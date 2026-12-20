//! Xenon's own settings (xenon.json in the profile root). Browser data that
//! Chromium already manages (bookmarks, history, passwords...) stays in Chromium's
//! profile; this file only holds what Xenon adds on top.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub first_run_done: bool,
    /// "google" | "bing" | "duckduckgo" | "brave" | "startpage" | "custom"
    pub search_engine: String,
    /// Custom engine URL with %s for the query.
    pub custom_search_url: String,
    pub search_suggestions: bool,
    /// "start" | "restore" | "urls" | "blank"
    pub startup: String,
    pub startup_urls: Vec<String>,
    pub homepage: String,
    pub show_home_button: bool,
    /// New-tab page: "start" (Xenon start page) | "blank"
    pub new_tab: String,
    pub start_clock: bool,
    pub start_top_sites: bool,
    pub start_bookmarks: bool,
    /// "system" | "light" | "dark"
    pub theme: String,
    /// "#rrggbb", empty = default
    pub accent: String,
    pub show_bookmarks_bar: bool,
    pub shields: bool,
    pub list_ads: bool,
    pub list_trackers: bool,
    pub list_malware: bool,
    pub custom_rules: String,
    pub allowlist: Vec<String>,
    pub ask_download: bool,
    pub download_dir: String,
    pub memory_saver: bool,
    pub hardware_acceleration: bool,
    pub block_third_party_cookies: bool,
    pub webrtc_protect: bool,
    /// User shortcut overrides: "Ctrl+Shift+X" -> action name ("none" disables).
    pub shortcuts: BTreeMap<String, String>,
    /// Selected WireGuard config file name (in <profile>/vpn).
    pub vpn_config: String,
    pub blocked_ads: u64,
    pub blocked_trackers: u64,
    pub blocked_malware: u64,
    pub top_sites: Vec<TopSite>,
    pub compact: bool,
    /// Tabs stay hidden until the mouse reaches the toolbar (top) or the left edge (side).
    pub autohide_tabs: bool,
    /// Opt-in: ask GitHub once a day whether a newer Xenon exists.
    pub check_updates: bool,
    pub vertical_tabs: bool,
    pub reduced_motion: bool,
    pub unload_after_minutes: u64,
    pub history_days: u64,
    pub vault_lock_minutes: u64,
    pub do_not_track: bool,
    /// Render light-only websites dark (Chromium auto-dark mode), per tab, live.
    pub force_dark_pages: bool,
    /// Remove tracking parameters (utm_*, fbclid, gclid...) from every navigation.
    pub strip_tracking_params: bool,
    /// Let Chromium download components from Google (Widevine DRM, certificate revocation list).
    pub google_components: bool,
    /// Sites excluded from forced dark mode.
    pub dark_exceptions: Vec<String>,
    /// origin -> [(permission bits, allowed)]; media permissions are stored shifted left by 24.
    pub site_permissions: BTreeMap<String, Vec<(u32, bool)>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TopSite {
    pub host: String,
    pub url: String,
    pub title: String,
    pub visits: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            first_run_done: false,
            search_engine: "duckduckgo".into(),
            custom_search_url: String::new(),
            search_suggestions: true,
            startup: "start".into(),
            startup_urls: vec![],
            homepage: "xenon://start".into(),
            show_home_button: false,
            new_tab: "start".into(),
            start_clock: true,
            start_top_sites: true,
            start_bookmarks: false,
            theme: "system".into(),
            accent: String::new(),
            show_bookmarks_bar: false,
            shields: true,
            list_ads: true,
            list_trackers: true,
            list_malware: true,
            custom_rules: String::new(),
            allowlist: vec![],
            ask_download: false,
            download_dir: String::new(),
            memory_saver: true,
            hardware_acceleration: true,
            block_third_party_cookies: true,
            webrtc_protect: true,
            shortcuts: BTreeMap::new(),
            vpn_config: String::new(),
            blocked_ads: 0,
            blocked_trackers: 0,
            blocked_malware: 0,
            top_sites: vec![],
            compact: false,
            autohide_tabs: false,
            check_updates: false,
            vertical_tabs: false,
            reduced_motion: false,
            unload_after_minutes: 30,
            history_days: 90,
            vault_lock_minutes: 15,
            do_not_track: false,
            force_dark_pages: false,
            strip_tracking_params: true,
            google_components: false,
            dark_exceptions: vec![],
            site_permissions: BTreeMap::new(),
        }
    }
}

pub const SEARCH_ENGINES: &[(&str, &str, &str)] = &[
    ("google", "Google", "https://www.google.com/search?q=%s"),
    ("bing", "Bing", "https://www.bing.com/search?q=%s"),
    ("duckduckgo", "DuckDuckGo", "https://duckduckgo.com/?q=%s"),
    ("brave", "Brave Search", "https://search.brave.com/search?q=%s"),
    ("startpage", "Startpage", "https://www.startpage.com/do/search?q=%s"),
];

impl Settings {
    pub fn search_url(&self) -> String {
        if self.search_engine == "custom" && self.custom_search_url.contains("%s") {
            return self.custom_search_url.clone();
        }
        SEARCH_ENGINES
            .iter()
            .find(|e| e.0 == self.search_engine)
            .unwrap_or(&SEARCH_ENGINES[2])
            .2
            .to_string()
    }

    pub fn is_allowlisted(&self, host: &str) -> bool {
        self.allowlist
            .iter()
            .any(|a| host == a || host.ends_with(&format!(".{a}")))
    }

    pub fn record_visit(&mut self, url: &str, title: &str) {
        let Some(host) = host_of(url) else { return };
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return;
        }
        if let Some(s) = self.top_sites.iter_mut().find(|s| s.host == host) {
            s.visits += 1;
            if !title.is_empty() {
                s.title = title.to_string();
            }
        } else {
            self.top_sites.push(TopSite {
                host: host.clone(),
                url: format!("{}://{}/", if url.starts_with("https") { "https" } else { "http" }, host),
                title: if title.is_empty() { host.clone() } else { title.to_string() },
                visits: 1,
            });
        }
        self.top_sites.sort_by(|a, b| b.visits.cmp(&a.visits));
        self.top_sites.truncate(24);
    }
}

/// Host part of an http(s) URL without "www.".
pub fn host_of(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit_once('@').map_or(host, |h| h.1);
    let host = if host.starts_with('[') { host } else { host.split(':').next()? };
    if host.is_empty() {
        return None;
    }
    Some(host.trim_start_matches("www.").to_ascii_lowercase())
}

struct Store {
    path: PathBuf,
    settings: Settings,
}

static STORE: OnceLock<Mutex<Store>> = OnceLock::new();

pub fn init(profile_root: &Path) {
    let path = profile_root.join("xenon.json");
    let settings = std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let _ = STORE.set(Mutex::new(Store { path, settings }));
}

pub fn get() -> Settings {
    STORE.get().map(|s| s.lock().unwrap().settings.clone()).unwrap_or_default()
}

/// Mutate and persist (atomic write via temp file + rename so a crash never truncates it).
pub fn update(f: impl FnOnce(&mut Settings)) -> Settings {
    let Some(store) = STORE.get() else { return Settings::default() };
    let mut s = store.lock().unwrap();
    f(&mut s.settings);
    if let Ok(json) = serde_json::to_vec_pretty(&s.settings) {
        let tmp = s.path.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &s.path);
        }
    }
    s.settings.clone()
}

/// Mutate in memory only (hot paths like page loads); persisted by the next `flush`/`update`.
pub fn update_quiet(f: impl FnOnce(&mut Settings)) {
    if let Some(store) = STORE.get() {
        f(&mut store.lock().unwrap().settings);
    }
}

pub fn flush() {
    update(|_| {});
}

/// Tests that mutate the global settings hold this lock.
#[cfg(test)]
pub static TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
pub fn test_init() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let d = std::env::temp_dir().join(format!("xenon-test-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        init(&d);
        d
    })
    .clone()
}

/// Apply a JSON patch coming from the settings page. Unknown keys and wrong types are rejected.
pub fn patch(json: &serde_json::Value) -> Result<Settings, String> {
    let mut current = serde_json::to_value(get()).map_err(|e| e.to_string())?;
    let obj = json.as_object().ok_or("expected object")?;
    for (k, v) in obj {
        if matches!(k.as_str(), "blocked_ads" | "blocked_trackers" | "blocked_malware" | "top_sites") {
            continue;
        }
        let slot = current.get_mut(k).ok_or(format!("unknown setting {k}"))?;
        if std::mem::discriminant(slot) != std::mem::discriminant(v) {
            return Err(format!("wrong type for {k}"));
        }
        *slot = v.clone();
    }
    let new: Settings = serde_json::from_value(current).map_err(|e| e.to_string())?;
    Ok(update(|s| *s = new))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts() {
        assert_eq!(host_of("https://www.Example.com/a?b").as_deref(), Some("example.com"));
        assert_eq!(host_of("http://user@site.org:8080/").as_deref(), Some("site.org"));
        assert_eq!(host_of("xenon://start").as_deref(), Some("start"));
        assert_eq!(host_of("nothing"), None);
    }

    #[test]
    fn allowlist_matches_subdomains_only() {
        let s = Settings { allowlist: vec!["example.com".into()], ..Default::default() };
        assert!(s.is_allowlisted("example.com"));
        assert!(s.is_allowlisted("news.example.com"));
        assert!(!s.is_allowlisted("badexample.com"));
    }

    #[test]
    fn top_sites_rank_by_visits() {
        let mut s = Settings::default();
        s.record_visit("https://a.com/x", "A");
        s.record_visit("https://b.com/", "B");
        s.record_visit("https://b.com/y", "B2");
        s.record_visit("chrome://settings", "");
        assert_eq!(s.top_sites.len(), 2);
        assert_eq!(s.top_sites[0].host, "b.com");
        assert_eq!(s.top_sites[0].visits, 2);
    }

    #[test]
    fn search_urls() {
        let mut s = Settings::default();
        assert!(s.search_url().contains("duckduckgo"));
        s.search_engine = "custom".into();
        s.custom_search_url = "https://x.test/?q=%s".into();
        assert_eq!(s.search_url(), "https://x.test/?q=%s");
    }

    #[test]
    fn patch_rejects_bad_input() {
        let dir = test_init();
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert!(patch(&serde_json::json!({"shields": "yes"})).is_err());
        assert!(patch(&serde_json::json!({"nope": 1})).is_err());
        let s = patch(&serde_json::json!({"shields": false, "blocked_ads": 99})).unwrap();
        assert!(!s.shields);
        assert_eq!(s.blocked_ads, 0);
        let reread: Settings = serde_json::from_slice(&std::fs::read(dir.join("xenon.json")).unwrap()).unwrap();
        assert!(!reread.shields);
        update(|s| s.shields = true);
    }
}
