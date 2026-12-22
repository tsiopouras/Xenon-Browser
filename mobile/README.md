# Xenon for Android

One small app around the phone's own Chromium (Android System WebView), with the desktop's ad blocker compiled from the
same Rust file (`xenon/src/shields.rs`).

* `core/` Rust library, called from Kotlin through JNI. `cargo test --release` runs it against the real filter lists.
* `app/` the app: plain Android views, no UI framework. `Browser.kt` is the screen, `Web.kt` what happens around a page.

Work in progress: not built or tested on a phone yet.
