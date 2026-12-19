# Architecture

```
Xenon.exe            CEF's sandbox bootstrap (C++, prebuilt by CEF), branded by tools/xenon-pack.
  └─ Xenon.dll       Rust. Every Xenon process (browser, renderer, GPU, utility) enters RunWinMain here.
       ├─ app.rs         CEF app + browser client: process setup and every page hook
       ├─ shell.rs       window manager: frameless windows, tabs, address bar, suggestions, menus,
       │                 info bars, find, zoom, downloads control, session restore, tab unloading
       ├─ pages.rs       xenon:// scheme handler + JSON API for Xenon's own pages
       ├─ shields.rs     ad/tracker/malware blocking (Brave's Rust adblock engine)
       ├─ vault.rs       password vault (Argon2id + XChaCha20-Poly1305)
       ├─ store.rs       bookmarks, history, download records
       ├─ settings.rs    xenon.json settings
       ├─ shortcuts.rs   keyboard shortcuts (all remappable)
       ├─ tor.rs         runs Arti on demand, parses bootstrap status
       ├─ vpn.rs         WireGuard for Windows tunnel-service control
       └─ winintegration.rs  registry (default browser), clipboard, UAC, Explorer
  libcef.dll + runtime   Chromium 158 (C++, Chromium Embedded Framework 158.0.7)
  tor/arti.exe           Arti 2.9.0 (Rust), started only when a Tor window opens
  lists/                 bundled filter lists, refreshed every 4 days
```

## Why it is built this way

* **Chromium through CEF.** CEF is the maintained way to embed real Chromium with a C API, which
  Rust uses through the `cef` crate. Electron and the OS WebView were excluded by the brief.
* **Alloy-style views in Xenon's own window.** CEF can show Chromium's own browser UI ("Chrome style"),
  but it allows only one such view per window ("Cannot add multiple Chrome style BrowserViews",
  verified). A custom tab strip therefore needs Alloy-style page views, hosted in a frameless CEF Views
  window that Xenon lays out from Rust. The cost is that Chrome's own features (extensions, Chrome's
  password manager, chrome:// settings) are unavailable, so Xenon implements bookmarks, history,
  downloads, permissions, find and the vault itself, in Rust.
* **The interface is HTML rendered by a small Alloy view (`xenon://ui`), driven by Rust.** Window state
  (tabs, page state, info bars, suggestions) lives in Rust on the UI thread. Rust pushes a JSON
  snapshot (coalesced to one update per frame), and the page sends commands back to `/api/ui`. The
  suggestion list is a separate overlay view positioned by Rust. Menus (main, tab, Shields, bookmark
  folders) are native CEF menus built in Rust.
* **The sandbox stays on.** On Windows, CEF's sandbox requires its bootstrap executable to load the
  application as a DLL. Xenon follows that model, so renderers run sandboxed.

## Non-Rust components and why

| Component | Language | Why |
|---|---|---|
| Chromium / CEF runtime | C++ | The rendering engine; rewriting it is out of scope by the brief |
| `Xenon.exe` (CEF bootstrap) | C++ (prebuilt) | Required for Chromium's Windows sandbox |
| `libcef_dll_wrapper` | C++ (compiled by `cef-dll-sys`) | CEF's C/C++ glue |
| `pages/*.html` | HTML/CSS/JS | Rendered by Chromium; contains presentation only, all logic is in Rust behind `/api` |
| Injected page scripts (in `app.rs`) | JS | Cosmetic filtering and password capture/fill must run inside web pages |
| `installer/xenon.nsi` | NSIS script | The Windows installer format |
| `scripts/*.sh` | Bash | Build automation |

## Data and isolation

* Normal windows: the Chromium profile is at `Profiles/<name>/Chromium`; Xenon data (`xenon.json`,
  `bookmarks.json`, `history.jsonl`, `downloads.json`, `vault.json`, `session.json`, `lists/`, `vpn/`,
  `tor/`) sits beside it.
* Private windows share one in-memory request context, discarded when the last private window closes.
* Tor windows use their own in-memory context with a fixed SOCKS5 proxy to Arti, WebRTC limited to
  proxied traffic and no network prediction; it is discarded when the last Tor window closes.
* Profiles are separate processes with separate roots (`--xenon-profile=<name>`).
