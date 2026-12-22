//! "Save for offline": a page with its pictures and styles in one file (MHTML, Chromium's own format, in which nothing
//! runs), kept in the profile and listed on xenon://offline. When a page cannot be reached and there is a copy, Xenon
//! offers it.

use crate::app::{cs, on_ui, us};
use crate::shell::{self, InfobarData, Kind};
use crate::{cdp, store};
use cef::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value as J, json};
use std::path::PathBuf;
use std::sync::Mutex;

const FILE: &str = "offline.json";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Copy {
    pub id: u64,
    pub url: String,
    pub title: String,
    pub size: u64,
    pub time: u64,
}

static COPIES: Mutex<Option<Vec<Copy>>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Vec<Copy>) -> R) -> R {
    let mut c = COPIES.lock().unwrap();
    f(c.get_or_insert_with(|| store::read(FILE).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()))
}

fn save_list(list: &[Copy]) {
    if let Ok(b) = serde_json::to_vec(list) {
        store::write_atomic(FILE, &b);
    }
}

fn dir() -> PathBuf {
    crate::profile_root().join("offline")
}

fn file(id: u64) -> PathBuf {
    dir().join(format!("{id}.mhtml"))
}

fn plain(url: &str) -> &str {
    url.split('#').next().unwrap_or(url)
}

pub fn all() -> Vec<Copy> {
    with(|c| c.iter().rev().cloned().collect())
}

/// The copy that is open at this file:// address.
pub fn at(url: &str) -> Option<Copy> {
    let id: u64 = url.strip_prefix("file://")?.split('#').next()?.strip_suffix(".mhtml")?.rsplit(['/', '\\']).next()?.parse().ok()?;
    with(|c| c.iter().find(|c| c.id == id).cloned()).filter(|c| address(c.id) == plain(url))
}

/// file:///C:/Users/... or file:///home/...
fn address(id: u64) -> String {
    let path = file(id).to_string_lossy().replace('\\', "/");
    let parts: Vec<String> = path.split('/').map(|p| if p.len() == 2 && p.ends_with(':') { p.to_string() } else { crate::pages::url_encode(p) }).collect();
    format!("file:///{}", parts.join("/").trim_start_matches('/'))
}

/// Keep the page that is open.
pub fn save(win_id: u32, b: &Browser) {
    // `ok` offers a button that opens the list.
    let toast = move |t: &str, ok: bool| shell::set_toast(win_id, json!({"text": t, "ok": ok, "url": "xenon://offline"}));
    if shell::kind_of_browser(b) != Kind::Normal {
        return toast("Pages are only kept in normal windows", false);
    }
    let url = b.main_frame().map(|f| us(&f.url())).unwrap_or_default();
    if !url.starts_with("http") {
        return toast("Open a website first", false);
    }
    let title = shell::title_of(b);
    cdp::ask(b, "Page.captureSnapshot", json!({"format": "mhtml"}), 60_000, move |answer| {
        let Some(J::String(data)) = answer.map(|mut a| a["data"].take()) else { return toast("This page could not be saved", false) };
        std::thread::spawn(move || {
            let id = with(|c| c.iter().map(|c| c.id).max().unwrap_or(0) + 1);
            let done = std::fs::create_dir_all(dir()).and_then(|_| std::fs::write(file(id), &data));
            if done.is_ok() {
                let old = with(|c| {
                    // A newer copy takes the place of the older one.
                    let old: Vec<u64> = c.extract_if(.., |c| c.url == plain(&url)).map(|c| c.id).collect();
                    c.push(Copy { id, url: plain(&url).into(), title, size: data.len() as u64, time: store::now() });
                    save_list(c);
                    old
                });
                old.into_iter().for_each(|id| drop(std::fs::remove_file(file(id))));
            }
            on_ui(move || match done {
                Ok(()) => toast("Saved for offline", true),
                Err(e) => toast(&format!("Could not save: {e}"), false),
            });
        });
    });
}

pub fn open(id: u64) {
    if file(id).exists() {
        shell::open_url(&address(id));
    }
}

pub fn remove(id: u64) {
    with(|c| {
        c.retain(|c| c.id != id);
        save_list(c);
    });
    let _ = std::fs::remove_file(file(id));
}

/// A page could not be reached: is there a copy?
pub fn load_failed(b: &Browser, error: Errorcode, url: &str) {
    // Chromium's connection errors are -100 to -199, and -7 is a time-out.
    let code = error.get_raw() as i32;
    if !(-199..=-100).contains(&code) && code != -7 || shell::kind_of_browser(b) != Kind::Normal {
        return;
    }
    let Some((w, t)) = shell::tab_of(b) else { return };
    if let Some(c) = with(|c| c.iter().find(|c| c.url == plain(url) && file(c.id).exists()).cloned()) {
        let days = store::now().saturating_sub(c.time) / 86_400;
        let when = match days {
            0 => "today".to_string(),
            1 => "yesterday".to_string(),
            n => format!("{n} days ago"),
        };
        shell::add_infobar(w, t, format!("This page cannot be reached. You saved it for offline {when}."), vec![("open", "Open the copy".into()), ("close", "✕".into())], InfobarData::Copy(c.id));
    }
}

/// Show a copy in the tab whose page could not be reached.
pub fn show_in(b: &Browser, id: u64) {
    if let Some(f) = b.main_frame() {
        f.load_url(Some(&cs(&address(id))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_own_files_count_as_copies() {
        with(|c| c.push(Copy { id: 424242, url: "https://a.test/".into(), ..Copy::default() }));
        let a = address(424242);
        assert!(a.starts_with("file:///") && a.ends_with("/offline/424242.mhtml"), "{a}");
        assert_eq!(at(&a).map(|c| c.url).as_deref(), Some("https://a.test/"));
        assert_eq!(at(&format!("{a}#part")).map(|c| c.id), Some(424242));
        assert!(at("file:///tmp/424242.mhtml").is_none() && at("file:///x").is_none() && at("https://a.test/424242.mhtml").is_none());
    }
}
