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
    pub search_suggestions: bool,
    /// "start" | "restore" | "urls" | "blank"
    pub startup: String,
    pub startup_urls: Vec<String>,
    pub homepage: String,
    pub show_home_button: bool,
    /// New-tab page: "start" (Xenon start page) | "blank"
    pub new_tab: String,
    pub start_clock: bool,
    /// The window's colour ("#rrggbb" or empty), and a number that changes with the start page's picture (0 = none).
    pub tint: String,
    pub start_picture: u64,
    /// The supporter pack (supporter.rs): a living theme ("day", "music"), the start page's scene, clock and layout, the icon.
    pub supporter_key: String,
    pub supporter_pass: String,
    pub living: String,
    pub start_scene: String,
    pub clock_style: String,
    pub start_layout: String,
    pub app_icon: String,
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
    /// Hide cookie pop-ups.
    pub list_cookies: bool,
    pub custom_rules: String,
    pub allowlist: Vec<String>,
    /// Focus mode: the sites that do not open, how long it lasts and when it ends (unix time, 0 = off).
    pub focus_sites: Vec<String>,
    pub focus_minutes: u64,
    pub focus_until: u64,
    pub ask_download: bool,
    pub download_dir: String,
    pub memory_saver: bool,
    pub hardware_acceleration: bool,
    pub block_third_party_cookies: bool,
    pub webrtc_protect: bool,
    /// Open every site over https; ask before going on without it.
    pub https_only: bool,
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
    /// On unless switched off, and never before the welcome screens asked: once a day, ask Xenon's download site for a newer version and download it.
    pub check_updates: bool,
    /// Noise in canvas/WebGL/audio readouts, per site and session (fingerprinting protection).
    pub fingerprint_noise: bool,
    /// Send Global Privacy Control (Sec-GPC: 1 and navigator.globalPrivacyControl).
    pub global_privacy_control: bool,
    /// Text typed into pages is written to disk, to be back after a restart.
    pub restore_text: bool,
    /// Delete cookies when Xenon closes, and caches and site storage before the next start.
    pub clear_on_exit: bool,
    /// Files websites had Xenon keep (images, scripts, fonts) are deleted when it closes: they can be used like a cookie.
    pub clear_cache_on_exit: bool,
    /// Who is asked for the addresses of websites, encrypted: "quad9" | "mullvad" | "cloudflare"; "system": like other programs.
    pub dns: String,
    /// Everything against tracking, also what is noticeable: signed out at every close, websites see UTC as the time zone.
    pub max_privacy: bool,
    /// The code of Rustify's bridge on this computer, for the Music panel.
    pub rustify_code: String,
    /// Ctrl+Tab jumps to the most recently used tab instead of the next one.
    pub ctrl_tab_recent: bool,
    pub vertical_tabs: bool,
    /// Side tabs on the right edge instead of the left.
    pub tabs_right: bool,
    /// Side tabs as a column of icons that opens to full width on hover.
    pub tabs_icons: bool,
    /// The active tab sits under a glass pane that glides between tabs.
    pub liquid_tab: bool,
    pub reduced_motion: bool,
    pub unload_after_minutes: u64,
    /// Unload background tabs while Xenon as a whole uses more than this; 0 = no limit.
    pub memory_limit_gb: u64,
    /// Close tabs not opened for this many days and list them under History; 0 = never.
    pub tidy_days: u64,
    pub history_days: u64,
    pub vault_lock_minutes: u64,
    /// Reader mode: "auto" (like Xenon) | "light" | "sepia" | "dark".
    pub reader_theme: String,
    pub reader_size: u32,
    /// 0 = narrow, 1 = medium, 2 = wide.
    pub reader_width: u32,
    pub reader_sans: bool,
    /// Listen to this page: the speed and the voice (empty: the system's own choice).
    pub listen_rate: f64,
    pub listen_voice: String,
    /// Language to translate pages into ("de"); empty: the one Windows is in.
    pub translate_to: String,
    /// Languages the user chose to have translated without asking.
    pub translate_always: Vec<String>,
    pub do_not_track: bool,
    /// Render light-only websites dark (Chromium auto-dark mode), per tab, live.
    pub force_dark_pages: bool,
    /// Remove tracking parameters (utm_*, fbclid, gclid...) from every navigation.
    pub strip_tracking_params: bool,
    /// Let Chromium download components from Google (Widevine DRM, certificate revocation list).
    pub google_components: bool,
    /// Sites excluded from forced dark mode.
    pub dark_exceptions: Vec<String>,
    /// Sites forgotten when their last tab closes -> origins to clear (see forget.rs).
    pub forget_sites: BTreeMap<String, Vec<String>>,
    /// More accounts besides the main one, and removed ones whose folder is still to be deleted.
    pub accounts: Vec<crate::accounts::Account>,
    pub accounts_removed: Vec<u32>,
    /// Site -> how the user made it look (restyle.rs).
    pub restyle: BTreeMap<String, crate::restyle::Style>,
    /// Hold the right mouse button and drag.
    pub mouse_gestures: bool,
    /// Changed gestures: directions ("DR") -> action name ("none" = nothing).
    pub gestures: BTreeMap<String, String>,
    /// Sites that keep the right mouse button for themselves.
    pub gesture_exceptions: Vec<String>,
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
            search_suggestions: false,
            startup: "start".into(),
            startup_urls: vec![],
            homepage: "xenon://start".into(),
            show_home_button: false,
            new_tab: "start".into(),
            start_clock: true,
            tint: String::new(),
            start_picture: 0,
            supporter_key: String::new(),
            supporter_pass: String::new(),
            living: String::new(),
            start_scene: String::new(),
            clock_style: String::new(),
            start_layout: String::new(),
            app_icon: String::new(),
            start_top_sites: true,
            start_bookmarks: false,
            theme: "system".into(),
            accent: String::new(),
            show_bookmarks_bar: false,
            shields: true,
            list_ads: true,
            list_trackers: true,
            list_malware: true,
            list_cookies: true,
            custom_rules: String::new(),
            allowlist: vec![],
            focus_sites: ["youtube.com", "instagram.com", "tiktok.com", "facebook.com", "x.com", "reddit.com", "twitch.tv", "netflix.com"].map(String::from).to_vec(),
            focus_minutes: 25,
            focus_until: 0,
            ask_download: false,
            download_dir: String::new(),
            memory_saver: true,
            hardware_acceleration: true,
            block_third_party_cookies: true,
            webrtc_protect: true,
            https_only: true,
            shortcuts: BTreeMap::new(),
            vpn_config: String::new(),
            blocked_ads: 0,
            blocked_trackers: 0,
            blocked_malware: 0,
            top_sites: vec![],
            compact: false,
            autohide_tabs: false,
            check_updates: true,
            fingerprint_noise: true,
            global_privacy_control: true,
            restore_text: true,
            clear_on_exit: false,
            clear_cache_on_exit: true,
            dns: "quad9".into(),
            max_privacy: false,
            rustify_code: String::new(),
            ctrl_tab_recent: false,
            vertical_tabs: false,
            tabs_right: false,
            tabs_icons: false,
            liquid_tab: true,
            reduced_motion: false,
            unload_after_minutes: 30,
            memory_limit_gb: 0,
            tidy_days: 0,
            history_days: 90,
            vault_lock_minutes: 15,
            reader_theme: "auto".into(),
            reader_size: 20,
            reader_width: 1,
            reader_sans: false,
            listen_rate: 1.0,
            listen_voice: String::new(),
            translate_to: String::new(),
            translate_always: vec![],
            do_not_track: false,
            force_dark_pages: false,
            strip_tracking_params: true,
            google_components: false,
            dark_exceptions: vec![],
            forget_sites: BTreeMap::new(),
            accounts: vec![],
            accounts_removed: vec![],
            restyle: BTreeMap::new(),
            mouse_gestures: false,
            gestures: BTreeMap::new(),
            gesture_exceptions: vec![],
            site_permissions: BTreeMap::new(),
        }
    }
}

/// Xenon searches with Google; Tor windows use DuckDuckGo's onion service (it never leaves Tor).
pub const SEARCH_URL: &str = "https://www.google.com/search?q=%s";
pub const TOR_SEARCH_URL: &str = "https://duckduckgogg42xjoc72x3sjasowoarfbgcmvfimaftt6twagswzczad.onion/?q=%s";

/// The search URL template for a window: Google, or DuckDuckGo over Tor in Tor windows.
pub fn search_url(tor: bool) -> &'static str {
    if tor { TOR_SEARCH_URL } else { SEARCH_URL }
}

/// The engine's name, for "Search … for".
pub fn search_name(tor: bool) -> &'static str {
    if tor { "DuckDuckGo" } else { "Google" }
}

impl Settings {
    /// Cookies and site data go when Xenon closes.
    pub fn signs_out(&self) -> bool {
        self.clear_on_exit || self.max_privacy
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
    let mut settings = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    crate::supporter::check(&mut settings);
    let _ = STORE.set(Mutex::new(Store { path, settings }));
}

pub fn get() -> Settings {
    STORE.get().map(|s| s.lock().unwrap().settings.clone()).unwrap_or_default()
}

/// Mutate and persist (atomic write via temp file + rename so a crash never truncates it).
pub fn update(f: impl FnOnce(&mut Settings)) -> Settings {
    let Some(store) = STORE.get() else { return Settings::default() };
    let mut s = store.lock().unwrap();
    let before = crate::sync::on().then(|| s.settings.clone());
    f(&mut s.settings);
    if let Ok(json) = serde_json::to_vec_pretty(&s.settings) {
        let tmp = s.path.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &s.path);
        }
    }
    if let Some(b) = before {
        crate::sync::settings_changed(&b, &s.settings);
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
        if matches!(k.as_str(), "blocked_ads" | "blocked_trackers" | "blocked_malware" | "top_sites" | "forget_sites" | "accounts" | "accounts_removed" | "restyle" | "supporter_key" | "supporter_pass") {
            continue;
        }
        let slot = current.get_mut(k).ok_or(format!("unknown setting {k}"))?;
        if std::mem::discriminant(slot) != std::mem::discriminant(v) {
            return Err(format!("wrong type for {k}"));
        }
        *slot = v.clone();
    }
    let mut new: Settings = serde_json::from_value(current).map_err(|e| e.to_string())?;
    if crate::supporter::check(&mut new) {
        return Err("This is part of the supporter pack.".into());
    }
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
        assert!(search_url(false).starts_with("https://www.google.com/"));
        assert!(search_url(true).contains(".onion/"));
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
