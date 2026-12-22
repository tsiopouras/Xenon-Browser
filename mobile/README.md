# Xenon for Android

One small app around the phone's own Chromium (Android System WebView), with the desktop's ad blocker compiled from the
same Rust file (`xenon/src/shields.rs`).

* `core/` Rust library, called from Kotlin through JNI. `cargo test --release` runs it against the real filter lists.
* `app/` the app: plain Android views, no UI framework. `Browser.kt` is the screen, `Web.kt` what happens around a page.

* `test/page.cjs` runs the script Xenon puts into pages, and reader mode, in Chromium against the Rust core.

`./build-core.sh`, then `gradle :app:assembleDebug`. In test builds `adb shell am broadcast -a app.xenon.SHOT -p
app.xenon.browser` saves what Xenon shows to `files/shot.png`.

Work in progress. The screens were tried on an emulator; web pages have not been opened on a phone yet.
