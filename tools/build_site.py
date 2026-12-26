#!/usr/bin/env python3
"""Builds the Floppa Media website (https://floppamedia.pages.dev) into site/.

Version: 1.0.0 (2026-12-18)

Same design system as floppaboost.pages.dev and floppanotepad.pages.dev (fonts, header, footer, security headers,
sitemap rules), with a terracotta accent taken from the app icon. Facts on the site come from the project itself:
  - version, date, SHA-256 and sizes from site/version.json and the files next to it
  - the patch notes from site/changelog.json (written by release.sh)
It also writes sitemap.xml (lastmod = the day a page really changed, kept in tools/site_lastmod.json), robots.txt,
llms.txt, security.txt, 404.html, the icons and the share picture assets/og.png. The only script is the shared footer.

Never moves /FloppaMedia.exe, /floppa-media-linux-x86_64, /version.json or /engine.json (the app's updater relies on them).
Usage: python3 tools/build_site.py   (release.sh runs it)
"""
import datetime
import hashlib
import html
import io
import json
import pathlib
import zoneinfo

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "site"
SRC = ROOT / "tools" / "site"
HOST = "https://floppamedia.pages.dev"
PATREON = "https://www.patreon.com/c/kianfloppa"
IMPRINT = "https://mein.online-impressum.de/kianfloppa/"
CONTACT = "https://floppaland.com/contact/"
DISCORD = "https://discord.gg/eMkAEEGpPB"
GITHUB = "https://github.com/KianFloppa/floppa-media"
BING = "9A0A752A0233CA00ADC194C65C154B3F"  # same Bing Webmaster code on every KianFloppa site
INDEXNOW_KEY = "4b9e2a7c1d6f8e3a5c0b9d2e7f1a6c84"
GOOGLE_FILE = "googlee3e2342532254b80.html"  # same Google Search Console verification file as the other KianFloppa sites
EXE = "FloppaMedia.exe"
LIN = "floppa-media-linux-x86_64"
TODAY = datetime.datetime.now(zoneinfo.ZoneInfo("Europe/Berlin")).date()
MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"]

e = html.escape


# Platform icons in the download buttons (2026-12-22, Kian's pick): Windows (Devicon, MIT), Tux (Simple Icons, CC0). Styled by svg.osi in site.css.
WIN_SVG = '<svg class="osi" viewBox="0 0 128 128" aria-hidden="true"><path d="M67.328 67.331h60.669V128H67.328zm-67.325 0h60.669V128H.003zM67.328 0h60.669v60.669H67.328zM.003 0h60.669v60.669H.003z"/></svg>'
TUX_SVG = '<svg class="osi" viewBox="0 0 24 24" aria-hidden="true"><path d="M12.504 0c-.155 0-.315.008-.48.021-4.226.333-3.105 4.807-3.17 6.298-.076 1.092-.3 1.953-1.05 3.02-.885 1.051-2.127 2.75-2.716 4.521-.278.832-.41 1.684-.287 2.489a.424.424 0 00-.11.135c-.26.268-.45.6-.663.839-.199.199-.485.267-.797.4-.313.136-.658.269-.864.68-.09.189-.136.394-.132.602 0 .199.027.4.055.536.058.399.116.728.04.97-.249.68-.28 1.145-.106 1.484.174.334.535.47.94.601.81.2 1.91.135 2.774.6.926.466 1.866.67 2.616.47.526-.116.97-.464 1.208-.946.587-.003 1.23-.269 2.26-.334.699-.058 1.574.267 2.577.2.025.134.063.198.114.333l.003.003c.391.778 1.113 1.132 1.884 1.071.771-.06 1.592-.536 2.257-1.306.631-.765 1.683-1.084 2.378-1.503.348-.199.629-.469.649-.853.023-.4-.2-.811-.714-1.376v-.097l-.003-.003c-.17-.2-.25-.535-.338-.926-.085-.401-.182-.786-.492-1.046h-.003c-.059-.054-.123-.067-.188-.135a.357.357 0 00-.19-.064c.431-1.278.264-2.55-.173-3.694-.533-1.41-1.465-2.638-2.175-3.483-.796-1.005-1.576-1.957-1.56-3.368.026-2.152.236-6.133-3.544-6.139zm.529 3.405h.013c.213 0 .396.062.584.198.19.135.33.332.438.533.105.259.158.459.166.724 0-.02.006-.04.006-.06v.105a.086.086 0 01-.004-.021l-.004-.024a1.807 1.807 0 01-.15.706.953.953 0 01-.213.335.71.71 0 00-.088-.042c-.104-.045-.198-.064-.284-.133a1.312 1.312 0 00-.22-.066c.05-.06.146-.133.183-.198.053-.128.082-.264.088-.402v-.02a1.21 1.21 0 00-.061-.4c-.045-.134-.101-.2-.183-.333-.084-.066-.167-.132-.267-.132h-.016c-.093 0-.176.03-.262.132a.8.8 0 00-.205.334 1.18 1.18 0 00-.09.4v.019c.002.089.008.179.02.267-.193-.067-.438-.135-.607-.202a1.635 1.635 0 01-.018-.2v-.02a1.772 1.772 0 01.15-.768c.082-.22.232-.406.43-.533a.985.985 0 01.594-.2zm-2.962.059h.036c.142 0 .27.048.399.135.146.129.264.288.344.465.09.199.14.4.153.667v.004c.007.134.006.2-.002.266v.08c-.03.007-.056.018-.083.024-.152.055-.274.135-.393.2.012-.09.013-.18.003-.267v-.015c-.012-.133-.04-.2-.082-.333a.613.613 0 00-.166-.267.248.248 0 00-.183-.064h-.021c-.071.006-.13.04-.186.132a.552.552 0 00-.12.27.944.944 0 00-.023.33v.015c.012.135.037.2.08.334.046.134.098.2.166.268.01.009.02.018.034.024-.07.057-.117.07-.176.136a.304.304 0 01-.131.068 2.62 2.62 0 01-.275-.402 1.772 1.772 0 01-.155-.667 1.759 1.759 0 01.08-.668 1.43 1.43 0 01.283-.535c.128-.133.26-.2.418-.2zm1.37 1.706c.332 0 .733.065 1.216.399.293.2.523.269 1.052.468h.003c.255.136.405.266.478.399v-.131a.571.571 0 01.016.47c-.123.31-.516.643-1.063.842v.002c-.268.135-.501.333-.775.465-.276.135-.588.292-1.012.267a1.139 1.139 0 01-.448-.067 3.566 3.566 0 01-.322-.198c-.195-.135-.363-.332-.612-.465v-.005h-.005c-.4-.246-.616-.512-.686-.71-.07-.268-.005-.47.193-.6.224-.135.38-.271.483-.336.104-.074.143-.102.176-.131h.002v-.003c.169-.202.436-.47.839-.601.139-.036.294-.065.466-.065zm2.8 2.142c.358 1.417 1.196 3.475 1.735 4.473.286.534.855 1.659 1.102 3.024.156-.005.33.018.513.064.646-1.671-.546-3.467-1.089-3.966-.22-.2-.232-.335-.123-.335.59.534 1.365 1.572 1.646 2.757.13.535.16 1.104.021 1.67.067.028.135.06.205.067 1.032.534 1.413.938 1.23 1.537v-.043c-.06-.003-.12 0-.18 0h-.016c.151-.467-.182-.825-1.065-1.224-.915-.4-1.646-.336-1.77.465-.008.043-.013.066-.018.135-.068.023-.139.053-.209.064-.43.268-.662.669-.793 1.187-.13.533-.17 1.156-.205 1.869v.003c-.02.334-.17.838-.319 1.35-1.5 1.072-3.58 1.538-5.348.334a2.645 2.645 0 00-.402-.533 1.45 1.45 0 00-.275-.333c.182 0 .338-.03.465-.067a.615.615 0 00.314-.334c.108-.267 0-.697-.345-1.163-.345-.467-.931-.995-1.788-1.521-.63-.4-.986-.87-1.15-1.396-.165-.534-.143-1.085-.015-1.645.245-1.07.873-2.11 1.274-2.763.107-.065.037.135-.408.974-.396.751-1.14 2.497-.122 3.854a8.123 8.123 0 01.647-2.876c.564-1.278 1.743-3.504 1.836-5.268.048.036.217.135.289.202.218.133.38.333.59.465.21.201.477.335.876.335.039.003.075.006.11.006.412 0 .73-.134.997-.268.29-.134.52-.334.74-.4h.005c.467-.135.835-.402 1.044-.7zm2.185 8.958c.037.6.343 1.245.882 1.377.588.134 1.434-.333 1.791-.765l.211-.01c.315-.007.577.01.847.268l.003.003c.208.199.305.53.391.876.085.4.154.78.409 1.066.486.527.645.906.636 1.14l.003-.007v.018l-.003-.012c-.015.262-.185.396-.498.595-.63.401-1.746.712-2.457 1.57-.618.737-1.37 1.14-2.036 1.191-.664.053-1.237-.2-1.574-.898l-.005-.003c-.21-.4-.12-1.025.056-1.69.176-.668.428-1.344.463-1.897.037-.714.076-1.335.195-1.814.12-.465.308-.797.641-.984l.045-.022zm-10.814.049h.01c.053 0 .105.005.157.014.376.055.706.333 1.023.752l.91 1.664.003.003c.243.533.754 1.064 1.189 1.637.434.598.77 1.131.729 1.57v.006c-.057.744-.48 1.148-1.125 1.294-.645.135-1.52.002-2.395-.464-.968-.536-2.118-.469-2.857-.602-.369-.066-.61-.2-.723-.4-.11-.2-.113-.602.123-1.23v-.004l.002-.003c.117-.334.03-.752-.027-1.118-.055-.401-.083-.71.043-.94.16-.334.396-.4.69-.533.294-.135.64-.202.915-.47h.002v-.002c.256-.268.445-.601.668-.838.19-.201.38-.336.663-.336zm7.159-9.074c-.435.201-.945.535-1.488.535-.542 0-.97-.267-1.28-.466-.154-.134-.28-.268-.373-.335-.164-.134-.144-.333-.074-.333.109.016.129.134.199.2.096.066.215.2.36.333.292.2.68.467 1.167.467.485 0 1.053-.267 1.398-.466.195-.135.445-.334.648-.467.156-.136.149-.267.279-.267.128.016.034.134-.147.332a8.097 8.097 0 01-.69.468zm-1.082-1.583V5.64c-.006-.02.013-.042.029-.05.074-.043.18-.027.26.004.063 0 .16.067.15.135-.006.049-.085.066-.135.066-.055 0-.092-.043-.141-.068-.052-.018-.146-.008-.163-.065zm-.551 0c-.02.058-.113.049-.166.066-.047.025-.086.068-.14.068-.05 0-.13-.02-.136-.068-.01-.066.088-.133.15-.133.08-.031.184-.047.259-.005.019.009.036.03.03.05v.02h.003z"/></svg>'

def nice_date(iso):
    y, m, d = (int(x) for x in iso.split("-"))
    return f"{d} {MONTHS[m - 1]} {y}"


VERSION = json.loads((OUT / "version.json").read_text(encoding="utf-8"))
LOG = json.loads((OUT / "changelog.json").read_text(encoding="utf-8"))
VER = VERSION["version"]
UPDATED = nice_date(VERSION.get("date") or LOG[0]["date"])


def mb(name):
    return f"{(OUT / name).stat().st_size / 1_000_000:.1f} MB"


SIZE = mb(EXE)
LSIZE = mb(LIN)


# copy the shared assets first: page templates below hash them for cache busting
(OUT / "assets").mkdir(parents=True, exist_ok=True)
for _f in ("site.css", "kf-footer.css", "kf-footer.js"):
    (OUT / "assets" / _f).write_text((SRC / _f).read_text(encoding="utf-8"), encoding="utf-8")


def asset_v(name):
    return hashlib.sha256((OUT / "assets" / name).read_bytes()).hexdigest()[:10]


# ---------------------------------------------------------------- page frame

NAV = [("/features/", "Features"), ("/replace-windows-photos/", "Replace Windows Photos"), ("/patch-notes/", "Patch notes")]


def header(path):
    links = "".join(f'<a href="{h}"{" aria-current=\"page\"" if path == h else ""}>{t}</a>' for h, t in NAV)
    dl_cur = ' aria-current="page"' if path == "/download/" else ""
    return f"""<header class="top"><div class="wrap">
<a class="brand" href="/"><img src="/icon.png" alt="" width="32" height="32"><span>FLOPPA MEDIA</span></a>
<nav aria-label="Main">{links}</nav>
<a class="top-dl" href="/download/"{dl_cur}>Download</a>
</div></header>"""


FOOTER = f"""<footer class="foot"><div class="wrap">
<div id="kf-footer" data-by="Made by" data-links="Legal imprint|{IMPRINT};Privacy|/privacy/;Terms|/legal/;Source code|{GITHUB}" data-note="Only official download: floppamedia.pages.dev. Not affiliated with Microsoft. Windows is a trademark of Microsoft Corporation."></div>
</div></footer>
<script src="/assets/kf-footer.js?v={asset_v('kf-footer.js')}" defer></script>
<script src="/now/count.js" defer></script>"""


def breadcrumbs(path, name):
    return {"@context": "https://schema.org", "@type": "BreadcrumbList", "itemListElement": [
        {"@type": "ListItem", "position": 1, "name": "Floppa Media", "item": HOST + "/"},
        {"@type": "ListItem", "position": 2, "name": name, "item": HOST + path}]}


PAGES = {}


def page(path, title, desc, main, crumb=None, ld=None, noindex=False, extra_head=""):
    assert len(title) <= 70, title
    assert 50 <= len(desc) <= 160, (path, len(desc))
    canonical = HOST + path
    lds = list(ld or [])
    if crumb:
        lds.append(breadcrumbs(path, crumb))
    ld_html = "".join(f'<script type="application/ld+json">{json.dumps(x, ensure_ascii=False)}</script>\n' for x in lds)
    robots = '<meta name="robots" content="noindex">\n' if noindex else ""
    PAGES[path] = f"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{e(title)}</title>
<meta name="description" content="{e(desc)}">
{robots}<link rel="canonical" href="{canonical}">
<meta property="og:type" content="website">
<meta property="og:site_name" content="Floppa Media">
<meta property="og:title" content="{e(title)}">
<meta property="og:description" content="{e(desc)}">
<meta property="og:url" content="{canonical}">
<meta property="og:image" content="{HOST}/assets/og.png">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta property="og:image:alt" content="Floppa Media: fast pictures, videos and music without AI or bloat">
<meta name="twitter:card" content="summary_large_image">
<meta name="theme-color" content="#1a1d21">
<link rel="icon" type="image/png" href="/favicon.png">
<link rel="preload" href="/fonts/chakra-petch-latin-700-normal.woff2" as="font" type="font/woff2" crossorigin>
<link rel="preload" href="/fonts/atkinson-hyperlegible-latin-400-normal.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="/assets/site.css?v={asset_v('site.css')}">
<link rel="stylesheet" href="/assets/kf-footer.css?v={asset_v('kf-footer.css')}">
{extra_head}{ld_html}</head>
<body>
<a class="skip" href="#main">Skip to content</a>
{header(path)}
<main id="main">
{main}
</main>
{FOOTER}
</body>
</html>
"""


# ---------------------------------------------------------------- pages

ENGINE = json.loads((OUT / "engine.json").read_text(encoding="utf-8")) if (OUT / "engine.json").exists() else None
ENGINE_MB = f"{ENGINE['size'] / 1_000_000:.0f} MB" if ENGINE else "about 30 MB"
ZIP_URL = f"{GITHUB}/releases/latest/download/FloppaMedia-windows-x64.zip"

AUTHOR = {"@type": "Person", "name": "KianFloppa", "url": "https://kianfloppa.pages.dev/"}
SHORT = "Free, fast picture viewer, video player and music player for Windows and Linux, written in Rust. Plays almost everything. No AI, no account, no bloat."
APP_LD = {
    "@context": "https://schema.org", "@type": "SoftwareApplication", "name": "Floppa Media",
    "description": SHORT, "applicationCategory": "MultimediaApplication", "applicationSubCategory": "Media player and image viewer",
    "operatingSystem": "Windows 10, Windows 11, Linux",
    "softwareVersion": VER, "datePublished": "2026-12-18", "dateModified": VERSION.get("date", ""),
    "downloadUrl": HOST + "/download/", "fileSize": SIZE, "isAccessibleForFree": True,
    "license": "https://opensource.org/license/mit", "sameAs": [GITHUB],
    "offers": {"@type": "Offer", "price": "0", "priceCurrency": "EUR"}, "author": AUTHOR,
    "url": HOST + "/", "image": HOST + "/assets/og.png",
}
SITE_LD = {"@context": "https://schema.org", "@type": "WebSite", "name": "Floppa Media", "url": HOST + "/", "author": AUTHOR}
GH_SVG = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.013 8.013 0 0016 8c0-4.42-3.58-8-8-8z"/></svg>'


def preview():
    return """<div class="fm" aria-label="Preview of Floppa Media playing a video">
<div class="fm-top"><span>holiday-2026.mp4</span><small>3 / 41</small><span><i></i><i></i><i></i></span></div>
<div class="fm-stage"><div class="fm-pic"></div>
<div class="fm-sub">Look, the cat found the sunset again</div>
<div class="fm-ctl"><div class="fm-bar"><b></b></div>
<div class="fm-row"><span class="fm-play"></span><span>1:43 / 4:31</span><span>Volume <i class="fm-vol"></i></span></div></div>
</div></div>"""


def home():
    main = f"""<div class="wrap hero">
<div class="hero-text">
<h1>Your pictures, videos and music. Nothing&nbsp;else.</h1>
<p class="lede">Floppa Media is a free viewer and player for Windows and Linux, written in Rust. Photos open instantly, videos and music play with mpv, the engine behind some of the best players around, and it can take over from the Windows Photos and Media Player apps. No AI, no account, no ads.</p>
<div class="hero-cta"><a class="btn-dl" href="/download/">Download for free</a> <a class="btn-src" href="{GITHUB}" rel="noopener">{GH_SVG}Source code</a></div>
<div class="open"><span>Open source, MIT license</span><span>No AI, no account</span><span>Windows and Linux</span></div>
<p class="meta">Version {VER}, updated {UPDATED}. {SIZE} for Windows; the video engine comes once with the first start.</p>
</div>
{preview()}
</div>
<div class="wrap"><div class="facts">
<a class="fact" href="/features/#pictures"><b>Pictures, instantly</b><span>JPEG, PNG, GIF, WebP, AVIF, HEIC and more. The next and previous picture are ready before you click.</span></a>
<a class="fact" href="/features/#video"><b>Plays almost everything</b><span>MP4, MKV, WebM, AVI, MOV and many more, decoded by your graphics card when it can. Subtitles included.</span></a>
<a class="fact" href="/features/#music"><b>Music too</b><span>MP3, FLAC, WAV, OGG, Opus, M4A and more, with cover art, and the next song in the folder plays by itself.</span></a>
<a class="fact" href="/features/#noai"><b>No AI, no account</b><span>No generative tools, no sign-in, no ads, no tracking, no cloud. Just your files.</span></a>
<a class="fact" href="/replace-windows-photos/"><b>Takes over from Windows</b><span>Open with, default apps and right-click menu in one click, and Photos or Media Player can go.</span></a>
<a class="fact" href="/features/#keys"><b>Made for the keyboard</b><span>Arrows to flip and seek, wheel to zoom or change volume, F for full screen, Del for the Recycle Bin.</span></a>
</div></div>
<div class="wrap narrow prose">
<h2>Floppa Media and the Windows apps</h2>
<p>Windows splits this job across Photos and Media Player, and Photos keeps getting AI editing tools. Floppa Media does the viewing and playing in one small app and leaves the rest out.</p>
{compare_table()}
<p class="small">The AI tools in Photos are made for editing, and some need a Copilot+ PC. If you want them, keep Photos: Floppa Media only removes the Windows apps when you click the button for it.</p>
</div>
<div class="wrap"><div class="more"><h2>More free tools</h2><div class="more-list"><a href="https://floppanotepad.pages.dev/"><img src="/assets/more-floppa-notepad.png" alt="" width="40" height="40" loading="lazy"><span><b>Floppad</b>A fast notepad without AI or bloat. Replaces Windows Notepad.</span></a><a href="https://floppashot.pages.dev/"><img src="/assets/more-floppa-shot.png" alt="" width="40" height="40" loading="lazy"><span><b>Floppa Shot</b>Print Screen, mark it up, copy the text. Replaces the Snipping Tool.</span></a></div></div></div>
<div class="wrap"><div class="support">
<p><b>Free, no ads, no account.</b> Made by KianFloppa. Support on Patreon means more time for Floppa Media and my other game projects and content.</p>
<a class="btn-line" href="{PATREON}" rel="noopener">Support on Patreon</a>
</div></div>"""
    page("/", "Floppa Media: picture viewer and media player without AI", SHORT, main, ld=[SITE_LD, APP_LD],
         extra_head=f'<meta name="msvalidate.01" content="{BING}">\n')


def compare_table():
    rows = [
        ("Pictures, videos and music in one app", "Yes", "Split into Photos and Media Player"),
        ("AI editing tools (generative erase, background removal and more)", "No, never", "Yes, in Photos"),
        ("Plays MKV, WebM, AVI, FLAC and Opus without extensions", "Yes", "Depends on installed codecs"),
        ("Runs on Linux", "Yes", "No"),
        ("Open source", "Yes (MIT, engine GPL)", "No"),
    ]
    body = "".join(f'<tr><td>{e(a)}</td><td class="yes">{e(b)}</td><td class="no">{e(c)}</td></tr>' for a, b, c in rows)
    return f'<table class="cmp"><thead><tr><th></th><th>Floppa Media</th><th>Windows Photos and Media Player</th></tr></thead><tbody>{body}</tbody></table>'


SMARTSCREEN = f"""<div class="warn">
<h2>Windows will probably warn you once</h2>
<p>Floppa Media is new and isn't code-signed yet, because a signing certificate costs money every year. So your browser and Windows SmartScreen may say they don't know it. It's a false alarm, and all of the code is <a href="{GITHUB}" rel="noopener">public on GitHub</a>.</p>
<ol class="steps">
<li>Your browser says the file isn't commonly downloaded: choose <b>Keep</b>.</li>
<li>Windows says <b>Windows protected your PC</b>: click <b>More info</b>, then <b>Run anyway</b>.</li>
</ol>
</div>"""


def download():
    eng = ""
    if ENGINE:
        eng = f"""<details id="engine"><summary>About the video and music engine</summary>
<p>Videos and music play with <a href="https://mpv.io" rel="noopener">mpv</a>'s library. On Windows, Floppa Media downloads it once on first start ({ENGINE_MB}, version {e(ENGINE['version'])}) from <a href="{GITHUB}/releases" rel="noopener">this project's GitHub releases</a> and checks it against this SHA-256 before using it:</p>
<p><code class="hash">{ENGINE['sha256']}</code></p>
<p>Pictures in the common formats work without it. The zip download has the engine already inside, for PCs without internet.</p>
</details>"""
    main = f"""<div class="wrap narrow">
<h1>Download Floppa Media</h1>
<p class="lede">Free, version {VER}, updated {UPDATED}. It updates itself when a new version comes out (you can switch that off).</p>
<div class="os">
<div class="dl-card"><h2>Windows</h2>
<a class="btn-dl" href="/{EXE}" download>{WIN_SVG}Download for Windows</a>
<p class="meta">{EXE}, {SIZE}. Windows 10 and 11, 64-bit. Fetches the video engine ({ENGINE_MB}) once on first start. Or the <a href="{ZIP_URL}" rel="noopener">zip with everything inside</a>.</p></div>
<div class="dl-card"><h2>Linux</h2>
<a class="btn-dl" href="/{LIN}" download>{TUX_SVG}Download for Linux</a>
<p class="meta">{LIN}, {LSIZE}. 64-bit, X11 and Wayland, glibc 2.31 or newer. Videos and music use your system's mpv library (package libmpv2, libmpv1, mpv-libs or mpv).</p></div>
</div>
{SMARTSCREEN}
<h2 class="sub">Get started on Windows</h2>
<ol class="steps">
<li>Start {EXE}. It works right away, from any folder. The first start fetches the video engine in the background.</li>
<li>Open <b>Settings</b> (the gear at the top right) and click <b>Install</b> under <b>Make it your media app</b>. That puts it in your Start menu, in "Open with" and in the right-click menu.</li>
<li>Want it to open your files? The same page has the buttons for that. See <a href="/replace-windows-photos/">Replace Windows Photos</a>.</li>
</ol>
<h2 class="sub">Get started on Linux</h2>
<ol class="steps">
<li>Install your system's mpv library, for example <code>sudo apt install libmpv2</code> on Ubuntu and Debian (<code>libmpv1</code> on older versions), <code>sudo dnf install mpv-libs</code> on Fedora or <code>sudo pacman -S mpv</code> on Arch.</li>
<li>Make the file runnable: <code>chmod +x {LIN}</code>, then start it: <code>./{LIN}</code>.</li>
<li>In <b>Settings</b>, <b>Install</b> adds it to your app menu and <b>Make default</b> opens your media with it.</li>
</ol>
<h2 class="sub">Stuck? Pick what you see</h2>
<details><summary>Your browser blocked the download</summary>
<p><b>Chrome</b>: press Ctrl+J to open your downloads, open the menu next to {EXE}, choose <b>Keep</b> (it may say <b>Download suspicious file</b>) and confirm.</p>
<p><b>Edge</b>: open the downloads (Ctrl+J), open the menu next to the file, choose <b>Keep</b>, then <b>Show more</b> and <b>Keep anyway</b>.</p>
<p><b>Firefox</b>: open the downloads list at the top right, right-click the file and choose <b>Allow Download</b>.</p>
<p>Only keep the file if you downloaded it from floppamedia.pages.dev.</p>
</details>
<details><summary>Windows blocked it</summary>
<p><b>Windows protected your PC</b> (SmartScreen): click <b>More info</b>, then <b>Run anyway</b>. It shows because the app is new and not signed yet.</p>
<p><b>Smart App Control</b> blocked it: the app can't start while Smart App Control is on. Please don't switch Smart App Control off just for this: Windows can't switch it back on later without a reset.</p>
</details>
<details><summary>Videos say the engine is missing</summary>
<p>The engine download needs internet once. If your PC is offline or a firewall blocks GitHub, use the <a href="{ZIP_URL}" rel="noopener">zip with everything inside</a>: unpack it and start FloppaMedia.exe from that folder.</p>
</details>
{eng}
<details id="check"><summary>Check that you got the real file</summary>
<p>Windows: open a command window in your Downloads folder and run <code>certutil -hashfile {EXE} SHA256</code>. Linux: <code>sha256sum {LIN}</code>. The result must be exactly this (version {VER}):</p>
<p>Windows: <code class="hash">{VERSION["windows"]["sha256"]}</code></p>
<p>Linux: <code class="hash">{VERSION["linux"]["sha256"]}</code></p>
</details>
<p class="small">Everything the app can do is on the <a href="/features/">features page</a>. Every version is in the <a href="/patch-notes/">patch notes</a>.</p>
<p class="small">Floppa Media is free. If it helps you, you can <a href="{PATREON}" rel="noopener">support it on Patreon</a>.</p>
</div>"""
    page("/download/", "Download – Floppa Media",
         f"Download Floppa Media {VER} for Windows or Linux for free, and what to click when your browser or SmartScreen warns you about the new app.",
         main, crumb="Download")


def features():
    main = """<div class="wrap narrow prose">
<h1>Features</h1>
<p class="lede">Everything you need to look at pictures, watch videos and listen to music, and nothing that gets in the way.</p>
<h2 id="pictures">Pictures</h2>
<ul class="ticks">
<li><b>Instant</b><span>Pictures are decoded in Rust on background threads, and the next and previous ones in the folder are prepared ahead, so flipping through a folder doesn't wait.</span></li>
<li><b>Formats</b><span>JPEG, PNG, GIF, WebP, BMP, ICO, TIFF, TGA, QOI, PNM and DDS built in, animated GIF, WebP and APNG included. AVIF, HEIC and JPEG XL through the video engine. Photos from phones and cameras are turned the right way up.</span></li>
<li><b>Zoom and move</b><span>Mouse wheel zooms where your pointer is, drag to move, double-click for 100% and back, 0 to fit. Sharp pixels when you zoom far into pixel art.</span></li>
<li><b>Turn and mirror</b><span>R, Shift+R and H, just for viewing: your file isn't changed.</span></li>
<li><b>Slideshow</b><span>F5, with your own interval.</span></li>
<li><b>Handy</b><span>Copy the picture (Ctrl+C), set it as desktop background, show it in its folder, move it to the Recycle Bin with Del.</span></li>
<li><b>Huge pictures</b><span>Bigger than your graphics card can show? They're shrunk just enough to fit, instead of failing.</span></li>
</ul>
<h2 id="gallery">Gallery</h2>
<ul class="ticks">
<li><b>The whole folder at a glance</b><span>Press G or open a folder to see every picture, video and song in it as a grid of thumbnails, with All, Pictures, Videos and Music filters.</span></li>
<li><b>Fast with thousands of files</b><span>Only the tiles you can see are drawn, thumbnails are made in the background and kept on your PC, so a folder opens quickly the second time.</span></li>
<li><b>Your way</b><span>Sort by name or newest first, make the tiles bigger or smaller (Ctrl + mouse wheel), move with the arrow keys and open with Enter.</span></li>
</ul>
<h2 id="video">Videos</h2>
<ul class="ticks">
<li><b>The mpv engine</b><span>Videos play with libmpv, the library of the mpv player: MP4, MKV, WebM, AVI, MOV, WMV, FLV, MPEG, TS and more, in H.264, H.265, VP9, AV1 and most other formats, no codec packs needed.</span></li>
<li><b>Graphics card decoding</b><span>When your graphics card can decode a video, it does: smoother playback, less power. Frames go straight from the engine into the window through OpenGL, without a detour through the processor.</span></li>
<li><b>Subtitles</b><span>Built-in and matching .srt or .ass files next to the video load by themselves; pick tracks or load a file from the menu. Subtitles move up when the controls show.</span></li>
<li><b>Continue where you stopped</b><span>Long videos remember their position.</span></li>
<li><b>Controls</b><span>Space to pause, Left and Right for 5 seconds, J and L for 10, comma and period for single frames, [ and ] for speed, S for a screenshot, wheel for volume, double-click for full screen. The controls hide while you watch.</span></li>
</ul>
<h2 id="music">Music</h2>
<ul class="ticks">
<li><b>Formats</b><span>MP3, FLAC, WAV, OGG, Opus, M4A and AAC, WMA, ALAC, AIFF, APE, WavPack and more.</span></li>
<li><b>Title, artist, cover</b><span>Shown from the file's tags, with the embedded cover art when there is one.</span></li>
<li><b>Plays on</b><span>When a song ends, the next one in the folder starts. Repeat with one click.</span></li>
</ul>
<h2 id="noai">No AI, no account, no bloat</h2>
<p>No generative tools, no sign-in, no cloud library, no ads, no tracking. The only time it goes online is a small daily update check, which you can switch off, and on Windows the one-time download of the video engine.</p>
<h2 id="keys">Keyboard</h2>
<ul class="ticks">
<li><b>Left / Right</b><span>Previous / next picture; in videos 5 seconds back or forward.</span></li>
<li><b>Page Up / Page Down</b><span>Previous / next file, pictures or videos.</span></li>
<li><b>G</b><span>Gallery of the whole folder, and back. Ctrl+Shift+O opens a folder.</span></li>
<li><b>F or F11, Esc</b><span>Full screen and back.</span></li>
<li><b>I</b><span>Info: size, dimensions, codecs, whether the graphics card decodes.</span></li>
<li><b>Del</b><span>Move to the Recycle Bin (it asks first, unless you switch that off).</span></li>
</ul>
<h2>Good to know</h2>
<ul class="ticks">
<li><b>Light and dark</b><span>Dark by default, or follow your system.</span></li>
<li><b>One window</b><span>Opening another file while the app runs shows it in the open window.</span></li>
<li><b>Settings</b><span>Saved in <code>%APPDATA%\\FloppaMedia</code> on Windows and <code>~/.config/floppa-media</code> on Linux.</span></li>
<li><b>Not in yet</b><span>Editing, a photo library, playlists you build yourself, and printing.</span></li>
</ul>
</div>"""
    page("/features/", "Features – Floppa Media",
         "Instant pictures, a gallery of the whole folder, videos with subtitles and graphics card decoding, music with cover art. No AI, no account, no bloat.",
         main, crumb="Features")


def replace_page():
    main = f"""<div class="wrap narrow prose">
<h1>Replace Windows Photos and Media Player</h1>
<p class="lede">Floppa Media can open all your pictures, videos and music instead of Windows' own apps, in small steps you can each undo. You find them in the app under <b>Settings &gt; Make it your media app</b>.</p>
<h2>1. Install</h2>
<p>Copies the app (and the engine) to <code>%LOCALAPPDATA%\\Programs\\Floppa Media</code>, adds it to the Start menu, to "Open with", to <b>Open with Floppa Media</b> in the right-click menu of pictures, videos and music, and to <b>Installed apps</b> in Windows Settings so it can be uninstalled like any other app. No admin rights needed.</p>
<h2>2. Make it the default</h2>
<p>Windows doesn't let apps make themselves the default. The button opens the right page of Windows Settings; pick Floppa Media for the file types you want, like .jpg, .png, .mp4, .mkv and .mp3.</p>
<h2>3. Remove Windows' own apps (optional)</h2>
<p>Photos, Media Player and Movies &amp; TV are normal apps that can be uninstalled for your user. Floppa Media shows which ones you have and removes each one with a click, after asking. Each gets a <b>Reinstall it</b> button that opens its official page in the Microsoft Store, in case you want it back. Keep Photos if you use its editing tools: Floppa Media is for viewing and playing.</p>
<h2>How much does it change?</h2>
<p>Honestly: your PC won't get faster in games, because none of these apps run while you play. What changes is that your files open in one fast app without AI tools, account prompts or a cloud library in the way. Removing the Windows apps saves a little disk space and their background updates.</p>
<h2>Undo everything</h2>
<ul class="ticks">
<li><b>Steps 1 and 2</b><span>Windows Settings &gt; Apps &gt; Installed apps &gt; Floppa Media &gt; Uninstall. Windows then goes back to its own apps for your files.</span></li>
<li><b>Step 3</b><span>The Reinstall buttons in the app, or search for the app in the Microsoft Store.</span></li>
</ul>
<h2>On Linux</h2>
<p><b>Install</b> copies the app to <code>~/.local/bin</code> with an app menu entry and icon. <b>Make default</b> sets it as the app for common picture, video and music types with <code>xdg-mime</code>.</p>
<p><a class="btn-dl" href="/download/">Download Floppa Media</a></p>
</div>"""
    page("/replace-windows-photos/", "Replace Windows Photos and Media Player – Floppa Media",
         "Make Floppa Media open your pictures, videos and music, and remove the Windows Photos and Media Player apps if you want. Every step can be undone.",
         main, crumb="Replace Windows Photos")


def patch_notes():
    def item(x, first):
        vid = "v" + x["version"].replace(".", "-")
        return (f'<li id="{vid}"{" class=\"newest\"" if first else ""}><div class="ver">Version {e(x["version"])}'
                f'<small>{nice_date(x["date"]) if x.get("date") else ""}</small></div><p>{e(x["notes"])}</p></li>')
    main = f"""<div class="wrap narrow">
<h1>Patch notes</h1>
<p class="lede">Every version in plain language, newest first. The app updates itself, or get the newest version on the <a href="/download/">download page</a>; your settings stay.</p>
<ul class="notes">{"".join(item(x, i == 0) for i, x in enumerate(LOG))}</ul>
</div>"""
    page("/patch-notes/", "Patch notes – Floppa Media",
         f"Every Floppa Media version in plain language, newest first. The latest is version {VER} from {UPDATED}.",
         main, crumb="Patch notes")


def privacy():
    main = f"""<div class="wrap narrow prose">
<h1>Privacy policy</h1>
<p class="lede">No cookies, no tracking, no ads, no accounts. Your pictures, videos and music never leave your computer. Last updated 26 December 2026.</p>
<h2>1. Who is responsible</h2>
<p>KianFloppa, with address and email in the <a href="{IMPRINT}" rel="noopener">legal imprint</a>. You can also write through the <a href="/contact/">contact page</a>.</p>
<h2>2. Hosting</h2>
<p>This website, the downloads and the update information are hosted by Cloudflare, Inc. (San Francisco, USA) with Cloudflare Pages. To deliver a page or a file, Cloudflare processes your IP address, the date and time, the requested address and your browser or app name. Legal basis: Art. 6(1)(f) GDPR (a working, secure website and updates). Transfers to the USA rely on the EU-US Data Privacy Framework and standard contractual clauses.</p>
<p>Live visitor counter: while a page is open, it keeps a connection to our counter, which holds your country (as Cloudflare reports it) and the page you are on, only in memory. To count each device once per day, a one-way code is made from your IP address, your browser name and a random value that changes every day; the codes are deleted every day at midnight UTC. Kept are only totals: visits per country and day for 30 days, and the most people online at once. No IP address, cookie or identifier is stored. Legal basis: Art. 6(1)(f) GDPR (visitor statistics without personal profiles); you can object under Art. 21 GDPR.</p>
<h2>3. The app</h2>
<p>Floppa Media runs on your computer. Your files and settings stay there (<code>%APPDATA%\\FloppaMedia</code> on Windows, <code>~/.config/floppa-media</code> on Linux), including the positions of long videos it remembers. There is no telemetry and no crash reporting.</p>
<p>The app connects to the internet only for: the update check (at most once a day it downloads <code>{HOST}/version.json</code>; when you click Update, the new version; both through Cloudflare as in section 2), and on Windows the one-time download of the video engine from GitHub (GitHub, Inc., USA, processes your IP address and the request to deliver the file). Nothing about you or your files is sent. The automatic update check can be switched off in Settings.</p>
<h2>4. Links to other sites</h2>
<p>Links to Patreon, GitHub, Discord, mpv, my other sites and the imprint provider send nothing until you click them. Then their own privacy policies apply.</p>
<h2>5. Email</h2>
<p>If you email me, I use your address and message only to answer you (Art. 6(1)(b) or (f) GDPR) and delete them when they're no longer needed.</p>
<h2>6. Your rights</h2>
<p>You have the right to access (Art. 15 GDPR), rectification (Art. 16), erasure (Art. 17), restriction (Art. 18), data portability (Art. 20) and to object (Art. 21). Write to the email address in the legal imprint. You can also complain to a data protection supervisory authority (Art. 77 GDPR).</p>
</div>"""
    page("/privacy/", "Privacy policy – Floppa Media",
         "Privacy policy of Floppa Media and its website: no cookies, no tracking, your files stay on your computer, and the update check can be switched off.",
         main, crumb="Privacy policy")


def legal():
    main = f"""<div class="wrap narrow prose">
<h1>Terms and licenses</h1>
<h2>Legal imprint</h2>
<p>The legal imprint (Impressum) of KianFloppa is at <a href="{IMPRINT}" rel="noopener">mein.online-impressum.de/kianfloppa</a>.</p>
<h2>License</h2>
<p>Floppa Media's own code is free and open source under the <a href="{GITHUB}/blob/main/LICENSE" rel="noopener">MIT license</a>: you may use, copy, change and share it; the license text has to stay with it.</p>
<h2>The video and music engine</h2>
<p>Videos and music play with libmpv, the library of <a href="https://mpv.io" rel="noopener">mpv</a>, which is free software under the GNU General Public License version 2 or later and includes FFmpeg and other libraries under the GPL and LGPL. On Windows, Floppa Media uses the libmpv build of <a href="https://github.com/shinchiro/mpv-winbuild-cmake" rel="noopener">shinchiro/mpv-winbuild-cmake</a>; its source code and build recipe are linked from every <a href="{GITHUB}/releases" rel="noopener">engine release</a> of this project. On Linux, your system's own libmpv is used. The engine is loaded while the app runs and stays a separate file.</p>
<h2>Other parts</h2>
<p>Floppa Media is built with egui and eframe, the image crate and other Rust libraries under MIT and Apache-2.0 licenses (the full list is in <code>Cargo.lock</code> in the source code). The fonts on this site are under the SIL Open Font License (<a href="/fonts/OFL-chakra-petch.txt">Chakra Petch</a>, <a href="/fonts/OFL-atkinson-hyperlegible.txt">Atkinson Hyperlegible</a>).</p>
<h2>Use at your own risk</h2>
<p>Floppa Media is given away for free; liability is limited as far as the law allows, which for a free gift under German law means intent and gross negligence (&sect; 521 BGB). Nothing here limits liability where the law doesn't allow it. Deleted files go to the Recycle Bin; keep backups of files that matter to you.</p>
<h2>Trademarks</h2>
<p>Floppa Media is not affiliated with, endorsed by or connected to Microsoft or the mpv project. Windows, Photos, Media Player and Microsoft Store are trademarks of Microsoft Corporation. Linux is a trademark of Linus Torvalds. Other names belong to their owners.</p>
<h2>Downloads</h2>
<p>The only official download is on this site and this project's GitHub releases. A file from anywhere else may be changed: check it with the SHA-256 value on the <a href="/download/#check">download page</a>.</p>
</div>"""
    page("/legal/", "Terms and licenses – Floppa Media",
         "Legal imprint, MIT license, the mpv engine's GPL license, terms of use and trademark notes for Floppa Media, the free media viewer and player.",
         main, crumb="Terms and licenses")


def contact():
    main = f"""<div class="wrap narrow prose">
<h1>Contact</h1>
<p class="lede">For problems, ideas, press and business.</p>
<div class="two">
<section><h2>Email</h2><p>My email address is on my <a href="{CONTACT}" rel="noopener">main contact page</a> and in the <a href="{IMPRINT}" rel="noopener">legal imprint</a>. I usually reply within a few days.</p></section>
<section><h2>Bugs and ideas</h2><p>Open an issue on <a href="{GITHUB}/issues" rel="noopener">GitHub</a>, or ask in the <a href="{DISCORD}" rel="noopener">Floppa Discord</a>.</p></section>
</div>
<h2>A good bug report has</h2>
<ul class="ticks"><li><b>The Floppa Media version</b><span>It's in Settings &gt; About and on the <a href="/patch-notes/">patch notes</a>.</span></li>
<li><b>Your system</b><span>Windows: press Windows+R, type winver, press Enter. Linux: your distribution and desktop.</span></li>
<li><b>The file it's about</b><span>Its type and the details from the Info panel (press I) help most. A screenshot helps too.</span></li></ul>
<p class="small">What happens with your email is in the <a href="/privacy/">privacy policy</a>.</p>
</div>"""
    page("/contact/", "Contact – Floppa Media",
         "Contact KianFloppa about Floppa Media: email for problems, press and business, GitHub issues and the Floppa Discord for bugs and ideas.",
         main, crumb="Contact")


def not_found():
    main = """<div class="wrap narrow"><h1>Page not found</h1>
<p class="lede">This address doesn't exist (any more). The site has a <a href="/download/">download page</a>, the <a href="/features/">features</a> and how to <a href="/replace-windows-photos/">replace Windows Photos</a>.</p></div>"""
    page("/404/", "Page not found – Floppa Media",
         "This page of the Floppa Media website doesn't exist. Go to the download page, the features or the guide to replacing Windows Photos.",
         main, noindex=True)


# ---------------------------------------------------------------- files around the pages

def write(rel, data):
    p = OUT / rel
    p.parent.mkdir(parents=True, exist_ok=True)
    b = data.encode("utf-8") if isinstance(data, str) else data
    if not p.exists() or p.read_bytes() != b:
        p.write_bytes(b)


def icons():
    from PIL import Image
    raw = (ROOT / "assets" / "icon256.rgba").read_bytes()
    src = Image.frombytes("RGBA", (256, 256), raw)
    for name, size in (("icon.png", 128), ("favicon.png", 48)):
        buf = io.BytesIO()
        src.resize((size, size), Image.LANCZOS).save(buf, "PNG")
        write(name, buf.getvalue())


def og_image():
    from fontTools.ttLib import TTFont
    from PIL import Image, ImageDraw, ImageFont

    def font(name, size):
        f = TTFont(str(OUT / "fonts" / name))
        f.flavor = None
        b = io.BytesIO()
        f.save(b)
        b.seek(0)
        return ImageFont.truetype(b, size)
    img = Image.new("RGB", (1200, 630), "#1a1d21")
    d = ImageDraw.Draw(img)
    d.rectangle([0, 0, 1200, 8], fill="#e06c4c")
    icon = Image.open(ROOT / "assets" / "icon512.png").convert("RGBA").resize((96, 96), Image.LANCZOS)
    img.paste(icon, (80, 92), icon)
    big = font("chakra-petch-latin-700-normal.woff2", 64)
    d.text((196, 104), "FLOPPA MEDIA", font=big, fill="#eceef0")
    head = font("chakra-petch-latin-700-normal.woff2", 76)
    d.text((80, 250), "Pictures, videos,", font=head, fill="#eceef0")
    d.text((80, 336), "music. No bloat.", font=head, fill="#eceef0")
    body = font("atkinson-hyperlegible-latin-400-normal.woff2", 34)
    d.text((80, 470), "Free and fast. No AI, no account. Windows and Linux.", font=body, fill="#a3abb4")
    d.text((80, 520), "floppamedia.pages.dev", font=font("atkinson-hyperlegible-latin-700-normal.woff2", 34), fill="#f5a524")
    big_icon = Image.open(ROOT / "assets" / "icon512.png").convert("RGBA").resize((300, 300), Image.LANCZOS)
    img.paste(big_icon, (840, 200), big_icon)
    buf = io.BytesIO()
    img.save(buf, "PNG")
    write("assets/og.png", buf.getvalue())


HEADERS = f"""# Security headers (same rules as the other KianFloppa sites: SECURITY.md in floppatreasure-site).
# The only script is the shared footer, so script-src stays 'self' only.
/*
  Strict-Transport-Security: max-age=31536000; includeSubDomains
  Content-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; frame-src 'none'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'self'; upgrade-insecure-requests
  X-Frame-Options: SAMEORIGIN
  X-Content-Type-Options: nosniff
  Referrer-Policy: strict-origin-when-cross-origin
  Permissions-Policy: camera=(), microphone=(), geolocation=(), payment=(), usb=(), serial=(), bluetooth=(), interest-cohort=(), browsing-topics=()
  Cross-Origin-Opener-Policy: same-origin-allow-popups
  X-Permitted-Cross-Domain-Policies: none

/version.json
  Cache-Control: no-cache, no-store, must-revalidate
  Access-Control-Allow-Origin: *
/{EXE}
  Cache-Control: no-cache
  Content-Type: application/vnd.microsoft.portable-executable
/{LIN}
  Cache-Control: no-cache
  Content-Type: application/octet-stream
  Content-Disposition: attachment; filename="{LIN}"
"""


def sitemap_and_more():
    lm_path = ROOT / "tools" / "site_lastmod.json"
    lm = json.loads(lm_path.read_text()) if lm_path.exists() else {}
    urls = []
    for path, htm in sorted(PAGES.items()):
        if path == "/404/":
            continue
        h = hashlib.sha256(htm.encode()).hexdigest()
        old = lm.get(path) or {}
        if old.get("hash") != h:
            lm[path] = {"hash": h, "date": TODAY.isoformat()}
        urls.append(f"<url><loc>{HOST}{path}</loc><lastmod>{lm[path]['date']}</lastmod></url>")
    lm_path.write_text(json.dumps(lm, indent=1, sort_keys=True) + "\n")
    write("sitemap.xml", '<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n' + "\n".join(urls) + "\n</urlset>\n")
    write("robots.txt", f"User-agent: *\nAllow: /\nDisallow: /api/\n\nSitemap: {HOST}/sitemap.xml\n")
    write(INDEXNOW_KEY + ".txt", INDEXNOW_KEY)
    write(GOOGLE_FILE, "google-site-verification: " + GOOGLE_FILE)
    write("llms.txt", f"# Floppa Media\n\n> {SHORT}\n\nVersion {VER}, updated {UPDATED}. Free and open source (MIT). Windows 10 and 11, and Linux.\n\n"
          f"- [Download]({HOST}/download/)\n- [Features]({HOST}/features/)\n- [Replace Windows Photos]({HOST}/replace-windows-photos/)\n- [Patch notes]({HOST}/patch-notes/)\n- [Privacy policy]({HOST}/privacy/)\n- [Source code]({GITHUB})\n")
    write(".well-known/security.txt", f"Contact: {CONTACT}\nExpires: {(TODAY + datetime.timedelta(days=365)).isoformat()}T00:00:00.000Z\nPreferred-Languages: en, de\nCanonical: {HOST}/.well-known/security.txt\n")
    write("_headers", HEADERS)


def main():
    (OUT / "assets").mkdir(parents=True, exist_ok=True)
    write("assets/site.css", (SRC / "site.css").read_text(encoding="utf-8"))
    for f in ("kf-footer.css", "kf-footer.js"):
        write("assets/" + f, (SRC / f).read_text(encoding="utf-8"))
    icons()
    og_image()
    home(); download(); features(); replace_page(); patch_notes(); privacy(); legal(); contact(); not_found()
    for path, htm in PAGES.items():
        write("404.html" if path == "/404/" else (path.strip("/") + "/index.html" if path != "/" else "index.html"), htm)
    sitemap_and_more()
    print(f"site: {len(PAGES)} pages, version {VER}, Windows {SIZE}, Linux {LSIZE}")


if __name__ == "__main__":
    main()
