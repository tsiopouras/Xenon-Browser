# Tools and technologies

## Languages

* **Rust:** all Xenon logic (`xenon/src`, `tools/xenon-pack`).
* **HTML/CSS/JS:** presentation of the xenon:// pages, and scripts injected into web pages.
* **C++:** Chromium/CEF (prebuilt) and `libcef_dll_wrapper` (compiled by `cef-dll-sys`).
* **NSIS script:** the installer. **Bash:** build scripts.

## Toolchain used for this build

| Tool | Version | Purpose |
|---|---|---|
| rustc / cargo | 1.97.0 | compiler and build |
| cargo-xwin | 0.25.0 | MSVC cross-compilation from Linux (downloads MSVC CRT 14.44 and the Windows SDK) |
| clang-cl / lld-link / llvm-lib | 20.1.2 | C/C++ compiler and linker for the MSVC target |
| CMake / Ninja | 3.28.3 / 1.11.1 | build libcef_dll_wrapper |
| NSIS | 3.09 | installer |
| librsvg / ImageMagick | Ubuntu 24.04 | icon rendering |
| Xvfb, xdotool, Node.js, Playwright | Ubuntu 24.04 | Linux test harness only |

## Runtime components

| Component | Version | License | Source |
|---|---|---|---|
| Chromium | 158.0.8127.108 | BSD and others (see THIRD-PARTY-NOTICES-CHROMIUM.html) | chromium.org |
| Chromium Embedded Framework | 158.0.7+g8900448 | BSD | https://cef-builds.spotifycdn.com |
| Arti | 2.9.0 | MIT OR Apache-2.0 | https://crates.io/crates/arti |
| EasyList / EasyPrivacy | bundled snapshot, auto-updated | GPLv3 / CC BY-SA 3.0 | https://easylist.to |
| URLhaus / phishing filter | bundled snapshot, auto-updated | CC0 / MIT | https://gitlab.com/malware-filter |

## Direct Rust dependencies (exact versions in Cargo.lock)

| Crate | Purpose |
|---|---|
| cef 158.1.1, cef-dll-sys | Rust bindings to the CEF C API |
| adblock 0.13.9 | Brave's filter engine (Shields) |
| argon2 0.5, chacha20poly1305 0.10, zeroize 1, getrandom 0.3 | vault cryptography |
| serde 1, serde_json 1 | settings and data files, API |
| windows-sys 0.61 | registry, shell, clipboard (Windows only) |
| editpe 0.2.4 | xenon-pack: icon and version info in Xenon.exe |

The full transitive list with licenses is in `THIRD-PARTY-NOTICES.md`.

## Not redistributable, so downloaded at build time

* The MSVC CRT and Windows SDK, fetched by cargo-xwin from Microsoft (aka.ms, download.visualstudio.microsoft.com).
  Setting `XWIN_ACCEPT_LICENSE=1` means you accept Microsoft's license.
* WireGuard for Windows (https://www.wireguard.com/install/), installed by the user for the VPN feature.
