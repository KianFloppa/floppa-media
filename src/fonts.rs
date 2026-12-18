//! UI font: Segoe UI on Windows (looks native), the built-in font elsewhere.

use eframe::egui::{FontData, FontDefinitions, FontFamily};
use std::sync::Arc;

pub fn definitions() -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    #[cfg(windows)]
    {
        let win = std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
        if let Ok(b) = std::fs::read(win.join("Fonts").join("segoeui.ttf")) {
            defs.font_data.insert("ui".into(), Arc::new(FontData::from_owned(b)));
            defs.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "ui".into());
        }
    }
    #[cfg(not(windows))]
    for p in ["/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf", "/usr/share/fonts/noto/NotoSans-Regular.ttf", "/usr/share/fonts/google-noto/NotoSans-Regular.ttf"] {
        if let Ok(b) = std::fs::read(p) {
            defs.font_data.insert("ui".into(), Arc::new(FontData::from_owned(b)));
            defs.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "ui".into());
            break;
        }
    }
    defs
}
