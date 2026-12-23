//! Making Floppa Media the system's picture, video and music app.
//!
//! Windows: "Install" copies the app (and the engine, when present) to %LOCALAPPDATA%\Programs\Floppa Media,
//! adds a Start menu shortcut, registers it for every supported file type and "Open with Floppa Media" in the
//! right-click menu (current user, no admin), and an entry in Installed apps. Windows' own Photos, Media Player
//! and Movies & TV apps can be removed for the current user (and reinstalled any time).
//! Linux: copies the binary to ~/.local/bin, adds a .desktop entry and icon, and can make it the default.

#[allow(unused_imports)]
use crate::media::{AUDIO_EXT, ENGINE_IMAGE_EXT, IMAGE_EXT, VIDEO_EXT};

#[cfg(windows)]
pub use win::*;

#[cfg(not(windows))]
pub use linux::*;

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub installed: bool,
    pub running_installed: bool,
    /// Windows apps: (package name, label, installed?) — None while still checking
    pub apps: Option<Vec<(String, String, bool)>>,
}

#[cfg(windows)]
pub const WINDOWS_APPS: &[(&str, &str)] = &[
    ("Microsoft.Windows.Photos", "Photos"),
    ("Microsoft.ZuneMusic", "Media Player"),
    ("Microsoft.ZuneVideo", "Movies & TV"),
];

#[cfg(windows)]
mod win {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;
    use std::process::Command;
    use winreg::enums::*;
    use winreg::RegKey;

    const NO_WINDOW: u32 = 0x0800_0000;
    const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\FloppaMedia";

    pub fn install_dir() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("C:\\"));
        base.join("Programs").join("Floppa Media")
    }

    pub fn installed_exe() -> PathBuf {
        install_dir().join("FloppaMedia.exe")
    }

    fn current_exe() -> PathBuf {
        std::env::current_exe().unwrap_or_default()
    }

    fn same(a: &std::path::Path, b: &std::path::Path) -> bool {
        let ca = std::fs::canonicalize(a).unwrap_or_else(|_| a.to_path_buf());
        let cb = std::fs::canonicalize(b).unwrap_or_else(|_| b.to_path_buf());
        ca.to_string_lossy().to_lowercase() == cb.to_string_lossy().to_lowercase()
    }

    pub fn status() -> Status {
        let installed = installed_exe().is_file();
        Status { installed, running_installed: installed && same(&current_exe(), &installed_exe()), apps: None }
    }

    fn powershell(script: &str) -> Result<String, String> {
        let out = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
            .creation_flags(NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().lines().next().unwrap_or("PowerShell failed").to_string())
        }
    }

    /// Which of Windows' own media apps are installed (slow: run in the background).
    pub fn windows_apps() -> Vec<(String, String, bool)> {
        let list = powershell("Get-AppxPackage | Select-Object -ExpandProperty Name").unwrap_or_default();
        WINDOWS_APPS.iter().map(|(pkg, label)| (pkg.to_string(), label.to_string(), list.lines().any(|l| l.trim() == *pkg))).collect()
    }

    pub fn remove_windows_app(pkg: &str) -> Result<(), String> {
        powershell(&format!("Get-AppxPackage -Name '{pkg}' | Remove-AppxPackage -ErrorAction Stop")).map(|_| ())
    }

    pub fn reinstall_windows_app(pkg: &str) {
        let id = match pkg {
            "Microsoft.Windows.Photos" => "9WZDNCRFJBH4",
            "Microsoft.ZuneMusic" => "9WZDNCRFJ3PT",
            _ => "9WZDNCRFJ3P2",
        };
        open_uri(&format!("ms-windows-store://pdp/?ProductId={id}"));
    }

    pub fn open_uri(uri: &str) {
        let _ = Command::new("explorer.exe").arg(uri).creation_flags(NO_WINDOW).spawn();
    }

    pub fn open_default_apps() {
        open_uri("ms-settings:defaultapps?registeredAppUser=Floppa%20Media");
    }

    pub fn install() -> Result<(), String> {
        let dir = install_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let cur = current_exe();
        if !same(&cur, &installed_exe()) {
            let old = dir.join("FloppaMedia.old.exe");
            let _ = std::fs::remove_file(&old);
            if installed_exe().exists() {
                let _ = std::fs::rename(installed_exe(), &old);
            }
            std::fs::copy(&cur, installed_exe()).map_err(|e| format!("Copying failed: {e}"))?;
            // bring the engine along if it sits next to this exe (zip download)
            if let Some(src) = cur.parent().map(|d| d.join(crate::engine::LIB_NAME)) {
                if src.is_file() && !dir.join(crate::engine::LIB_NAME).is_file() {
                    let _ = std::fs::copy(&src, dir.join(crate::engine::LIB_NAME));
                }
            }
        }
        register(&installed_exe())?;
        let lnk = start_menu_link();
        let script = format!(
            "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath='{}';$s.WorkingDirectory='{}';$s.Description='Pictures, videos and music';$s.Save()",
            q(&lnk.display().to_string()),
            q(&installed_exe().display().to_string()),
            q(&dir.display().to_string())
        );
        powershell(&script)?;
        notify();
        Ok(())
    }

    fn q(s: &str) -> String {
        s.replace('\'', "''")
    }

    fn start_menu_link() -> PathBuf {
        let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default();
        base.join(r"Microsoft\Windows\Start Menu\Programs\Floppa Media.lnk")
    }

    fn register(exe: &std::path::Path) -> Result<(), String> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let exe_s = exe.display().to_string();
        let cmd = format!("\"{exe_s}\" \"%1\"");
        let icon = format!("\"{exe_s}\",0");
        let err = |e: std::io::Error| format!("Registry: {e}");

        let groups: [(&str, &str, Vec<&str>); 3] = [
            ("FloppaMedia.Image", "Picture", IMAGE_EXT.iter().chain(ENGINE_IMAGE_EXT.iter()).copied().collect()),
            ("FloppaMedia.Video", "Video", VIDEO_EXT.to_vec()),
            ("FloppaMedia.Audio", "Music", AUDIO_EXT.to_vec()),
        ];
        let (app, _) = hkcu.create_subkey(r"Software\Classes\Applications\FloppaMedia.exe").map_err(err)?;
        app.set_value("FriendlyAppName", &"Floppa Media").map_err(err)?;
        let (aopen, _) = app.create_subkey(r"shell\open\command").map_err(err)?;
        aopen.set_value("", &cmd).map_err(err)?;
        let (types, _) = app.create_subkey("SupportedTypes").map_err(err)?;
        let (caps, _) = hkcu.create_subkey(r"Software\FloppaMedia\Capabilities").map_err(err)?;
        caps.set_value("ApplicationName", &"Floppa Media").map_err(err)?;
        caps.set_value("ApplicationDescription", &"Fast pictures, videos and music. No AI, no account, no bloat.").map_err(err)?;
        let (fa, _) = caps.create_subkey("FileAssociations").map_err(err)?;
        for (progid, label, exts) in &groups {
            let (prog, _) = hkcu.create_subkey(format!(r"Software\Classes\{progid}")).map_err(err)?;
            prog.set_value("", &format!("{label} (Floppa Media)")).map_err(err)?;
            let (di, _) = prog.create_subkey("DefaultIcon").map_err(err)?;
            di.set_value("", &icon).map_err(err)?;
            let (open, _) = prog.create_subkey(r"shell\open\command").map_err(err)?;
            open.set_value("", &cmd).map_err(err)?;
            for ext in exts {
                let dot = format!(".{ext}");
                types.set_value(&dot, &"").map_err(err)?;
                fa.set_value(&dot, progid).map_err(err)?;
                let (owp, _) = hkcu.create_subkey(format!(r"Software\Classes\{dot}\OpenWithProgids")).map_err(err)?;
                owp.set_value(*progid, &"").map_err(err)?;
            }
        }
        for perceived in ["image", "video", "audio"] {
            let (k, _) = hkcu.create_subkey(format!(r"Software\Classes\SystemFileAssociations\{perceived}\shell\FloppaMedia")).map_err(err)?;
            k.set_value("", &"Open with Floppa Media").map_err(err)?;
            k.set_value("Icon", &icon).map_err(err)?;
            let (c, _) = k.create_subkey("command").map_err(err)?;
            c.set_value("", &cmd).map_err(err)?;
        }
        let (reg, _) = hkcu.create_subkey(r"Software\RegisteredApplications").map_err(err)?;
        reg.set_value("Floppa Media", &r"Software\FloppaMedia\Capabilities").map_err(err)?;

        let (un, _) = hkcu.create_subkey(UNINSTALL).map_err(err)?;
        un.set_value("DisplayName", &"Floppa Media").map_err(err)?;
        un.set_value("DisplayVersion", &crate::VERSION).map_err(err)?;
        un.set_value("Publisher", &"KianFloppa").map_err(err)?;
        un.set_value("DisplayIcon", &icon).map_err(err)?;
        un.set_value("InstallLocation", &install_dir().display().to_string()).map_err(err)?;
        un.set_value("UninstallString", &format!("\"{exe_s}\" --uninstall")).map_err(err)?;
        un.set_value("URLInfoAbout", &"https://floppamedia.pages.dev").map_err(err)?;
        un.set_value("NoModify", &1u32).map_err(err)?;
        un.set_value("NoRepair", &1u32).map_err(err)?;
        Ok(())
    }

    fn unregister() {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        for k in ["FloppaMedia.Image", "FloppaMedia.Video", "FloppaMedia.Audio", r"Applications\FloppaMedia.exe"] {
            let _ = hkcu.delete_subkey_all(format!(r"Software\Classes\{k}"));
        }
        for perceived in ["image", "video", "audio"] {
            let _ = hkcu.delete_subkey_all(format!(r"Software\Classes\SystemFileAssociations\{perceived}\shell\FloppaMedia"));
        }
        let _ = hkcu.delete_subkey_all(r"Software\FloppaMedia");
        if let Ok(k) = hkcu.open_subkey_with_flags(r"Software\RegisteredApplications", KEY_SET_VALUE) {
            let _ = k.delete_value("Floppa Media");
        }
        for ext in IMAGE_EXT.iter().chain(ENGINE_IMAGE_EXT).chain(VIDEO_EXT).chain(AUDIO_EXT) {
            if let Ok(k) = hkcu.open_subkey_with_flags(format!(r"Software\Classes\.{ext}\OpenWithProgids"), KEY_SET_VALUE) {
                for p in ["FloppaMedia.Image", "FloppaMedia.Video", "FloppaMedia.Audio"] {
                    let _ = k.delete_value(p);
                }
            }
        }
        let _ = hkcu.delete_subkey_all(UNINSTALL);
        notify();
    }

    fn notify() {
        unsafe {
            use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
            SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, std::ptr::null(), std::ptr::null());
        }
    }

    pub fn uninstall() -> Result<(), String> {
        unregister();
        let _ = std::fs::remove_file(start_menu_link());
        let dir = install_dir();
        if dir.exists() {
            let _ = Command::new("cmd.exe")
                .args(["/C", &format!("ping 127.0.0.1 -n 3 > nul & rmdir /S /Q \"{}\"", dir.display())])
                .creation_flags(NO_WINDOW)
                .spawn();
        }
        Ok(())
    }

    pub fn set_wallpaper(p: &std::path::Path) -> Result<(), String> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_SETDESKWALLPAPER};
        let w: Vec<u16> = p.display().to_string().encode_utf16().chain(std::iter::once(0)).collect();
        let ok = unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, w.as_ptr() as *mut _, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) };
        if ok != 0 { Ok(()) } else { Err("Windows didn't accept this picture as wallpaper.".into()) }
    }
}

#[cfg(not(windows))]
mod linux {
    use super::*;
    use std::path::PathBuf;
    use std::process::Command;

    fn home() -> PathBuf {
        std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"))
    }
    fn data_home() -> PathBuf {
        std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| home().join(".local/share"))
    }
    /// Installed by the system's package manager (FloppaOS ships it this way): it brings the menu entry
    /// and the updates, so the app must not install or update a second copy of itself.
    pub fn packaged() -> bool {
        std::env::current_exe().map(|e| e.starts_with("/usr")).unwrap_or(false)
    }
    pub fn installed_exe() -> PathBuf {
        if packaged() {
            return PathBuf::from("/usr/bin/floppa-media");
        }
        home().join(".local/bin/floppa-media")
    }
    fn desktop_file() -> PathBuf {
        data_home().join("applications/floppa-media.desktop")
    }
    fn icon_file() -> PathBuf {
        data_home().join("icons/hicolor/256x256/apps/floppa-media.png")
    }

    pub const MIME: &[&str] = &[
        "image/png", "image/jpeg", "image/gif", "image/webp", "image/bmp", "image/x-icon", "image/tiff", "image/x-tga", "image/avif", "image/heic", "image/jxl",
        "video/mp4", "video/x-matroska", "video/webm", "video/x-msvideo", "video/quicktime", "video/x-ms-wmv", "video/mpeg", "video/mp2t", "video/3gpp", "video/ogg", "video/x-flv",
        "audio/mpeg", "audio/flac", "audio/x-wav", "audio/ogg", "audio/opus", "audio/mp4", "audio/aac", "audio/x-ms-wma", "audio/x-aiff", "audio/x-matroska",
    ];

    pub fn status() -> Status {
        let cur = std::env::current_exe().ok().and_then(|p| std::fs::canonicalize(p).ok());
        let inst = std::fs::canonicalize(installed_exe()).ok();
        Status { installed: packaged() || (installed_exe().is_file() && desktop_file().is_file()), running_installed: cur.is_some() && cur == inst, apps: Some(vec![]) }
    }

    pub fn install() -> Result<(), String> {
        let cur = std::env::current_exe().map_err(|e| e.to_string())?;
        std::fs::create_dir_all(installed_exe().parent().unwrap()).map_err(|e| e.to_string())?;
        if std::fs::canonicalize(&cur).ok() != std::fs::canonicalize(installed_exe()).ok() {
            let tmp = installed_exe().with_extension("new");
            std::fs::copy(&cur, &tmp).map_err(|e| e.to_string())?;
            std::fs::rename(&tmp, installed_exe()).map_err(|e| e.to_string())?;
        }
        std::fs::create_dir_all(icon_file().parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(icon_file(), crate::ICON_PNG).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(desktop_file().parent().unwrap()).map_err(|e| e.to_string())?;
        let desktop = format!(
            "[Desktop Entry]\nType=Application\nName=Floppa Media\nGenericName=Media Viewer\nComment=Pictures, videos and music. No AI, no account, no bloat.\nExec=\"{}\" %f\nIcon=floppa-media\nTerminal=false\nCategories=AudioVideo;Graphics;Viewer;Player;\nMimeType={};\nStartupWMClass=floppa-media\nKeywords=image;photo;video;music;player;viewer;\n",
            installed_exe().display(),
            MIME.join(";")
        );
        std::fs::write(desktop_file(), desktop).map_err(|e| e.to_string())?;
        let _ = Command::new("update-desktop-database").arg(desktop_file().parent().unwrap()).status();
        Ok(())
    }

    pub fn set_default() -> Result<(), String> {
        if !packaged() && !desktop_file().is_file() {
            install()?;
        }
        let mut args = vec!["default", "floppa-media.desktop"];
        args.extend_from_slice(MIME);
        let ok = Command::new("xdg-mime").args(&args).status().map(|s| s.success()).unwrap_or(false);
        if ok { Ok(()) } else { Err("xdg-mime is not available on this system.".into()) }
    }

    pub fn uninstall() -> Result<(), String> {
        let _ = std::fs::remove_file(desktop_file());
        let _ = std::fs::remove_file(icon_file());
        let _ = std::fs::remove_file(installed_exe());
        Ok(())
    }

    pub fn set_wallpaper(p: &std::path::Path) -> Result<(), String> {
        let uri = format!("file://{}", p.display());
        let mut ok = false;
        for key in ["picture-uri", "picture-uri-dark"] {
            ok |= Command::new("gsettings").args(["set", "org.gnome.desktop.background", key, &uri]).status().map(|s| s.success()).unwrap_or(false);
        }
        if ok { Ok(()) } else { Err("Setting the wallpaper works on GNOME-based desktops only for now.".into()) }
    }
}

pub fn open_url(url: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url]).creation_flags(0x0800_0000).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

pub fn show_in_folder(p: &std::path::Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer.exe").arg(format!("/select,{}", p.display())).spawn();
    }
    #[cfg(not(windows))]
    {
        if let Some(d) = p.parent() {
            let _ = std::process::Command::new("xdg-open").arg(d).spawn();
        }
    }
}
