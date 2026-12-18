//! Decoding pictures in Rust (PNG, JPEG, GIF, WebP, BMP, ICO, TIFF, TGA, QOI, PNM, DDS), on background
//! threads, with animation frames and the camera's rotation (EXIF orientation) applied.
//! The next and previous pictures in the folder are decoded ahead, so flipping through is instant.

use eframe::egui::ColorImage;
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use std::collections::HashMap;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::SystemTime;

pub struct Frame {
    pub image: ColorImage,
    pub delay_ms: u32,
}

pub struct Decoded {
    pub frames: Vec<Frame>,
    /// size of the original file in pixels (before any downscale for the graphics card)
    pub width: u32,
    pub height: u32,
    pub format: String,
    pub downscaled: bool,
    pub frames_cut: bool,
}

/// Animations bigger than this (all frames together) are cut, so a huge GIF can't eat all memory.
const MAX_ANIM_BYTES: usize = 600 << 20;

pub fn decode(path: &Path, max_side: u32) -> Result<Decoded, String> {
    let reader = ImageReader::open(path).map_err(|e| e.to_string())?.with_guessed_format().map_err(|e| e.to_string())?;
    let format = reader.format();
    let fname = format.map(|f| format!("{f:?}").to_uppercase()).unwrap_or_else(|| "?".into());
    let open = || -> Result<BufReader<std::fs::File>, String> { Ok(BufReader::new(std::fs::File::open(path).map_err(|e| e.to_string())?)) };

    // animations
    let anim: Option<Vec<image::Frame>> = match format {
        Some(ImageFormat::Gif) => {
            let d = image::codecs::gif::GifDecoder::new(open()?).map_err(|e| e.to_string())?;
            Some(collect_frames(d.into_frames()))
        }
        Some(ImageFormat::WebP) => {
            let d = image::codecs::webp::WebPDecoder::new(open()?).map_err(|e| e.to_string())?;
            if d.has_animation() { Some(collect_frames(d.into_frames())) } else { None }
        }
        Some(ImageFormat::Png) => {
            let d = image::codecs::png::PngDecoder::new(open()?).map_err(|e| e.to_string())?;
            if d.is_apng().unwrap_or(false) { Some(collect_frames(d.apng().map_err(|e| e.to_string())?.into_frames())) } else { None }
        }
        _ => None,
    };
    if let Some(frames) = anim {
        if frames.len() > 1 {
            let (w, h) = frames[0].buffer().dimensions();
            let mut out = Vec::new();
            let mut bytes = 0usize;
            let mut cut = false;
            for f in frames {
                let (num, den) = f.delay().numer_denom_ms();
                let mut delay = if den == 0 { 100 } else { num / den };
                if delay < 20 {
                    delay = 100; // browsers treat 0-10 ms GIF delays as 100 ms
                }
                let buf = f.into_buffer();
                bytes += buf.len();
                if bytes > MAX_ANIM_BYTES {
                    cut = true;
                    break;
                }
                let img = fit_max(DynamicImage::ImageRgba8(buf), max_side);
                out.push(Frame { image: to_color_image(img), delay_ms: delay });
            }
            return Ok(Decoded { frames: out, width: w, height: h, format: fname, downscaled: w.max(h) > max_side, frames_cut: cut });
        }
    }

    // still pictures
    let mut dec = reader.into_decoder().map_err(|e| e.to_string())?;
    let orientation = dec.orientation().ok();
    let mut img = DynamicImage::from_decoder(dec).map_err(|e| e.to_string())?;
    if let Some(o) = orientation {
        img.apply_orientation(o);
    }
    let (w, h) = (img.width(), img.height());
    let img = fit_max(img, max_side);
    Ok(Decoded { frames: vec![Frame { image: to_color_image(img), delay_ms: 0 }], width: w, height: h, format: fname, downscaled: w.max(h) > max_side, frames_cut: false })
}

fn collect_frames(it: image::Frames<'_>) -> Vec<image::Frame> {
    it.take(5000).filter_map(|f| f.ok()).collect()
}

/// Graphics cards can't show textures above a size limit (often 16384 px): shrink only those.
fn fit_max(img: DynamicImage, max_side: u32) -> DynamicImage {
    if img.width().max(img.height()) <= max_side {
        return img;
    }
    img.resize(max_side, max_side, image::imageops::FilterType::Triangle)
}

fn to_color_image(img: DynamicImage) -> ColorImage {
    let rgba = img.into_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    ColorImage::from_rgba_unmultiplied(size, rgba.as_raw())
}

type Key = (PathBuf, Option<SystemTime>);

/// Background decoder with a small cache (current + neighbours).
pub struct Loader {
    tx: Sender<(Key, Result<Arc<Decoded>, String>)>,
    rx: Receiver<(Key, Result<Arc<Decoded>, String>)>,
    cache: HashMap<Key, Arc<Decoded>>,
    errors: HashMap<Key, String>,
    pending: Vec<Key>,
    pub max_side: u32,
}

fn key(p: &Path) -> Key {
    (p.to_path_buf(), std::fs::metadata(p).and_then(|m| m.modified()).ok())
}

impl Loader {
    pub fn new() -> Self {
        let (tx, rx) = channel();
        Loader { tx, rx, cache: HashMap::new(), errors: HashMap::new(), pending: Vec::new(), max_side: 16384 }
    }

    /// Starts decoding if it isn't cached or running already.
    pub fn request(&mut self, p: &Path, wake: impl Fn() + Send + 'static) {
        let k = key(p);
        if self.cache.contains_key(&k) || self.pending.contains(&k) || self.errors.contains_key(&k) {
            return;
        }
        self.pending.push(k.clone());
        let tx = self.tx.clone();
        let max = self.max_side;
        std::thread::spawn(move || {
            let r = decode(&k.0, max).map(Arc::new);
            let _ = tx.send((k, r));
            wake();
        });
    }

    /// Collects finished decodes. Keeps only the pictures in `keep` cached.
    pub fn poll(&mut self, keep: &[PathBuf]) {
        while let Ok((k, r)) = self.rx.try_recv() {
            self.pending.retain(|x| x != &k);
            match r {
                Ok(d) => {
                    self.cache.insert(k, d);
                }
                Err(e) => {
                    self.errors.insert(k, e);
                }
            }
        }
        self.cache.retain(|k, _| keep.contains(&k.0));
        if self.errors.len() > 100 {
            self.errors.clear();
        }
    }

    pub fn get(&self, p: &Path) -> Option<Arc<Decoded>> {
        self.cache.get(&key(p)).cloned()
    }

    pub fn error(&self, p: &Path) -> Option<String> {
        self.errors.get(&key(p)).cloned()
    }

    pub fn forget(&mut self, p: &Path) {
        self.cache.retain(|k, _| k.0 != p);
        self.errors.retain(|k, _| k.0 != p);
    }
}
