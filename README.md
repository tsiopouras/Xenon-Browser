# Xenon

**Everything you need in a browser. Nothing you don't.**

Xenon is a desktop web browser for Windows and Linux. Pages are rendered by the real Chromium engine
(Chromium 158 via the Chromium Embedded Framework); everything around the page, from windows and tabs
to the address bar, bookmarks, history, downloads, password vault, ad blocking, Tor, VPN control
and settings, is Xenon's own and written in Rust.

Made by Gvnx and Claude.

---

## Install

* **Installer:** run `Xenon-Setup.exe`. It installs for your Windows account only, without administrator
  rights, into `%LOCALAPPDATA%\Programs\Xenon`. It creates Start-menu and desktop shortcuts and registers
  Xenon as a browser that Windows can make default. You can uninstall from *Settings › Apps*;
  the uninstaller asks whether to keep your data.
* **Portable:** unzip `Xenon-Windows.zip` anywhere and run `Xenon\Xenon.exe`.
* Requires Windows 10 or 11 (64-bit). No other runtime is needed (the C runtime is linked statically).

* **Linux:** `sudo apt install ./xenon-browser_1.8.0_amd64.deb` on Debian, Ubuntu, Mint and the like (64-bit). Pages run in
  Chromium's sandbox. There is no VPN control on Linux, and Xenon tells you about updates but does not install them.

* **Android:** open `Xenon-Android.apk` on a phone with Android 8 or newer (64-bit). A first, smaller version, around the
  phone's own Chromium; see [mobile/README.md](mobile/README.md).

Your data lives in `%LOCALAPPDATA%\Xenon\Profiles\<profile>` (Linux: `~/.config/Xenon/Profiles/<profile>`).

## The interface

* **Tabs on top or on the side.** You choose on first launch, and can switch any time in Settings,
  with the side-bar icon or with Alt+Shift+V. The switch applies live to open windows.
* **The address capsule** shows the site name with a security dot when idle and the full address when
  you click it. It also holds the bookmark star, the Shields counter and the zoom level. Typing shows
  suggestions from open tabs, bookmarks, history and (optionally) your search engine.
* **Dark pages** renders websites without a dark mode in dark colours (Chromium's auto-dark renderer),
  and darkens Xenon's own bars too. Use the quick tile in Settings or Alt+Shift+D, and exclude sites in
  *Settings › Appearance*.
* **Settings** has quick tiles (Shields, Dark pages, Tabs, Theme), a category rail and search.
* **Private windows** (Ctrl+Shift+N) and **Tor windows** (Alt+Shift+N) are coloured differently and
  labelled *Private* / *Tor*.

* **Extensions** (main menu › Extensions): install Chrome extensions from the Web Store, a .crx/.zip or an
  unpacked folder, or write your own in Extensions › Create your own.
* **Address-bar shortcuts:** `!yt lofi`, `!w`, `!gh`, `!r`, `!a`, `!maps` and more (list in Settings › Search).
* **Privacy:** fingerprinting protection and Global Privacy Control are on by default; clear-on-exit is one switch away.

## What works, honestly

### Implemented and tested

These run on the Linux development build, which is the same Rust code as Windows, driven with real
input and inspected through the DevTools protocol:

| Area | What |
|---|---|
| Engine | Chromium 158 rendering, JavaScript, WebAssembly, HTTPS, media (Chromium Embedded Framework 158.0.7) |
| Windows & tabs | Frameless Xenon windows; tabs on top, left, right or as icons only, optionally hidden until the pointer reaches them; split view (two tabs side by side); pop-out video; reader mode; private on-device page translation; restyle any site; mouse gestures (optional); side panel; accounts; workspaces and tab groups; Ctrl/middle-click opens background tabs; new/close/duplicate/pin/mute tabs; drag to reorder; reopen closed tab; move tab to new window; popups and `target=_blank` become tabs (opener kept); background tabs unload after inactivity (configurable) or above a memory limit (optional); tab usage list; restored tabs load lazily |
| Address bar | URL-vs-search detection (unit-tested), suggestions popup (tabs, bookmarks, history, Google suggestions if enabled); searches with Google, Tor windows with DuckDuckGo's onion service, keyboard navigation, security indicator, loading progress |
| Navigation | Back/forward/reload/stop, find in page with match count, per-tab zoom, full screen, view source, print, save page, developer tools |
| Bookmarks | Folders (nested), add/edit/delete/move/reorder (drag), search, duplicate detection, bookmarks bar with folder menus, import from Chrome/Edge/Brave/Vivaldi/Opera bookmark files and any HTML bookmark export, export to HTML |
| History | Date-grouped, searchable, select-and-delete, per-site filter, configurable retention, clear by time range |
| Downloads | Real progress, speed and time left, pause/resume/cancel/retry, open, show in folder, delete file (with confirmation), download list, completion/failure notice in the toolbar, default/custom folder, **ask where to save each file** (operating-system Save dialog) |
| Password vault | Argon2id + XChaCha20-Poly1305 encrypted vault, master password, auto-lock, save prompt on sign-in, autofill on matching sites, generator, strength meter, reuse detection, search, edit, delete, secure notes, CSV import, encrypted backup, master-password change, re-authentication before revealing a password |
| Shields | Brave's Rust `adblock` engine with EasyList, EasyPrivacy, uBlock Origin's lists (filters, quick fixes, unbreak, privacy, badware), URLhaus and phishing lists bundled; uBlock Origin's scriptlets (`##+js`, e.g. YouTube) and redirect resources; network blocking; cosmetic filtering (site-specific and generic); cookie pop-ups hidden, never accepted (EasyList Cookie, uBlock Origin annoyances); custom rules; per-site toggle; real per-page and total counters |
| Privacy | No background traffic to Google while idle (measured, see [docs/PRIVACY.md](docs/PRIVACY.md)); click-tracking parameters (`utm_*`, `fbclid`, `gclid`…) stripped from every navigation; no link prefetching; optional https-only mode; chosen sites forgotten when their last tab closes; private windows (in-memory profile, no history, no top sites); third-party cookie blocking; WebRTC IP protection; clear browsing data (history, downloads, cookies and site data, cache, passwords, permissions; hour / day / week / 4 weeks / all time) |
| Permissions | Xenon prompts for camera, microphone, location, notifications and others; remembered per site; reset in Settings |
| Tor | Tor windows run through Arti (the Tor Project's Rust Tor client), started on demand. Verified on Windows: a Tor window connects, and check.torproject.org confirms the page came through Tor. There is no direct fallback. If Tor stops, pages fail rather than connecting directly. New identity closes Tor windows and restarts Tor |
| Shortcuts | Every default from the brief (Ctrl+T/N/Shift+N/W/Shift+T/L/D/H/J/R, Ctrl+Tab, Ctrl+1…9, Ctrl+Shift+Delete, F11, …) plus more, all remappable or disableable in Settings |
| This page | Screenshots of the whole page with an editor (cut out, draw, arrow, box, cover for good); reading aloud with the computer's own voices; the address as a QR code for your phone; copies to read offline; highlights with notes that are there on the next visit |
| Restoration | Scroll position, typed text (never passwords, cards or codes) and Back/Forward come back after a restart, a crash, unloading and reopening; after a crash the last tabs are offered |
| Focus mode | Chosen sites wait for 15 to 90 minutes, also across a restart; their tabs return where they were |
| Themes | Window colour, accent and start page picture, shared as one file; text contrast stays at 4.5:1 or more |
| Start page & startup | Minimal start page (clock, frequent sites, bookmarks; each optional); startup: start page / continue where I left off / specific pages / blank; home page; new-tab page |
| First run | Step-by-step setup: tab layout, look, bookmark import (Chromium family by profile, Firefox family), privacy choices, default browser |
| Profiles | Separate profiles (each its own data and settings), opened side by side |

### Tested on Windows

Xenon is cross-compiled on Linux, then its installer is run on Windows Server 2025 on GitHub's computers
([tests/windows/run.mjs](tests/windows/run.mjs), started by [scripts/test-on-windows.sh](scripts/test-on-windows.sh)).
Checked there: installing, registering as a browser, the first start, a real mouse and keyboard, menus, real
websites, ad blocking, a page through the Tor network, that nothing stays running after a crash, and
uninstalling while keeping your data. Everything else is tested on Linux, where the same Rust code runs, and
the Linux package was installed and run as a normal user.

Compiled but not run on Windows: opening *Default apps*, the UAC prompt for WireGuard, Explorer's
*Show in folder*. Windows 10 and 11 on an ordinary PC were not tested.

### Needs external infrastructure

* **VPN:** Xenon controls the official *WireGuard for Windows* tunnel service. You install WireGuard and
  import `.conf` files from your provider or your own server; Xenon connects and disconnects them (with a
  UAC prompt) and shows the state Windows reports. With an all-traffic configuration, WireGuard itself
  provides the kill switch and blocks DNS and IPv6 leaks. The tunnel is system-wide. Latency display and
  automatic server selection are not implemented. Not tested: there is no WireGuard server here.

### Not implemented

* **A sync server.** Sync works through one encrypted file in a folder you choose (OneDrive, Dropbox, a USB stick). Open tabs and history are not synced.
* **Address and payment-card autofill** (login autofill works). **Passkey management** is not
  implemented; websites can still use Windows Hello passkeys through Chromium's own WebAuthn support,
  but this is untested.
* **Importing history or passwords** directly from other browsers (use bookmark import and password CSV import).
* **Google Safe Browsing** needs Google API keys; Shields' malware and phishing lists are used instead.
* **DRM video (Widevine)** needs Chromium's component downloads from Google, which are off by default for privacy.
  Turn on *Settings › Privacy › Download Chromium components from Google* for Netflix, Spotify and similar.
* **Chrome extensions** run on Xenon's own extension engine, not Chromium's, so only the common APIs exist
  (storage, messaging, tabs, scripting, action, i18n, permissions). Extensions that need webRequest,
  declarativeNetRequest, native messaging, devtools or offscreen documents will not fully work.
  Installing from the Web Store was not tested end to end here (no access to Google's download server).
* **Tor Browser's anti-fingerprinting.** Xenon's Tor windows give network anonymity via Tor, but do not
  include Tor Browser's anti-fingerprinting protections. Use Tor Browser for high-risk situations.
* **Incognito is not anonymity.** It does not hide you from websites, your network or your provider.
  Downloads and bookmarks made in a private window are kept.

## Performance (measured, not estimated)

Same Linux machine, virtual display, software rendering; summed proportional memory (PSS) of all processes.
The reference is *Chrome for Testing 158*, the same Chromium major version.

| | Xenon | Chrome for Testing 158 |
|---|---|---|
| Memory, 1 tab, idle | **~424 MB** (9 processes) | ~475 MB (15 processes) |
| Memory, 5 tabs (start page + 4 pages of one site) | **~448 MB** (9 processes) | ~491 MB (17 processes) |
| Warm start to first page (1.0.0) | 286–364 ms | 271–316 ms |

Xenon's totals include Shields (EasyList, EasyPrivacy, uBlock Origin's lists and scriptlets).

Windows numbers, and comparisons with Edge, Firefox and Brave, were **not** measured. See
[docs/PERFORMANCE.md](docs/PERFORMANCE.md) for the method.

Sizes: `Xenon.dll` 10.6 MB (all Xenon code, with the ad blocker and the translator). The distribution is about 487 MB, of which Chromium
(`libcef.dll`) is 302 MB.

## Documentation

* [docs/FEATURES.md](docs/FEATURES.md): every feature and where to find it
* [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): how Xenon is built, and why some parts are not Rust
* [docs/BUILD.md](docs/BUILD.md): build every deliverable from source
* [docs/PRIVACY.md](docs/PRIVACY.md): what Xenon sends, measured, and the remaining gaps
* [docs/SECURITY.md](docs/SECURITY.md): security model, encryption and network isolation
* [docs/PERFORMANCE.md](docs/PERFORMANCE.md): measurements and lightweight design
* [docs/TESTING.md](docs/TESTING.md): unit tests and the browser test harness
* [docs/TOOLS.md](docs/TOOLS.md): languages, toolchain and dependency inventory with versions
* [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md)
* [CHANGELOG.md](CHANGELOG.md)
* Licenses: `LICENSE.txt` (Xenon, MIT), `THIRD-PARTY-NOTICES.md`, `THIRD-PARTY-NOTICES-CHROMIUM.html`, `LICENSE-CEF.txt`
