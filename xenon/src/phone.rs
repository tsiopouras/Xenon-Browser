//! Xenon on your phone: pairing by QR code, and what the two tell each other (over `pair`). The PC keeps the merged
//! bookmarks; open tabs go both ways; passwords only go to the phone, only if you allowed it, and only while the vault is open.

use crate::{pair, shell, store, vault, winintegration};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as J};
use std::sync::Mutex;

const FILE: &str = "phone.json";

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
struct Saved {
    /// Encrypted for this Windows account where Windows offers that; else as it is, in a file only you can read.
    key: String,
    sealed: bool,
    name: String,
    at: u64,
    tabs: Vec<(String, String)>,
    passwords: bool,
}

static SAVED: Mutex<Option<Saved>> = Mutex::new(None);
static SERVER: Mutex<Option<pair::Server>> = Mutex::new(None);

fn with<R>(save: bool, f: impl FnOnce(&mut Saved) -> R) -> R {
    let mut g = SAVED.lock().unwrap();
    let s = g.get_or_insert_with(|| std::fs::read(crate::profile_root().join(FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default());
    let r = f(s);
    if save {
        store::write_atomic(FILE, &serde_json::to_vec(s).unwrap_or_default());
        #[cfg(unix)]
        let _ = std::fs::set_permissions(crate::profile_root().join(FILE), std::os::unix::fs::PermissionsExt::from_mode(0o600));
    }
    r
}

fn key() -> Option<[u8; 32]> {
    let (k, sealed) = with(false, |s| (vault::unhex(&s.key).ok(), s.sealed));
    if sealed { winintegration::unprotect(&k?) } else { k }?.try_into().ok()
}

/// At start, and after pairing: listen while a phone is paired. Never without one.
pub fn start() -> Result<(), String> {
    let mut g = SERVER.lock().unwrap();
    *g = None;
    let Some(key) = key() else { return Ok(()) };
    // The old one lets go of the port a moment after it was told to stop.
    let mut r = Err(String::new());
    for _ in 0..10 {
        r = pair::serve(pair::PORT, key, |q| exchange(&serde_json::from_slice(&q).unwrap_or_default()).to_string().into_bytes());
        if r.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    *g = Some(r?);
    Ok(())
}

/// A new key; a phone paired before is no longer known. Returns what the QR code says.
pub fn pair() -> Result<String, String> {
    let ip = pair::own_address().ok_or("This PC is not on a network.")?;
    let key = pair::new_key();
    let sealed = winintegration::protect(&key);
    with(true, |s| *s = Saved { sealed: sealed.is_some(), key: vault::hex(sealed.as_deref().unwrap_or(&key)), passwords: s.passwords, ..Default::default() });
    start()?;
    Ok(pair::link(ip, pair::PORT, &key))
}

pub fn forget() {
    with(true, |s| *s = Saved::default());
    *SERVER.lock().unwrap() = None;
}

pub fn set_passwords(on: bool) {
    with(true, |s| s.passwords = on);
}

pub fn status() -> J {
    with(false, |s| json!({"paired": !s.key.is_empty(), "name": s.name, "at": s.at, "tabs": s.tabs.len(), "passwords": s.passwords}))
}

/// Tabs open on the phone the last time it was in touch: address and title.
pub fn tabs() -> Vec<(String, String)> {
    with(false, |s| s.tabs.clone())
}

fn web(url: &str) -> bool {
    (url.starts_with("http://") || url.starts_with("https://")) && url.len() < 4000
}

fn pairs(v: &J) -> Vec<(String, String)> {
    v.as_array().into_iter().flatten().filter_map(|x| Some((x["u"].as_str().filter(|u| web(u))?.to_string(), x["t"].as_str().unwrap_or("").chars().take(300).collect()))).take(20_000).collect()
}

fn list(v: impl IntoIterator<Item = (String, String)>) -> J {
    v.into_iter().map(|(u, t)| json!({"u": u, "t": t})).collect()
}

fn computer() -> String {
    let n = std::env::var("COMPUTERNAME").ok().or_else(|| std::fs::read_to_string("/etc/hostname").ok()).unwrap_or_default();
    if n.trim().is_empty() { "PC".into() } else { n.trim().into() }
}

fn exchange(q: &J) -> J {
    if q["v"] != 1 {
        return json!({"error": "Update Xenon on both, your PC and your phone."});
    }
    let phone = pairs(&q["bookmarks"]);
    let urls: Vec<String> = phone.iter().map(|p| p.0.clone()).collect();
    let base: Vec<String> = q["base"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
    let all = store::bookmarks(|b| {
        let pc: Vec<String> = b.flat().into_iter().filter_map(|x| x.url).collect();
        let (add, remove) = pair::merge(&pc, &urls, &base);
        for u in add {
            let title = phone.iter().find(|p| p.0 == *u).map_or("", |p| &p.1);
            let _ = b.add(store::OTHER, if title.is_empty() { u } else { title }, Some(u));
        }
        for u in remove {
            if let Some(id) = b.find_url(u) {
                b.delete(id);
            }
        }
        b.flat().into_iter().filter_map(|x| Some((x.url.filter(|u| web(u))?, x.title))).collect::<Vec<_>>()
    });
    let allowed = with(true, |s| {
        s.name = q["name"].as_str().unwrap_or("Phone").chars().filter(|c| !c.is_control()).take(60).collect();
        s.at = store::now();
        s.tabs = pairs(&q["tabs"]).into_iter().take(200).collect();
        s.passwords
    });
    crate::app::on_ui(shell::refresh_all);
    let mut a = json!({"bookmarks": list(all), "tabs": list(shell::on_ui_open_tabs()), "name": computer()});
    if allowed && q["passwords"] == true {
        match vault::list("") {
            Ok(l) => a["logins"] = l.into_iter().map(|(l, _)| json!({"o": l.origin, "n": l.username, "p": l.password, "c": l.totp})).collect(),
            Err(_) => a["locked"] = json!(true),
        }
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_websites_come_in() {
        let v = json!([{"u": "https://a.test/", "t": "A"}, {"u": "javascript:alert(1)", "t": "x"}, {"u": "xenon://settings"}, {}]);
        assert_eq!(pairs(&v), vec![("https://a.test/".to_string(), "A".to_string())]);
    }
}
