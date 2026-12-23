# Xenon for Android

One small app around the phone's own Chromium (Android System WebView), with the desktop's ad blocker compiled from the
same Rust file (`xenon/src/shields.rs`).

* `core/` Rust library, called from Kotlin through JNI. `cargo test --release` runs it against the real filter lists.
* `app/` the app: plain Android views, no UI framework. `Browser.kt` is the screen, `Web.kt` what happens around a page.

* `test/page.cjs` runs the script Xenon puts into pages, and reader mode, in Chromium against the Rust core.

`./build-core.sh`, then `gradle :app:assembleDebug`. In test builds `adb shell am broadcast -a app.xenon.SHOT -p
app.xenon.browser` saves what Xenon shows to `files/shot.png`.

`mobile/release.sh` builds the signed app on the website (needs the keystore, which is not in the repository).
`mobile/test/on-github.sh <apk>` runs `test/phone.mjs` on an Android 15 emulator on GitHub's computers: real websites, ad
blocking, reader mode, Listen, private tabs, a restart, a wrong certificate, large text, the privacy protections. Not tried on a real phone yet.

Not in the app yet: Tor, the password vault, highlights, focus mode, page restoration, offline pages, translation, sync.

Privacy: every phone looks the same to sites (`xenon/pages/inject-fp.js`, shared with the desktop), links open encrypted or ask,
and saved files go at every fresh start. Maximum privacy also deletes cookies and storage then, hides the time zone (`utc.js`) and
where a link was opened. 

Against the pages of privacytests.org (`mobile/test/privacy.sh`, 2026-12-23, emulator with WebView 124; not an official result of
that site; its two checks for installed fonts left out): 90 passed and 28 failed as installed, 111 and 8 with Maximum privacy.
Those 8: the IP address, encrypted lookups and ECH (use the phone's Private DNS), the Global Privacy Control header on requests
inside a page, shared connections (two), blob addresses and the list of locks.
