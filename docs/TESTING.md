# Testing

## Unit tests (26)

```bash
CEF_PATH=... cargo test --release --lib -p xenon
```

They cover settings validation, the Shields categories and allowlist, accelerator parsing and required
default shortcuts, the Tor log parser and missing-component errors, WireGuard config validation and safe
service names, registry entries, `--single-argument` handling, bookmark tree operations, HTML import/export
round-trip, Chromium bookmark import, history ranking and deletion, the vault lifecycle (wrong password,
master change, CSV import, no plaintext on disk), the password generator and strength meter, address-bar
input resolution, and API request validation.

## Browser test harness (Linux)

The real browser runs under Xvfb and is driven through Chrome DevTools (a page-level WebSocket client) and
`xdotool`. Scenarios exercised for this release:

* Typing in the address capsule, suggestions, Enter, navigation and the security indicator.
* Ctrl+T, Ctrl+F (find with counts), Ctrl+D, Ctrl+Shift+B, sent as real X11 key presses.
* A popup becomes a tab.
* A download goes to the Downloads folder with a toast and a record.
* Network blocking, specific and generic cosmetic filtering, and the toolbar counter.
* Website access to the xenon:// API is refused.
* The password save prompt, vault creation, save, then autofill on revisit.
* An incognito window (dark, "Private", no top sites).
* The Settings page, the first-run page, and top/side tab switching live.
* Dark pages applied to a light page and to Xenon's bars.
* A Tor window: Arti spawned, bootstrap status shown, traffic on Arti's SOCKS port.
* A clean quit (exit code 0) saves the session, and restore loads only the active tab.

## Windows

Not executed in this delivery (no Windows machine; Wine is broken in the build container). Static checks:
x64 PE, `RunWinMain` exported, imports limited to Windows system DLLs and `libcef.dll`, no VC++ runtime,
and the icon and version resources present. Please run through `docs/FEATURES.md` on Windows,
especially the default-browser registration, the installer and uninstaller, and the WireGuard control.
