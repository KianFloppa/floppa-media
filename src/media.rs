//! Which files Floppa Media opens, and the list of media files in a folder (for next / previous).

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// decoded in Rust (fast, no engine needed)
    Image,
    /// a picture format only the engine can decode (AVIF, HEIC, JPEG XL)
    EngineImage,
    Video,
    Audio,
}

pub const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "jpe", "jfif", "gif", "webp", "bmp", "dib", "ico", "tif", "tiff", "tga", "qoi", "pnm", "pbm", "pgm", "ppm", "dds"];
pub const ENGINE_IMAGE_EXT: &[&str] = &["avif", "heic", "heif", "jxl"];
pub const VIDEO_EXT: &[&str] = &["mp4", "m4v", "mkv", "webm", "avi", "mov", "wmv", "flv", "mpg", "mpeg", "m2v", "ts", "m2ts", "mts", "3gp", "3g2", "ogv", "vob", "divx", "asf", "rm", "rmvb", "f4v"];
pub const AUDIO_EXT: &[&str] = &["mp3", "flac", "wav", "ogg", "oga", "opus", "m4a", "m4b", "aac", "wma", "alac", "aiff", "aif", "ape", "wv", "mka", "mpc", "ac3", "dts", "amr", "mid", "midi"];

pub fn kind_of(p: &Path) -> Option<Kind> {
    let ext = p.extension()?.to_string_lossy().to_lowercase();
    let e = ext.as_str();
    if IMAGE_EXT.contains(&e) {
        Some(Kind::Image)
    } else if ENGINE_IMAGE_EXT.contains(&e) {
        Some(Kind::EngineImage)
    } else if VIDEO_EXT.contains(&e) {
        Some(Kind::Video)
    } else if AUDIO_EXT.contains(&e) {
        Some(Kind::Audio)
    } else {
        None
    }
}

impl Kind {
    pub fn is_picture(self) -> bool {
        matches!(self, Kind::Image | Kind::EngineImage)
    }
}

/// All media files in a folder, in natural name order.
pub fn dir_list(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_file() && kind_of(p).is_some()).collect())
        .unwrap_or_default();
    v.sort_by(|a, b| natural_cmp(&name_lower(a), &name_lower(b)));
    v
}

/// All media files in the folder of `file`, in natural name order ("2.jpg" before "10.jpg").
pub fn folder_list(file: &Path) -> Vec<PathBuf> {
    let Some(dir) = file.parent() else { return vec![file.to_path_buf()] };
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_file() && kind_of(p).is_some()).collect())
        .unwrap_or_default();
    v.sort_by(|a, b| natural_cmp(&name_lower(a), &name_lower(b)));
    if !v.iter().any(|p| p == file) {
        v.push(file.to_path_buf());
    }
    v
}

fn name_lower(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Compares names so that numbers sort by value.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (mut ai, mut bi) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(c) = ai.peek().copied().filter(|c| c.is_ascii_digit()) {
                    na.push(c);
                    ai.next();
                }
                let mut nb = String::new();
                while let Some(c) = bi.peek().copied().filter(|c| c.is_ascii_digit()) {
                    nb.push(c);
                    bi.next();
                }
                let ta = na.trim_start_matches('0');
                let tb = nb.trim_start_matches('0');
                let o = ta.len().cmp(&tb.len()).then(ta.cmp(tb)).then(na.len().cmp(&nb.len()));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
                ai.next();
                bi.next();
            }
        }
    }
}

pub fn human_size(b: u64) -> String {
    let f = b as f64;
    if f >= 1e9 {
        format!("{:.2} GB", f / 1e9)
    } else if f >= 1e6 {
        format!("{:.1} MB", f / 1e6)
    } else if f >= 1e3 {
        format!("{:.0} KB", f / 1e3)
    } else {
        format!("{b} bytes")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural() {
        let mut v = vec!["img10.jpg", "img2.jpg", "img1.jpg", "a.png", "img02.jpg"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, vec!["a.png", "img1.jpg", "img2.jpg", "img02.jpg", "img10.jpg"]);
    }

    #[test]
    fn kinds() {
        assert_eq!(kind_of(Path::new("a.JPG")), Some(Kind::Image));
        assert_eq!(kind_of(Path::new("a.mkv")), Some(Kind::Video));
        assert_eq!(kind_of(Path::new("a.flac")), Some(Kind::Audio));
        assert_eq!(kind_of(Path::new("a.heic")), Some(Kind::EngineImage));
        assert_eq!(kind_of(Path::new("a.txt")), None);
    }
}
