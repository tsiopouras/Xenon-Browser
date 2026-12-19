# Changelog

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
