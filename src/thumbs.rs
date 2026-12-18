//! Thumbnails for the gallery: made on background threads, only for the tiles on screen, and kept on disk
//! so a big folder opens instantly the second time.
//! Pictures: decoded in Rust. Videos and songs (cover art): one frame from a hidden second mpv player.

use crate::media::{self, Kind};
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};

pub const SIZE: u32 = 384;

pub enum Thumb {
    Pending,
    Ready(TextureHandle),
    None,
}

#[derive(Default)]
struct Queue {
    items: Vec<PathBuf>,
}

struct Shared {
    pics: Mutex<Queue>,
    media: Mutex<Queue>,
    cv: Condvar,
    engine: Mutex<Option<PathBuf>>,
}

pub struct Thumbs {
    shared: Arc<Shared>,
    rx: Receiver<(PathBuf, Option<ColorImage>)>,
    map: HashMap<PathBuf, Thumb>,
    last_seen: HashMap<PathBuf, u64>,
    frame: u64,
}

pub fn cache_dir() -> PathBuf {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("FloppaMedia");
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir)
        .join("floppa-media");
    base.join("thumbs")
}

fn cache_file(p: &Path) -> Option<PathBuf> {
    let m = std::fs::metadata(p).ok()?;
    let mtime = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    let mut h = Sha256::new();
    h.update(p.display().to_string().as_bytes());
    h.update(mtime.to_le_bytes());
    h.update(m.len().to_le_bytes());
    let hex: String = h.finalize().iter().take(16).map(|b| format!("{b:02x}")).collect();
    Some(cache_dir().join(format!("{hex}.jpg")))
}

fn load_jpg(p: &Path) -> Option<ColorImage> {
    let img = image::open(p).ok()?.into_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()))
}

fn save_jpg(p: &Path, img: &image::RgbaImage) {
    let rgb = image::DynamicImage::ImageRgba8(img.clone()).into_rgb8();
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = p.with_extension("part");
    if let Ok(f) = std::fs::File::create(&tmp) {
        let mut w = std::io::BufWriter::new(f);
        if image::codecs::jpeg::JpegEncoder::new_with_quality(&mut w, 82).encode_image(&rgb).is_ok() {
            drop(w);
            let _ = std::fs::rename(&tmp, p);
        }
    }
}

fn picture_thumb(p: &Path) -> Option<ColorImage> {
    let cf = cache_file(p);
    if let Some(c) = &cf {
        if let Some(i) = load_jpg(c) {
            return Some(i);
        }
    }
    let reader = image::ImageReader::open(p).ok()?.with_guessed_format().ok()?;
    let mut d2 = reader.into_decoder().ok()?;
    let orient = image::ImageDecoder::orientation(&mut d2).ok();
    let mut img = image::DynamicImage::from_decoder(d2).ok()?;
    if let Some(o) = orient {
        img.apply_orientation(o);
    }
    let t = img.thumbnail(SIZE, SIZE).into_rgba8();
    if let Some(c) = &cf {
        save_jpg(c, &t);
    }
    Some(ColorImage::from_rgba_unmultiplied([t.width() as usize, t.height() as usize], t.as_raw()))
}

impl Thumbs {
    pub fn new(ctx: &egui::Context) -> Self {
        let shared = Arc::new(Shared { pics: Mutex::new(Queue::default()), media: Mutex::new(Queue::default()), cv: Condvar::new(), engine: Mutex::new(None) });
        let (tx, rx) = channel();
        // leave a core free for the window and the player
        let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).saturating_sub(1).clamp(1, 3);
        for _ in 0..n {
            spawn_picture_worker(shared.clone(), tx.clone(), ctx.clone());
        }
        spawn_media_worker(shared.clone(), tx, ctx.clone());
        Thumbs { shared, rx, map: HashMap::new(), last_seen: HashMap::new(), frame: 0 }
    }

    /// The engine library, for video and song thumbnails (set once it's available).
    pub fn set_engine(&self, lib: Option<PathBuf>) {
        let mut e = self.shared.engine.lock().unwrap();
        if *e != lib {
            *e = lib;
            self.shared.cv.notify_all();
        }
    }

    /// Call once per frame with the files whose tiles are on screen.
    pub fn frame(&mut self, ctx: &egui::Context, visible: &[PathBuf]) {
        self.frame += 1;
        while let Ok((p, img)) = self.rx.try_recv() {
            let t = match img {
                Some(i) => Thumb::Ready(ctx.load_texture(format!("thumb:{}", p.display()), i, TextureOptions::LINEAR)),
                None => Thumb::None,
            };
            self.map.insert(p, t);
        }
        let vis: HashSet<&PathBuf> = visible.iter().collect();
        // forget queued work for tiles that scrolled away
        for q in [&self.shared.pics, &self.shared.media] {
            let mut q = q.lock().unwrap();
            let gone: Vec<PathBuf> = q.items.iter().filter(|p| !vis.contains(p)).cloned().collect();
            q.items.retain(|p| vis.contains(p));
            for g in gone {
                if matches!(self.map.get(&g), Some(Thumb::Pending)) {
                    self.map.remove(&g);
                }
            }
        }
        for p in visible {
            self.last_seen.insert(p.clone(), self.frame);
            if !self.map.contains_key(p) {
                self.map.insert(p.clone(), Thumb::Pending);
                let q = if media::kind_of(p) == Some(Kind::Image) { &self.shared.pics } else { &self.shared.media };
                q.lock().unwrap().items.push(p.clone());
                self.shared.cv.notify_all();
            }
        }
        // keep memory in check: drop textures of tiles not seen for a while
        if self.map.len() > 700 {
            let f = self.frame;
            let old: Vec<PathBuf> = self.last_seen.iter().filter(|(_, s)| f - **s > 300).map(|(p, _)| p.clone()).collect();
            for p in old {
                if !matches!(self.map.get(&p), Some(Thumb::Pending)) {
                    self.map.remove(&p);
                    self.last_seen.remove(&p);
                }
            }
        }
    }

    pub fn get(&self, p: &Path) -> Option<&Thumb> {
        self.map.get(p)
    }

    pub fn busy(&self) -> bool {
        !self.shared.pics.lock().unwrap().items.is_empty() || self.map.values().any(|t| matches!(t, Thumb::Pending))
    }
}

fn pop(q: &Mutex<Queue>, shared: &Shared, need_engine: bool) -> PathBuf {
    let mut g = q.lock().unwrap();
    loop {
        let engine_ok = !need_engine || shared.engine.lock().unwrap().is_some();
        if engine_ok {
            // newest request first: what you just scrolled to
            if let Some(p) = g.items.pop() {
                return p;
            }
        }
        g = shared.cv.wait_timeout(g, std::time::Duration::from_millis(500)).unwrap().0;
    }
}

fn spawn_picture_worker(shared: Arc<Shared>, tx: Sender<(PathBuf, Option<ColorImage>)>, ctx: egui::Context) {
    std::thread::spawn(move || loop {
        let p = pop(&shared.pics, &shared, false);
        let img = picture_thumb(&p);
        if tx.send((p, img)).is_err() {
            return;
        }
        ctx.request_repaint();
    });
}

fn spawn_media_worker(shared: Arc<Shared>, tx: Sender<(PathBuf, Option<ColorImage>)>, ctx: egui::Context) {
    std::thread::spawn(move || {
        let outdir = cache_dir().join("work");
        let _ = std::fs::create_dir_all(&outdir);
        let mut player: Option<(PathBuf, crate::mpv::Mpv)> = None;
        loop {
            let p = pop(&shared.media, &shared, true);
            let cf = cache_file(&p);
            if let Some(i) = cf.as_ref().and_then(|c| load_jpg(c)) {
                let _ = tx.send((p, Some(i)));
                ctx.request_repaint();
                continue;
            }
            // a marker file remembers "no picture" (songs without cover art), so it isn't tried again
            if let Some(c) = &cf {
                if c.with_extension("none").exists() {
                    let _ = tx.send((p, None));
                    continue;
                }
            }
            let lib = shared.engine.lock().unwrap().clone();
            let Some(lib) = lib else { continue };
            if player.as_ref().map(|(l, _)| l != &lib).unwrap_or(true) {
                player = crate::mpv::Mpv::thumbnailer(&lib, &outdir).ok().map(|m| (lib.clone(), m));
            }
            let Some((_, m)) = &player else {
                let _ = tx.send((p, None));
                continue;
            };
            let frame = outdir.join("00000001.jpg");
            let _ = std::fs::remove_file(&frame);
            m.command(&["loadfile", &p.display().to_string()]);
            let start = std::time::Instant::now();
            loop {
                match m.wait_event(1.0) {
                    Some(crate::mpv::MpvEvent::EndFile { .. }) => break,
                    _ => {}
                }
                if start.elapsed().as_secs() > 12 {
                    m.command(&["stop"]);
                    break;
                }
            }
            let img = load_jpg(&frame);
            match (&img, &cf) {
                (Some(_), Some(c)) => {
                    let _ = std::fs::create_dir_all(cache_dir());
                    let _ = std::fs::copy(&frame, c);
                }
                (None, Some(c)) => {
                    let _ = std::fs::write(c.with_extension("none"), b"");
                }
                _ => {}
            }
            if tx.send((p, img)).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    });
}
