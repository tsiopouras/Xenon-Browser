# Changelog

## 1.2.0 (2026-12-19)

Fixes:
* Closing one tab no longer closes every tab and the app on Windows. Xenon now handles CEF's close
  request per tab; only closing the window (or its last tab) closes the window.
* Menus (main menu, tab menu, Shields menu, bookmark folders) are drawn by Xenon inside the window,
  anchored to their button, instead of as native popups placed in screen coordinates that drifted on
  scaled displays. They close on outside click, Escape, or a second click on their button, and support
  arrow keys. Submenus open in place.
* .onion addresses load in Tor windows: typed onion addresses use http:// (onion services are encrypted
  end to end by Tor and mostly serve only http), and Chromium's automatic HTTPS upgrade skips .onion
  hosts in Tor windows. Other sites in Tor windows are still upgraded.
* First-run bookmark import lists every installed browser profile (Chrome, Edge, Brave, Vivaldi, Opera,
  Opera GX, Yandex, Arc, Chromium, Thorium and their beta/dev channels, each profile by name) and the
  Firefox family (Firefox, Waterfox, LibreWolf, Floorp, Zen, from their automatic bookmark backups).
  Browsers are chosen with checkboxes that can be unselected, then imported together.
* The toolbar now resizes when its content changes height (the find bar and info bars were clipped).

New:
* *Hide tabs until needed* (Settings › Appearance, or the main menu): with tabs on top the tab row folds
  away until the mouse is over the toolbar; with tabs on the side the side bar shrinks to a thin edge
  that opens when the mouse reaches it.
* Opening an .onion address in a normal or private window offers to open it in a Tor window.
* *Check for updates* (Settings › Privacy, off by default): once a day asks GitHub's releases API whether
  a newer Xenon exists and shows an info bar with a download link.

## 1.1.0 (2026-12-19)

Privacy:
* No background requests to Google while idle. Measured with Chromium's network log: before, six Google
  hosts in 45 s; after, none (apart from the Linux-only spellcheck dictionary). Disabled: pings, domain
  reliability, network time, Google search warm-up/prefetch/preconnect, optimization hints, autofill
  server and media-router discovery; Chromium's internal default search engine follows Xenon's setting.
* Chromium component downloads (Widevine, CRLSet) are now opt-in: *Settings › Privacy*.
* Click-tracking parameters (`utm_*`, `fbclid`, `gclid`, `msclkid` and others) are stripped from every navigation.
* No DNS prefetch or preconnect to sites you have not opened.
* The bookmarks bar and manager no longer fetch favicons from every bookmarked site.
* Bundled filter lists are no longer re-downloaded right after installation.
* New docs/PRIVACY.md.

## 1.0.0 (2026-12-19)

* First release: Xenon's own frameless interface (pill tabs on top or on the side, address capsule,
  quick-tile Settings) on Chromium 158 / CEF 158.0.7.
* Rust implementations of bookmarks, history, downloads, password vault, permissions, find, shortcuts,
  session restore and tab unloading.
* Shields (adblock-rust with EasyList, EasyPrivacy, URLhaus and phishing lists), private windows,
  Tor windows (Arti 2.9.0), WireGuard VPN control.
* Dark pages (forced dark mode for websites and Xenon's bars).
* Windows integration: per-user browser registration, NSIS installer, portable zip.
