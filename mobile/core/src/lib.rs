//! Xenon's Rust core on Android: the desktop's ad blocker (the very same file), called from Kotlin (`app.xenon.Core`).

pub mod settings;
#[path = "../../../xenon/src/pair.rs"]
pub mod pair;
#[path = "../../../xenon/src/otp.rs"]
pub mod otp;
#[path = "../../../xenon/src/tor.rs"]
pub mod tor;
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

/// One exchange with the PC: {"at", "key"} as `pairing` gave them -> {"answer", "at"} or {"error"}. Waits for the network.
pub fn exchange(at: &str, key: &str, question: &str) -> String {
    let r = at.parse().ok().zip(pair::key_of(key)).ok_or_else(|| "Pair your phone again.".to_string()).and_then(|(at, key)| pair::ask(at, &key, question.as_bytes()));
    match r {
        Ok((a, at)) => json!({"answer": String::from_utf8_lossy(&a), "at": at.to_string()}),
        Err(e) => json!({"error": e}),
    }
    .to_string()
}

/// What the QR code on the PC opened -> {"at", "key"}, or None if it is not one.
pub fn pairing(link: &str) -> Option<String> {
    let (at, _) = pair::read_link(link)?;
    Some(json!({"at": at.to_string(), "key": link.rsplit_once(':')?.1}).to_string())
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

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_xenon_Core_exchange<'a>(mut env: JNIEnv<'a>, _: JClass<'a>, at: JString<'a>, key: JString<'a>, question: JString<'a>) -> jstring {
    let r = exchange(&text(&mut env, &at), &text(&mut env, &key), &text(&mut env, &question));
    give(&env, Some(r))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_xenon_Core_pairing<'a>(mut env: JNIEnv<'a>, _: JClass<'a>, link: JString<'a>) -> jstring {
    let r = pairing(&text(&mut env, &link));
    give(&env, r)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_xenon_Core_code<'a>(mut env: JNIEnv<'a>, _: JClass<'a>, key: JString<'a>) -> jstring {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let r = otp::code(&text(&mut env, &key), now).map(|c| c.0);
    give(&env, r)
}

/// Starts Arti; the port for pages, or 0.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_xenon_Core_torStart<'a>(mut env: JNIEnv<'a>, _: JClass<'a>, exe: JString<'a>, data: JString<'a>) -> jint {
    tor::init(text(&mut env, &exe).into(), text(&mut env, &data).into());
    tor::start().map_or(0, |p| p as jint)
}

/// "" when connected, else what to tell the user.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_xenon_Core_torStatus<'a>(env: JNIEnv<'a>, _: JClass<'a>) -> jstring {
    give(&env, Some(match tor::status() {
        tor::Status::Ready => String::new(),
        tor::Status::Off => "Tor is off.".into(),
        tor::Status::Starting(s) => s,
        tor::Status::Failed(s) => format!("Tor failed: {s}. Leave Tor and turn it on again."),
    }))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_xenon_Core_torStop<'a>(_: JNIEnv<'a>, _: JClass<'a>) {
    tor::stop();
}
