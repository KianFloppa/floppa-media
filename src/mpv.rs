//! Video and music playback through libmpv (the engine of the mpv player), loaded at runtime.
//!
//! The library is opened with `libloading` instead of being linked, so Floppa Media starts (and shows
//! pictures) even when the engine isn't there yet. Frames are drawn with mpv's OpenGL render API straight
//! into a texture of our window: hardware decoding, no copies through the CPU.

use libloading::Library;
use std::ffi::{c_char, c_double, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[allow(non_camel_case_types)]
type mpv_handle = c_void;
#[allow(non_camel_case_types)]
type mpv_render_context = c_void;

#[repr(C)]
struct RenderParam {
    kind: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct OpenGlInitParams {
    get_proc_address: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    ctx: *mut c_void,
}

#[repr(C)]
struct OpenGlFbo {
    fbo: c_int,
    w: c_int,
    h: c_int,
    internal_format: c_int,
}

#[repr(C)]
struct Event {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct EventEndFile {
    reason: c_int,
    error: c_int,
}

const FORMAT_FLAG: c_int = 3;
const FORMAT_INT64: c_int = 4;
const FORMAT_DOUBLE: c_int = 5;

const EVENT_NONE: c_int = 0;
const EVENT_SHUTDOWN: c_int = 1;
const EVENT_END_FILE: c_int = 7;
const EVENT_FILE_LOADED: c_int = 8;
const EVENT_VIDEO_RECONFIG: c_int = 17;

const RENDER_API_TYPE: c_int = 1;
const RENDER_OPENGL_INIT: c_int = 2;
const RENDER_OPENGL_FBO: c_int = 3;
const RENDER_FLIP_Y: c_int = 4;
const RENDER_UPDATE_FRAME: u64 = 1;

struct Api {
    create: unsafe extern "C" fn() -> *mut mpv_handle,
    initialize: unsafe extern "C" fn(*mut mpv_handle) -> c_int,
    set_option_string: unsafe extern "C" fn(*mut mpv_handle, *const c_char, *const c_char) -> c_int,
    command: unsafe extern "C" fn(*mut mpv_handle, *mut *const c_char) -> c_int,
    command_async: unsafe extern "C" fn(*mut mpv_handle, u64, *mut *const c_char) -> c_int,
    set_property: unsafe extern "C" fn(*mut mpv_handle, *const c_char, c_int, *mut c_void) -> c_int,
    set_property_string: unsafe extern "C" fn(*mut mpv_handle, *const c_char, *const c_char) -> c_int,
    get_property: unsafe extern "C" fn(*mut mpv_handle, *const c_char, c_int, *mut c_void) -> c_int,
    get_property_string: unsafe extern "C" fn(*mut mpv_handle, *const c_char) -> *mut c_char,
    free: unsafe extern "C" fn(*mut c_void),
    wait_event: unsafe extern "C" fn(*mut mpv_handle, c_double) -> *mut Event,
    set_wakeup_callback: unsafe extern "C" fn(*mut mpv_handle, Option<unsafe extern "C" fn(*mut c_void)>, *mut c_void),
    terminate_destroy: unsafe extern "C" fn(*mut mpv_handle),
    render_create: unsafe extern "C" fn(*mut *mut mpv_render_context, *mut mpv_handle, *mut RenderParam) -> c_int,
    render_set_update_callback: unsafe extern "C" fn(*mut mpv_render_context, Option<unsafe extern "C" fn(*mut c_void)>, *mut c_void),
    render_update: unsafe extern "C" fn(*mut mpv_render_context) -> u64,
    render_render: unsafe extern "C" fn(*mut mpv_render_context, *mut RenderParam) -> c_int,
    render_free: unsafe extern "C" fn(*mut mpv_render_context),
    _lib: Library,
}

impl Api {
    unsafe fn load(path: &Path) -> Result<Api, String> {
        let lib = Library::new(path).map_err(|e| e.to_string())?;
        macro_rules! sym {
            ($n:literal) => {
                *lib.get(concat!($n, "\0").as_bytes()).map_err(|e| format!("{}: {e}", $n))?
            };
        }
        Ok(Api {
            create: sym!("mpv_create"),
            initialize: sym!("mpv_initialize"),
            set_option_string: sym!("mpv_set_option_string"),
            command: sym!("mpv_command"),
            command_async: sym!("mpv_command_async"),
            set_property: sym!("mpv_set_property"),
            set_property_string: sym!("mpv_set_property_string"),
            get_property: sym!("mpv_get_property"),
            get_property_string: sym!("mpv_get_property_string"),
            free: sym!("mpv_free"),
            wait_event: sym!("mpv_wait_event"),
            set_wakeup_callback: sym!("mpv_set_wakeup_callback"),
            terminate_destroy: sym!("mpv_terminate_destroy"),
            render_create: sym!("mpv_render_context_create"),
            render_set_update_callback: sym!("mpv_render_context_set_update_callback"),
            render_update: sym!("mpv_render_context_update"),
            render_render: sym!("mpv_render_context_render"),
            render_free: sym!("mpv_render_context_free"),
            _lib: lib,
        })
    }
}

/// What happened since the last poll.
#[derive(Debug, Clone, PartialEq)]
pub enum MpvEvent {
    FileLoaded,
    VideoReconfig,
    /// Playback of a file ended. `eof`: it played to the end (not stopped / replaced).
    EndFile { eof: bool, error: Option<String> },
    Shutdown,
    Other,
}

pub type GetProcAddress = Arc<dyn Fn(&CStr) -> *const c_void + Send + Sync>;

pub struct Mpv {
    api: Arc<Api>,
    h: *mut mpv_handle,
}

// libmpv's client API is thread-safe.
unsafe impl Send for Mpv {}
unsafe impl Sync for Mpv {}

struct WakeBox(Box<dyn Fn() + Send + Sync>);

unsafe extern "C" fn wake_trampoline(d: *mut c_void) {
    let b = &*(d as *const WakeBox);
    (b.0)();
}

impl Mpv {
    /// Opens the library and starts a player instance with Floppa Media's defaults.
    pub fn new(lib_path: &Path, config_dir: &Path, hwdec: bool, wake: impl Fn() + Send + Sync + 'static) -> Result<Mpv, String> {
        let api = unsafe { Api::load(lib_path)? };
        // libmpv requires the C locale for number parsing
        #[cfg(unix)]
        unsafe {
            extern "C" {
                fn setlocale(category: c_int, locale: *const c_char) -> *mut c_char;
            }
            setlocale(4 /* LC_NUMERIC on glibc */, c"C".as_ptr());
        }
        let h = unsafe { (api.create)() };
        if h.is_null() {
            return Err("mpv_create failed".into());
        }
        let m = Mpv { api: Arc::new(api), h };
        let watch_later = config_dir.join("watch_later");
        let _ = std::fs::create_dir_all(&watch_later);
        for (k, v) in [
            ("vo", "libmpv"),
            ("hwdec", if hwdec { "auto-safe" } else { "no" }),
            ("keep-open", "yes"),
            ("idle", "yes"),
            ("input-default-bindings", "no"),
            ("input-vo-keyboard", "no"),
            ("osc", "no"),
            ("osd-level", "0"),
            ("terminal", "no"),
            ("config", "no"),
            ("load-scripts", "no"),
            ("ytdl", "no"),
            ("sub-auto", "fuzzy"),
            ("audio-file-auto", "no"),
            ("image-display-duration", "inf"),
            ("save-position-on-quit", "no"),
            ("resume-playback", "yes"),
            ("watch-later-options", "start,vid,aid,sid,sub-delay,audio-delay"),
            ("audio-display", "embedded-first"),
            // only art inside the song file: in a mixed folder, "cover.png" next to it is usually something else
            ("cover-art-auto", "no"),
            ("screenshot-directory", &screenshot_dir()),
            ("screenshot-template", "%F-%wH.%wM.%wS"),
            ("screenshot-format", "png"),
            ("volume-max", "150"),
            ("cache", "yes"),
            ("audio-fallback-to-null", "yes"),
            ("demuxer-max-bytes", "150MiB"),
        ] {
            m.set_option(k, v);
        }
        m.set_option("watch-later-dir", &watch_later.display().to_string());
        // troubleshooting: FLOPPA_MEDIA_LOG=path writes mpv's log there
        if let Ok(p) = std::env::var("FLOPPA_MEDIA_LOG") {
            m.set_option("log-file", &p);
        }
        let wake: *mut WakeBox = Box::into_raw(Box::new(WakeBox(Box::new(wake))));
        unsafe {
            (m.api.set_wakeup_callback)(m.h, Some(wake_trampoline), wake as *mut c_void);
            let r = (m.api.initialize)(m.h);
            if r < 0 {
                return Err(format!("mpv_initialize failed ({r})"));
            }
        }
        Ok(m)
    }

    /// A hidden second player that writes one small JPEG frame per file into `outdir` (gallery thumbnails).
    pub fn thumbnailer(lib_path: &Path, outdir: &Path) -> Result<Mpv, String> {
        let api = unsafe { Api::load(lib_path)? };
        let h = unsafe { (api.create)() };
        if h.is_null() {
            return Err("mpv_create failed".into());
        }
        let m = Mpv { api: Arc::new(api), h };
        for (k, v) in [
            ("vo", "image"),
            ("vo-image-format", "jpg"),
            ("vo-image-jpeg-quality", "85"),
            ("ao", "null"),
            ("aid", "no"),
            ("sid", "no"),
            ("frames", "1"),
            ("start", "25%"),
            ("hwdec", "no"),
            ("idle", "yes"),
            ("keep-open", "no"),
            ("config", "no"),
            ("load-scripts", "no"),
            ("ytdl", "no"),
            ("osc", "no"),
            ("terminal", "no"),
            ("audio-display", "embedded-first"),
            ("cover-art-auto", "no"),
            ("image-display-duration", "0"),
            ("vf", "lavfi=[scale=w=384:h=384:force_original_aspect_ratio=decrease]"),
        ] {
            m.set_option(k, v);
        }
        m.set_option("vo-image-outdir", &outdir.display().to_string());
        let r = unsafe { (m.api.initialize)(m.h) };
        if r < 0 {
            return Err(format!("mpv_initialize failed ({r})"));
        }
        Ok(m)
    }

    /// Waits up to `timeout` seconds for the next event that matters.
    pub fn wait_event(&self, timeout: f64) -> Option<MpvEvent> {
        let ev = unsafe { &*(self.api.wait_event)(self.h, timeout) };
        match ev.event_id {
            EVENT_NONE => None,
            EVENT_FILE_LOADED => Some(MpvEvent::FileLoaded),
            EVENT_VIDEO_RECONFIG => Some(MpvEvent::VideoReconfig),
            EVENT_SHUTDOWN => Some(MpvEvent::Shutdown),
            EVENT_END_FILE => {
                let e = unsafe { &*(ev.data as *const EventEndFile) };
                Some(MpvEvent::EndFile { eof: e.reason == 0, error: None })
            }
            _ => Some(MpvEvent::Other),
        }
    }

    fn set_option(&self, k: &str, v: &str) {
        let (k, v) = (cstr(k), cstr(v));
        unsafe { (self.api.set_option_string)(self.h, k.as_ptr(), v.as_ptr()) };
    }

    pub fn command(&self, args: &[&str]) -> bool {
        let owned: Vec<CString> = args.iter().map(|a| cstr(a)).collect();
        let mut ptrs: Vec<*const c_char> = owned.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        unsafe { (self.api.command)(self.h, ptrs.as_mut_ptr()) >= 0 }
    }

    /// Same as `command`, without waiting (for things that can take a moment, like opening a file).
    pub fn command_async(&self, args: &[&str]) {
        let owned: Vec<CString> = args.iter().map(|a| cstr(a)).collect();
        let mut ptrs: Vec<*const c_char> = owned.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        unsafe { (self.api.command_async)(self.h, 0, ptrs.as_mut_ptr()) };
    }

    pub fn load(&self, path: &Path) {
        self.command_async(&["loadfile", &path.display().to_string(), "replace"]);
    }

    pub fn set_str(&self, k: &str, v: &str) {
        let (k, v) = (cstr(k), cstr(v));
        unsafe { (self.api.set_property_string)(self.h, k.as_ptr(), v.as_ptr()) };
    }

    pub fn set_flag(&self, k: &str, v: bool) {
        let k = cstr(k);
        let mut x: c_int = v as c_int;
        unsafe { (self.api.set_property)(self.h, k.as_ptr(), FORMAT_FLAG, &mut x as *mut c_int as *mut c_void) };
    }

    pub fn set_f64(&self, k: &str, v: f64) {
        let k = cstr(k);
        let mut x: c_double = v;
        unsafe { (self.api.set_property)(self.h, k.as_ptr(), FORMAT_DOUBLE, &mut x as *mut c_double as *mut c_void) };
    }

    pub fn get_f64(&self, k: &str) -> Option<f64> {
        let k = cstr(k);
        let mut x: c_double = 0.0;
        let r = unsafe { (self.api.get_property)(self.h, k.as_ptr(), FORMAT_DOUBLE, &mut x as *mut c_double as *mut c_void) };
        (r >= 0).then_some(x)
    }

    pub fn get_i64(&self, k: &str) -> Option<i64> {
        let k = cstr(k);
        let mut x: i64 = 0;
        let r = unsafe { (self.api.get_property)(self.h, k.as_ptr(), FORMAT_INT64, &mut x as *mut i64 as *mut c_void) };
        (r >= 0).then_some(x)
    }

    pub fn get_flag(&self, k: &str) -> Option<bool> {
        let k = cstr(k);
        let mut x: c_int = 0;
        let r = unsafe { (self.api.get_property)(self.h, k.as_ptr(), FORMAT_FLAG, &mut x as *mut c_int as *mut c_void) };
        (r >= 0).then_some(x != 0)
    }

    pub fn get_str(&self, k: &str) -> Option<String> {
        let k = cstr(k);
        unsafe {
            let p = (self.api.get_property_string)(self.h, k.as_ptr());
            if p.is_null() {
                return None;
            }
            let s = CStr::from_ptr(p).to_string_lossy().into_owned();
            (self.api.free)(p as *mut c_void);
            Some(s)
        }
    }

    /// Returns all pending events (never blocks).
    pub fn events(&self) -> Vec<MpvEvent> {
        let mut out = Vec::new();
        loop {
            let ev = unsafe { &*(self.api.wait_event)(self.h, 0.0) };
            match ev.event_id {
                EVENT_NONE => break,
                EVENT_FILE_LOADED => out.push(MpvEvent::FileLoaded),
                EVENT_VIDEO_RECONFIG => out.push(MpvEvent::VideoReconfig),
                EVENT_SHUTDOWN => out.push(MpvEvent::Shutdown),
                EVENT_END_FILE => {
                    let e = unsafe { &*(ev.data as *const EventEndFile) };
                    let error = if e.reason == 4 { Some(format!("mpv error {}", e.error)) } else { None };
                    out.push(MpvEvent::EndFile { eof: e.reason == 0, error });
                }
                _ => {}
            }
        }
        out
    }

    /// Creates the OpenGL renderer. Must be called with the window's GL context current.
    pub fn create_renderer(&self, gpa: GetProcAddress, on_frame: impl Fn() + Send + Sync + 'static) -> Result<Renderer, String> {
        unsafe extern "C" fn gpa_tramp(ctx: *mut c_void, name: *const c_char) -> *mut c_void {
            let f = &*(ctx as *const GetProcAddress);
            f(CStr::from_ptr(name)) as *mut c_void
        }
        let gpa_box: *mut GetProcAddress = Box::into_raw(Box::new(gpa));
        let mut init = OpenGlInitParams { get_proc_address: gpa_tramp, ctx: gpa_box as *mut c_void };
        let api_type = c"opengl";
        let mut params = [
            RenderParam { kind: RENDER_API_TYPE, data: api_type.as_ptr() as *mut c_void },
            RenderParam { kind: RENDER_OPENGL_INIT, data: &mut init as *mut _ as *mut c_void },
            RenderParam { kind: 0, data: std::ptr::null_mut() },
        ];
        let mut ctx: *mut mpv_render_context = std::ptr::null_mut();
        let r = unsafe { (self.api.render_create)(&mut ctx, self.h, params.as_mut_ptr()) };
        if r < 0 || ctx.is_null() {
            return Err(format!("mpv render context failed ({r})"));
        }
        let cb: *mut WakeBox = Box::into_raw(Box::new(WakeBox(Box::new(on_frame))));
        unsafe { (self.api.render_set_update_callback)(ctx, Some(wake_trampoline), cb as *mut c_void) };
        Ok(Renderer { api: self.api.clone(), ctx })
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        unsafe { (self.api.terminate_destroy)(self.h) };
    }
}

pub struct Renderer {
    api: Arc<Api>,
    ctx: *mut mpv_render_context,
}

unsafe impl Send for Renderer {}
unsafe impl Sync for Renderer {}

impl Renderer {
    /// True when mpv has a new frame to draw.
    pub fn needs_frame(&self) -> bool {
        unsafe { (self.api.render_update)(self.ctx) & RENDER_UPDATE_FRAME != 0 }
    }

    /// Draws the current frame into an OpenGL framebuffer of `w` x `h` pixels.
    pub fn render(&self, fbo: u32, w: i32, h: i32, flip: bool) {
        let mut f = OpenGlFbo { fbo: fbo as c_int, w, h, internal_format: 0 };
        let mut flip_y: c_int = flip as c_int;
        let mut params = [
            RenderParam { kind: RENDER_OPENGL_FBO, data: &mut f as *mut _ as *mut c_void },
            RenderParam { kind: RENDER_FLIP_Y, data: &mut flip_y as *mut _ as *mut c_void },
            RenderParam { kind: 0, data: std::ptr::null_mut() },
        ];
        unsafe { (self.api.render_render)(self.ctx, params.as_mut_ptr()) };
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        unsafe { (self.api.render_free)(self.ctx) };
    }
}

fn cstr(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap()
}

fn screenshot_dir() -> String {
    let base = if cfg!(windows) { std::env::var_os("USERPROFILE") } else { std::env::var_os("HOME") };
    let p = base.map(PathBuf::from).unwrap_or_default().join("Pictures").join("Floppa Media");
    p.display().to_string()
}

/// Seconds as 1:23 or 1:02:03.
pub fn fmt_time(t: f64) -> String {
    let t = if t.is_finite() && t > 0.0 { t as u64 } else { 0 };
    let (h, m, s) = (t / 3600, (t / 60) % 60, t % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

#[cfg(test)]
mod tests {
    #[test]
    fn time() {
        assert_eq!(super::fmt_time(0.0), "0:00");
        assert_eq!(super::fmt_time(83.9), "1:23");
        assert_eq!(super::fmt_time(3723.0), "1:02:03");
        assert_eq!(super::fmt_time(f64::NAN), "0:00");
    }
}
