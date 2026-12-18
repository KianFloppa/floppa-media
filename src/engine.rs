//! Finding (and on Windows, fetching once) the video and music engine, libmpv.
//!
//! Windows: `libmpv-2.dll` next to the exe (the zip download has it there), else in
//! `%LOCALAPPDATA%\FloppaMedia\engine\`. If neither exists, it's downloaded once from this project's
//! GitHub release (gzip-compressed, about a third of its size) and checked against the SHA-256 published
//! in https://floppamedia.pages.dev/version.json before it's used.
//! Linux: the system's libmpv (packages libmpv2 / libmpv1 / mpv-libs / mpv).

use std::path::PathBuf;

#[cfg(windows)]
pub const LIB_NAME: &str = "libmpv-2.dll";

pub fn find() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) {
            let p = dir.join(LIB_NAME);
            if p.is_file() {
                return Some(p);
            }
        }
        let p = engine_dir().join(LIB_NAME);
        if p.is_file() {
            return Some(p);
        }
        None
    }
    #[cfg(not(windows))]
    {
        // dlopen searches the system paths for these names
        for name in ["libmpv.so.2", "libmpv.so.1", "libmpv.so"] {
            if unsafe { libloading::Library::new(name) }.is_ok() {
                return Some(PathBuf::from(name));
            }
        }
        None
    }
}

#[cfg(windows)]
pub fn engine_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("FloppaMedia").join("engine")
}

/// Downloads and unpacks the engine (Windows). Runs on a background thread.
#[cfg(windows)]
pub fn download(info: &crate::update::Info) -> Result<PathBuf, String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let e = info.engine.as_ref().ok_or("No engine download is published yet.")?;
    let gz = crate::update::fetch(&e.url)?;
    let got = crate::update::hex(&Sha256::digest(&gz));
    if !got.eq_ignore_ascii_case(&e.sha256) {
        return Err("The engine download didn't match its checksum, so it wasn't used. Try again later.".into());
    }
    let mut dll = Vec::with_capacity(gz.len() * 3);
    flate2::read::GzDecoder::new(&gz[..]).read_to_end(&mut dll).map_err(|e| format!("Unpacking failed: {e}"))?;
    let dir = engine_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = dir.join("libmpv-2.dll.part");
    std::fs::write(&tmp, &dll).map_err(|e| e.to_string())?;
    let target = dir.join(LIB_NAME);
    let _ = std::fs::remove_file(&target);
    std::fs::rename(&tmp, &target).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("version.txt"), &e.version).ok();
    Ok(target)
}

/// Text shown on Linux when the system has no libmpv.
#[cfg(not(windows))]
pub const LINUX_HINT: &str = "Videos and music need the mpv library from your system:\n\
Ubuntu, Debian, Mint: sudo apt install libmpv2   (older versions: libmpv1)\n\
Fedora: sudo dnf install mpv-libs\n\
Arch: sudo pacman -S mpv\n\
openSUSE: sudo zypper install libmpv2\n\
Then start Floppa Media again.";
