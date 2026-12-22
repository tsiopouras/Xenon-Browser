// Not in src: shields.rs brings the desktop's own unit tests, which need the desktop's settings.
use std::path::Path;
use xenon::{cosmetic, generic, kind, settings, shields};

#[test]
fn kinds() {
    assert_eq!(kind("https://a.test/", "text/html,application/xhtml+xml", true, "GET", false), 0);
    assert_eq!(kind("https://a.test/f", "text/html,*/*", false, "GET", false), 1);
    assert_eq!(kind("https://a.test/x.js?v=1", "*/*", false, "GET", false), 3);
    assert_eq!(kind("https://a.test/i", "image/avif,image/webp,*/*", false, "GET", false), 4);
    assert_eq!(kind("https://a.test/api", "*/*", false, "POST", false), 13);
    assert_eq!(kind("https://a.test/unknown", "*/*", false, "GET", false), 6);
}

/// The real lists, as the app ships them.
#[test]
fn blocks_real_ads() {
    let lists = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lists");
    settings::set("{}");
    let t = std::time::Instant::now();
    shields::init(&lists, &std::env::temp_dir().join("xenon-mobile-none"));
    while !shields::is_ready() {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    println!("lists ready after {:?}", t.elapsed());
    let page = "https://news.example/";
    let hit = |u: &str, accept: &str| shields::check(u, page, kind(u, accept, false, "GET", false), 7).is_some();
    assert!(hit("https://securepubads.g.doubleclick.net/tag/js/gpt.js", "*/*"));
    assert!(hit("https://www.google-analytics.com/analytics.js", "*/*"));
    assert!(!hit("https://news.example/app.js", "*/*"));
    assert_eq!(shields::tab_count(7), 2);
    assert!(cosmetic(page).unwrap().contains("\"generic\":true"));
    assert!(generic(r#"{"c":["ad_banner","headline"],"i":[],"x":[]}"#).contains(".ad_banner"));
    settings::set(r#"{"allowlist":["news.example"]}"#);
    assert!(!hit("https://securepubads.g.doubleclick.net/tag/js/gpt.js", "*/*") && cosmetic(page).is_none());
    assert_eq!(shields::strip_tracking("https://a.test/?utm_source=x&b=1").as_deref(), Some("https://a.test/?b=1"));
}
