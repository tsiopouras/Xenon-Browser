//! The few settings `shields.rs` reads. Kotlin keeps them and sends them as JSON.

use serde_json::Value as J;
use std::sync::Mutex;

#[derive(Clone, PartialEq)]
pub struct Settings {
    pub shields: bool,
    pub allowlist: Vec<String>,
    pub custom_rules: String,
    pub list_ads: bool,
    pub list_trackers: bool,
    pub list_malware: bool,
    pub list_cookies: bool,
    pub blocked_ads: u64,
    pub blocked_trackers: u64,
    pub blocked_malware: u64,
}

impl Settings {
    const DEFAULT: Settings = Settings {
        shields: true,
        allowlist: vec![],
        custom_rules: String::new(),
        list_ads: true,
        list_trackers: true,
        list_malware: true,
        list_cookies: true,
        blocked_ads: 0,
        blocked_trackers: 0,
        blocked_malware: 0,
    };

    pub fn is_allowlisted(&self, host: &str) -> bool {
        self.allowlist.iter().any(|a| host == a || host.ends_with(&format!(".{a}")))
    }
}

static NOW: Mutex<Settings> = Mutex::new(Settings::DEFAULT);

pub fn get() -> Settings {
    NOW.lock().unwrap().clone()
}

pub fn update(f: impl FnOnce(&mut Settings)) {
    f(&mut NOW.lock().unwrap());
}

/// Take over what the JSON has, the default for the rest. Returns whether the lists have to be built again.
pub fn set(json: &str) -> bool {
    let v: J = serde_json::from_str(json).unwrap_or_default();
    let on = |k: &str| v[k].as_bool().unwrap_or(true);
    let mut s = NOW.lock().unwrap();
    let old = s.clone();
    *s = Settings {
        shields: on("shields"),
        allowlist: v["allowlist"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect(),
        custom_rules: v["custom_rules"].as_str().unwrap_or("").into(),
        list_ads: on("list_ads"),
        list_trackers: on("list_trackers"),
        list_malware: on("list_malware"),
        list_cookies: on("list_cookies"),
        ..*s
    };
    (old.list_ads, old.list_trackers, old.list_malware, old.list_cookies, &old.custom_rules) != (s.list_ads, s.list_trackers, s.list_malware, s.list_cookies, &s.custom_rules)
}

pub fn host_of(url: &str) -> Option<String> {
    let host = url.split_once("://")?.1.split(['/', '?', '#']).next()?;
    let host = host.rsplit_once('@').map_or(host, |h| h.1);
    let host = if host.starts_with('[') { host } else { host.split(':').next()? };
    (!host.is_empty()).then(|| host.trim_start_matches("www.").to_ascii_lowercase())
}
