# Floppa Media

A fast picture viewer, video player and music player for **Windows and Linux**, written in Rust.
**No AI, no account, no bloat.**

**Download:** https://floppamedia.pages.dev/download/

![Floppa Media icon](assets/icon256.png)

## Features

**Pictures**
- Decoded in Rust on background threads; the next and previous picture in the folder are decoded ahead, so flipping is instant.
- JPEG, PNG, GIF, WebP, BMP, ICO, TIFF, TGA, QOI, PNM, DDS built in (animated GIF / WebP / APNG too); AVIF, HEIC and JPEG XL through the engine.
- EXIF rotation applied; textures with mipmaps (big photos stay smooth when shown small); sharp "nearest" pixels when zoomed far in.
- Zoom at the cursor (wheel / pinch), drag to pan, double-click 100% / fit, rotate and mirror (view only), slideshow, copy picture,
  set as desktop background, move to Recycle Bin, info panel. Pictures above the GPU's texture limit are shrunk just enough.

**Gallery**
- `G` or "Open a folder" (Ctrl+Shift+O): every picture, video and song of the folder as a virtualized grid (`ScrollArea::show_rows`),
  filters All / Pictures / Videos / Music, sort by name or newest, tile size slider / Ctrl+wheel, arrows / Home / End / Enter.
- Thumbnails: pictures decoded on worker threads, videos and songs through a second, headless libmpv (`vo=image`, frame at 25%,
  embedded cover art for songs). 384 px JPEGs cached in `%LOCALAPPDATA%\FloppaMedia\thumbs` (Linux: `~/.cache/floppa-media/thumbs`),
  keyed by path + size + modified time; off-screen work is dropped while you scroll.

**Videos and music** (libmpv)
- Everything mpv plays: MP4, MKV, WebM, AVI, MOV, WMV, TS ... H.264, H.265, VP9, AV1 ...; MP3, FLAC, WAV, OGG, Opus, M4A, WMA, ALAC, AIFF, APE ...
- Hardware decoding (`hwdec=auto-safe`), frames rendered by mpv's OpenGL render API straight into an FBO and blitted into the window.
  The window only repaints when mpv has a new frame (plus 4 clock updates a second while playing).
- Subtitles (auto-loaded, track menu, load file; they move above the controls while those show), audio tracks, speed, frame stepping,
  screenshots, repeat, resume position of long videos (mpv watch-later), plays the next song / video in the folder.
- Music shows title, artist, album and the cover art embedded in the file (a `cover.jpg` lying in the folder is ignored on purpose:
  it's often the art of something else), placed above the controls.
- Falls back to silent output if no sound device works (instead of refusing to play).

**Everything else**
- One window: opening a file while it runs sends it to the open window.
- Light / dark / system theme, icons drawn with shapes (no icon font, no emoji).
- Self-update with SHA-256 check, using the system's `curl` (no TLS stack in the exe).

## The engine (libmpv)

The app loads libmpv at runtime with `libloading`, so it starts and shows pictures even without it.

- **Windows:** `libmpv-2.dll` next to the exe (zip download), else `%LOCALAPPDATA%\FloppaMedia\engine\`. If missing, the app downloads it
  once: the URL, size and SHA-256 come from `version.json` on the website (copied from `site/engine.json`), the file is a gzip of the DLL
  published as a GitHub release of this repo. The CI job **engine** (Actions > CI > Run workflow > tick "Publish a new Windows engine")
  takes the newest `mpv-dev-x86_64` build of [shinchiro/mpv-winbuild-cmake](https://github.com/shinchiro/mpv-winbuild-cmake), publishes
  `engine-<tag>` with `libmpv-2.dll.gz` and a THIRD-PARTY note, and commits `site/engine.json`. Then run `./release.sh` so
  `version.json` carries it.
- **Linux:** the system's libmpv (`libmpv.so.2`, `.so.1`): `libmpv2` / `libmpv1` (Debian, Ubuntu), `mpv-libs` (Fedora), `mpv` (Arch).

mpv is GPL-2.0-or-later (the shinchiro builds include GPL/LGPL FFmpeg and more); Floppa Media's own code is MIT. The engine stays a
separate file and its source is linked from every engine release.

## Make it your media app

In the app: **Settings > Make it your media app**.

| | Windows | Linux |
|---|---|---|
| Install | Copies exe (+ engine) to `%LOCALAPPDATA%\Programs\Floppa Media`, Start menu, Installed apps entry (uninstall runs `FloppaMedia.exe --uninstall`) | `~/.local/bin/floppa-media`, `.desktop` file, icon |
| Open with / right-click | ProgIDs `FloppaMedia.Image/Video/Audio`, `OpenWithProgids` for every extension, `SystemFileAssociations\{image,video,audio}\shell\FloppaMedia` (all HKCU) | MimeType list in the `.desktop` file |
| Default app | Opens Windows Settings > Default apps on the app's page (apps can't set defaults themselves) | `xdg-mime default floppa-media.desktop <types>` |
| Remove Windows apps | Photos, Media Player, Movies & TV: `Remove-AppxPackage` for the current user, after asking; "Reinstall it" opens the Store page | - |

## Where things are saved

| | Windows | Linux |
|---|---|---|
| Settings | `%APPDATA%\FloppaMedia\settings.json` | `~/.config/floppa-media/settings.json` |
| Video positions | `%APPDATA%\FloppaMedia\watch_later\` | `~/.config/floppa-media/watch_later/` |
| Screenshots | `Pictures\Floppa Media` | `~/Pictures/Floppa Media` |
| Engine (Windows) | `%LOCALAPPDATA%\FloppaMedia\engine\` | system library |

Troubleshooting: start with the environment variable `FLOPPA_MEDIA_LOG=C:\path\mpv.log` to get mpv's log.

## Privacy

No telemetry, no crash reports, no account. Network: the update check (`floppamedia.pages.dev/version.json`, once a day, can be
switched off) and on Windows the one-time engine download from GitHub.

## Building

```bash
cargo run -- some/picture.jpg   # Linux needs libmpv for video/music
cargo test
./release.sh "what changed"     # Windows + Linux release builds into site/, plus the website
```

`release.sh` needs `rustup target add x86_64-pc-windows-gnu`, `mingw-w64`, and `cargo-zigbuild` with `zig` (Linux build for glibc 2.31+).
GitHub Actions tests and builds on Windows (MSVC) and Linux for every push; a `v*` tag makes a GitHub release with the Linux binary and a
Windows zip that already contains the engine.

### Code map

| File | What's in it |
|---|---|
| `src/main.rs` | Command line, single-instance hand-off, window setup |
| `src/app.rs` | Window: picture viewer, player UI, info panel, settings, dialogs, updates, OpenGL video callback |
| `src/mpv.rs` | libmpv bindings (loaded at runtime), render API |
| `src/engine.rs` | Finding / downloading libmpv |
| `src/picture.rs` | Picture decoding, animations, EXIF rotation, background loader with neighbour cache |
| `src/media.rs` | Supported types, folder list with natural sort |
| `src/thumbs.rs` | Gallery thumbnails: workers, headless mpv thumbnailer, disk cache |
| `src/icons.rs` | Icons drawn with shapes |
| `src/system.rs` | Install, file associations, Windows app removal, wallpaper |
| `src/ipc.rs`, `src/update.rs`, `src/settings.rs`, `src/fonts.rs` | Single instance, self-update, settings, UI font |
| `tools/build_site.py` | Builds the website in `site/` (Cloudflare Pages project `floppamedia`, output folder `site`) |

## Support

Floppa Media is free. If it helps you, you can support me on [Patreon](https://www.patreon.com/c/kianfloppa).

## License

MIT, see [LICENSE](LICENSE). The engine (libmpv) is GPL-2.0-or-later. Not affiliated with Microsoft or the mpv project.
