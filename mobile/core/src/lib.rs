//! Xenon's Rust core on Android: the desktop's ad blocker (the very same file), called from Kotlin (`app.xenon.Core`).

pub mod settings;
#[path = "../../../xenon/src/shields.rs"]
pub mod shields;

use jni::JNIEnv;
use jni::objects::{JClass, JString};
use jni::sys::{jint, jstring};
use serde_json::{Value as J, json};
use std::path::Path;

/// WebView does not say what a request is for: the page's `Accept` header and the address have to do.
/// The numbers are those `shields::request_type` knows.
pub fn kind(url: &str, accept: &str, main_frame: bool, method: &str, xhr: bool) -> u32 {
    if main_frame {
        return 0;
    }
    if xhr || method != "GET" {
        return 13;
    }
    let path = url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
    let ends = |list: &[&str]| list.iter().any(|e| path.ends_with(e));
    if accept.starts_with("text/html") {
        1
    } else if accept.starts_with("text/css") || ends(&[".css"]) {
        2
    } else if ends(&[".js", ".mjs"]) {
        3
    } else if accept.starts_with("image/") || ends(&[".png", ".jpg", ".jpeg", ".gif", ".webp", ".avif", ".svg", ".ico"]) {
        4
    } else if ends(&[".woff", ".woff2", ".ttf", ".otf"]) {
        5
    } else if ends(&[".mp4", ".webm", ".m3u8", ".mpd", ".mp3", ".m4a", ".ts", ".m4s"]) {
        8
    } else {
        6
    }
}

fn strings(v: &J) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect()
}

/// Everything a page needs hidden, as JSON for the page script; None if Shields are off here.
pub fn cosmetic(url: &str) -> Option<String> {
    let (css, script, exceptions, generic) = shields::cosmetic(url)?;
    Some(json!({"css": css, "script": script, "exceptions": exceptions, "generic": generic}).to_string())
}

/// The classes and ids found on a page ({"c": [], "i": [], "x": exceptions}) -> CSS.
pub fn generic(found: &str) -> String {
    let v: J = serde_json::from_str(found).unwrap_or_default();
    shields::generic_selectors(&strings(&v["c"]), &strings(&v["i"]), &strings(&v["x"]))
}

// ---------------------------------------------------------------- Kotlin

fn text(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(|s| s.into()).unwrap_or_default()
}

fn give(env: &JNIEnv, s: Option<String>) -> jstring {
    s.and_then(|s| env.new_string(s).ok()).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_xenon_Core_start<'a>(mut env: JNIEnv<'a>, _: JClass<'a>, bundled: JString<'a>, updated: JString<'a>, options: JString<'a>) {
    settings::set(&text(&mut env, &options));
    shields::init(Path::new(&text(&mut env, &bundled)), Path::new(&text(&mut env, &updated)));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_xenon_Core_options<'a>(mut env: JNIEnv<'a>, _: JClass<'a>, options: JString<'a>) {
    if settings::set(&text(&mut env, &options)) {
        shields::reload();
    }
}

/// 0 = let it through, else 1 malware, 2 tracker, 3 ad, 4 cookie pop-up.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_xenon_Core_check<'a>(mut env: JNIEnv<'a>, _: JClass<'a>, url: JString<'a>, page: JString<'a>, accept: JString<'a>, method: JString<'a>, main_frame: jint, xhr: jint, tab: jint) -> jint {
    let (url, page) = (text(&mut env, &url), text(&mut env, &page));
    let kind = kind(&url, &text(&mut env, &accept), main_frame != 0, &text(&mut env, &method), xhr != 0);
    shields::check(&url, &page, kind, tab).map_or(0, |c| c as jint + 1)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_xenon_Core_cosmetic<'a>(mut env: JNIEnv<'a>, _: JClass<'a>, url: JString<'a>) -> jstring {
    let r = cosmetic(&text(&mut env, &url));
    give(&env, r)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_xenon_Core_generic<'a>(mut env: JNIEnv<'a>, _: JClass<'a>, found: JString<'a>) -> jstring {
    let r = generic(&text(&mut env, &found));
    give(&env, Some(r))
}

/// The address without tracking parameters, or null if it had none.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_xenon_Core_clean<'a>(mut env: JNIEnv<'a>, _: JClass<'a>, url: JString<'a>) -> jstring {
    let r = shields::strip_tracking(&text(&mut env, &url));
    give(&env, r)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_xenon_Core_blocked<'a>(_: JNIEnv<'a>, _: JClass<'a>, tab: jint) -> jint {
    shields::tab_count(tab) as jint
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_xenon_Core_newPage<'a>(_: JNIEnv<'a>, _: JClass<'a>, tab: jint) {
    shields::reset_tab(tab);
}
