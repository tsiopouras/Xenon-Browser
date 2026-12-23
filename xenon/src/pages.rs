//! `xenon://` pages and their JSON API, served from memory by a Rust scheme handler.
//! The API only answers requests from Xenon's own pages (the requesting frame must be
//! a xenon:// page and no foreign Origin), so websites cannot call it; navigation from
//! websites into xenon:// is refused in app.rs.

use crate::app::{self, cs, on_ui_sync, us};
use crate::{settings, shell, shields, shortcuts, store, sync, tor, update, vault, vpn, winintegration};
use cef::*;
use serde_json::{Value as J, json};
use std::sync::{Arc, Mutex};

const STYLE: &str = include_str!("../pages/style.css");
const DIALOGS: &str = include_str!("../pages/dialogs.js");
const LIVE: &str = include_str!("../pages/live.js");
const LOGO: &str = include_str!("../pages/logo.svg");
const UI: &str = include_str!("../pages/ui.html");
const POPUP: &str = include_str!("../pages/popup.html");
const MENU: &str = include_str!("../pages/menu.html");
const PANEL: &str = include_str!("../pages/panel.html");
const PEEK: &str = include_str!("../pages/peek.html");
const COMMAND: &str = include_str!("../pages/command.html");
const CRASHED: &str = include_str!("../pages/crashed.html");
const INSECURE: &str = include_str!("../pages/insecure.html");
const FOCUS: &str = include_str!("../pages/focus.html");
const OFFLINE: &str = include_str!("../pages/offline.html");
const SCREENSHOT: &str = include_str!("../pages/screenshot.html");
const MARKS: &str = include_str!("../pages/marks.html");
const EXTENSIONS: &str = include_str!("../pages/extensions.html");
const START: &str = include_str!("../pages/start.html");
const SETTINGS: &str = include_str!("../pages/settings.html");
const SCENES: &str = include_str!("../pages/scenes.css");
const MUSIC: &str = include_str!("../pages/music.html");
const WELCOME: &str = include_str!("../pages/welcome.html");
const TOR: &str = include_str!("../pages/tor.html");
const USAGE: &str = include_str!("../pages/usage.html");
const HISTORY: &str = include_str!("../pages/history.html");
const BOOKMARKS: &str = include_str!("../pages/bookmarks.html");
const DOWNLOADS: &str = include_str!("../pages/downloads.html");
const PASSWORDS: &str = include_str!("../pages/passwords.html");

pub fn register_on(ctx: &RequestContext) {
    let mut factory = XenonSchemeFactory::new();
    ctx.register_scheme_handler_factory(Some(&cs("xenon")), None, Some(&mut factory));
}

pub fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Split "xenon://host/path?query" into (host, path).
pub fn route(url: &str) -> (String, String) {
    let rest = url.strip_prefix("xenon://").unwrap_or("");
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    (host.to_ascii_lowercase(), path.to_string())
}

/// (id, label) of every section in Settings, read from the page itself (its lines `  ['id', 'Label', …`).
pub fn settings_sections() -> impl Iterator<Item = (&'static str, &'static str)> {
    SETTINGS.lines().filter_map(|l| {
        let (id, rest) = l.strip_prefix("  ['")?.split_once("', '")?;
        (!id.is_empty()).then_some((id, rest.split_once("', ")?.0))
    })
}

struct Reply {
    status: i32,
    mime: &'static str,
    body: Vec<u8>,
    /// UI pages may show site favicons; content pages only load Xenon's own resources.
    favicons: bool,
    /// An extension's page: the extension content security policy instead of Xenon's.
    ext: bool,
}

fn page(html: &str) -> Reply {
    Reply { status: 200, mime: "text/html", body: html.as_bytes().to_vec(), favicons: false, ext: false }
}

fn json_reply(v: J) -> Reply {
    Reply { status: 200, mime: "application/json", body: v.to_string().into_bytes(), favicons: false, ext: false }
}

fn error(status: i32, msg: &str) -> Reply {
    Reply { status, mime: "application/json", body: json!({ "error": msg }).to_string().into_bytes(), favicons: false, ext: false }
}

/// Assets and the API live under every page's own host (same origin, so no CORS needed).
fn static_route(host: &str, path: &str) -> Option<Reply> {
    Some(match (host, path) {
        (_, "assets/style.css") => Reply { status: 200, mime: "text/css", body: format!("{STYLE}\n{}", crate::themes::css(&crate::themes::now())).into_bytes(), favicons: false, ext: false },
        // For the pages of the window, which have their styles inside.
        (_, "assets/theme.css") => Reply { status: 200, mime: "text/css", body: crate::themes::css(&crate::themes::now()).into_bytes(), favicons: false, ext: false },
        (_, "assets/start-picture") => {
            let (mime, body) = crate::themes::picture()?;
            Reply { status: 200, mime, body, favicons: false, ext: false }
        }
        (_, "assets/dialogs.js") => Reply { status: 200, mime: "text/javascript", body: DIALOGS.as_bytes().to_vec(), favicons: false, ext: false },
        (_, "assets/live.js") => Reply { status: 200, mime: "text/javascript", body: LIVE.as_bytes().to_vec(), favicons: false, ext: false },
        (_, "assets/scenes.css") => Reply { status: 200, mime: "text/css", body: SCENES.as_bytes().to_vec(), favicons: false, ext: false },
        (_, p) if p.starts_with("assets/icon/") => Reply { status: 200, mime: "image/png", body: crate::icons::png(&p[12..])?.to_vec(), favicons: false, ext: false },
        (_, "assets/xenon.svg") => Reply { status: 200, mime: "image/svg+xml", body: LOGO.as_bytes().to_vec(), favicons: false, ext: false },
        (_, "assets/logo.svg") if !settings::get().app_icon.is_empty() => Reply { status: 200, mime: "image/png", body: crate::icons::current().to_vec(), favicons: false, ext: false },
        (_, "assets/logo.svg") => Reply { status: 200, mime: "image/svg+xml", body: LOGO.as_bytes().to_vec(), favicons: false, ext: false },
        ("ui", "") => Reply { favicons: true, ..page(UI) },
        ("ui", "popup") => Reply { favicons: true, ..page(POPUP) },
        ("ui", "menu") => page(MENU),
        ("ui", "peek") => page(PEEK),
        ("ui", "panel") => page(PANEL),
        ("ui", "command") => Reply { favicons: true, ..page(COMMAND) },
        ("start" | "newtab", "") => Reply { favicons: true, ..page(START) },
        ("settings", "") => page(SETTINGS),
        ("welcome", "") => page(WELCOME),
        ("music", "") => Reply { favicons: true, ..page(MUSIC) },
        ("tor", "") => page(TOR),
        ("translate", "") => page("<!doctype html><title>Translator</title>"),
        ("translate", "engine.wasm") => Reply { status: 200, mime: "application/wasm", body: crate::translate::ENGINE_WASM.to_vec(), favicons: false, ext: false },
        ("crashed", "") => page(CRASHED),
        ("insecure", "") => page(INSECURE),
        ("focus", "") => page(FOCUS),
        ("extensions", "") => Reply { favicons: true, ..page(EXTENSIONS) },
        ("usage", "") => page(USAGE),
        ("history", "") => page(HISTORY),
        ("bookmarks", "") => page(BOOKMARKS),
        ("highlights", "") => page(MARKS),
        ("offline", "") => page(OFFLINE),
        ("screenshot", "") => page(SCREENSHOT),
        ("downloads", "") => page(DOWNLOADS),
        ("passwords", "") => page(PASSWORDS),
        _ => return None,
    })
}

/// Where an installed browser keeps its bookmarks.
enum BookmarkSource {
    /// A Chromium-family `Bookmarks` JSON file.
    Chromium(std::path::PathBuf),
    /// A Firefox-family profile's `bookmarkbackups` folder (daily .jsonlz4 backups).
    Firefox(std::path::PathBuf),
}

impl BookmarkSource {
    fn import(&self, label: &str) -> Result<usize, String> {
        let folder = format!("From {label}");
        match self {
            BookmarkSource::Chromium(p) => {
                let text = std::fs::read_to_string(p).map_err(|e| e.to_string())?;
                Ok(store::bookmarks(|b| b.import_chromium(&text, &folder)))
            }
            BookmarkSource::Firefox(dir) => {
                let newest = std::fs::read_dir(dir)
                    .map_err(|e| e.to_string())?
                    .flatten()
                    .filter(|e| e.file_name().to_string_lossy().ends_with(".jsonlz4"))
                    .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
                    .ok_or("no bookmark backup found yet: open that browser once, then try again")?;
                let raw = std::fs::read(newest.path()).map_err(|e| e.to_string())?;
                let json = store::mozlz4(&raw).ok_or("unreadable bookmark backup")?;
                Ok(store::bookmarks(|b| b.import_firefox(&String::from_utf8_lossy(&json), &folder)))
            }
        }
    }
}

/// Every installed browser profile Xenon can import bookmarks from, with a readable label.
fn browser_sources() -> Vec<(String, BookmarkSource)> {
    use std::path::PathBuf;
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from).unwrap_or_default();
    let mut out: Vec<(String, BookmarkSource)> = vec![];

    // Chromium family: a "User Data" folder with Default / Profile N subfolders.
    let mut chromium = |name: &str, user_data: PathBuf| {
        let names: serde_json::Value = std::fs::read(user_data.join("Local State")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let mut found: Vec<(String, PathBuf)> = vec![];
        // Opera keeps its default profile in the root folder itself.
        if user_data.join("Bookmarks").is_file() {
            found.push((String::new(), user_data.join("Bookmarks")));
        }
        let mut dirs: Vec<_> = std::fs::read_dir(&user_data).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|d| d == "Default" || d.starts_with("Profile ")).collect();
        dirs.sort();
        for d in dirs {
            let f = user_data.join(&d).join("Bookmarks");
            if f.is_file() {
                found.push((names["profile"]["info_cache"][&d]["name"].as_str().unwrap_or(&d).to_string(), f));
            }
        }
        let many = found.len() > 1;
        for (profile, f) in found {
            let label = if many && !profile.is_empty() { format!("{name} — {profile}") } else { name.to_string() };
            if !out.iter().any(|(l, _)| *l == label) {
                out.push((label, BookmarkSource::Chromium(f)));
            }
        }
    };
    #[cfg(windows)]
    {
        let (local, roaming) = (env("LOCALAPPDATA"), env("APPDATA"));
        for (name, rel) in [
            ("Google Chrome", "Google/Chrome/User Data"),
            ("Chrome Beta", "Google/Chrome Beta/User Data"),
            ("Chrome Dev", "Google/Chrome Dev/User Data"),
            ("Chrome Canary", "Google/Chrome SxS/User Data"),
            ("Microsoft Edge", "Microsoft/Edge/User Data"),
            ("Edge Beta", "Microsoft/Edge Beta/User Data"),
            ("Edge Dev", "Microsoft/Edge Dev/User Data"),
            ("Edge Canary", "Microsoft/Edge SxS/User Data"),
            ("Brave", "BraveSoftware/Brave-Browser/User Data"),
            ("Brave Beta", "BraveSoftware/Brave-Browser-Beta/User Data"),
            ("Brave Nightly", "BraveSoftware/Brave-Browser-Nightly/User Data"),
            ("Vivaldi", "Vivaldi/User Data"),
            ("Yandex", "Yandex/YandexBrowser/User Data"),
            ("Chromium", "Chromium/User Data"),
            ("Thorium", "Thorium/User Data"),
            ("Cốc Cốc", "CocCoc/Browser/User Data"),
        ] {
            chromium(name, local.join(rel));
        }
        chromium("Opera", roaming.join("Opera Software/Opera Stable"));
        chromium("Opera GX", roaming.join("Opera Software/Opera GX Stable"));
        // Arc installs as a Store package with a versioned folder name.
        for e in std::fs::read_dir(local.join("Packages")).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().starts_with("TheBrowserCompany.Arc") {
                chromium("Arc", e.path().join("LocalCache/Local/Arc/User Data"));
            }
        }
    }
    #[cfg(not(windows))]
    {
        let home = env("HOME");
        chromium("Google Chrome", home.join(".config/google-chrome"));
        chromium("Chromium", home.join(".config/chromium"));
        chromium("Brave", home.join(".config/BraveSoftware/Brave-Browser"));
    }

    // Firefox family: Profiles/<random>.<name>/bookmarkbackups.
    #[cfg(windows)]
    let firefox_roots: Vec<(&str, PathBuf)> = {
        let r = env("APPDATA");
        vec![("Firefox", r.join("Mozilla/Firefox/Profiles")), ("Waterfox", r.join("Waterfox/Profiles")), ("LibreWolf", r.join("librewolf/Profiles")), ("Floorp", r.join("Floorp/Profiles")), ("Zen", r.join("zen/Profiles"))]
    };
    #[cfg(not(windows))]
    let firefox_roots: Vec<(&str, PathBuf)> = vec![("Firefox", env("HOME").join(".mozilla/firefox"))];
    for (name, root) in firefox_roots {
        let mut profiles: Vec<(String, PathBuf)> = std::fs::read_dir(&root)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.join("bookmarkbackups").is_dir())
            .map(|p| (p.file_name().unwrap_or_default().to_string_lossy().split_once('.').map_or(String::new(), |x| x.1.to_string()), p.join("bookmarkbackups")))
            .collect();
        profiles.sort();
        let many = profiles.len() > 1;
        for (profile, dir) in profiles {
            let label = if many && !profile.is_empty() { format!("{name} — {profile}") } else { name.to_string() };
            if !out.iter().any(|(l, _)| *l == label) {
                out.push((label, BookmarkSource::Firefox(dir)));
            }
        }
    }
    out
}

fn profiles() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(crate::data_root().join("Profiles"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn state(browser_id: i32) -> J {
    let kind = on_ui_sync(move || shell::find_browser(browser_id).and_then(|(w, _)| shell::window_kind(w))).flatten().unwrap_or(shell::Kind::Normal);
    let private = kind != shell::Kind::Normal;
    let mut s = settings::get();
    if private {
        // Private windows never show what was browsed in normal windows.
        s.top_sites.clear();
        s.forget_sites.clear();
        s.accounts.clear();
        s.restyle.clear();
    }
    let (ads, trackers, malware) = shields::totals();
    let tor_status = match tor::status() {
        tor::Status::Off => json!({ "state": "off" }),
        tor::Status::Starting(m) => json!({ "state": "starting", "message": m }),
        tor::Status::Ready => json!({ "state": "ready" }),
        tor::Status::Failed(m) => json!({ "state": "failed", "message": m }),
    };
    let vpn_configs: Vec<J> = vpn::list()
        .into_iter()
        .map(|c| json!({ "name": c.name, "endpoint": c.endpoint, "full_tunnel": c.full_tunnel, "dns": c.dns, "state": vpn::state(&c.name) }))
        .collect();
    let shortcut_rows: Vec<J> = shortcuts::effective(&s.shortcuts).into_iter().map(|(k, a)| json!({ "keys": k, "action": a, "label": shortcuts::label(&a) })).collect();
    let actions: Vec<J> = shortcuts::ACTIONS.iter().map(|(id, l)| json!({ "id": id, "label": l })).collect();
    let bar: Vec<J> = if private { vec![] } else { store::bookmarks_read(|b| b.roots[0].children.iter().filter(|c| c.url.is_some()).take(12).map(|c| json!({"name": c.title, "url": c.url})).collect()) };
    s.supporter_key.clear(); // pages need not know it
    let number = crate::supporter::number(&std::mem::take(&mut s.supporter_pass));
    json!({
        "supporter": { "number": number, "shop": crate::supporter::SHOP, "scenes": crate::supporter::SCENES, "clocks": crate::supporter::CLOCKS, "layouts": crate::supporter::LAYOUTS, "icons": crate::icons::NAMES },
        "private": private,
        "translate": crate::translate::settings_json(),
        "settings": s,
        "search_url": settings::search_url(kind == shell::Kind::Tor),
        "shields": { "ads": ads, "trackers": trackers, "malware": malware, "ready": shields::is_ready() },
        "tor": { "available": tor::available(), "status": tor_status },
        "vpn": { "wireguard": vpn::wireguard_installed(), "configs": vpn_configs, "windows": cfg!(windows) },
        "default_browser": { "supported": cfg!(windows) || winintegration::is_registered(), "is_default": winintegration::is_default(), "registered": winintegration::is_registered() },
        "shortcuts": shortcut_rows,
        "actions": actions,
        "gestures": crate::gestures::rows(&s),
        "bookmarks": bar,
        "browsers": browser_sources().into_iter().map(|b| b.0).collect::<Vec<_>>(),
        "profiles": profiles(),
        "profile": crate::profile_name(),
        "vault": { "exists": vault::exists(), "unlocked": vault::is_unlocked() },
        "update": update::status_json(),
        "sync": sync::status(),
        "phone": crate::phone::status(),
        "about": {
            "version": env!("CARGO_PKG_VERSION"),
            "chromium": format!("{}.{}.{}.{}", sys::CHROME_VERSION_MAJOR, sys::CHROME_VERSION_MINOR, sys::CHROME_VERSION_BUILD, sys::CHROME_VERSION_PATCH),
            "cef": format!("{}.{}.{}", sys::CEF_VERSION_MAJOR, sys::CEF_VERSION_MINOR, sys::CEF_VERSION_PATCH),
            "data_dir": crate::profile_root().to_string_lossy(),
        }
    })
}

pub fn after_settings_change(old: &settings::Settings, new: &settings::Settings) {
    if (old.list_ads, old.list_trackers, old.list_malware, old.list_cookies, &old.custom_rules) != (new.list_ads, new.list_trackers, new.list_malware, new.list_cookies, &new.custom_rules) {
        shields::reload();
    }
    crate::gestures::changed(old, new);
    let tint = old.tint != new.tint;
    let (living, icon) = (old.living != new.living, old.app_icon != new.app_icon);
    let _ = on_ui_sync(move || {
        for (ctx, kind) in shell::contexts() {
            if kind == shell::Kind::Normal {
                app::apply_prefs(&ctx);
            }
            crate::https_only::apply(&ctx, kind);
        }
        if tint {
            shell::theme_changed();
        }
        if living {
            crate::themes::living();
        }
        if icon {
            shell::icon_changed();
        }
        shell::refresh_all();
        shell::usage::watch_limit();
    });
    if new.dns != old.dns {
        app::on_ui(|| app::apply_dns(false));
    }
    if crate::update::wanted(&new) && !crate::update::wanted(&old) {
        app::on_ui(update::auto);
    }
}

/// Clear browsing data. `since` = unix seconds (0 = all time).
fn clear_data(kinds: &[String], since: u64) -> J {
    let has = |k: &str| kinds.iter().any(|x| x == k);
    let origins: Vec<String> = store::history_search("", 100_000)
        .into_iter()
        .filter(|v| v.ts >= since)
        .filter_map(|v| v.url.split_once("://").map(|(s, r)| format!("{s}://{}", r.split('/').next().unwrap_or(""))))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    if has("history") {
        store::history_clear_since(since);
        settings::update(|s| s.top_sites.clear());
    }
    if has("downloads") {
        store::downloads_clear_since(since);
    }
    if has("permissions") {
        settings::update(|s| s.site_permissions.clear());
    }
    if has("passwords") && vault::is_unlocked() {
        if let Ok(list) = vault::list("") {
            for (l, _) in list.into_iter().filter(|(l, _)| l.updated >= since) {
                let _ = vault::delete_login(l.id);
            }
        }
    }
    let cookies = has("cookies");
    let cache = has("cache");
    let _ = on_ui_sync(move || {
        for a in std::iter::once(0).chain(crate::accounts::ids()) {
            if cookies {
                let sites = (since > 0).then(|| origins.iter().filter_map(|o| crate::forget::site_of(o)).collect());
                crate::forget::wipe(a, sites, origins.clone(), |_| ());
            }
            if cache {
                crate::accounts::with(a, |ctx| ctx.clear_http_cache(Some(&mut crate::accounts::Ignore::new())));
            }
        }
    });
    json!({ "ok": true })
}

fn action(name: &str, arg: &J, browser_id: i32) -> Result<J, String> {
    let s = |k: &str| arg[k].as_str().unwrap_or("").to_string();
    let id = |k: &str| arg[k].as_u64().unwrap_or(0);
    match name {
        "open" => {
            let url = s("url");
            if url.starts_with("javascript:") || url.starts_with("data:") {
                return Err("unsupported url".into());
            }
            let new_tab = arg["new_tab"].as_bool().unwrap_or(true);
            let _ = on_ui_sync(move || {
                let w = shell::find_browser(browser_id).map(|x| x.0).or_else(shell::focused_window);
                match (w, new_tab) {
                    (Some(w), true) => {
                        shell::new_tab(w, &url, true);
                    }
                    (Some(w), false) => shell::navigate(w, &url),
                    (None, _) => shell::open_url(&url),
                }
            });
        }
        "window" => {
            let kind = match s("kind").as_str() {
                "incognito" => shell::Kind::Incognito,
                "tor" => shell::Kind::Tor,
                _ => shell::Kind::Normal,
            };
            let _ = on_ui_sync(move || shell::new_window(kind, vec![], 0));
        }
        "tor_new_identity" => {
            let _ = on_ui_sync(app::tor_new_identity);
        }
        "go" => {
            let text = s("text");
            app::on_ui(move || shell::go_typed(browser_id, &text));
        }
        "tor_stop" => tor::stop(),
        "vpn_import" => return vpn::import(&s("name"), &s("text")).map(|n| json!({ "name": n })),
        "vpn_remove" => vpn::remove(&s("name"))?,
        "vpn_connect" => {
            vpn::connect(&s("name"))?;
            settings::update(|st| st.vpn_config = s("name"));
        }
        "vpn_disconnect" => vpn::disconnect(&s("name"))?,
        "default_browser" => winintegration::open_default_apps()?,
        "update_check" => {
            let tor = on_ui_sync(move || shell::find_browser(browser_id).and_then(|(w, _)| shell::window_kind(w))).flatten() == Some(shell::Kind::Tor);
            if tor {
                return Err("Tor windows only connect over Tor. Check from a normal window.".into());
            }
            update::check();
            return Ok(update::status_json());
        }
        "update_status" => return Ok(update::status_json()),
        "update_act" => app::on_ui(move || {
            if let Some((w, _)) = shell::find_browser(browser_id) {
                update::act(w, false);
            }
        }),
        "update_lists" => {
            let _ = on_ui_sync(|| update_filter_lists(true));
        }
        "reset_stats" => {
            for c in [&shields::BLOCKED_ADS, &shields::BLOCKED_TRACKERS, &shields::BLOCKED_MALWARE] {
                c.store(0, std::sync::atomic::Ordering::Relaxed);
            }
            shields::persist_totals();
        }
        "remove_top_site" => {
            let host = s("host");
            settings::update(|st| st.top_sites.retain(|t| t.host != host));
        }
        "focus_start" => {
            let minutes = arg["minutes"].as_u64().unwrap_or_else(|| settings::get().focus_minutes);
            let _ = on_ui_sync(move || crate::focus::start(minutes));
        }
        "focus_stop" => {
            let _ = on_ui_sync(crate::focus::stop);
        }
        "allow_http" => {
            let url = s("url");
            let _ = on_ui_sync(move || {
                if let Some(b) = shell::browser_by_id(browser_id) {
                    crate::https_only::allow(&b, &url);
                }
            });
        }
        "translate_remove" => crate::translate::remove(&s("pair")),
        "restyle_on" => {
            let (host, on) = (s("host"), arg["on"] == true);
            let _ = on_ui_sync(move || crate::restyle::set_on(&host, on));
        }
        "restyle_remove" => {
            let host = s("host");
            let _ = on_ui_sync(move || crate::restyle::remove(&host));
        }
        "account_new" => {
            crate::accounts::create();
        }
        "account_rename" => {
            let (a, name) = (id("id") as u32, s("name"));
            let _ = on_ui_sync(move || crate::accounts::rename(a, &name));
        }
        "account_remove" => {
            let a = id("id") as u32;
            let _ = on_ui_sync(move || crate::accounts::remove(a));
        }
        "forget_remove" => crate::forget::remove(&s("site")),
        "remove_permission" => {
            let origin = s("origin");
            settings::update(|st| {
                st.site_permissions.remove(&origin);
            });
        }
        "clear_data" => {
            let kinds: Vec<String> = arg["kinds"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
            let since = match s("range").as_str() {
                "hour" => store::now().saturating_sub(3600),
                "day" => store::now().saturating_sub(86400),
                "week" => store::now().saturating_sub(7 * 86400),
                "month" => store::now().saturating_sub(28 * 86400),
                _ => 0,
            };
            return Ok(clear_data(&kinds, since));
        }
        "open_profile" => {
            let name: String = s("name").chars().filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-').take(40).collect();
            if name.trim().is_empty() {
                return Err("invalid profile name".into());
            }
            std::fs::create_dir_all(crate::data_root().join("Profiles").join(name.trim())).map_err(|e| e.to_string())?;
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            std::process::Command::new(exe).arg(format!("--xenon-profile={}", name.trim())).spawn().map_err(|e| e.to_string())?;
        }
        "open_folder" => {
            let p = match s("which").as_str() {
                "profile" => crate::profile_root(),
                "sync-backups" => crate::profile_root().join("sync-backups"),
                _ => {
                    let d = settings::get().download_dir;
                    if d.is_empty() { crate::default_downloads() } else { d.into() }
                }
            };
            winintegration::open_path(&p)?;
        }
        // ---- tab usage
        "usage" => return Ok(on_ui_sync(move || shell::usage::report(browser_id)).unwrap_or_default()),
        "usage_act" => {
            let (tab, what) = (id("tab") as u32, s("what"));
            let ask = what == "ask";
            if !on_ui_sync(move || shell::usage::act(browser_id, tab, &what)).unwrap_or(false) {
                return Err("That tab is gone".into());
            }
            if ask {
                // A page that is playing or holds typing does not answer.
                std::thread::sleep(std::time::Duration::from_millis(700));
                return Ok(json!({ "busy": on_ui_sync(move || shell::usage::is_loaded(tab)) }));
            }
        }
        // ---- history
        "history" => {
            let list = store::history_search(&s("q"), arg["limit"].as_u64().unwrap_or(300) as usize);
            return Ok(json!(list));
        }
        "tidied" => return Ok(json!(store::tidied())),
        "tidied_remove" => store::tidied_remove(arg["url"].as_str().map(|u| (u, arg["ts"].as_u64().unwrap_or(0)))),
        "history_delete" => {
            let items: Vec<(String, u64)> = arg["items"].as_array().into_iter().flatten().map(|i| (i["url"].as_str().unwrap_or("").to_string(), i["ts"].as_u64().unwrap_or(0))).collect();
            store::history_delete(&items);
        }
        // ---- offline copies
        "offline" => return Ok(json!(crate::offline::all())),
        "offline_open" => {
            let id = arg["id"].as_u64().unwrap_or(0);
            let _ = on_ui_sync(move || crate::offline::open(id));
        }
        "offline_remove" => crate::offline::remove(arg["id"].as_u64().unwrap_or(0)),
        // ---- highlights
        "marks" => return Ok(json!(crate::marks::all())),
        "mark_open" => {
            let id = arg["id"].as_u64().unwrap_or(0);
            let _ = on_ui_sync(move || crate::marks::open(id));
        }
        "mark_remove" => {
            let id = arg["id"].as_u64().unwrap_or(0);
            let _ = on_ui_sync(move || crate::marks::remove(id));
        }
        // ---- bookmarks
        "bookmarks" => return Ok(store::bookmarks_read(|b| json!(b.roots))),
        "bookmark_add" => {
            let parent = arg["parent"].as_u64().unwrap_or(store::OTHER);
            let url = arg["url"].as_str().filter(|u| !u.is_empty());
            let r = store::bookmarks(|b| b.add(parent, &s("title"), url))?;
            refresh_ui();
            return Ok(json!({ "id": r }));
        }
        "bookmark_update" => {
            store::bookmarks(|b| b.update(id("id"), arg["title"].as_str(), arg["url"].as_str()))?;
            refresh_ui();
        }
        "bookmark_delete" => {
            store::bookmarks(|b| b.delete(id("id")));
            refresh_ui();
        }
        "bookmark_move" => {
            store::bookmarks(|b| b.move_to(id("id"), id("parent"), arg["index"].as_u64().unwrap_or(u64::MAX) as usize))?;
            refresh_ui();
        }
        "bookmark_import" => {
            let text = s("text");
            let n = store::bookmarks(|b| if text.trim_start().starts_with('{') { b.import_chromium(&text, "Imported") } else { b.import_html(&text, "Imported") });
            refresh_ui();
            return Ok(json!({ "count": n }));
        }
        "bookmark_import_browser" => {
            let want = s("browser");
            let (label, src) = browser_sources().into_iter().find(|b| b.0 == want).ok_or("browser not found")?;
            let n = src.import(&label)?;
            refresh_ui();
            return Ok(json!({ "count": n }));
        }
        // ---- extensions
        "ext_list" => return Ok(crate::ext::list_json()),
        "ext_install_store" => {
            let id = crate::ext::parse_store_id(&s("input")).ok_or("Paste a Chrome Web Store link or an extension ID")?;
            let (tx, rx) = std::sync::mpsc::channel();
            let url = crate::ext::store_download_url(&id);
            app::on_ui(move || http_get(&url, move |body| { let _ = tx.send(body); }));
            let body = rx.recv_timeout(std::time::Duration::from_secs(90)).map_err(|_| "Could not download the extension from the Chrome Web Store")?;
            let name = crate::ext::install_bytes(&body, Some(&id))?;
            return Ok(json!({ "name": name }));
        }
        "ext_toggle" => crate::ext::set_enabled(&s("id"), arg["on"].as_bool().unwrap_or(true)),
        "ext_reload" => return crate::ext::reload(&s("id")).map(|name| json!({ "name": name })),
        "ext_source" => return crate::ext::custom_source(&s("id")).ok_or_else(|| "not an extension made in Xenon".to_string()),
        "ext_save_custom" => {
            let id = arg["id"].as_str().filter(|i| !i.is_empty()).map(String::from);
            let matches: Vec<String> = arg["matches"].as_array().into_iter().flatten().filter_map(|m| m.as_str().map(String::from)).collect();
            let name = crate::ext::save_custom(id.as_deref(), &s("name"), &matches, &s("js"), &s("css"), &s("run_at"))?;
            return Ok(json!({ "name": name }));
        }
        "ext_load_folder" => {
            let Some(path) = pick_folder(browser_id, "Choose an unpacked extension folder") else { return Ok(json!({ "cancelled": true })) };
            let name = crate::ext::load_folder(std::path::Path::new(&path))?;
            return Ok(json!({ "name": name }));
        }
        "ext_remove" => crate::ext::remove(&s("id")),
        // ---- sync
        "sync_pick_folder" => {
            let Some(path) = pick_folder(browser_id, "Choose the folder for the sync file") else { return Ok(json!({ "cancelled": true })) };
            return Ok(json!({ "exists": sync::has_file(&path), "path": path }));
        }
        "sync_set_up" => sync::set_up(&s("folder"), &zeroize::Zeroizing::new(s("pass")), &arg["include"])?,
        "sync_pass" => sync::enter_pass(&zeroize::Zeroizing::new(s("pass")))?,
        "sync_include" => sync::set_include(&arg["include"])?,
        "sync_now" => sync::run(true)?,
        "sync_off" => sync::turn_off(arg["delete_file"] == true),
        "bookmark_export" => {
            let html = store::bookmarks_read(|b| b.export_html());
            let path = app::unique_path(&crate::default_downloads(), "xenon-bookmarks.html");
            std::fs::write(&path, html).map_err(|e| e.to_string())?;
            return Ok(json!({ "path": path.to_string_lossy() }));
        }
        // ---- downloads
        "downloads" => return Ok(json!(store::downloads())),
        "download_control" => {
            let did = id("id") as u32;
            let act = s("action");
            let ok = on_ui_sync(move || shell::download_control(did, &act)).unwrap_or(false);
            if !ok {
                return Err("This download can no longer be controlled".into());
            }
        }
        "download_retry" => {
            let url = s("url");
            let _ = on_ui_sync(move || {
                if let Some(h) = shell::any_normal_browser().and_then(|b| b.host()) {
                    h.start_download(Some(&cs(&url)));
                }
            });
        }
        "download_open" => winintegration::open_path(std::path::Path::new(&s("path")))?,
        "download_show" => winintegration::show_in_folder(std::path::Path::new(&s("path")))?,
        "download_remove" => store::download_remove(id("id") as u32, arg["started"].as_u64().unwrap_or(0)),
        "download_delete_file" => {
            let path = s("path");
            let known = store::downloads().iter().any(|d| d.path == path && d.state == "complete");
            if !known {
                return Err("Only completed downloads can be deleted".into());
            }
            std::fs::remove_file(&path).map_err(|e| e.to_string())?;
            store::download_remove(id("id") as u32, arg["started"].as_u64().unwrap_or(0));
        }
        // ---- password vault
        "vault_create" | "vault_unlock" => {
            if name == "vault_create" { vault::create(&s("master"))? } else { vault::unlock(&s("master"))? }
            let _ = on_ui_sync(shell::save_waiting_passwords); // so that the list shows them
        }
        "vault_lock" => vault::lock(),
        "vault_list" => {
            let list = vault::list(&s("q"))?;
            // Passwords are never sent to the page in lists; only strength and reuse.
            return Ok(json!(list.into_iter().map(|(l, dup)| json!({"id": l.id, "origin": l.origin, "username": l.username, "note": l.note, "totp": !l.totp.is_empty(), "updated": l.updated, "reused": dup, "strength": vault::strength(&l.password)})).collect::<Vec<_>>()));
        }
        "vault_reveal" => {
            // Authentication before revealing: the master password is checked again.
            vault::unlock(&s("master")).map_err(|_| "Wrong master password".to_string())?;
            let l = vault::list("")?.into_iter().find(|(l, _)| l.id == id("id")).ok_or("not found")?.0;
            return Ok(json!({ "password": l.password, "totp": l.totp }));
        }
        "vault_copy" => {
            let l = vault::list("")?.into_iter().find(|(l, _)| l.id == id("id")).ok_or("not found")?.0;
            winintegration::set_clipboard(&l.password);
            std::thread::spawn(|| {
                // Clear the clipboard after 30 seconds.
                std::thread::sleep(std::time::Duration::from_secs(30));
                winintegration::set_clipboard("");
            });
        }
        "vault_save" => {
            let url = s("origin");
            if !url.starts_with("http") {
                return Err("Use a full address, e.g. https://example.com".into());
            }
            if id("id") > 0 {
                vault::update_login(id("id"), &url, &s("username"), &s("password"), &s("note"), arg["totp"].as_str())?;
            } else {
                vault::save_login(&url, &s("username"), &s("password"))?;
                if let Some(l) = vault::logins_for(&url).into_iter().find(|l| l.username == s("username")) {
                    vault::update_login(l.id, &url, &l.username, &l.password, &s("note"), arg["totp"].as_str())?;
                }
            }
        }
        "vault_code" => {
            let l = vault::list("")?.into_iter().find(|(l, _)| l.id == id("id")).ok_or("not found")?.0;
            let (code, left) = crate::otp::code(&l.totp, store::now()).ok_or("This login has no two-step key.")?;
            if arg["copy"] == true {
                winintegration::set_clipboard(&code);
            }
            return Ok(json!({ "code": code, "left": left }));
        }
        "vault_leaks" => {
            let all = vault::list("")?;
            let n = crate::net::leaks(&all.iter().map(|(l, _)| l.password.clone()).collect::<Vec<_>>())?;
            return Ok(json!(all.iter().zip(n).filter(|(_, n)| *n > 0).map(|((l, _), n)| json!({"id": l.id, "times": n})).collect::<Vec<_>>()));
        }
        "music_connect" => return crate::music::connect(arg["code"].as_str()),
        "music_search" => return if s("from") == "youtube" { crate::music::youtube(&s("q")) } else { crate::music::audius(&s("q")) },
        "supporter_key" => {
            let (key, old) = (s("key").split_whitespace().collect::<String>(), settings::get());
            let pass = if !key.is_empty() {
                crate::supporter::redeem(&key)?
            } else {
                // First the server: a key taken away here alone could never be used again.
                crate::supporter::free(&old.supporter_key)?;
                String::new()
            };
            let new = settings::update(|s| {
                (s.supporter_key, s.supporter_pass) = (key, pass);
                crate::supporter::check(s);
            });
            after_settings_change(&old, &new);
        }
        "song_colour" => crate::themes::song(arg["colour"].as_str()),
        "phone_pair" => {
            let link = crate::phone::pair()?;
            let (size, path) = shell::qr_path(&link).ok_or("The code could not be drawn.")?;
            return Ok(json!({ "size": size, "path": path }));
        }
        "phone_forget" => crate::phone::forget(),
        "phone_passwords" => crate::phone::set_passwords(arg["on"] == true),
        "alias_service" => return Ok(json!({ "service": crate::alias::service()? })),
        "alias_duck_ask" => crate::alias::duck_ask(&s("user"))?,
        "alias_duck_enter" => crate::alias::duck_enter(&s("user"), &s("phrase"))?,
        "alias_set" => crate::alias::set(&s("service"), &s("key"))?,
        "alias_new" => return Ok(json!({ "address": crate::alias::new("Xenon")? })),
        "vault_delete" => vault::delete_login(id("id"))?,
        "vault_generate" => {
            let pw = vault::generate(arg["length"].as_u64().unwrap_or(20) as usize, arg["upper"].as_bool().unwrap_or(true), arg["digits"].as_bool().unwrap_or(true), arg["symbols"].as_bool().unwrap_or(true));
            return Ok(json!({ "password": pw, "strength": vault::strength(&pw) }));
        }
        "vault_strength" => return Ok(json!({ "strength": vault::strength(&s("password")) })),
        "vault_notes" => return Ok(json!(vault::notes()?)),
        "vault_note_save" => return Ok(json!({ "id": vault::save_note(arg["id"].as_u64().filter(|i| *i > 0), &s("title"), &s("body"))? })),
        "vault_note_delete" => vault::delete_note(id("id"))?,
        "vault_import_csv" => return Ok(json!({ "count": vault::import_csv(&s("text"))? })),
        "vault_backup" => {
            let path = app::unique_path(&crate::default_downloads(), "xenon-vault-backup.json");
            vault::backup_to(&path)?;
            return Ok(json!({ "path": path.to_string_lossy() }));
        }
        "vault_change_master" => vault::change_master(&s("old"), &s("new"))?,
        _ => return Err(format!("unknown action {name}")),
    }
    Ok(json!({ "ok": true }))
}

/// The system folder picker, from the page that asked; waits for the person's choice.
fn pick_folder(browser_id: i32, title: &'static str) -> Option<String> {
    let (tx, rx) = std::sync::mpsc::channel::<Vec<String>>();
    let tx = Arc::new(Mutex::new(Some(tx)));
    app::on_ui(move || {
        if let Some(h) = shell::browser_by_id(browser_id).and_then(|b| b.host()) {
            let mut cb = FolderPicked::new(tx);
            // CEF crashes without a filter list, although it calls it optional.
            h.run_file_dialog(FileDialogMode::OPEN_FOLDER, Some(&cs(title)), None, Some(&mut CefStringList::new()), Some(&mut cb));
        }
    });
    rx.recv_timeout(std::time::Duration::from_secs(1800)).unwrap_or_default().into_iter().next()
}

fn refresh_ui() {
    let _ = on_ui_sync(shell::refresh_all);
}

fn api(path: &str, method: &str, body: &[u8], browser_id: i32) -> Reply {
    if let Some(id) = path.strip_prefix("ext-api/") {
        let arg: J = serde_json::from_slice(body).unwrap_or(J::Null);
        let id = id.to_string();
        return json_reply(on_ui_sync(move || crate::ext::page_api(&id, browser_id, &arg)).unwrap_or(J::Null));
    }
    if let Some(file) = path.strip_prefix("translate-pack/") {
        return match crate::translate::read(file) {
            Ok(body) => Reply { status: 200, mime: "application/octet-stream", body, favicons: false, ext: false },
            Err(e) => Reply { status: 404, mime: "text/plain", body: e.into_bytes(), favicons: false, ext: false },
        };
    }
    if path == "shot" {
        return match crate::capture::image() {
            Some(body) => Reply { status: 200, mime: "image/png", body, favicons: false, ext: false },
            None => error(404, "There is no screenshot"),
        };
    }
    if let Some(r) = match path {
        "action/theme_picture" => Some(crate::themes::set_picture(body).map(|_| json!({ "ok": true }))),
        "action/theme_import" => Some(crate::themes::import(body)),
        "action/theme_export" => Some(crate::themes::export().map(|p| json!({ "path": p }))),
        _ => None,
    } {
        return r.map(json_reply).unwrap_or_else(|e| error(400, &e));
    }
    if path == "action/shot_save" {
        return match crate::capture::save(body) {
            Ok(path) => json_reply(json!({ "path": path })),
            Err(e) => error(400, &e),
        };
    }
    if path == "action/ext_install_file" {
        // The raw .crx/.zip bytes are the body.
        return match crate::ext::install_bytes(body, None) {
            Ok(name) => json_reply(json!({ "name": name })),
            Err(e) => error(400, &e),
        };
    }
    let arg: J = serde_json::from_slice(body).unwrap_or(J::Null);
    if path != "state" && method != "POST" {
        return error(405, "POST required");
    }
    match path {
        "state" => json_reply(state(browser_id)),
        "music/audio" => match crate::music::audio(arg["id"].as_str().unwrap_or("")) {
            Ok((mime, body)) => Reply { status: 200, mime, body, favicons: false, ext: false },
            Err(e) => json_reply(json!({ "error": e })),
        },
        // The picture of a song, for its colour: a page may not look into pictures of other sites.
        "music/cover" => match arg["url"].as_str().filter(|u| u.starts_with("https://")).map(|u| crate::net::bytes("GET", u, &[], None)) {
            Some(Ok((200, body))) => Reply { status: 200, mime: "application/octet-stream", body, favicons: false, ext: false },
            _ => error(404, "no picture"),
        },
        "shot_about" => json_reply(crate::capture::about()),
        "ui" => {
            // Only the window UI pages may drive windows.
            let role = on_ui_sync(move || shell::find_browser(browser_id).map(|x| x.1)).flatten();
            match role {
                Some(shell::Role::Ui | shell::Role::Popup | shell::Role::Menu | shell::Role::Command | shell::Role::PeekBack | shell::Role::SideBar) => json_reply(on_ui_sync(move || shell::ui_command(browser_id, &arg)).unwrap_or(J::Null)),
                _ => error(403, "forbidden"),
            }
        }
        "settings" => {
            let old = settings::get();
            match settings::patch(&arg) {
                Ok(new) => {
                    after_settings_change(&old, &new);
                    json_reply(json!({ "ok": true }))
                }
                Err(e) => error(400, &e),
            }
        }
        a => match action(a.strip_prefix("action/").unwrap_or(a), &arg, browser_id) {
            Ok(v) => json_reply(v),
            Err(e) => error(400, &e),
        },
    }
}

fn post_body(request: &Request) -> Vec<u8> {
    let mut out = vec![];
    if let Some(pd) = request.post_data() {
        // The binding uses the vector's length as the element capacity.
        let mut elements = vec![None; pd.element_count()];
        pd.elements(Some(&mut elements));
        for e in elements.into_iter().flatten() {
            let n = e.bytes_count();
            let mut buf = vec![0u8; n];
            e.bytes(n, buf.as_mut_ptr());
            out.extend(buf);
        }
    }
    out
}

wrap_scheme_handler_factory! {
    struct XenonSchemeFactory;

    impl SchemeHandlerFactory {
        fn create(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, _scheme_name: Option<&CefString>, request: Option<&mut Request>) -> Option<ResourceHandler> {
            let request = request?;
            let url = us(&request.url());
            let (host, path) = route(&url);
            let frame_host = frame.as_ref().map(|f| route(&us(&f.url())).0).unwrap_or_default();
            // Extensions live on xenon://ext-<id>/: their pages get their own API, never Xenon's.
            if let Some(id) = host.strip_prefix("ext-").map(String::from) {
                // The extension's own pages, a page of it opened as a document (popup, options tab; websites
                // cannot link here, see on_before_browse), or Xenon's toolbar and manager showing its icon.
                // Everything else (websites): only web_accessible_resources.
                let own = frame_host == host || request.resource_type().get_raw() as u32 == 0 || frame_host == "ui" || frame_host == "extensions";
                if path == "api/ext" {
                    let asker = frame.as_ref().filter(|f| us(&f.url()).is_empty()).map(|f| Asker { frame: (**f).clone(), ext: Some(host.clone()) });
                    if !own && asker.is_none() || us(&request.method()) != "POST" {
                        return Some(XenonResource::new(Arc::new(Mutex::new(Some(error(403, "forbidden")))), Arc::new(Mutex::new(0)), Arc::new(Mutex::new(None))));
                    }
                    let body = post_body(request);
                    let bid = browser.map(|b| b.identifier()).unwrap_or(-1);
                    return Some(XenonResource::new(Arc::new(Mutex::new(None)), Arc::new(Mutex::new(0)), Arc::new(Mutex::new(Some((format!("ext-api/{id}"), "POST".into(), body, bid, asker))))));
                }
                let reply = match crate::ext::serve(&id, &path, own) {
                    Some((mime, body)) => Reply { status: 200, mime, body, favicons: false, ext: true },
                    None => Reply { status: 404, mime: "text/plain", body: b"Not found".to_vec(), favicons: false, ext: true },
                };
                return Some(XenonResource::new(Arc::new(Mutex::new(Some(reply))), Arc::new(Mutex::new(0)), Arc::new(Mutex::new(None))));
            }
            // The translator's page works for web pages: it may read its engine and language packs, and nothing may read them but it.
            let translator = frame_host == "translate" && host == "translate" && us(&request.method()) == "GET";
            if let Some(file) = path.strip_prefix("pack/").filter(|_| translator) {
                return Some(XenonResource::new(Arc::new(Mutex::new(None)), Arc::new(Mutex::new(0)), Arc::new(Mutex::new(Some((format!("translate-pack/{file}"), "GET".into(), vec![], -1, None))))));
            }
            if (frame_host.starts_with("ext-") || frame_host == "translate") && path.starts_with("api/") || host == "translate" && !path.is_empty() && !translator {
                return Some(XenonResource::new(Arc::new(Mutex::new(Some(error(403, "forbidden")))), Arc::new(Mutex::new(0)), Arc::new(Mutex::new(None))));
            }
            let reply = if let Some(path) = path.strip_prefix("api/").map(String::from) {
                let origin = us(&request.header_by_name(Some(&cs("Origin"))));
                let asker = frame.as_ref().filter(|f| us(&f.url()).is_empty()).map(|f| Asker { frame: (**f).clone(), ext: None });
                let from_xenon = (asker.is_some() || frame.as_ref().is_some_and(|f| may_ask(&us(&f.url()), None))) && (origin.is_empty() || origin.starts_with("xenon://"));
                if !from_xenon || request.resource_type().get_raw() as u32 == 0 {
                    error(403, "forbidden")
                } else {
                    let method = us(&request.method());
                    let body = post_body(request);
                    let id = browser.map(|b| b.identifier()).unwrap_or(-1);
                    // Work happens off the IO thread (some calls wait for the UI thread or spawn sc.exe).
                    return Some(XenonResource::new(Arc::new(Mutex::new(None)), Arc::new(Mutex::new(0)), Arc::new(Mutex::new(Some((path, method, body, id, asker))))));
                }
            } else {
                static_route(&host, &path).unwrap_or_else(|| Reply { status: 404, mime: "text/html", body: b"<h1>Not found</h1>".to_vec(), favicons: false, ext: false })
            };
            Some(XenonResource::new(Arc::new(Mutex::new(Some(reply))), Arc::new(Mutex::new(0)), Arc::new(Mutex::new(None))))
        }
    }
}

type Pending = Option<(String, String, Vec<u8>, i32, Option<Asker>)>;

type PickedTx = Arc<Mutex<Option<std::sync::mpsc::Sender<Vec<String>>>>>;

wrap_run_file_dialog_callback! {
    struct FolderPicked {
        tx: PickedTx,
    }

    impl RunFileDialogCallback {
        fn on_file_dialog_dismissed(&self, file_paths: Option<&mut CefStringList>) {
            let paths: Vec<String> = file_paths.map(|l| std::mem::take(l).into_iter().collect()).unwrap_or_default();
            if let Some(tx) = self.tx.lock().unwrap().take() {
                let _ = tx.send(paths);
            }
        }
    }
}

/// A page that asks before Chromium has said which page it is: its address is still empty then, which happens to the
/// first request of a page that has just opened. Refusing would leave that page dead, so the answer waits.
struct Asker {
    frame: Frame,
    /// The extension page it has to be, or one of Xenon's own.
    ext: Option<String>,
}
// SAFETY: CEF frames are reference counted; `url` and `is_valid` may be called on any thread of the browser process.
unsafe impl Send for Asker {}

impl Asker {
    fn allowed(&self) -> bool {
        for _ in 0..150 {
            let url = us(&self.frame.url());
            if !url.is_empty() {
                return may_ask(&url, self.ext.as_deref());
            }
            if self.frame.is_valid() == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        false
    }
}

/// May the page at `url` use the API of the extension page `ext`, or else Xenon's own?
fn may_ask(url: &str, ext: Option<&str>) -> bool {
    let host = route(url).0;
    url.starts_with("xenon://") && ext.map_or(!host.starts_with("ext-") && host != "translate", |e| host == e)
}

struct SendCallback(Callback);
// SAFETY: CEF callbacks are reference counted and documented as callable from any thread.
unsafe impl Send for SendCallback {}

wrap_resource_handler! {
    struct XenonResource {
        reply: Arc<Mutex<Option<Reply>>>,
        offset: Arc<Mutex<usize>>,
        pending: Arc<Mutex<Pending>>,
    }

    impl ResourceHandler {
        fn open(&self, _request: Option<&mut Request>, handle_request: Option<&mut ::std::os::raw::c_int>, callback: Option<&mut Callback>) -> ::std::os::raw::c_int {
            let Some(handle) = handle_request else { return 0 };
            match self.pending.lock().unwrap().take() {
                None => *handle = 1,
                Some((path, method, body, id, asker)) => {
                    *handle = 0;
                    let Some(cb) = callback.map(|c| SendCallback(c.clone())) else { return 0 };
                    let slot = self.reply.clone();
                    std::thread::spawn(move || {
                        let cb = cb;
                        *slot.lock().unwrap() = Some(if asker.is_none_or(|a| a.allowed()) { api(&path, &method, &body, id) } else { error(403, "forbidden") });
                        cb.0.cont();
                    });
                }
            }
            1
        }

        fn response_headers(&self, response: Option<&mut Response>, response_length: Option<&mut i64>, _redirect_url: Option<&mut CefString>) {
            let guard = self.reply.lock().unwrap();
            let Some(reply) = guard.as_ref() else { return };
            if let Some(r) = response {
                r.set_status(reply.status);
                r.set_mime_type(Some(&cs(reply.mime)));
                r.set_charset(Some(&cs("utf-8")));
                r.set_header_by_name(Some(&cs("Cache-Control")), Some(&cs("no-store")), 1);
                r.set_header_by_name(Some(&cs("X-Content-Type-Options")), Some(&cs("nosniff")), 1);
                if reply.ext && reply.mime == "text/html" {
                    // Close to Chrome's default for extensions; eval stays allowed for importScripts.
                    r.set_header_by_name(
                        Some(&cs("Content-Security-Policy")),
                        Some(&cs("script-src 'self' 'unsafe-eval' 'wasm-unsafe-eval'; object-src 'self'; frame-ancestors 'none'")),
                        1,
                    );
                } else if reply.mime == "text/html" {
                    // Only the translator's page runs WebAssembly.
                    let wasm = if reply.body.ends_with(b"<title>Translator</title>") { " 'wasm-unsafe-eval'" } else { "" };
                    let media = if reply.favicons { "media-src blob: https:; " } else { "" }; // the Music panel
                    let img = if reply.favicons { "img-src 'self' data: https: http: xenon:" } else { "img-src 'self' data:" };
                    r.set_header_by_name(
                        Some(&cs("Content-Security-Policy")),
                        Some(&cs(&format!("default-src 'self'; script-src 'self' 'unsafe-inline'{wasm}; style-src 'self' 'unsafe-inline'; {img}; connect-src 'self'; {media}frame-ancestors 'none'"))),
                        1,
                    );
                }
            }
            if let Some(len) = response_length {
                *len = reply.body.len() as i64;
            }
        }

        fn read(&self, data_out: *mut u8, bytes_to_read: ::std::os::raw::c_int, bytes_read: Option<&mut ::std::os::raw::c_int>, _callback: Option<&mut ResourceReadCallback>) -> ::std::os::raw::c_int {
            let guard = self.reply.lock().unwrap();
            let Some(reply) = guard.as_ref() else { return 0 };
            let mut off = self.offset.lock().unwrap();
            let n = (reply.body.len() - *off).min(bytes_to_read.max(0) as usize);
            if n == 0 {
                if let Some(b) = bytes_read { *b = 0; }
                return 0;
            }
            // SAFETY: CEF guarantees data_out has room for bytes_to_read bytes.
            unsafe { std::ptr::copy_nonoverlapping(reply.body[*off..].as_ptr(), data_out, n) };
            *off += n;
            if let Some(b) = bytes_read { *b = n as i32; }
            1
        }

        fn cancel(&self) {}
    }
}

// ---------------------------------------------------------------- HTTP via Chromium's network stack

type Done = Arc<Mutex<Option<Box<dyn FnOnce(Vec<u8>) + Send>>>>;

/// GET `url` with Chromium's network stack (global profile); `done` gets the body on HTTP 200.
pub fn http_get(url: &str, done: impl FnOnce(Vec<u8>) + Send + 'static) {
    let Some(mut req) = request_create() else { return };
    req.set_url(Some(&cs(url)));
    req.set_method(Some(&cs("GET")));
    let mut client = HttpGet::new(Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Some(Box::new(done)))));
    let _ = urlrequest_create(Some(&mut req), Some(&mut client), None);
}

wrap_urlrequest_client! {
    struct HttpGet {
        buf: Arc<Mutex<Vec<u8>>>,
        done: Done,
    }

    impl UrlrequestClient {
        fn on_download_data(&self, _request: Option<&mut Urlrequest>, data: *const u8, data_length: usize) {
            // SAFETY: CEF passes a valid buffer of data_length bytes.
            let chunk = unsafe { std::slice::from_raw_parts(data, data_length) };
            let mut b = self.buf.lock().unwrap();
            if b.len() < 64 * 1024 * 1024 {
                b.extend_from_slice(chunk);
            }
        }

        fn on_request_complete(&self, request: Option<&mut Urlrequest>) {
            let ok = request.and_then(|r| r.response()).is_some_and(|resp| resp.status() == 200);
            if ok {
                if let Some(f) = self.done.lock().unwrap().take() {
                    f(std::mem::take(&mut *self.buf.lock().unwrap()));
                }
            }
        }
    }
}

/// Refresh filter lists older than 4 days (or all, if forced).
pub fn update_filter_lists(force: bool) {
    let dirs = [crate::profile_root().join("lists"), crate::install_dir().join("lists")];
    for (name, url) in shields::LISTS.iter().map(|l| (l.1, l.2)).chain([shields::RESOURCES]) {
        // Fresh if the downloaded or the bundled copy is younger than 4 days.
        let fresh = dirs.iter().any(|d| {
            std::fs::metadata(d.join(name))
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age.as_secs() < 4 * 24 * 3600)
        });
        if fresh && !force {
            continue;
        }
        let name = name.to_string();
        http_get(url, move |body| {
            if shields::store_downloaded_list(&name, &String::from_utf8_lossy(&body)) {
                shields::reload();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_may_ask() {
        assert!(may_ask("xenon://welcome/", None) && may_ask("xenon://ui/menu", None));
        assert!(!may_ask("https://example.com/?xenon://ui", None) && !may_ask("about:blank", None) && !may_ask("", None));
        assert!(!may_ask("xenon://ext-abc/popup.html", None) && !may_ask("xenon://translate/", None));
        assert!(may_ask("xenon://ext-abc/popup.html", Some("ext-abc")) && !may_ask("xenon://ext-other/", Some("ext-abc")) && !may_ask("xenon://ui/", Some("ext-abc")));
    }

    #[test]
    fn routes_and_encoding() {
        assert_eq!(route("xenon://settings/#shields"), ("settings".into(), "".into()));
        assert_eq!(route("xenon://ui/api/ui"), ("ui".into(), "api/ui".into()));
        assert_eq!(route("xenon://Start?x=1"), ("start".into(), "".into()));
        assert_eq!(url_encode("a b&c"), "a%20b%26c");
        assert!(static_route("start", "assets/style.css").is_some());
        assert!(static_route("ui", "popup").is_some_and(|r| r.favicons));
        assert!(static_route("passwords", "").is_some_and(|r| !r.favicons));
        assert!(static_route("nope", "").is_none());
    }

    #[test]
    fn api_rejects_bad_requests() {
        settings::test_init();
        assert_eq!(api("settings", "GET", b"{}", 1).status, 405);
        assert_eq!(api("action/nope", "POST", b"{}", 1).status, 400);
        assert_eq!(api("action/open", "POST", br#"{"url":"javascript:alert(1)"}"#, 1).status, 400);
        assert_eq!(api("action/download_delete_file", "POST", br#"{"path":"/etc/passwd"}"#, 1).status, 400);
        assert_eq!(api("action/vault_list", "POST", b"{}", 1).status, 400, "locked vault");
    }
}
