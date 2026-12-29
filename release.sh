#!/usr/bin/env bash
# Builds Floppa Media for Windows and Linux, puts both with version.json into site/ (served by Cloudflare Pages
# at https://floppamedia.pages.dev, which the app's updater reads), then rebuilds the website.
# version.json also carries the Windows engine (libmpv) from site/engine.json, which the CI "engine" job writes.
# Usage: ./release.sh "what changed, in plain language"
# Needs: rustup target x86_64-pc-windows-gnu + mingw-w64, cargo-zigbuild + zig (Linux build for glibc 2.31+).
set -euo pipefail
cd "$(dirname "$0")"
# FROM=<folder>: takes both files from there (built by .github/workflows/build.yml) instead of building
if [ -z "${FROM:-}" ]; then
cargo test --quiet
cargo build --release --target x86_64-pc-windows-gnu
cargo zigbuild --release --target x86_64-unknown-linux-gnu.2.31
FROM=$(mktemp -d)
cp target/x86_64-pc-windows-gnu/release/FloppaMedia.exe "$FROM/"
cp target/x86_64-unknown-linux-gnu/release/FloppaMedia "$FROM/floppa-media-linux-x86_64"
fi
VER=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
mkdir -p site
cp "$FROM/FloppaMedia.exe" "$FROM/floppa-media-linux-x86_64" site/
WSHA=$(sha256sum site/FloppaMedia.exe | cut -d' ' -f1)
LSHA=$(sha256sum site/floppa-media-linux-x86_64 | cut -d' ' -f1)
NOTES=${1:-""}
DATE=$(TZ=Europe/Berlin date +%F)
python3 - "$VER" "$WSHA" "$LSHA" "$NOTES" "$DATE" <<'PY'
import json, sys, os
v, wsha, lsha, notes, date = sys.argv[1:6]
info = {"version": v, "notes": notes, "date": date,
        "windows": {"file": "FloppaMedia.exe", "sha256": wsha},
        "linux": {"file": "floppa-media-linux-x86_64", "sha256": lsha}}
if os.path.exists("site/engine.json"):
    e = json.load(open("site/engine.json"))
    info["engine"] = {k: e[k] for k in ("version", "url", "sha256", "size")}
json.dump(info, open("site/version.json", "w"), indent=2)
path = "site/changelog.json"
log = json.load(open(path)) if os.path.exists(path) else []
log = [x for x in log if x.get("version") != v]
log.insert(0, {"version": v, "date": date, "notes": notes})
json.dump(log, open(path, "w"), indent=1, ensure_ascii=False)
PY
python3 tools/build_site.py
python3 tools/seo_check.py site
python3 tools/csp_check.py --lint site
echo "released $VER  windows $WSHA  linux $LSHA"
