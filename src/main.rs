#![windows_subsystem = "windows"]
#![cfg_attr(not(windows), allow(dead_code))]
//! Floppa Media - fast pictures, videos and music for Windows and Linux.
//! No AI, no account, no bloat. https://floppamedia.pages.dev

mod app;
mod engine;
mod fonts;
mod icons;
mod ipc;
mod media;
mod mpv;
mod picture;
mod settings;
mod system;
mod thumbs;
mod update;

use std::path::PathBuf;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const ICON_PNG: &[u8] = include_bytes!("../assets/icon256.png");
pub const PATREON: &str = "https://www.patreon.com/c/kianfloppa";
pub const GITHUB: &str = "https://github.com/KianFloppa/floppa-media";
pub const SITE: &str = "https://floppamedia.pages.dev";

pub struct Args {
    pub files: Vec<PathBuf>,
    pub new_window: bool,
    pub after_update: bool,
}

fn parse_args() -> Args {
    let mut files = Vec::new();
    let mut new_window = false;
    let mut after_update = false;
    for a in std::env::args_os().skip(1) {
        match a.to_string_lossy().as_ref() {
            "--new-window" => new_window = true,
            "--updated" => after_update = true,
            _ => files.push(PathBuf::from(a)),
        }
    }
    Args { files, new_window, after_update }
}

fn main() -> eframe::Result<()> {
    let raw: Vec<String> = std::env::args().collect();
    if raw.len() >= 2 && raw[1] == "--uninstall" {
        let r = system::uninstall();
        std::process::exit(if r.is_ok() { 0 } else { 1 });
    }
    let args = parse_args();
    // one window: a file opened while the app runs goes to the open window
    if !args.new_window && !args.files.is_empty() && ipc::send_to_running(&args.files) {
        return Ok(());
    }
    update::cleanup();

    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let icon = {
        let rgba = include_bytes!("../assets/icon256.rgba");
        eframe::egui::IconData { rgba: rgba.to_vec(), width: 256, height: 256 }
    };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Floppa Media")
            .with_app_id("floppa-media")
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([420.0, 300.0])
            .with_drag_and_drop(true)
            .with_icon(icon),
        multisampling: 0,
        depth_buffer: 0,
        stencil_buffer: 0,
        persist_window: true,
        ..Default::default()
    };
    let owner = !args.new_window;
    let res = eframe::run_native("Floppa Media", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, args)))));
    if owner {
        ipc::clear();
    }
    res
}
