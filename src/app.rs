//! The window: picture viewer, video and music player, settings page.

use crate::icons::{self, Icon};
use crate::media::{self, Kind};
use crate::mpv::{self, GetProcAddress, Mpv, MpvEvent, Renderer};
use crate::picture::{Decoded, Loader};
use crate::settings::{Backdrop, Settings, ThemeChoice};
use crate::{engine, system, update};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Button, Color32, CornerRadius, CursorIcon, FontId, Key, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, TextureHandle,
    TextureOptions, Ui, Vec2, ViewportCommand,
};
use eframe::glow::{self, HasContext};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const ACCENT: Color32 = Color32::from_rgb(0xE0, 0x6C, 0x4C);
const AMBER: Color32 = Color32::from_rgb(0xF5, 0xA5, 0x24);

// ---------------------------------------------------------------- state

struct PicView {
    path: PathBuf,
    data: Option<Arc<Decoded>>,
    tex: Vec<TextureHandle>,
    tex_nearest: Option<TextureHandle>,
    frame: usize,
    next_frame: Instant,
    /// None = fit to window
    zoom: Option<f32>,
    pan: Vec2,
    rot: u8,
    flip: bool,
    error: Option<String>,
}

struct MediaView {
    path: PathBuf,
    kind: Kind,
    loaded: bool,
    error: Option<String>,
}

enum View {
    Empty,
    Pic(PicView),
    Media(MediaView),
}

enum EngineState {
    Unknown,
    Ready(Arc<Mpv>),
    Missing,
    Downloading(Receiver<Result<PathBuf, String>>),
    Failed(String),
}

/// Shared with the OpenGL paint callback.
struct Gl {
    mpv: Option<Arc<Mpv>>,
    renderer: Option<Renderer>,
    fbo: Option<glow::Framebuffer>,
    tex: Option<glow::Texture>,
    size: (i32, i32),
    gpa: Option<GetProcAddress>,
    ctx: egui::Context,
    error: Option<String>,
}

#[derive(Default, Clone)]
struct PlayState {
    pos: f64,
    dur: f64,
    paused: bool,
    eof: bool,
    has_video: bool,
    speed: f64,
    looping: bool,
    title: String,
    artist: String,
    album: String,
    vw: i64,
    vh: i64,
    sub_margin: f64,
}

enum Dialog {
    Delete(PathBuf),
    Message(String, String),
    RemoveApp(String, String),
}

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Viewer,
    Settings,
}

pub struct App {
    settings: Settings,
    saved_settings: Settings,
    view: View,
    list: Vec<PathBuf>,
    index: usize,
    loader: Loader,
    engine: EngineState,
    gl: Arc<Mutex<Gl>>,
    play: PlayState,
    fullscreen: bool,
    last_mouse_move: Instant,
    last_mouse_pos: Option<Pos2>,
    slideshow: Option<Instant>,
    dialogs: Vec<Dialog>,
    page: Page,
    inbox: Arc<Mutex<Vec<PathBuf>>>,
    toast: Option<(String, Instant)>,
    upd_rx: Option<Receiver<Result<update::Info, String>>>,
    upd_info: Option<update::Info>,
    /// installs by itself, without a restart
    upd_quiet: Option<(update::Info, Receiver<Result<(), String>>)>,
    upd_installing: Option<Receiver<Result<PathBuf, String>>>,
    upd_msg: Option<String>,
    upd_manual: bool,
    sys: system::Status,
    sys_rx: Option<Receiver<Vec<(String, String, bool)>>>,
    sys_busy: Option<Receiver<Result<String, String>>>,
    title: String,
    owns_ipc: bool,
    applied_theme: Option<ThemeChoice>,
    seek_drag: Option<f64>,
    want_engine_download: bool,
    engine_size: u64,
    pending_load: Option<PathBuf>,
    gallery: bool,
    thumbs: crate::thumbs::Thumbs,
    filter: Filter,
    gallery_sel: usize,
    gallery_scroll: bool,
    gallery_cols: usize,
    kick_until: Option<Instant>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Pictures,
    Videos,
    Music,
}

impl Filter {
    fn keep(self, p: &Path) -> bool {
        match (self, media::kind_of(p)) {
            (Filter::All, Some(_)) => true,
            (Filter::Pictures, Some(k)) => k.is_picture(),
            (Filter::Videos, Some(k)) => k == Kind::Video,
            (Filter::Music, Some(k)) => k == Kind::Audio,
            _ => false,
        }
    }
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, args: crate::Args) -> Self {
        let settings = Settings::load();
        cc.egui_ctx.set_fonts(crate::fonts::definitions());
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let inbox = Arc::new(Mutex::new(Vec::new()));
        let gpa = cc.get_proc_address.clone().map(|f| {
            let f: GetProcAddress = Arc::new(move |name: &std::ffi::CStr| f(name));
            f
        });
        let mut loader = Loader::new();
        loader.max_side = cc.egui_ctx.input(|i| i.max_texture_side).max(2048) as u32;
        let mut app = App {
            saved_settings: settings.clone(),
            settings,
            view: View::Empty,
            list: Vec::new(),
            index: 0,
            loader,
            engine: EngineState::Unknown,
            gl: Arc::new(Mutex::new(Gl { mpv: None, renderer: None, fbo: None, tex: None, size: (0, 0), gpa, ctx: cc.egui_ctx.clone(), error: None })),
            play: PlayState::default(),
            fullscreen: false,
            last_mouse_move: Instant::now(),
            last_mouse_pos: None,
            slideshow: None,
            dialogs: Vec::new(),
            page: Page::Viewer,
            inbox: inbox.clone(),
            toast: None,
            upd_rx: None,
            upd_info: None,
            upd_quiet: None,
            upd_installing: None,
            upd_msg: None,
            upd_manual: false,
            sys: system::Status::default(),
            sys_rx: None,
            sys_busy: None,
            title: String::new(),
            owns_ipc: !args.new_window,
            applied_theme: None,
            seek_drag: None,
            want_engine_download: false,
            engine_size: 0,
            pending_load: None,
            gallery: false,
            thumbs: crate::thumbs::Thumbs::new(&cc.egui_ctx),
            filter: Filter::All,
            gallery_sel: 0,
            gallery_scroll: false,
            gallery_cols: 1,
            kick_until: None,
        };
        if app.owns_ipc {
            let ctx = cc.egui_ctx.clone();
            crate::ipc::listen(inbox, move || ctx.request_repaint());
        }
        if let Some(f) = args.files.first() {
            app.open(f.clone(), &cc.egui_ctx);
        }
        if args.after_update {
            app.toast(format!("Updated to version {}", crate::VERSION));
        }
        // Windows: fetch the engine in the background on first start, so the first video plays right away
        #[cfg(windows)]
        if engine::find().is_none() {
            app.want_engine_download = true;
            app.start_update_check(false, Duration::from_millis(500));
        }
        let now = chrono::Utc::now().timestamp();
        if app.settings.auto_update() && !packaged() && now - app.settings.last_update_check > 20 * 3600 && app.upd_rx.is_none() {
            app.start_update_check(false, Duration::from_secs(4));
        }
        app
    }

    fn toast(&mut self, s: String) {
        self.toast = Some((s, Instant::now()));
    }

    // ---------------------------------------------------------------- engine

    fn engine(&mut self, ctx: &egui::Context) -> Option<Arc<Mpv>> {
        if let EngineState::Ready(m) = &self.engine {
            return Some(m.clone());
        }
        if matches!(self.engine, EngineState::Unknown) {
            match engine::find() {
                Some(p) => self.start_engine(&p, ctx),
                None => {
                    self.engine = EngineState::Missing;
                    #[cfg(windows)]
                    {
                        self.want_engine_download = true;
                        if self.upd_info.is_none() {
                            self.start_update_check(false, Duration::ZERO);
                        }
                    }
                }
            }
        }
        if let EngineState::Ready(m) = &self.engine { Some(m.clone()) } else { None }
    }

    fn engine_text(&self) -> String {
        if self.engine_size > 0 {
            format!("Getting the video and music engine (only once, {:.0} MB)...", self.engine_size as f64 / 1e6)
        } else {
            "Getting the video and music engine (only once)...".into()
        }
    }

    fn start_engine(&mut self, lib: &Path, ctx: &egui::Context) {
        let c = ctx.clone();
        match Mpv::new(lib, &crate::settings::config_dir(), self.settings.hwdec, move || c.request_repaint()) {
            Ok(m) => {
                let m = Arc::new(m);
                m.set_f64("volume", self.settings.volume);
                m.set_flag("mute", self.settings.muted);
                self.gl.lock().unwrap().mpv = Some(m.clone());
                self.engine = EngineState::Ready(m);
                self.thumbs.set_engine(Some(lib.to_path_buf()));
            }
            Err(e) => self.engine = EngineState::Failed(format!("The video engine couldn't start: {e}")),
        }
    }

    // ---------------------------------------------------------------- opening files

    /// The folder's media files with the gallery's filter and sort order (`keep` always stays in).
    fn build_list(&self, anchor: &Path) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = media::folder_list(anchor).into_iter().filter(|p| p == anchor || self.filter.keep(p)).collect();
        if self.settings.sort_newest {
            let mut with_t: Vec<(std::time::SystemTime, PathBuf)> =
                v.into_iter().map(|p| (std::fs::metadata(&p).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), p)).collect();
            with_t.sort_by(|a, b| b.0.cmp(&a.0));
            v = with_t.into_iter().map(|x| x.1).collect();
        }
        v
    }

    fn open(&mut self, path: PathBuf, ctx: &egui::Context) {
        let path = std::fs::canonicalize(&path).map(strip_unc).unwrap_or(path);
        if path.is_dir() {
            self.open_folder(path, ctx);
            return;
        }
        self.list = self.build_list(&path);
        self.index = self.list.iter().position(|p| p == &path).unwrap_or(0);
        self.settings.push_recent(&path);
        self.gallery = false;
        self.show_current(ctx);
    }

    /// A folder opens in the gallery.
    fn open_folder(&mut self, dir: PathBuf, ctx: &egui::Context) {
        let list: Vec<PathBuf> = media::dir_list(&dir).into_iter().filter(|p| self.filter.keep(p)).collect();
        if list.is_empty() {
            self.toast("No pictures, videos or music in that folder".into());
            return;
        }
        self.leave_media();
        self.list = list;
        self.index = 0;
        if self.settings.sort_newest {
            let first = self.list[0].clone();
            self.list = self.build_list(&first);
        }
        self.view = View::Empty;
        self.gallery = true;
        self.gallery_sel = 0;
        self.gallery_scroll = true;
        self.page = Page::Viewer;
        let _ = ctx;
    }

    fn enter_gallery(&mut self) {
        if self.list.is_empty() {
            return;
        }
        if let Some(m) = self.mpv() {
            m.set_flag("pause", true);
        }
        self.slideshow = None;
        self.gallery = true;
        self.gallery_sel = self.index;
        self.gallery_scroll = true;
        self.page = Page::Viewer;
    }

    fn leave_gallery_to(&mut self, i: usize, ctx: &egui::Context) {
        self.gallery = false;
        let same = self.current_path().as_ref() == self.list.get(i);
        self.index = i;
        if !same {
            self.show_current(ctx);
        }
    }

    fn show_current(&mut self, ctx: &egui::Context) {
        self.page = Page::Viewer;
        let Some(path) = self.list.get(self.index).cloned() else {
            self.view = View::Empty;
            return;
        };
        self.leave_media();
        let kind = media::kind_of(&path).unwrap_or(Kind::Image);
        if kind == Kind::Image {
            let c = ctx.clone();
            self.loader.request(&path, move || c.request_repaint());
            self.view = View::Pic(PicView {
                path,
                data: None,
                tex: Vec::new(),
                tex_nearest: None,
                frame: 0,
                next_frame: Instant::now(),
                zoom: None,
                pan: Vec2::ZERO,
                rot: 0,
                flip: false,
                error: None,
            });
            self.preload(ctx);
        } else {
            self.view = View::Media(MediaView { path: path.clone(), kind, loaded: false, error: None });
            self.play = PlayState { speed: 1.0, ..Default::default() };
            if let Some(m) = self.engine(ctx) {
                m.set_str("loop-file", if kind == Kind::EngineImage { "inf" } else { "no" });
                m.set_flag("pause", false);
                m.set_f64("speed", 1.0);
                // mpv needs its OpenGL renderer before a video starts: the first paint creates it, then the file loads
                if self.gl.lock().unwrap().renderer.is_some() {
                    m.load(&path);
                } else {
                    self.pending_load = Some(path.clone());
                    ctx.request_repaint();
                }
            }
        }
    }

    /// Stops a playing file (saving the position of long videos first).
    fn leave_media(&mut self) {
        if let View::Media(mv) = &self.view {
            if let EngineState::Ready(m) = &self.engine {
                let (pos, dur) = (self.play.pos, self.play.dur);
                if self.settings.remember_position && mv.kind == Kind::Video && dur > 300.0 && pos > 15.0 && dur - pos > 30.0 {
                    m.command(&["write-watch-later-config"]);
                } else if mv.kind == Kind::Video {
                    m.command(&["delete-watch-later-config"]);
                }
                m.command(&["stop"]);
            }
        }
    }

    fn preload(&mut self, ctx: &egui::Context) {
        let n = self.list.len();
        if n < 2 {
            return;
        }
        for i in [(self.index + 1) % n, (self.index + n - 1) % n] {
            if media::kind_of(&self.list[i]) == Some(Kind::Image) {
                let c = ctx.clone();
                let p = self.list[i].clone();
                self.loader.request(&p, move || c.request_repaint());
            }
        }
    }

    fn step(&mut self, d: i32, ctx: &egui::Context) {
        let n = self.list.len();
        if n == 0 {
            return;
        }
        // the folder may have changed: refresh it so new files show up and deleted ones don't
        if let Some(cur) = self.list.get(self.index).cloned() {
            let fresh = self.build_list(&cur);
            if let Some(i) = fresh.iter().position(|p| p == &cur) {
                self.list = fresh;
                self.index = i;
            }
        }
        let n = self.list.len() as i32;
        self.index = (((self.index as i32 + d) % n + n) % n) as usize;
        self.show_current(ctx);
    }

    /// Next file of the same kind (for playing music / videos one after another).
    fn next_same_kind(&mut self, ctx: &egui::Context) -> bool {
        let Some(kind) = self.list.get(self.index).and_then(|p| media::kind_of(p)) else { return false };
        for i in self.index + 1..self.list.len() {
            if media::kind_of(&self.list[i]) == Some(kind) {
                self.index = i;
                self.show_current(ctx);
                return true;
            }
        }
        false
    }

    fn current_path(&self) -> Option<PathBuf> {
        match &self.view {
            View::Pic(p) => Some(p.path.clone()),
            View::Media(m) => Some(m.path.clone()),
            View::Empty => None,
        }
    }

    fn open_folder_dialog(&mut self, ctx: &egui::Context) {
        let mut d = rfd::FileDialog::new().set_title("Open a folder");
        if let Some(dir) = self.current_path().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
            d = d.set_directory(dir);
        }
        if let Some(dir) = d.pick_folder() {
            self.open_folder(dir, ctx);
        }
    }

    fn open_dialog(&mut self, ctx: &egui::Context) {
        let mut all: Vec<&str> = Vec::new();
        all.extend(media::IMAGE_EXT);
        all.extend(media::ENGINE_IMAGE_EXT);
        all.extend(media::VIDEO_EXT);
        all.extend(media::AUDIO_EXT);
        let mut dlg = rfd::FileDialog::new()
            .add_filter("Pictures, videos and music", &all)
            .add_filter("Pictures", &[media::IMAGE_EXT, media::ENGINE_IMAGE_EXT].concat())
            .add_filter("Videos", media::VIDEO_EXT)
            .add_filter("Music", media::AUDIO_EXT)
            .add_filter("All files", &["*"]);
        if let Some(dir) = self.current_path().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
            dlg = dlg.set_directory(dir);
        }
        if let Some(p) = dlg.pick_file() {
            self.open(p, ctx);
        }
    }

    fn delete_now(&mut self, path: PathBuf, ctx: &egui::Context) {
        self.leave_media();
        if let View::Pic(_) | View::Media(_) = self.view {
            self.view = View::Empty;
        }
        match trash::delete(&path) {
            Ok(()) => {
                self.loader.forget(&path);
                if let Some(i) = self.list.iter().position(|p| p == &path) {
                    self.list.remove(i);
                    if self.list.is_empty() {
                        self.view = View::Empty;
                    } else {
                        self.index = i.min(self.list.len() - 1);
                        self.show_current(ctx);
                    }
                }
                self.toast("Moved to the Recycle Bin".into());
            }
            Err(e) => {
                self.dialogs.push(Dialog::Message("Couldn't delete the file".into(), e.to_string()));
                self.show_current(ctx);
            }
        }
    }

    // ---------------------------------------------------------------- updates & background work

    fn start_update_check(&mut self, manual: bool, delay: Duration) {
        if packaged() {
            if manual {
                self.upd_msg = Some("Updates come with \"Update FloppaOS\".".into());
            }
            return;
        }
        if self.upd_rx.is_some() {
            return;
        }
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            std::thread::sleep(delay);
            let _ = tx.send(update::check());
        });
        self.upd_rx = Some(rx);
        self.upd_manual = manual;
        if manual {
            self.upd_msg = Some("Checking for updates...".into());
        }
    }

    /// The first start: may the app update itself? Until it is answered nothing is looked for.
    fn ask_updates(&mut self, ctx: &egui::Context) {
        if !self.settings.ask_updates() || packaged() {
            return;
        }
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("ask-updates")).show(ctx, |ui| {
            ui.set_width(430.0);
            ui.label(RichText::new("Allow automatic updates?").size(18.0).strong());
            ui.add_space(6.0);
            ui.label("Yes: Floppa Media looks for a new version once a day and installs it by itself. It counts from the next start, nothing closes while you use it.");
            ui.add_space(4.0);
            ui.label("No: it never looks. You click Check now in the settings, see what is new, and decide.");
            ui.add_space(4.0);
            ui.label(RichText::new("Every update is checked before it replaces anything. You can change this any time in the settings.").weak().small());
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.add(Button::new(RichText::new("Yes, update automatically").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                    answer = Some(true);
                }
                if ui.button("No, I update myself").clicked() {
                    answer = Some(false);
                }
            });
        });
        if let Some(yes) = answer {
            self.settings.check_updates = yes;
            self.settings.updates_asked = true;
            self.settings.save();
            if yes {
                self.start_update_check(false, Duration::ZERO);
            }
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.upd_rx {
            if let Ok(r) = rx.try_recv() {
                self.upd_rx = None;
                self.settings.last_update_check = chrono::Utc::now().timestamp();
                match r {
                    Ok(info) => {
                        self.engine_size = info.engine.as_ref().map(|e| e.size).unwrap_or(0);
                        if update::newer(&info.version, crate::VERSION) && !self.upd_manual {
                            // looked by itself: install it too, or say nothing (Windows also looks for the video engine)
                            if self.settings.auto_update() && !packaged() {
                                let (tx, rx) = channel();
                                let i = info.clone();
                                std::thread::spawn(move || {
                                    let _ = tx.send(update::install(&i).map(|_| ()));
                                });
                                self.upd_quiet = Some((info.clone(), rx));
                            }
                        } else if update::newer(&info.version, crate::VERSION) {
                            if self.upd_manual || info.version != self.settings.skipped_version {
                                self.upd_msg = None;
                                self.upd_info = Some(info.clone());
                            }
                        } else if self.upd_manual {
                            self.upd_msg = Some(format!("You have the newest version ({}).", crate::VERSION));
                        }
                        #[cfg(windows)]
                        if self.want_engine_download {
                            self.want_engine_download = false;
                            let (tx, rx) = channel();
                            let c = ctx.clone();
                            std::thread::spawn(move || {
                                let _ = tx.send(engine::download(&info));
                                c.request_repaint();
                            });
                            self.engine = EngineState::Downloading(rx);
                        }
                    }
                    Err(e) => {
                        if self.upd_manual {
                            self.upd_msg = Some(format!("Couldn't check for updates: {e}"));
                        }
                        if self.want_engine_download {
                            self.want_engine_download = false;
                            self.engine = EngineState::Failed(format!("Couldn't download the video and music engine: {e}"));
                        }
                    }
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(300));
            }
        }
        if let EngineState::Downloading(rx) = &self.engine {
            match rx.try_recv() {
                Ok(Ok(p)) => {
                    self.start_engine(&p, ctx);
                    if let View::Media(_) = self.view {
                        self.show_current(ctx);
                    }
                }
                Ok(Err(e)) => self.engine = EngineState::Failed(e),
                Err(_) => ctx.request_repaint_after(Duration::from_millis(300)),
            }
        }
        if let Some(r) = self.upd_quiet.as_ref().map(|q| q.1.try_recv()) {
            match r {
                Ok(r) => {
                    let (info, _) = self.upd_quiet.take().unwrap();
                    match r {
                        Ok(()) => self.toast(format!("Version {} is in place. It counts from the next start", info.version)),
                        // by itself it didn't work: the window in the corner offers it
                        Err(_) => self.upd_info = Some(info),
                    }
                }
                Err(_) => ctx.request_repaint_after(Duration::from_millis(500)),
            }
        }
        if let Some(rx) = &self.upd_installing {
            if let Ok(r) = rx.try_recv() {
                self.upd_installing = None;
                match r {
                    Ok(exe) => {
                        self.leave_media();
                        self.settings.save();
                        crate::ipc::clear();
                        let mut cmd = std::process::Command::new(exe);
                        cmd.arg("--updated");
                        if let Some(p) = self.current_path() {
                            cmd.arg(p);
                        }
                        let _ = cmd.spawn();
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                    Err(e) => self.upd_msg = Some(e),
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }
        if let Some(rx) = &self.sys_rx {
            if let Ok(v) = rx.try_recv() {
                self.sys.apps = Some(v);
                self.sys_rx = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(300));
            }
        }
        if let Some(rx) = &self.sys_busy {
            if let Ok(r) = rx.try_recv() {
                self.sys_busy = None;
                match r {
                    Ok(m) => self.toast(m),
                    Err(e) => self.dialogs.push(Dialog::Message("That didn't work".into(), e)),
                }
                self.refresh_sys();
            } else {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }
    }

    fn refresh_sys(&mut self) {
        self.sys = system::status();
        #[cfg(windows)]
        {
            let (tx, rx) = channel();
            std::thread::spawn(move || {
                let _ = tx.send(system::windows_apps());
            });
            self.sys_rx = Some(rx);
        }
    }

    fn run_sys(&mut self, f: impl FnOnce() -> Result<String, String> + Send + 'static) {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(f());
        });
        self.sys_busy = Some(rx);
    }

    // ---------------------------------------------------------------- player state

    fn poll_player(&mut self, ctx: &egui::Context) {
        let EngineState::Ready(m) = &self.engine else { return };
        let m = m.clone();
        if self.pending_load.is_some() && self.gl.lock().unwrap().renderer.is_some() {
            if let Some(p) = self.pending_load.take() {
                if matches!(&self.view, View::Media(mv) if mv.path == p) {
                    m.load(&p);
                }
            }
        }
        let mut reached_end = false;
        for ev in m.events() {
            match ev {
                MpvEvent::FileLoaded => {
                    if let View::Media(mv) = &mut self.view {
                        mv.loaded = true;
                        mv.error = None;
                        self.kick_until = Some(Instant::now() + Duration::from_millis(1500));
                    }
                }
                MpvEvent::EndFile { error: Some(e), .. } => {
                    if let View::Media(mv) = &mut self.view {
                        mv.error = Some(format!("This file can't be played ({e})."));
                    }
                }
                _ => {}
            }
        }
        if let View::Media(mv) = &self.view {
            let p = &mut self.play;
            p.pos = m.get_f64("time-pos").unwrap_or(0.0);
            p.dur = m.get_f64("duration").unwrap_or(0.0);
            p.paused = m.get_flag("pause").unwrap_or(false);
            let eof = m.get_flag("eof-reached").unwrap_or(false);
            if eof && !p.eof && mv.loaded {
                reached_end = true;
            }
            p.eof = eof;
            p.vw = m.get_i64("dwidth").unwrap_or(0);
            p.vh = m.get_i64("dheight").unwrap_or(0);
            let had = p.has_video;
            p.has_video = p.vw > 0 && p.vh > 0;
            // a new picture (video or cover art) just showed up: keep drawing for a moment so
            // the first frame always reaches the screen
            if p.has_video != had {
                self.kick_until = Some(Instant::now() + Duration::from_millis(1500));
            }
            if let Some(t) = self.kick_until {
                if Instant::now() < t {
                    ctx.request_repaint();
                } else {
                    self.kick_until = None;
                }
            }
            p.speed = m.get_f64("speed").unwrap_or(1.0);
            p.looping = m.get_str("loop-file").map(|s| s != "no").unwrap_or(false);
            if mv.loaded && p.title.is_empty() {
                p.title = m.get_str("metadata/by-key/title").or_else(|| m.get_str("media-title")).unwrap_or_default();
                p.artist = m.get_str("metadata/by-key/artist").or_else(|| m.get_str("metadata/by-key/album_artist")).unwrap_or_default();
                p.album = m.get_str("metadata/by-key/album").unwrap_or_default();
            }
            if !p.paused {
                // the clock on screen: 4 updates a second are enough (video frames repaint on their own)
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        }
        if reached_end && self.settings.autoplay_next && !self.play.looping {
            let is_av = matches!(&self.view, View::Media(mv) if mv.kind == Kind::Audio || mv.kind == Kind::Video);
            if is_av {
                if let View::Media(mv) = &self.view {
                    if mv.kind == Kind::Video {
                        m.command(&["delete-watch-later-config"]);
                    }
                }
                self.next_same_kind(ctx);
            }
        }
    }

    fn mpv(&self) -> Option<Arc<Mpv>> {
        if let EngineState::Ready(m) = &self.engine { Some(m.clone()) } else { None }
    }

    fn toggle_pause(&mut self) {
        if let Some(m) = self.mpv() {
            if self.play.eof {
                m.command(&["seek", "0", "absolute"]);
                m.set_flag("pause", false);
            } else {
                m.command(&["cycle", "pause"]);
            }
        }
    }

    fn seek(&self, secs: f64) {
        if let Some(m) = self.mpv() {
            m.command(&["seek", &format!("{secs}"), "relative", "exact"]);
        }
    }

    fn set_volume(&mut self, v: f64) {
        self.settings.volume = v.clamp(0.0, 150.0);
        if let Some(m) = self.mpv() {
            m.set_f64("volume", self.settings.volume);
            if self.settings.muted && v > 0.0 {
                self.settings.muted = false;
                m.set_flag("mute", false);
            }
        }
    }

    fn toggle_mute(&mut self) {
        self.settings.muted = !self.settings.muted;
        if let Some(m) = self.mpv() {
            m.set_flag("mute", self.settings.muted);
        }
    }

    fn set_fullscreen(&mut self, on: bool, ctx: &egui::Context) {
        self.fullscreen = on;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(on));
    }

    // ---------------------------------------------------------------- keyboard

    fn keys(&mut self, ctx: &egui::Context) {
        if !self.dialogs.is_empty() || self.page == Page::Settings || ctx.memory(|m| m.focused().is_some()) {
            if self.page == Page::Settings && ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.page = Page::Viewer;
            }
            return;
        }
        let (events, mods) = ctx.input(|i| (i.events.clone(), i.modifiers));
        let pressed: Vec<Key> = events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Key { key, pressed: true, .. } => Some(*key),
                _ => None,
            })
            .collect();
        if self.gallery {
            self.gallery_keys(&pressed, mods, ctx);
            return;
        }
        let is_media = matches!(&self.view, View::Media(mv) if mv.kind != Kind::EngineImage);
        for k in pressed {
            match k {
                Key::O if mods.command && mods.shift => self.open_folder_dialog(ctx),
                Key::O if mods.command => self.open_dialog(ctx),
                Key::G if !mods.command => self.enter_gallery(),
                Key::F11 | Key::F if !mods.command => {
                    let f = !self.fullscreen;
                    self.set_fullscreen(f, ctx)
                }
                Key::Escape => {
                    if self.slideshow.is_some() {
                        self.slideshow = None;
                    } else if self.fullscreen {
                        self.set_fullscreen(false, ctx)
                    }
                }
                Key::Delete => {
                    if let Some(p) = self.current_path() {
                        if self.settings.confirm_delete {
                            self.dialogs.push(Dialog::Delete(p));
                        } else {
                            self.delete_now(p, ctx);
                        }
                    }
                }
                Key::I if !mods.command => self.settings.show_info = !self.settings.show_info,
                Key::PageDown | Key::N => self.step(1, ctx),
                Key::PageUp | Key::P if !mods.command => self.step(-1, ctx),
                Key::Home if !is_media => {
                    self.index = 0;
                    self.show_current(ctx)
                }
                Key::End if !is_media => {
                    self.index = self.list.len().saturating_sub(1);
                    self.show_current(ctx)
                }
                Key::C if mods.command => self.copy(mods.shift),
                _ => {}
            }
            if is_media {
                match k {
                    Key::Space | Key::K => self.toggle_pause(),
                    Key::ArrowLeft => self.seek(if mods.command { -60.0 } else if mods.shift { -1.0 } else { -5.0 }),
                    Key::ArrowRight => self.seek(if mods.command { 60.0 } else if mods.shift { 1.0 } else { 5.0 }),
                    Key::J => self.seek(-10.0),
                    Key::L => self.seek(10.0),
                    Key::ArrowUp => self.set_volume(self.settings.volume + 5.0),
                    Key::ArrowDown => self.set_volume(self.settings.volume - 5.0),
                    Key::M => self.toggle_mute(),
                    Key::Comma => {
                        if let Some(m) = self.mpv() {
                            m.command(&["frame-back-step"]);
                        }
                    }
                    Key::Period => {
                        if let Some(m) = self.mpv() {
                            m.command(&["frame-step"]);
                        }
                    }
                    Key::OpenBracket => self.speed_step(-1),
                    Key::CloseBracket => self.speed_step(1),
                    Key::Backspace => {
                        if let Some(m) = self.mpv() {
                            m.set_f64("speed", 1.0);
                        }
                    }
                    Key::S if !mods.command => {
                        if let Some(m) = self.mpv() {
                            m.command(&["screenshot", "video"]);
                            self.toast("Screenshot saved in Pictures\\Floppa Media".into());
                        }
                    }
                    _ => {}
                }
            } else {
                match k {
                    Key::ArrowRight | Key::Space if !mods.command => self.step(1, ctx),
                    Key::ArrowLeft if !mods.command => self.step(-1, ctx),
                    Key::Plus | Key::Equals => self.zoom_by(1.25, None),
                    Key::Minus => self.zoom_by(0.8, None),
                    Key::Num0 => self.set_zoom(None),
                    Key::Num1 => self.set_zoom(Some(1.0)),
                    Key::R => self.rotate(if mods.shift { 3 } else { 1 }),
                    Key::H if !mods.command => {
                        if let View::Pic(p) = &mut self.view {
                            p.flip = !p.flip;
                        }
                    }
                    Key::F5 => self.toggle_slideshow(),
                    _ => {}
                }
            }
        }
    }

    fn speed_step(&mut self, d: i32) {
        const S: [f64; 9] = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 3.0];
        let cur = self.play.speed;
        let i = S.iter().position(|s| (*s - cur).abs() < 0.01).unwrap_or(3) as i32;
        let n = S[(i + d).clamp(0, S.len() as i32 - 1) as usize];
        if let Some(m) = self.mpv() {
            m.set_f64("speed", n);
        }
        self.toast(format!("Speed {n}x"));
    }

    fn toggle_slideshow(&mut self) {
        if self.slideshow.is_some() {
            self.slideshow = None;
        } else {
            self.slideshow = Some(Instant::now());
            self.toast("Slideshow: Esc to stop".into());
        }
    }

    fn copy(&mut self, path_only: bool) {
        let Some(p) = self.current_path() else { return };
        if path_only {
            if let Ok(mut cb) = arboard::Clipboard::new() {
                let _ = cb.set_text(p.display().to_string());
                self.toast("Path copied".into());
            }
            return;
        }
        if let View::Pic(pv) = &self.view {
            if let Some(d) = &pv.data {
                let img = &d.frames[pv.frame.min(d.frames.len() - 1)].image;
                let bytes: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
                let ok = arboard::Clipboard::new()
                    .and_then(|mut cb| cb.set_image(arboard::ImageData { width: img.resolution()[0], height: img.resolution()[1], bytes: bytes.into() }))
                    .is_ok();
                self.toast(if ok { "Picture copied".into() } else { "Couldn't copy the picture".into() });
                return;
            }
        }
        if let Ok(mut cb) = arboard::Clipboard::new() {
            let _ = cb.set_text(p.display().to_string());
            self.toast("Path copied".into());
        }
    }

    // ---------------------------------------------------------------- picture zoom

    fn set_zoom(&mut self, z: Option<f32>) {
        if let View::Pic(p) = &mut self.view {
            p.zoom = z.map(|z| z.clamp(0.02, 64.0));
            p.pan = Vec2::ZERO;
        }
    }

    fn zoom_by(&mut self, f: f32, _at: Option<Pos2>) {
        if let View::Pic(p) = &mut self.view {
            let cur = p.zoom.unwrap_or(p_fit_cache());
            p.zoom = Some((cur * f).clamp(0.02, 64.0));
        }
    }

    fn rotate(&mut self, q: u8) {
        if let View::Pic(p) = &mut self.view {
            p.rot = (p.rot + q) % 4;
            p.pan = Vec2::ZERO;
        }
    }

    // ---------------------------------------------------------------- theme

    fn apply_theme(&mut self, ctx: &egui::Context) {
        if self.applied_theme == Some(self.settings.theme) {
            return;
        }
        self.applied_theme = Some(self.settings.theme);
        ctx.set_theme(match self.settings.theme {
            ThemeChoice::System => egui::ThemePreference::System,
            ThemeChoice::Light => egui::ThemePreference::Light,
            ThemeChoice::Dark => egui::ThemePreference::Dark,
        });
        for (theme, mut v) in [(egui::Theme::Dark, egui::Visuals::dark()), (egui::Theme::Light, egui::Visuals::light())] {
            let dark = theme == egui::Theme::Dark;
            v.selection.bg_fill = if dark { Color32::from_rgb(0x8A, 0x45, 0x32) } else { Color32::from_rgb(0xF6, 0xC9, 0xB8) };
            v.selection.stroke = Stroke::new(1.0, if dark { Color32::WHITE } else { Color32::BLACK });
            v.hyperlink_color = if dark { AMBER } else { Color32::from_rgb(0xB0, 0x4A, 0x2E) };
            v.panel_fill = if dark { Color32::from_rgb(0x17, 0x18, 0x1A) } else { Color32::from_rgb(0xF3, 0xF3, 0xF3) };
            v.window_fill = if dark { Color32::from_rgb(0x23, 0x24, 0x28) } else { Color32::WHITE };
            v.window_corner_radius = CornerRadius::same(10);
            v.menu_corner_radius = CornerRadius::same(8);
            v.slider_trailing_fill = true;
            ctx.set_visuals_of(theme, v);
        }
        ctx.all_styles_mut(|s| {
            s.spacing.button_padding = vec2(8.0, 4.0);
            s.spacing.item_spacing = vec2(8.0, 6.0);
        });
    }

    fn backdrop(&self, ctx: &egui::Context) -> Color32 {
        match self.settings.backdrop {
            Backdrop::Black => Color32::BLACK,
            Backdrop::Light => Color32::from_rgb(0xF2, 0xF2, 0xF2),
            Backdrop::Checker | Backdrop::Dark => {
                if ctx.style_of(ctx.theme()).visuals.dark_mode {
                    Color32::from_rgb(0x12, 0x13, 0x15)
                } else {
                    Color32::from_rgb(0xE9, 0xE9, 0xEA)
                }
            }
        }
    }

    // ---------------------------------------------------------------- UI: top bar

    fn top_bar(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let sz = 32.0;
            if icons::button(ui, Icon::Open, sz, "Open a file (Ctrl+O), a folder (Ctrl+Shift+O)", true).clicked() {
                self.open_dialog(ctx);
            }
            let has = !self.list.is_empty();
            if icons::button(ui, Icon::Prev, sz, "Previous (Left / Page Up)", has).clicked() {
                self.step(-1, ctx);
            }
            if icons::button(ui, Icon::Next, sz, "Next (Right / Page Down)", has).clicked() {
                self.step(1, ctx);
            }
            if icons::button(ui, Icon::Grid, sz, "Gallery: the whole folder (G)", has).clicked() {
                if self.gallery {
                    let i = self.gallery_sel;
                    self.leave_gallery_to(i, ctx);
                } else {
                    self.enter_gallery();
                }
            }
            ui.add_space(8.0);
            if self.gallery {
                let folder = self.list.first().and_then(|p| p.parent()).map(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| d.display().to_string())).unwrap_or_default();
                ui.label(RichText::new(folder).strong());
                ui.add_space(4.0);
                ui.label(RichText::new(format!("{} files", self.list.len())).weak());
            } else if let Some(p) = self.current_path() {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                ui.label(RichText::new(name).strong()).on_hover_text(p.display().to_string());
                if self.list.len() > 1 {
                    ui.label(RichText::new(format!("{} / {}", self.index + 1, self.list.len())).weak());
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if icons::button(ui, Icon::Settings, sz, "Settings", true).clicked() {
                    if self.page == Page::Settings {
                        self.page = Page::Viewer;
                    } else {
                        self.page = Page::Settings;
                        self.refresh_sys();
                    }
                }
                if icons::button(ui, if self.fullscreen { Icon::ExitFullscreen } else { Icon::Fullscreen }, sz, "Full screen (F11)", true).clicked() {
                    let f = !self.fullscreen;
                    self.set_fullscreen(f, ctx);
                }
                let has_file = self.current_path().is_some() && !self.gallery;
                let more = icons::button(ui, Icon::More, sz, "More", has_file);
                egui::Popup::menu(&more).show(|ui| {
                    ui.set_min_width(200.0);
                    if ui.button("Copy picture or path").on_hover_text("Ctrl+C").clicked() {
                        self.copy(false);
                    }
                    if ui.button("Copy file path").on_hover_text("Ctrl+Shift+C").clicked() {
                        self.copy(true);
                    }
                    if ui.button("Show in folder").clicked() {
                        if let Some(p) = self.current_path() {
                            system::show_in_folder(&p);
                        }
                    }
                    if matches!(self.view, View::Pic(_)) && ui.button("Set as desktop background").clicked() {
                        if let Some(p) = self.current_path() {
                            match system::set_wallpaper(&p) {
                                Ok(()) => self.toast("Desktop background set".into()),
                                Err(e) => self.toast(e),
                            }
                        }
                    }
                    if let View::Media(mv) = &self.view {
                        if mv.kind == Kind::Video && ui.button("Take a screenshot").on_hover_text("S").clicked() {
                            if let Some(m) = self.mpv() {
                                m.command(&["screenshot", "video"]);
                                self.toast("Screenshot saved in Pictures, folder Floppa Media".into());
                            }
                        }
                    }
                });
                if icons::button(ui, Icon::Delete, sz, "Move to Recycle Bin (Del)", has_file).clicked() {
                    if let Some(p) = self.current_path() {
                        if self.settings.confirm_delete {
                            self.dialogs.push(Dialog::Delete(p));
                        } else {
                            self.delete_now(p, ctx);
                        }
                    }
                }
                if icons::button(ui, Icon::Info, sz, "Info (I)", has_file).clicked() {
                    self.settings.show_info = !self.settings.show_info;
                }
                if matches!(self.view, View::Pic(_)) && !self.gallery {
                    let label = if self.slideshow.is_some() { "Stop slideshow (Esc)" } else { "Slideshow (F5)" };
                    if icons::button(ui, Icon::Slideshow, sz, label, self.list.len() > 1).clicked() {
                        self.toggle_slideshow();
                    }
                    if icons::button(ui, Icon::Flip, sz, "Mirror (H)", true).clicked() {
                        if let View::Pic(p) = &mut self.view {
                            p.flip = !p.flip;
                        }
                    }
                    if icons::button(ui, Icon::RotateRight, sz, "Rotate right (R)", true).clicked() {
                        self.rotate(1);
                    }
                    if icons::button(ui, Icon::RotateLeft, sz, "Rotate left (Shift+R)", true).clicked() {
                        self.rotate(3);
                    }
                    ui.add_space(6.0);
                    if icons::button(ui, Icon::Fit, sz, "Fit to window (0)", true).clicked() {
                        self.set_zoom(None);
                    }
                    if icons::button(ui, Icon::ZoomIn, sz, "Zoom in (+)", true).clicked() {
                        self.zoom_by(1.25, None);
                    }
                    let z = zoom_shown();
                    if ui.add(egui::Label::new(RichText::new(format!("{:.0}%", z * 100.0)).monospace()).sense(Sense::click())).on_hover_text("Click for 100% (1)").clicked() {
                        self.set_zoom(Some(1.0));
                    }
                    if icons::button(ui, Icon::ZoomOut, sz, "Zoom out (-)", true).clicked() {
                        self.zoom_by(0.8, None);
                    }
                }
            });
        });
    }

    // ---------------------------------------------------------------- UI: picture

    fn picture_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let rect = ui.max_rect();
        let resp = ui.interact(rect, ui.scope_id().with("pic"), Sense::click_and_drag());
        let View::Pic(pv) = &mut self.view else { return };
        let keep: Vec<PathBuf> = {
            let n = self.list.len();
            if n == 0 {
                vec![pv.path.clone()]
            } else {
                vec![self.list[self.index].clone(), self.list[(self.index + 1) % n].clone(), self.list[(self.index + n - 1) % n].clone()]
            }
        };
        self.loader.poll(&keep);
        if pv.data.is_none() {
            if let Some(d) = self.loader.get(&pv.path) {
                // upload textures (mipmaps: big photos stay sharp and smooth when shown small)
                let opt = TextureOptions { magnification: egui::TextureFilter::Linear, minification: egui::TextureFilter::Linear, wrap_mode: egui::TextureWrapMode::ClampToEdge, mipmap_mode: Some(egui::TextureFilter::Linear) };
                pv.tex = d.frames.iter().enumerate().map(|(i, f)| ctx.load_texture(format!("pic{i}"), f.image.clone(), if d.frames.len() > 1 { TextureOptions::LINEAR } else { opt })).collect();
                pv.next_frame = Instant::now() + Duration::from_millis(d.frames[0].delay_ms as u64);
                pv.data = Some(d);
            } else if let Some(e) = self.loader.error(&pv.path) {
                pv.error = Some(e);
            }
        }
        let painter = ui.painter_at(rect);
        let bg = match self.settings.backdrop {
            Backdrop::Black => Color32::BLACK,
            Backdrop::Light => Color32::from_rgb(0xF2, 0xF2, 0xF2),
            _ => {
                if ui.visuals().dark_mode {
                    Color32::from_rgb(0x12, 0x13, 0x15)
                } else {
                    Color32::from_rgb(0xE9, 0xE9, 0xEA)
                }
            }
        };
        painter.rect_filled(rect, 0.0, bg);
        if let Some(e) = &pv.error {
            painter.text(rect.center(), Align2::CENTER_CENTER, format!("This picture can't be shown.\n{e}"), FontId::proportional(15.0), ui.visuals().weak_text_color());
            return;
        }
        let Some(d) = pv.data.clone() else {
            // decoding: show a quiet spinner only if it takes a moment
            if ctx.input(|i| i.time) > 0.0 {
                let c = rect.center();
                egui::Spinner::new().paint_at(ui, Rect::from_center_size(c, vec2(28.0, 28.0)));
            }
            return;
        };
        // animation
        if d.frames.len() > 1 {
            let now = Instant::now();
            if now >= pv.next_frame {
                pv.frame = (pv.frame + 1) % d.frames.len();
                pv.next_frame = now + Duration::from_millis(d.frames[pv.frame].delay_ms as u64);
            }
            ctx.request_repaint_after(pv.next_frame.saturating_duration_since(now));
        }
        let tex_size = vec2(d.frames[0].image.resolution()[0] as f32, d.frames[0].image.resolution()[1] as f32);
        // the "logical" size: the original pixel size (textures may be downscaled for the graphics card)
        let scale_tex = d.width as f32 / tex_size.x;
        let rotated = pv.rot % 2 == 1;
        let logical = if rotated { vec2(d.height as f32, d.width as f32) } else { vec2(d.width as f32, d.height as f32) };
        let ppp = ctx.pixels_per_point();
        let avail = rect.size() - vec2(16.0, 16.0);
        // fit zoom in "image pixel per screen pixel"
        let mut fit = (avail.x * ppp / logical.x).min(avail.y * ppp / logical.y);
        if !self.settings.upscale_small {
            fit = fit.min(1.0);
        }
        set_fit_cache(fit);
        // mouse wheel: zoom at the cursor
        let hover = resp.hover_pos();
        let scroll = wheel(ui) * 50.0;
        let pinch = ui.input(|i| i.zoom_delta());
        let mut z = pv.zoom.unwrap_or(fit);
        let mut factor = 1.0;
        if resp.hovered() && scroll != 0.0 {
            factor = if scroll > 0.0 { 1.15f32.powf((scroll / 50.0).clamp(0.2, 3.0)) } else { 1.0 / 1.15f32.powf((-scroll / 50.0).clamp(0.2, 3.0)) };
        }
        if resp.hovered() && pinch != 1.0 {
            factor *= pinch;
        }
        if factor != 1.0 {
            let nz = (z * factor).clamp(0.02, 64.0);
            if let Some(h) = hover {
                // keep the point under the cursor in place
                let c = rect.center() + pv.pan;
                let off = h - c;
                pv.pan += off - off * (nz / z);
            }
            z = nz;
            pv.zoom = Some(z);
        }
        if resp.dragged() {
            pv.pan += resp.drag_delta();
            if pv.zoom.is_none() {
                pv.zoom = Some(z);
            }
        }
        if resp.double_clicked() {
            if pv.zoom.is_none() || (pv.zoom.unwrap() - fit).abs() < 0.001 {
                pv.zoom = Some(1.0);
                if let Some(h) = hover {
                    let off = h - rect.center();
                    pv.pan = off - off * (1.0 / fit);
                }
            } else {
                pv.zoom = None;
                pv.pan = Vec2::ZERO;
            }
        }
        if pv.zoom.is_none() {
            pv.pan = Vec2::ZERO;
        }
        let shown = logical * z / ppp;
        // keep the picture from being dragged off screen
        let max_pan = ((shown - rect.size()) / 2.0).max(Vec2::ZERO) + vec2(60.0, 60.0);
        pv.pan = pv.pan.clamp(-max_pan, max_pan);
        set_zoom_shown(z);
        let center = rect.center() + pv.pan;
        let draw_size = if rotated { vec2(shown.y, shown.x) } else { shown };
        let img_rect = Rect::from_center_size(center, draw_size);
        if self.settings.backdrop == Backdrop::Checker {
            checker(&painter, img_rect.intersect(rect), ui.visuals().dark_mode);
        }
        // pixel-art look when zoomed in far
        let nearest = self.settings.pixelated_zoom && z / scale_tex >= 3.0 && d.frames.len() == 1;
        let tex_id = if nearest {
            if pv.tex_nearest.is_none() {
                pv.tex_nearest = Some(ctx.load_texture("pic-nearest", d.frames[0].image.clone(), TextureOptions::NEAREST));
            }
            pv.tex_nearest.as_ref().unwrap().id()
        } else {
            pv.tex[pv.frame.min(pv.tex.len() - 1)].id()
        };
        let mut uv = [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)];
        if pv.flip {
            uv = [uv[1], uv[0], uv[3], uv[2]];
        }
        uv.rotate_right(pv.rot as usize % 4);
        let corners = [img_rect.left_top(), img_rect.right_top(), img_rect.right_bottom(), img_rect.left_bottom()];
        let mut mesh = egui::Mesh::with_texture(tex_id);
        for i in 0..4 {
            mesh.vertices.push(egui::epaint::Vertex { pos: corners[i], uv: uv[i], color: Color32::WHITE });
        }
        mesh.indices = vec![0, 1, 2, 0, 2, 3];
        painter.add(egui::Shape::mesh(mesh));
        if resp.hovered() && z > fit + 0.001 {
            ctx.set_cursor_icon(if resp.dragged() { CursorIcon::Grabbing } else { CursorIcon::Grab });
        }
        // big previous / next arrows at the sides on hover
        if self.list.len() > 1 {
            self.side_arrows(ui, rect, ctx);
        }
    }

    fn side_arrows(&mut self, ui: &mut Ui, rect: Rect, ctx: &egui::Context) {
        let Some(h) = ui.input(|i| i.pointer.hover_pos()) else { return };
        if !rect.contains(h) {
            return;
        }
        for (dir, icon) in [(-1, Icon::Prev), (1, Icon::Next)] {
            let x = if dir < 0 { rect.left() + 34.0 } else { rect.right() - 34.0 };
            let r = Rect::from_center_size(pos2(x, rect.center().y), vec2(44.0, 64.0));
            let near = (h.x - x).abs() < 110.0;
            if !near {
                continue;
            }
            let resp = ui.interact(r, ui.scope_id().with(("arrow", dir)), Sense::click());
            let a = if resp.hovered() { 200 } else { 130 };
            ui.painter().rect_filled(r, 10.0, Color32::from_black_alpha(a));
            icons::draw(ui.painter(), r.shrink(10.0), icon, Color32::WHITE);
            if resp.clicked() {
                self.step(dir, ctx);
                return;
            }
        }
    }

    // ---------------------------------------------------------------- UI: video and music

    fn media_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let rect = ui.max_rect();
        let View::Media(mv) = &self.view else { return };
        let kind = mv.kind;
        let error = mv.error.clone();
        let painter = ui.painter_at(rect);
        let black = kind != Kind::Audio || self.play.has_video;
        painter.rect_filled(rect, 0.0, if black { Color32::BLACK } else { self.backdrop(ctx) });

        // engine missing / downloading
        let engine_msg: Option<(String, bool)> = match &self.engine {
            EngineState::Ready(_) => None,
            EngineState::Downloading(_) => Some((self.engine_text(), true)),
            EngineState::Failed(e) => Some((e.clone(), false)),
            EngineState::Missing | EngineState::Unknown => {
                #[cfg(windows)]
                {
                    Some((self.engine_text(), true))
                }
                #[cfg(not(windows))]
                {
                    Some((engine::LINUX_HINT.to_string(), false))
                }
            }
        };
        if let Some((msg, spin)) = engine_msg {
            let c = rect.center();
            if spin {
                egui::Spinner::new().paint_at(ui, Rect::from_center_size(c - vec2(0.0, 30.0), vec2(28.0, 28.0)));
            }
            painter.text(c + vec2(0.0, 10.0), Align2::CENTER_TOP, msg, FontId::proportional(15.0), Color32::from_gray(200));
            if !spin {
                let b = Rect::from_center_size(c + vec2(0.0, 120.0), vec2(120.0, 32.0));
                if ui.put(b, Button::new("Try again")).clicked() {
                    self.engine = EngineState::Unknown;
                    self.show_current(ctx);
                }
            }
            return;
        }

        // video frame (drawn by mpv through OpenGL). Songs with cover art: the cover sits above the
        // title and the controls, so nothing covers it.
        let audio_cover = kind == Kind::Audio && self.play.has_video;
        let video_rect = if audio_cover { Rect::from_min_max(rect.min + vec2(0.0, 20.0), pos2(rect.max.x, rect.max.y - 190.0)) } else { rect };
        if self.play.has_video || kind != Kind::Audio {
            let gl = self.gl.clone();
            let cb = eframe::egui_glow::CallbackFn::new(move |info, painter| {
                let mut st = gl.lock().unwrap();
                unsafe { draw_video(&mut st, &info, painter) };
            });
            painter.add(egui::PaintCallback { rect: video_rect, callback: Arc::new(cb) });
            if let Some(e) = self.gl.lock().unwrap().error.clone() {
                painter.text(rect.center(), Align2::CENTER_CENTER, e, FontId::proportional(14.0), Color32::LIGHT_RED);
            }
            if audio_cover {
                let p = &self.play;
                let fallback = self.current_path().and_then(|x| x.file_stem().map(|s| s.to_string_lossy().into_owned())).unwrap_or_default();
                let title = if p.title.is_empty() { fallback } else { p.title.clone() };
                let sub = [p.artist.clone(), p.album.clone()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("  -  ");
                painter.text(pos2(rect.center().x, video_rect.bottom() + 18.0), Align2::CENTER_TOP, title, FontId::proportional(20.0), Color32::WHITE);
                painter.text(pos2(rect.center().x, video_rect.bottom() + 48.0), Align2::CENTER_TOP, sub, FontId::proportional(14.0), Color32::from_gray(170));
            }
        } else {
            if kind == Kind::Audio {
                self.music_card(ui, rect);
            }
            // make sure the renderer exists so mpv can start (and show cover art if the song has one)
            let gl = self.gl.clone();
            let cb = eframe::egui_glow::CallbackFn::new(move |info, painter| {
                let mut st = gl.lock().unwrap();
                unsafe { draw_video(&mut st, &info, painter) };
            });
            painter.add(egui::PaintCallback { rect: Rect::from_min_size(rect.min, vec2(2.0, 2.0)), callback: Arc::new(cb) });
        }
        if let Some(e) = error {
            let at = if kind == Kind::Audio { pos2(rect.center().x, rect.bottom() - 140.0) } else { rect.center() };
            painter.text(at, Align2::CENTER_CENTER, e, FontId::proportional(15.0), Color32::from_rgb(0xF0, 0x9A, 0x80));
        }

        if kind == Kind::EngineImage {
            if self.list.len() > 1 {
                self.side_arrows(ui, rect, ctx);
            }
            return;
        }

        // click: play/pause, double click: full screen, wheel: volume
        let area = Rect::from_min_max(rect.min, pos2(rect.max.x, rect.max.y - 70.0));
        let resp = ui.interact(area, ui.scope_id().with("video-area"), Sense::click());
        if resp.double_clicked() {
            self.toggle_pause();
            let f = !self.fullscreen;
            self.set_fullscreen(f, ctx);
        } else if resp.clicked() {
            self.toggle_pause();
        }
        if resp.hovered() {
            let sy = wheel(ui);
            if sy != 0.0 {
                self.set_volume(self.settings.volume + if sy > 0.0 { 5.0 } else { -5.0 });
            }
        }

        // controls: always visible for music and when paused; for playing video, hidden after 2.5 s without mouse movement
        let idle = self.last_mouse_move.elapsed() > Duration::from_millis(2500);
        let show = !self.play.has_video || kind == Kind::Audio || self.play.paused || !idle || self.seek_drag.is_some();
        if let Some(m) = self.mpv() {
            let want = if show && self.play.has_video && kind != Kind::Audio { 70.0 } else { 22.0 };
            if (self.play.sub_margin - want).abs() > 0.5 {
                m.set_str("sub-margin-y", &format!("{}", want as i64));
                self.play.sub_margin = want;
            }
        }
        if !show {
            if ui.rect_contains_pointer(rect) {
                ctx.set_cursor_icon(CursorIcon::None);
            }
            return;
        }
        if !idle {
            ctx.request_repaint_after(Duration::from_millis(2600) - self.last_mouse_move.elapsed().min(Duration::from_millis(2500)));
        }
        let bar = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 96.0), rect.max);
        if self.play.has_video && kind != Kind::Audio {
            // soft shade behind the controls
            let mut mesh = egui::Mesh::default();
            let top = Color32::TRANSPARENT;
            let bot = Color32::from_black_alpha(190);
            let i = mesh.vertices.len() as u32;
            mesh.colored_vertex(bar.left_top(), top);
            mesh.colored_vertex(bar.right_top(), top);
            mesh.colored_vertex(bar.right_bottom(), bot);
            mesh.colored_vertex(bar.left_bottom(), bot);
            mesh.add_triangle(i, i + 1, i + 2);
            mesh.add_triangle(i, i + 2, i + 3);
            ui.painter().add(mesh);
        }
        let inner = bar.shrink2(vec2(16.0, 8.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(Layout::bottom_up(Align::Min)));
        self.controls(&mut child, ctx);
    }

    fn controls(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let p = self.play.clone();
        let text = Color32::from_gray(235);
        let dark = self.play.has_video || ui.visuals().dark_mode;
        let fg = if dark { text } else { Color32::from_gray(30) };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let b = |ui: &mut Ui, i: Icon, tip: &str| if dark { icons::overlay_button(ui, i, 34.0, tip) } else { icons::button(ui, i, 34.0, tip, true) };
            if b(ui, Icon::Prev, "Previous file (Page Up)").clicked() {
                self.step(-1, ctx);
            }
            let playing = !p.paused && !p.eof;
            if b(ui, if playing { Icon::Pause } else { Icon::Play }, "Play / pause (Space)").clicked() {
                self.toggle_pause();
            }
            if b(ui, Icon::Next, "Next file (Page Down)").clicked() {
                self.step(1, ctx);
            }
            if b(ui, Icon::Back10, "Back 10 seconds (J)").clicked() {
                self.seek(-10.0);
            }
            if b(ui, Icon::Fwd10, "Forward 10 seconds (L)").clicked() {
                self.seek(10.0);
            }
            ui.add_space(6.0);
            ui.label(RichText::new(format!("{} / {}", mpv::fmt_time(self.seek_drag.unwrap_or(p.pos)), mpv::fmt_time(p.dur))).color(fg).monospace());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if b(ui, if self.fullscreen { Icon::ExitFullscreen } else { Icon::Fullscreen }, "Full screen (F)").clicked() {
                    let f = !self.fullscreen;
                    self.set_fullscreen(f, ctx);
                }
                // settings menu: speed, tracks
                let more = b(ui, Icon::Subtitles, "Subtitles, audio and speed");
                egui::Popup::menu(&more).show(|ui| {
                    ui.set_min_width(230.0);
                    self.tracks_menu(ui);
                });
                let lp = b(ui, Icon::Loop, if p.looping { "Repeat: on" } else { "Repeat: off" });
                if p.looping {
                    ui.painter().circle_filled(lp.rect.center_bottom() - vec2(0.0, 3.0), 2.0, AMBER);
                }
                if lp.clicked() {
                    if let Some(m) = self.mpv() {
                        m.set_str("loop-file", if p.looping { "no" } else { "inf" });
                    }
                }
                // volume
                let mut v = self.settings.volume as f32;
                let s = ui.add_sized(vec2(90.0, 20.0), egui::Slider::new(&mut v, 0.0..=150.0).show_value(false).trailing_fill(true));
                if s.changed() {
                    self.set_volume(v as f64);
                }
                s.on_hover_text(format!("Volume {:.0}% (Up / Down)", self.settings.volume));
                let lvl = if self.settings.muted || self.settings.volume <= 0.0 { 0 } else if self.settings.volume < 40.0 { 1 } else if self.settings.volume < 90.0 { 2 } else { 3 };
                if b(ui, Icon::Volume(lvl), "Mute (M)").clicked() {
                    self.toggle_mute();
                }
                if (p.speed - 1.0).abs() > 0.01 {
                    ui.label(RichText::new(format!("{}x", p.speed)).color(AMBER));
                }
            });
        });
        // seek bar
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::click_and_drag());
        let track = Rect::from_center_size(r.center(), vec2(r.width(), if resp.hovered() || resp.dragged() { 6.0 } else { 4.0 }));
        let painter = ui.painter();
        painter.rect_filled(track, 3.0, if dark { Color32::from_white_alpha(60) } else { Color32::from_black_alpha(40) });
        let frac = |t: f64| if p.dur > 0.0 { (t / p.dur).clamp(0.0, 1.0) as f32 } else { 0.0 };
        let shown = self.seek_drag.unwrap_or(p.pos);
        let fx = track.left() + track.width() * frac(shown);
        painter.rect_filled(Rect::from_min_max(track.min, pos2(fx, track.max.y)), 3.0, ACCENT);
        if resp.hovered() || resp.dragged() {
            painter.circle_filled(pos2(fx, track.center().y), 7.0, Color32::WHITE);
            if let Some(h) = resp.hover_pos() {
                let t = ((h.x - track.left()) / track.width()).clamp(0.0, 1.0) as f64 * p.dur;
                egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), ui.scope_id().with("seek-tip"), egui::PopupAnchor::Pointer).show(|ui| {
                    ui.label(mpv::fmt_time(t));
                });
            }
        }
        if let Some(pos) = resp.interact_pointer_pos() {
            if resp.dragged() || resp.drag_started() || resp.clicked() {
                let t = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0) as f64 * p.dur;
                self.seek_drag = Some(t);
                if let Some(m) = self.mpv() {
                    // fast keyframe seeks while dragging, exact on release
                    m.command(&["seek", &format!("{t}"), "absolute", if resp.dragged() { "keyframes" } else { "exact" }]);
                }
            }
        }
        if resp.drag_stopped() {
            if let (Some(t), Some(m)) = (self.seek_drag, self.mpv()) {
                m.command(&["seek", &format!("{t}"), "absolute", "exact"]);
            }
        }
        if !resp.dragged() && !resp.is_pointer_button_down_on() {
            self.seek_drag = None;
        }
    }

    fn tracks_menu(&mut self, ui: &mut Ui) {
        let Some(m) = self.mpv() else { return };
        ui.label(RichText::new("Speed").weak());
        ui.horizontal_wrapped(|ui| {
            for s in [0.5, 0.75, 1.0, 1.25, 1.5, 2.0] {
                if ui.selectable_label((self.play.speed - s).abs() < 0.01, format!("{s}x")).clicked() {
                    m.set_f64("speed", s);
                }
            }
        });
        let n = m.get_i64("track-list/count").unwrap_or(0);
        for (kind, title, prop) in [("sub", "Subtitles", "sid"), ("audio", "Audio track", "aid")] {
            let mut items = Vec::new();
            for i in 0..n {
                if m.get_str(&format!("track-list/{i}/type")).as_deref() != Some(kind) {
                    continue;
                }
                let id = m.get_i64(&format!("track-list/{i}/id")).unwrap_or(0);
                let lang = m.get_str(&format!("track-list/{i}/lang")).unwrap_or_default();
                let t = m.get_str(&format!("track-list/{i}/title")).unwrap_or_default();
                let sel = m.get_flag(&format!("track-list/{i}/selected")).unwrap_or(false);
                let ext = m.get_flag(&format!("track-list/{i}/external")).unwrap_or(false);
                let mut label = [t, lang].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(", ");
                if label.is_empty() {
                    label = format!("Track {id}");
                }
                if ext {
                    label.push_str(" (file)");
                }
                items.push((id, label, sel));
            }
            if kind == "audio" && items.len() < 2 {
                continue;
            }
            ui.separator();
            ui.label(RichText::new(title).weak());
            if kind == "sub" {
                if items.is_empty() {
                    ui.label(RichText::new("None in this video").weak().small());
                } else if ui.selectable_label(!items.iter().any(|x| x.2), "Off").clicked() {
                    m.set_str(prop, "no");
                }
            }
            for (id, label, sel) in items {
                if ui.selectable_label(sel, label).clicked() {
                    m.set_str(prop, &id.to_string());
                }
            }
        }
        ui.separator();
        if ui.button("Load a subtitle file...").clicked() {
            if let Some(f) = rfd::FileDialog::new().add_filter("Subtitles", &["srt", "ass", "ssa", "vtt", "sub", "sup"]).pick_file() {
                m.command(&["sub-add", &f.display().to_string(), "select"]);
            }
        }
    }

    fn music_card(&mut self, ui: &mut Ui, rect: Rect) {
        let p = &self.play;
        let painter = ui.painter_at(rect);
        let c = rect.center() - vec2(0.0, 60.0);
        let art = Rect::from_center_size(c - vec2(0.0, 30.0), vec2(150.0, 150.0));
        painter.rect_filled(art, 18.0, ACCENT.gamma_multiply(0.9));
        icons::draw(&painter, art.shrink(36.0), Icon::Music, Color32::WHITE);
        let fallback = self.current_path().and_then(|x| x.file_stem().map(|s| s.to_string_lossy().into_owned())).unwrap_or_default();
        let title = if p.title.is_empty() { fallback } else { p.title.clone() };
        let strong = ui.visuals().strong_text_color();
        let weak = ui.visuals().weak_text_color();
        painter.text(pos2(c.x, art.bottom() + 22.0), Align2::CENTER_TOP, title, FontId::proportional(22.0), strong);
        let sub = [p.artist.clone(), p.album.clone()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("  -  ");
        painter.text(pos2(c.x, art.bottom() + 54.0), Align2::CENTER_TOP, sub, FontId::proportional(15.0), weak);
    }

    fn info_panel(&mut self, ui: &mut Ui) {
        let Some(p) = self.current_path() else {
            ui.label("Nothing open.");
            return;
        };
        let meta = std::fs::metadata(&p).ok();
        let row = |ui: &mut Ui, k: &str, v: String| {
            ui.label(RichText::new(k).weak().small());
            ui.label(v);
            ui.add_space(4.0);
        };
        ui.heading("Info");
        ui.add_space(6.0);
        row(ui, "Name", p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
        row(ui, "Folder", p.parent().map(|d| d.display().to_string()).unwrap_or_default());
        if let Some(m) = &meta {
            row(ui, "Size", media::human_size(m.len()));
            if let Ok(t) = m.modified() {
                let dt: chrono::DateTime<chrono::Local> = t.into();
                row(ui, "Changed", dt.format("%d.%m.%Y %H:%M").to_string());
            }
        }
        match &self.view {
            View::Pic(pv) => {
                if let Some(d) = &pv.data {
                    row(ui, "Dimensions", format!("{} x {} px ({:.1} MP)", d.width, d.height, d.width as f64 * d.height as f64 / 1e6));
                    row(ui, "Format", d.format.clone());
                    if d.frames.len() > 1 {
                        let total: u32 = d.frames.iter().map(|f| f.delay_ms).sum();
                        row(ui, "Animation", format!("{} frames, {:.1} s{}", d.frames.len(), total as f32 / 1000.0, if d.frames_cut { " (cut: too big)" } else { "" }));
                    }
                    if d.downscaled {
                        row(ui, "Note", "Shown a little smaller: it's bigger than your graphics card can show at once.".into());
                    }
                }
            }
            View::Media(_) => {
                if let Some(m) = self.mpv() {
                    if self.play.has_video {
                        row(ui, "Video", format!("{} x {}, {}", self.play.vw, self.play.vh, m.get_str("video-codec").unwrap_or_default()));
                        if let Some(fps) = m.get_f64("container-fps") {
                            row(ui, "Frame rate", format!("{fps:.3} fps"));
                        }
                        if let Some(hw) = m.get_str("hwdec-current").filter(|s| !s.is_empty() && s != "no") {
                            row(ui, "Decoding", format!("Graphics card ({hw})"));
                        } else {
                            row(ui, "Decoding", "Processor".into());
                        }
                    }
                    if let Some(a) = m.get_str("audio-codec-name") {
                        let rate = m.get_i64("audio-params/samplerate").map(|r| format!(", {} kHz", r as f64 / 1000.0)).unwrap_or_default();
                        let ch = m.get_i64("audio-params/channel-count").map(|c| match c { 1 => ", mono".to_string(), 2 => ", stereo".to_string(), c => format!(", {c} channels") }).unwrap_or_default();
                        row(ui, "Audio", format!("{a}{rate}{ch}"));
                    }
                    if let Some(br) = m.get_f64("audio-bitrate").filter(|b| *b > 0.0) {
                        row(ui, "Audio bitrate", format!("{:.0} kbit/s", br / 1000.0));
                    }
                    if self.play.dur > 0.0 {
                        row(ui, "Length", mpv::fmt_time(self.play.dur));
                    }
                }
            }
            View::Empty => {}
        }
    }

    fn empty_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() / 2.0 - 160.0).max(20.0));
            let tex = app_icon(ctx);
            ui.add(egui::Image::new((tex.id(), vec2(84.0, 84.0))));
            ui.add_space(10.0);
            ui.label(RichText::new("Floppa Media").size(26.0).strong());
            ui.label(RichText::new("Pictures, videos and music. Drop a file here or open one.").weak());
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                let w = 160.0 * 2.0 + ui.spacing().item_spacing.x;
                ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
                if ui.add(Button::new(RichText::new("Open a file").color(Color32::WHITE).size(16.0)).fill(ACCENT).min_size(vec2(160.0, 38.0))).clicked() {
                    self.open_dialog(ctx);
                }
                if ui.add(Button::new(RichText::new("Open a folder").size(16.0)).min_size(vec2(160.0, 38.0))).on_hover_text("See all pictures, videos and songs in a folder as a grid").clicked() {
                    self.open_folder_dialog(ctx);
                }
            });
            let recent: Vec<PathBuf> = self.settings.recent.iter().filter(|p| p.exists()).take(6).cloned().collect();
            if !recent.is_empty() {
                ui.add_space(22.0);
                ui.label(RichText::new("Recent").weak());
                for p in recent {
                    if ui.link(p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).on_hover_text(p.display().to_string()).clicked() {
                        self.open(p, ctx);
                    }
                }
            }
        });
    }

    // ---------------------------------------------------------------- settings page

    fn settings_page(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(14.0);
            let w = ui.available_width().min(760.0);
            let pad = ((ui.available_width() - w) / 2.0).max(16.0);
            egui::Frame::new().inner_margin(Margin { left: pad as i8, right: 16, top: 0, bottom: 24 }).show(ui, |ui| {
                ui.set_max_width(w);
                ui.horizontal(|ui| {
                    if ui.button("Back").clicked() {
                        self.page = Page::Viewer;
                    }
                    ui.heading(RichText::new("Settings").strong());
                });
                ui.add_space(10.0);
                section(ui, "Appearance", |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Theme");
                        ui.selectable_value(&mut self.settings.theme, ThemeChoice::System, "System");
                        ui.selectable_value(&mut self.settings.theme, ThemeChoice::Light, "Light");
                        ui.selectable_value(&mut self.settings.theme, ThemeChoice::Dark, "Dark");
                    });
                    ui.horizontal(|ui| {
                        ui.label("Behind pictures");
                        ui.selectable_value(&mut self.settings.backdrop, Backdrop::Dark, "Soft");
                        ui.selectable_value(&mut self.settings.backdrop, Backdrop::Black, "Black");
                        ui.selectable_value(&mut self.settings.backdrop, Backdrop::Light, "Light");
                        ui.selectable_value(&mut self.settings.backdrop, Backdrop::Checker, "Checkerboard");
                    });
                });
                section(ui, "Pictures", |ui| {
                    ui.checkbox(&mut self.settings.upscale_small, "Enlarge small pictures to fill the window");
                    ui.checkbox(&mut self.settings.pixelated_zoom, "Show sharp pixels when zoomed in far (good for pixel art)");
                    ui.checkbox(&mut self.settings.confirm_delete, "Ask before moving a file to the Recycle Bin");
                    ui.horizontal(|ui| {
                        ui.label("Slideshow: next picture every");
                        ui.add(egui::DragValue::new(&mut self.settings.slideshow_secs).range(1.0..=60.0).speed(0.25).suffix(" s"));
                    });
                });
                section(ui, "Videos and music", |ui| {
                    ui.checkbox(&mut self.settings.hwdec, "Use the graphics card to decode videos (smoother, less power)")
                        .on_hover_text("Takes effect after a restart of the app.");
                    ui.checkbox(&mut self.settings.remember_position, "Continue long videos where I stopped");
                    ui.checkbox(&mut self.settings.autoplay_next, "Play the next song or video in the folder when one ends");
                    let engine = match &self.engine {
                        EngineState::Ready(_) => "Engine: ready (mpv)".to_string(),
                        EngineState::Downloading(_) => "Engine: downloading...".to_string(),
                        EngineState::Failed(e) => format!("Engine: {e}"),
                        _ => "Engine: starts when you open a video or song".to_string(),
                    };
                    ui.label(RichText::new(engine).weak().small());
                });
                self.integration_section(ui);
                section(ui, "Updates", |ui| {
                    if ui.checkbox(&mut self.settings.check_updates, "Update automatically (looks once a day, the new version counts from the next start)").changed() {
                        self.settings.updates_asked = true;
                    }
                    ui.horizontal(|ui| {
                        if ui.add_enabled(self.upd_rx.is_none(), Button::new("Check now")).clicked() {
                            self.start_update_check(true, Duration::ZERO);
                        }
                        if let Some(m) = &self.upd_msg {
                            ui.label(m.clone());
                        }
                    });
                });
                section(ui, "Keyboard", |ui| {
                    egui::Grid::new("keys").num_columns(2).spacing([24.0, 4.0]).show(ui, |ui| {
                        for (k, v) in [
                            ("Left / Right", "Previous / next picture; in videos: 5 s back / forward"),
                            ("Page Up / Page Down", "Previous / next file"),
                            ("Space", "Next picture; in videos: play / pause"),
                            ("Mouse wheel", "Zoom pictures; volume in videos"),
                            ("+ / - / 0 / 1", "Zoom in / out / fit / 100%"),
                            ("R / Shift+R / H", "Rotate right / left, mirror"),
                            ("F or F11, Esc", "Full screen, leave full screen"),
                            ("J / L, Up / Down, M", "10 s back / forward, volume, mute"),
                            ("[ / ], Backspace", "Slower / faster, normal speed"),
                            (", / .", "One frame back / forward"),
                            ("S", "Video screenshot"),
                            ("F5", "Slideshow"),
                            ("I", "Info"),
                            ("Del", "Move to Recycle Bin"),
                            ("Ctrl+C / Ctrl+Shift+C", "Copy picture / copy path"),
                        ] {
                            ui.label(RichText::new(k).strong());
                            ui.label(v);
                            ui.end_row();
                        }
                    });
                });
                section(ui, "About", |ui| {
                    ui.horizontal(|ui| {
                        let tex = app_icon(ui.ctx());
                        ui.add(egui::Image::new((tex.id(), vec2(48.0, 48.0))));
                        ui.vertical(|ui| {
                            ui.label(RichText::new(format!("Floppa Media {}", crate::VERSION)).strong().size(16.0));
                            ui.label("Pictures, videos and music. No AI, no account, no bloat.");
                            ui.label(RichText::new("Free and open source (MIT). Videos and music play with the mpv engine (GPL).").weak());
                        });
                    });
                    ui.horizontal_wrapped(|ui| {
                        if ui.link("Website").clicked() {
                            system::open_url(crate::SITE);
                        }
                        if ui.link("Source code on GitHub").clicked() {
                            system::open_url(crate::GITHUB);
                        }
                        if ui.link("Report a problem").clicked() {
                            system::open_url(&format!("{}/issues", crate::GITHUB));
                        }
                        if ui.link("Licenses").clicked() {
                            system::open_url(&format!("{}/legal/", crate::SITE));
                        }
                    });
                    ui.add_space(4.0);
                    if ui.add(Button::new(RichText::new("Support me on Patreon").color(Color32::WHITE).strong()).fill(ACCENT)).clicked() {
                        system::open_url(crate::PATREON);
                    }
                    ui.label(RichText::new("Floppa Media stays free. Support on Patreon helps me keep working on my projects.").weak().small());
                });
            });
        });
    }

    #[cfg(windows)]
    fn integration_section(&mut self, ui: &mut Ui) {
        let busy = self.sys_busy.is_some();
        section(ui, "Make it your media app", |ui| {
            let st = self.sys.clone();
            row(ui, "1. Install", if st.installed { "Installed for this user." } else { "Copies the app to your programs folder, adds it to the Start menu, \"Open with\" and the right-click menu." }, |ui| {
                let label = if st.installed && st.running_installed { "Reinstall" } else if st.installed { "Update installed copy" } else { "Install" };
                if ui.add_enabled(!busy, Button::new(label)).clicked() {
                    self.run_sys(|| system::install().map(|_| "Installed. Floppa Media is in your Start menu now.".to_string()));
                }
            });
            row(ui, "2. Default for your files", "Windows lets only you change default apps. This opens the right Settings page: pick Floppa Media for the file types you want.", |ui| {
                if ui.add_enabled(st.installed && !busy, Button::new("Open default apps")).clicked() {
                    system::open_default_apps();
                }
            });
            match &st.apps {
                None => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Checking Windows' own media apps...");
                    });
                }
                Some(apps) => {
                    for (pkg, label, installed) in apps.clone() {
                        let text = if installed {
                            format!("Windows' {label} app is installed. You can remove it for your user; it can be reinstalled any time.")
                        } else {
                            format!("Windows' {label} app isn't installed for your user.")
                        };
                        row(ui, &format!("Remove {label}"), &text, |ui| {
                            if installed {
                                if ui.add_enabled(!busy, Button::new("Remove")).clicked() {
                                    self.dialogs.push(Dialog::RemoveApp(pkg.clone(), label.clone()));
                                }
                            } else if ui.button("Reinstall it").clicked() {
                                system::reinstall_windows_app(&pkg);
                            }
                        });
                    }
                }
            }
            if busy {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Working...");
                });
            }
            ui.label(RichText::new("Uninstall any time from Windows Settings > Apps > Installed apps.").weak().small());
        });
    }

    #[cfg(not(windows))]
    fn integration_section(&mut self, ui: &mut Ui) {
        let busy = self.sys_busy.is_some();
        section(ui, "Make it your media app", |ui| {
            let st = self.sys.clone();
            if !packaged() { row(ui, "1. Install", if st.installed { "Installed in ~/.local/bin, with an app menu entry." } else { "Copies the app to ~/.local/bin and adds it to your app menu." }, |ui| {
                if ui.add_enabled(!busy, Button::new(if st.installed { "Reinstall" } else { "Install" })).clicked() {
                    self.run_sys(|| system::install().map(|_| "Installed. Floppa Media is in your app menu now.".to_string()));
                }
            }); }
            row(ui, "2. Default for your files", "Opens pictures, videos and music with Floppa Media (uses xdg-mime).", |ui| {
                if ui.add_enabled(!busy, Button::new("Make default")).clicked() {
                    self.run_sys(|| system::set_default().map(|_| "Floppa Media now opens your pictures, videos and music.".to_string()));
                }
            });
            if st.installed && !packaged() {
                row(ui, "Uninstall", "Removes the app menu entry, icon and the copy in ~/.local/bin.", |ui| {
                    if ui.add_enabled(!busy, Button::new("Uninstall")).clicked() {
                        self.run_sys(|| system::uninstall().map(|_| "Uninstalled.".to_string()));
                    }
                });
            }
        });
    }

    fn dialogs_ui(&mut self, ctx: &egui::Context) {
        let Some(d) = self.dialogs.last() else { return };
        let mut close = false;
        let mut act: Option<Box<dyn FnOnce(&mut App, &egui::Context)>> = None;
        match d {
            Dialog::Delete(p) => {
                let p = p.clone();
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                modal(ctx, "del", |ui| {
                    ui.label(RichText::new("Move to the Recycle Bin?").strong().size(17.0));
                    ui.label(format!("\"{name}\" goes to the Recycle Bin. You can restore it from there."));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.add(Button::new(RichText::new("Move to Recycle Bin").color(Color32::WHITE)).fill(ACCENT)).clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                            close = true;
                            act = Some(Box::new(move |a: &mut App, c: &egui::Context| a.delete_now(p, c)));
                        }
                        if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                            close = true;
                        }
                    });
                });
            }
            Dialog::Message(t, x) => {
                let (t, x) = (t.clone(), x.clone());
                modal(ctx, "msg", |ui| {
                    ui.label(RichText::new(t).strong().size(17.0));
                    ui.label(x);
                    ui.add_space(8.0);
                    if ui.button("OK").clicked() || ui.input(|i| i.key_pressed(Key::Escape) || i.key_pressed(Key::Enter)) {
                        close = true;
                    }
                });
            }
            Dialog::RemoveApp(pkg, label) => {
                let (pkg, label) = (pkg.clone(), label.clone());
                modal(ctx, "rm", |ui| {
                    ui.label(RichText::new(format!("Remove Windows' {label} app?")).strong().size(17.0));
                    ui.label("It's uninstalled for your user only. Nothing else in Windows changes, and you can reinstall it from the Microsoft Store whenever you want.");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.add(Button::new(RichText::new("Remove").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                            close = true;
                            act = Some(Box::new(move |a: &mut App, _c: &egui::Context| {
                                #[cfg(windows)]
                                a.run_sys(move || system::remove_windows_app(&pkg).map(|_| format!("Windows' {label} app was removed for your user.")));
                                #[cfg(not(windows))]
                                let _ = (a, pkg, label);
                            }));
                        }
                        if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                            close = true;
                        }
                    });
                });
            }
        }
        if close {
            self.dialogs.pop();
        }
        if let Some(a) = act {
            a(self, ctx);
        }
    }
}

// ---------------------------------------------------------------- eframe

impl eframe::App for App {
    fn ui(&mut self, root: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        self.apply_theme(&ctx);
        self.poll(&ctx);
        self.poll_player(&ctx);

        let incoming: Vec<PathBuf> = std::mem::take(&mut *self.inbox.lock().unwrap());
        for p in incoming {
            if p.as_os_str() == "::focus" {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            } else {
                self.open(p, &ctx);
            }
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if let Some(p) = dropped.into_iter().next() {
            self.open(p, &ctx);
        }
        if let Some(p) = ctx.input(|i| i.pointer.hover_pos()) {
            if self.last_mouse_pos.map(|q| (q - p).length() > 1.0).unwrap_or(true) {
                self.last_mouse_move = Instant::now();
                self.last_mouse_pos = Some(p);
            }
        }
        // the window's own full screen state can change (Esc on some systems, window manager)
        let fs = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        if fs != self.fullscreen && self.last_mouse_move.elapsed() > Duration::from_millis(300) {
            self.fullscreen = fs;
        }
        self.keys(&ctx);

        // slideshow
        if let Some(t) = self.slideshow {
            let every = Duration::from_secs_f32(self.settings.slideshow_secs);
            if t.elapsed() >= every {
                self.slideshow = Some(Instant::now());
                let n = self.list.len();
                // skip videos and music in a slideshow
                for _ in 0..n {
                    self.index = (self.index + 1) % n.max(1);
                    if media::kind_of(&self.list[self.index]).map(|k| k.is_picture()).unwrap_or(false) {
                        break;
                    }
                }
                self.show_current(&ctx);
            }
            ctx.request_repaint_after(every.saturating_sub(t.elapsed()));
        }

        let show_chrome = !self.fullscreen || self.last_mouse_move.elapsed() < Duration::from_millis(2500) && ctx.input(|i| i.pointer.hover_pos().map(|p| p.y < 60.0).unwrap_or(false));
        if show_chrome || self.page == Page::Settings {
            egui::Panel::top("top").frame(egui::Frame::new().fill(ctx.style_of(ctx.theme()).visuals.panel_fill).inner_margin(Margin::symmetric(8, 4))).show(root, |ui| {
                self.top_bar(ui, &ctx);
            });
        }
        if self.settings.show_info && self.page == Page::Viewer && !self.fullscreen {
            egui::Panel::right("info").resizable(false).exact_size(260.0).frame(egui::Frame::new().fill(ctx.style_of(ctx.theme()).visuals.panel_fill).inner_margin(Margin::same(14))).show(root, |ui| {
                self.info_panel(ui);
            });
        }
        let bg = if matches!(self.view, View::Media(_)) { Color32::BLACK } else { self.backdrop(&ctx) };
        egui::CentralPanel::default().frame(egui::Frame::new().fill(bg)).show(root, |ui| {
            if self.page == Page::Settings {
                egui::Frame::new().fill(ui.visuals().panel_fill).show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    self.settings_page(ui);
                });
                return;
            }
            if self.gallery {
                egui::Frame::new().fill(ui.visuals().panel_fill).show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    self.gallery_ui(ui, &ctx);
                });
                return;
            }
            match self.view {
                View::Empty => {
                    egui::Frame::new().fill(ui.visuals().panel_fill).show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        self.empty_ui(ui, &ctx);
                    });
                }
                View::Pic(_) => self.picture_ui(ui, &ctx),
                View::Media(_) => self.media_ui(ui, &ctx),
            }
        });

        self.ask_updates(&ctx);
        // update banner
        if let Some(info) = self.upd_info.clone() {
            egui::Area::new(egui::Id::unique("upd")).anchor(Align2::RIGHT_BOTTOM, vec2(-16.0, -16.0)).show(&ctx, |ui| {
                egui::Frame::popup(ui.style()).inner_margin(Margin::same(12)).show(ui, |ui| {
                    ui.set_max_width(320.0);
                    ui.label(RichText::new(format!("Floppa Media {} is out", info.version)).strong());
                    ui.label(info.notes.clone());
                    ui.horizontal(|ui| {
                        if self.upd_installing.is_some() {
                            ui.spinner();
                            ui.label("Updating...");
                        } else {
                            if ui.add(Button::new(RichText::new("Update and restart").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                                let (tx, rx) = channel();
                                let inf = info.clone();
                                std::thread::spawn(move || {
                                    let _ = tx.send(update::install(&inf));
                                });
                                self.upd_installing = Some(rx);
                            }
                            if ui.button("Not now").clicked() {
                                self.settings.skipped_version = info.version.clone();
                                self.upd_info = None;
                            }
                        }
                    });
                    if let Some(m) = &self.upd_msg {
                        ui.label(m.clone());
                    }
                });
            });
        }

        self.dialogs_ui(&ctx);

        if let Some((msg, t)) = &self.toast {
            let age = t.elapsed().as_secs_f32();
            if age > 2.5 {
                self.toast = None;
            } else {
                let msg = msg.clone();
                egui::Area::new(egui::Id::unique("toast")).anchor(Align2::CENTER_TOP, vec2(0.0, 60.0)).interactable(false).show(&ctx, |ui| {
                    egui::Frame::popup(ui.style()).inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| {
                        ui.label(msg);
                    });
                });
                ctx.request_repaint_after(Duration::from_secs_f32(2.6 - age));
            }
        }

        let title = match self.current_path() {
            Some(p) => format!("{} - Floppa Media", p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
            None => "Floppa Media".into(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        if self.settings != self.saved_settings {
            self.settings.save();
            self.saved_settings = self.settings.clone();
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            self.leave_media();
        }
    }

    fn on_exit(&mut self, gl: Option<&glow::Context>) {
        self.leave_media();
        self.settings.save();
        // the renderer must go before the player, with the GL context still alive
        let mut st = self.gl.lock().unwrap();
        st.renderer = None;
        if let Some(gl) = gl {
            unsafe {
                if let Some(f) = st.fbo.take() {
                    gl.delete_framebuffer(f);
                }
                if let Some(t) = st.tex.take() {
                    gl.delete_texture(t);
                }
            }
        }
        st.mpv = None;
    }
}

/// Draws mpv's current frame into the callback's rectangle (runs on the GL thread).
unsafe fn draw_video(st: &mut Gl, info: &egui::PaintCallbackInfo, painter: &eframe::egui_glow::Painter) {
    let gl = painter.gl();
    let Some(m) = st.mpv.clone() else { return };
    if st.renderer.is_none() {
        let Some(gpa) = st.gpa.clone() else {
            st.error = Some("No OpenGL access for video.".into());
            return;
        };
        let c = st.ctx.clone();
        match m.create_renderer(gpa, move || c.request_repaint()) {
            Ok(r) => st.renderer = Some(r),
            Err(e) => {
                st.error = Some(e);
                return;
            }
        }
    }
    let vp = info.viewport_in_pixels();
    let (w, h) = (vp.width_px.max(1), vp.height_px.max(1));
    if st.size != (w, h) || st.fbo.is_none() {
        // the new buffer is made before the old one is freed so it never gets the old one's id:
        // mpv keeps state per buffer id and would draw black into a resized buffer with the same id
        let old_fbo = st.fbo.take();
        let old_tex = st.tex.take();
        let tex = gl.create_texture().unwrap();
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
        let fbo = gl.create_framebuffer().unwrap();
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
        if let Some(f) = old_fbo {
            gl.delete_framebuffer(f);
        }
        if let Some(t) = old_tex {
            gl.delete_texture(t);
        }
        st.fbo = Some(fbo);
        st.tex = Some(tex);
        st.size = (w, h);
    }
    let r = st.renderer.as_ref().unwrap();
    let _ = r.needs_frame();
    let fbo_id = st.fbo.unwrap().0.get();
    // egui leaves scissoring and blending on: mpv must draw the whole frame, unblended
    gl.disable(glow::SCISSOR_TEST);
    gl.disable(glow::BLEND);
    gl.disable(glow::FRAMEBUFFER_SRGB);
    r.render(fbo_id, w, h, true);
    if std::env::var_os("FM_DEBUG").is_some() {
        let mut px = [0u8; 4];
        gl.bind_framebuffer(glow::READ_FRAMEBUFFER, st.fbo);
        gl.read_pixels(w / 2, h / 2, 1, 1, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut px)));
        eprintln!("draw {w}x{h} fbo={fbo_id} center={px:?} vp=({},{})", vp.left_px, vp.from_bottom_px);
    }
    // copy into egui's framebuffer at the right place
    gl.bind_framebuffer(glow::READ_FRAMEBUFFER, st.fbo);
    gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, painter.intermediate_fbo());
    gl.disable(glow::SCISSOR_TEST);
    gl.blit_framebuffer(0, 0, w, h, vp.left_px, vp.from_bottom_px, vp.left_px + w, vp.from_bottom_px + h, glow::COLOR_BUFFER_BIT, glow::NEAREST);
    gl.bind_framebuffer(glow::FRAMEBUFFER, painter.intermediate_fbo());
}

// ---------------------------------------------------------------- helpers

thread_local! {
    static FIT: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
    static SHOWN: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}
fn set_fit_cache(f: f32) {
    FIT.with(|c| c.set(f));
}
fn p_fit_cache() -> f32 {
    FIT.with(|c| c.get())
}
fn set_zoom_shown(f: f32) {
    SHOWN.with(|c| c.set(f));
}
fn zoom_shown() -> f32 {
    SHOWN.with(|c| c.get())
}

/// Mouse wheel movement this frame, in "notches" (positive = up / away from you).
fn wheel(ui: &Ui) -> f32 {
    ui.input(|i| {
        i.events
            .iter()
            .map(|e| match e {
                egui::Event::MouseWheel { unit, delta, .. } => match unit {
                    egui::MouseWheelUnit::Line => delta.y,
                    egui::MouseWheelUnit::Point => delta.y / 50.0,
                    egui::MouseWheelUnit::Page => delta.y * 3.0,
                },
                _ => 0.0,
            })
            .sum()
    })
}

fn checker(p: &egui::Painter, r: Rect, dark: bool) {
    let (a, b) = if dark { (Color32::from_gray(40), Color32::from_gray(56)) } else { (Color32::from_gray(255), Color32::from_gray(226)) };
    p.rect_filled(r, 0.0, a);
    let s = 12.0;
    let mut y = r.top();
    let mut row = 0;
    while y < r.bottom() {
        let mut x = r.left() + if row % 2 == 0 { 0.0 } else { s };
        while x < r.right() {
            p.rect_filled(Rect::from_min_max(pos2(x, y), pos2((x + s).min(r.right()), (y + s).min(r.bottom()))), 0.0, b);
            x += 2.0 * s;
        }
        y += s;
        row += 1;
    }
}

fn section(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    ui.add_space(6.0);
    ui.label(RichText::new(title).strong().size(15.0));
    egui::Frame::group(ui.style()).corner_radius(10).inner_margin(Margin::same(14)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        body(ui);
    });
    ui.add_space(8.0);
}

fn row(ui: &mut Ui, title: &str, text: &str, right: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width(ui.available_width() - 190.0);
            ui.label(RichText::new(title).strong());
            ui.label(RichText::new(text).weak());
        });
        ui.with_layout(Layout::right_to_left(Align::Center), right);
    });
    ui.add_space(6.0);
}

fn modal(ctx: &egui::Context, id: &str, body: impl FnOnce(&mut Ui)) {
    egui::Modal::new(egui::Id::unique(("modal", id))).show(ctx, |ui| {
        ui.set_max_width(420.0);
        body(ui);
    });
}

fn app_icon(ctx: &egui::Context) -> TextureHandle {
    let id = egui::Id::unique("app-icon-tex");
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return t;
    }
    let rgba = include_bytes!("../assets/icon256.rgba");
    let img = egui::ColorImage::from_rgba_unmultiplied([256, 256], rgba);
    let t = ctx.load_texture("app-icon", img, TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

fn strip_unc(p: PathBuf) -> PathBuf {
    let s = p.display().to_string();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => p,
    }
}

// ---------------------------------------------------------------- gallery

impl App {
    fn gallery_keys(&mut self, keys: &[Key], mods: egui::Modifiers, ctx: &egui::Context) {
        let n = self.list.len();
        if n == 0 {
            return;
        }
        let cols = self.gallery_cols.max(1);
        for k in keys {
            let s = self.gallery_sel;
            match k {
                Key::ArrowRight => self.gallery_sel = (s + 1).min(n - 1),
                Key::ArrowLeft => self.gallery_sel = s.saturating_sub(1),
                Key::ArrowDown => self.gallery_sel = (s + cols).min(n - 1),
                Key::ArrowUp => self.gallery_sel = s.saturating_sub(cols),
                Key::PageDown => self.gallery_sel = (s + cols * 4).min(n - 1),
                Key::PageUp => self.gallery_sel = s.saturating_sub(cols * 4),
                Key::Home => self.gallery_sel = 0,
                Key::End => self.gallery_sel = n - 1,
                Key::Enter | Key::Space => {
                    let i = self.gallery_sel;
                    self.leave_gallery_to(i, ctx);
                    return;
                }
                Key::G | Key::Escape if !mods.command => {
                    if !matches!(self.view, View::Empty) {
                        self.gallery = false;
                    }
                    return;
                }
                Key::O if mods.command && mods.shift => self.open_folder_dialog(ctx),
                Key::O if mods.command => self.open_dialog(ctx),
                Key::F11 | Key::F => {
                    let f = !self.fullscreen;
                    self.set_fullscreen(f, ctx);
                }
                _ => continue,
            }
            self.gallery_scroll = true;
        }
    }

    fn set_filter(&mut self, f: Filter) {
        if self.filter == f {
            return;
        }
        self.filter = f;
        let anchor = self.list.get(self.gallery_sel).or(self.list.first()).cloned();
        if let Some(a) = anchor {
            let dir = a.parent().map(|d| d.to_path_buf()).unwrap_or_default();
            let mut v: Vec<PathBuf> = media::dir_list(&dir).into_iter().filter(|p| f.keep(p)).collect();
            if v.is_empty() {
                v = vec![];
            }
            if self.settings.sort_newest && !v.is_empty() {
                let first = v[0].clone();
                v = self.build_list(&first).into_iter().filter(|p| f.keep(p)).collect();
            }
            self.gallery_sel = v.iter().position(|p| p == &a).unwrap_or(0);
            self.list = v;
            self.index = self.gallery_sel;
            self.gallery_scroll = true;
        }
    }

    fn gallery_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        // filters and sort
        let dir = self.list.first().and_then(|p| p.parent()).map(|d| d.to_path_buf());
        let counts = dir.as_ref().map(|d| {
            let all = media::dir_list(d);
            let c = |f: Filter| all.iter().filter(|p| f.keep(p)).count();
            (c(Filter::All), c(Filter::Pictures), c(Filter::Videos), c(Filter::Music))
        });
        egui::Frame::new().inner_margin(Margin { left: 14, right: 14, top: 10, bottom: 6 }).show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some((a, p, v, m)) = counts {
                    for (f, label, n) in [(Filter::All, "All", a), (Filter::Pictures, "Pictures", p), (Filter::Videos, "Videos", v), (Filter::Music, "Music", m)] {
                        if n == 0 && f != Filter::All {
                            continue;
                        }
                        if ui.selectable_label(self.filter == f, format!("{label}  {n}")).clicked() {
                            self.set_filter(f);
                        }
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut size = self.settings.gallery_size;
                    if ui.add(egui::Slider::new(&mut size, 110.0..=320.0).show_value(false)).on_hover_text("Tile size (Ctrl + mouse wheel)").changed() {
                        self.settings.gallery_size = size;
                    }
                    let label = if self.settings.sort_newest { "Newest first" } else { "By name" };
                    if ui.button(label).on_hover_text("Change the order").clicked() {
                        self.settings.sort_newest = !self.settings.sort_newest;
                        if let Some(a) = self.list.get(self.gallery_sel).cloned() {
                            self.list = self.build_list(&a);
                            self.gallery_sel = self.list.iter().position(|p| p == &a).unwrap_or(0);
                            self.gallery_scroll = true;
                        }
                    }
                });
            });
        });
        // ctrl + wheel: tile size
        if ui.input(|i| i.modifiers.command) {
            let w = wheel(ui);
            if w != 0.0 {
                self.settings.gallery_size = (self.settings.gallery_size + w * 15.0).clamp(110.0, 320.0);
            }
        }
        // video and song thumbnails need the engine
        if matches!(self.engine, EngineState::Unknown) && self.list.iter().any(|p| matches!(media::kind_of(p), Some(Kind::Video | Kind::Audio))) {
            let _ = self.engine(ctx);
        }
        let n = self.list.len();
        if n == 0 {
            ui.centered_and_justified(|ui| ui.label(RichText::new("Nothing here with this filter.").weak()));
            return;
        }
        let gap = 10.0;
        let tile = self.settings.gallery_size;
        let tile_h = tile + 26.0;
        let avail = ui.available_width() - 28.0;
        let cols = (((avail + gap) / (tile + gap)).floor() as usize).max(1);
        self.gallery_cols = cols;
        let rows = n.div_ceil(cols);
        let left_pad = 14.0 + ((avail - (cols as f32 * (tile + gap) - gap)) / 2.0).max(0.0);
        let ctrl = ui.input(|i| i.modifiers.command);
        let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]).wheel_scroll_multiplier(if ctrl { vec2(0.0, 0.0) } else { vec2(1.0, 1.0) });
        if self.gallery_scroll {
            self.gallery_scroll = false;
            let row = self.gallery_sel / cols;
            let view_h = ui.available_height();
            let step = tile_h + gap + ui.spacing().item_spacing.y;
            let y = (row as f32 * step - view_h / 2.0 + tile_h / 2.0).max(0.0);
            area = area.vertical_scroll_offset(y);
        }
        let mut open: Option<usize> = None;
        let mut visible: Vec<PathBuf> = Vec::new();
        let dark = ui.visuals().dark_mode;
        area.show_rows(ui, tile_h + gap, rows, |ui, range| {
            for row in range {
                let (row_rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), tile_h + gap), Sense::hover());
                for c in 0..cols {
                    let i = row * cols + c;
                    if i >= n {
                        break;
                    }
                    let p = self.list[i].clone();
                    visible.push(p.clone());
                    let r = Rect::from_min_size(pos2(row_rect.left() + left_pad + c as f32 * (tile + gap), row_rect.top() + gap / 2.0), vec2(tile, tile_h));
                    let resp = ui.interact(r, ui.scope_id().with(("tile", i)), Sense::click());
                    let painter = ui.painter();
                    let img_r = Rect::from_min_size(r.min, vec2(tile, tile));
                    let base = if dark { Color32::from_rgb(0x22, 0x23, 0x27) } else { Color32::from_rgb(0xE6, 0xE6, 0xE8) };
                    painter.rect_filled(img_r, 8.0, if resp.hovered() { base.gamma_multiply(1.25) } else { base });
                    let kind = media::kind_of(&p).unwrap_or(Kind::Image);
                    let thumb = self.thumbs.get(&p);
                    match thumb {
                        Some(crate::thumbs::Thumb::Ready(t)) => {
                            let ts = t.resolution_vec2();
                            let s = (tile - 8.0) / ts.x.max(ts.y);
                            let ir = Rect::from_center_size(img_r.center(), ts * s);
                            painter.image(t.id(), ir, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                        }
                        _ => {
                            let icon = match kind {
                                Kind::Video => Icon::Play,
                                Kind::Audio => Icon::Music,
                                _ => Icon::Picture,
                            };
                            let col = if dark { Color32::from_gray(90) } else { Color32::from_gray(160) };
                            icons::draw(painter, Rect::from_center_size(img_r.center(), vec2(tile * 0.32, tile * 0.32)), icon, col);
                        }
                    }
                    // small badge for videos and songs
                    if kind == Kind::Video || kind == Kind::Audio {
                        let b = Rect::from_min_size(img_r.left_bottom() + vec2(6.0, -28.0), vec2(22.0, 22.0));
                        painter.rect_filled(b, 6.0, Color32::from_black_alpha(170));
                        icons::draw(painter, b.shrink(4.0), if kind == Kind::Video { Icon::Play } else { Icon::Music }, Color32::WHITE);
                    }
                    if i == self.gallery_sel {
                        painter.rect_stroke(img_r.expand(2.0), 9.0, Stroke::new(2.5, ACCENT), egui::StrokeKind::Outside);
                    }
                    let name = p.file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
                    let txt_col = ui.visuals().text_color();
                    let g = painter.layout_no_wrap(name.clone(), FontId::proportional(12.5), txt_col);
                    let g = if g.size().x > tile {
                        let mut t: String = name.chars().collect();
                        loop {
                            t.pop();
                            let gg = painter.layout_no_wrap(format!("{t}..."), FontId::proportional(12.5), txt_col);
                            if gg.size().x <= tile || t.is_empty() {
                                break gg;
                            }
                        }
                    } else {
                        g
                    };
                    painter.galley(pos2(r.center().x - g.size().x / 2.0, img_r.bottom() + 5.0), g, txt_col);
                    if resp.clicked() {
                        self.gallery_sel = i;
                        open = Some(i);
                    }
                    resp.on_hover_text(&name);
                }
            }
        });
        self.thumbs.frame(ctx, &visible);
        if let Some(i) = open {
            self.leave_gallery_to(i, ctx);
        }
    }
}

/// See system::packaged (Linux only; Windows always updates itself).
fn packaged() -> bool {
    #[cfg(not(windows))]
    return system::packaged();
    #[cfg(windows)]
    false
}
