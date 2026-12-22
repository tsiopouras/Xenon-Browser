//! Highlights and notes: texts marked on web pages, kept in marks.json with the words around them so that they are found
//! again when the page changes. pages/marks.js paints them and asks for changes; it is only told about, and can only
//! change, the highlights of the page it runs in. Normal windows only.

use crate::app::us;
use crate::shell::{self, Kind};
use crate::{reader, restyle, settings, shields, store};
use cef::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value as J, json};
use std::cell::RefCell;
use std::sync::Mutex;

pub const MSG: &str = "xenon_marks";
const JS: &str = include_str!("../pages/marks.js");
const COLORS: [&str; 4] = ["yellow", "green", "blue", "pink"];
const FILE: &str = "marks.json";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mark {
    pub id: u64,
    pub url: String,
    pub title: String,
    pub text: String,
    /// The letters right before and after it, without spaces.
    pub before: String,
    pub after: String,
    pub color: String,
    pub note: String,
    pub time: u64,
}

static MARKS: Mutex<Option<Vec<Mark>>> = Mutex::new(None);

thread_local! {
    /// A highlight to scroll to when its page opens.
    static GO: RefCell<Option<(String, u64)>> = const { RefCell::new(None) };
    /// Browsers whose page was told about highlights.
    static TOLD: RefCell<std::collections::HashSet<i32>> = RefCell::default();
}

fn with<R>(f: impl FnOnce(&mut Vec<Mark>) -> R) -> R {
    let mut m = MARKS.lock().unwrap();
    f(m.get_or_insert_with(|| store::read(FILE).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()))
}

fn save(list: &[Mark]) {
    if let Ok(b) = serde_json::to_vec(list) {
        store::write_atomic(FILE, &b);
    }
}

/// The page a highlight belongs to: its address without the part after # and without tracking.
fn page_of(url: &str) -> Option<String> {
    if !url.starts_with("http") {
        return None;
    }
    let url = url.split('#').next().unwrap_or(url);
    Some(shields::strip_tracking(url).unwrap_or_else(|| url.to_string()))
}

pub fn all() -> Vec<Mark> {
    with(|m| m.clone())
}

/// What a page asked for. Returns the highlight to open, or None when there is nothing to do or the request is odd.
fn change(list: &mut Vec<Mark>, page: &str, title: &str, ask: &J) -> Option<u64> {
    let text = |k: &str, max: usize| ask[k].as_str().filter(|s| s.chars().count() <= max).map(String::from);
    let color = || ask["color"].as_str().filter(|c| COLORS.contains(c)).map(String::from);
    let mine = |m: &Mark| Some(m.id) == ask["id"].as_u64() && m.url == page;
    match ask["op"].as_str()? {
        "add" => {
            let (text, before, after) = (text("text", 5000).filter(|t| !t.trim().is_empty())?, text("before", 40)?, text("after", 40)?);
            let id = list.iter().map(|m| m.id).max().unwrap_or(0) + 1;
            // The last colour that was chosen goes on.
            let color = list.last().map_or(COLORS[0].into(), |m| m.color.clone());
            list.push(Mark { id, url: page.into(), title: title.into(), text, before, after, color, note: String::new(), time: store::now() });
            Some(id)
        }
        "set" => {
            let (note, color) = (text("note", 5000)?, color()?);
            let m = list.iter_mut().find(|m| mine(m))?;
            (m.note, m.color) = (note, color);
            Some(0)
        }
        "remove" => {
            let n = list.len();
            list.retain(|m| !mine(m));
            (list.len() < n).then_some(0)
        }
        _ => None,
    }
}

fn send(b: &Browser, v: J) {
    if let (Some(f), Some(mut msg)) = (b.main_frame(), reader::message(MSG, &v.to_string())) {
        f.send_process_message(ProcessId::RENDERER, Some(&mut msg));
    }
}

fn url_of(b: &Browser) -> String {
    b.main_frame().map(|f| us(&f.url())).unwrap_or_default()
}

fn show(b: &Browser, page: &str, open: u64, go: u64) {
    let s = settings::get();
    TOLD.with_borrow_mut(|t| t.insert(b.identifier()));
    let mine: Vec<Mark> = with(|m| m.iter().filter(|m| m.url == page).cloned().collect());
    send(b, json!({"marks": mine, "show": open, "go": go, "dark": shell::dark_theme(), "accent": if s.accent.is_empty() { "#5b6cff" } else { &s.accent }}));
}

/// A page has loaded (or changed its address): paint what was marked on it.
pub fn page_ready(b: &Browser) {
    if shell::kind_of_browser(b) != Kind::Normal {
        return;
    }
    let Some(page) = page_of(&url_of(b)) else { return };
    let go = GO.with_borrow_mut(|g| g.take_if(|g| g.0 == page)).map_or(0, |g| g.1);
    if with(|m| m.iter().any(|m| m.url == page)) {
        show(b, &page, 0, go);
    } else if TOLD.with_borrow_mut(|t| t.remove(&b.identifier())) {
        show(b, &page, 0, 0); // the ones of the page before
        TOLD.with_borrow_mut(|t| t.remove(&b.identifier()));
    }
}

/// Mark the selected text.
pub fn add(win_id: u32, b: &Browser) {
    let toast = |t: &str| shell::set_toast(win_id, json!({"text": t, "ok": false}));
    if shell::kind_of_browser(b) != Kind::Normal {
        return toast("Highlights are only kept in normal windows");
    }
    if page_of(&url_of(b)).is_none() {
        return toast("Open a website first");
    }
    reader::close(b);
    send(b, json!({"op": "add"}));
}

/// From the page.
pub fn on_page(b: &Browser, m: &ProcessMessage) {
    let Some((win_id, _)) = shell::tab_of(b) else { return };
    let text = m.argument_list().map(|a| us(&a.string(0))).unwrap_or_default();
    let (Some(page), Ok(ask)) = (page_of(&url_of(b)), serde_json::from_str::<J>(&text)) else { return };
    if shell::kind_of_browser(b) != Kind::Normal {
        return;
    }
    let toast = |t: &str| shell::set_toast(win_id, json!({"text": t, "ok": false}));
    match ask["op"].as_str() {
        Some("empty") => return toast("Select some text on the page first"),
        Some("long") => return toast("That is too much text for one highlight"),
        _ => {}
    }
    let title: String = shell::title_of(b).chars().take(300).collect();
    let open = with(|list| {
        let r = change(list, &page, &title, &ask);
        if r.is_some() {
            save(list);
        }
        r
    });
    if let Some(id @ 1..) = open {
        show(b, &page, id, 0);
    }
}

/// From the list of highlights: open its page there.
pub fn open(id: u64) {
    if let Some(m) = with(|l| l.iter().find(|m| m.id == id).cloned()) {
        GO.set(Some((m.url.clone(), id)));
        shell::open_url(&m.url);
    }
}

pub fn remove(id: u64) {
    let page = with(|l| {
        let i = l.iter().position(|m| m.id == id)?;
        let m = l.remove(i);
        save(l);
        Some(m.url)
    });
    if let Some(page) = page {
        for (b, k) in shell::page_browsers() {
            if k == Kind::Normal && page_of(&url_of(&b)).as_deref() == Some(&page) {
                show(&b, &page, 0, 0);
            }
        }
    }
}

/// Renderer process.
pub fn on_browser(f: &Frame, m: &ProcessMessage) {
    let text = m.argument_list().map(|a| us(&a.string(0))).unwrap_or_default();
    if let Some(ctx) = f.v8_context().filter(|_| f.is_main() == 1 && us(&f.url()).starts_with("http")) {
        restyle::keep_running(&ctx, f, MSG, JS, &text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_changes_only_its_own() {
        let mut l = vec![];
        let add = json!({"op": "add", "text": "two words", "before": "a", "after": "b"});
        assert_eq!(change(&mut l, "https://a.test/", "A", &add), Some(1));
        assert_eq!(change(&mut l, "https://a.test/", "A", &json!({"op": "set", "id": 1, "note": "hm", "color": "blue"})), Some(0));
        assert_eq!((l[0].note.as_str(), l[0].color.as_str()), ("hm", "blue"));
        assert_eq!(change(&mut l, "https://b.test/", "B", &json!({"op": "set", "id": 1, "note": "x", "color": "pink"})), None);
        assert_eq!(change(&mut l, "https://b.test/", "B", &json!({"op": "remove", "id": 1})), None);
        assert_eq!(change(&mut l, "https://b.test/", "B", &add), Some(2));
        assert_eq!(l[1].color, "blue");
        for bad in [json!({"op": "add", "text": " ", "before": "", "after": ""}), json!({"op": "add", "text": "x".repeat(6000), "before": "", "after": ""}), json!({"op": "set", "id": 1, "note": "", "color": "red;}"}), json!({"op": "x"}), json!(5)] {
            assert_eq!(change(&mut l, "https://a.test/", "A", &bad), None);
        }
        assert_eq!(change(&mut l, "https://a.test/", "A", &json!({"op": "remove", "id": 1})), Some(0));
        assert_eq!(l.len(), 1);
    }

    #[test]
    fn one_page_whatever_the_link_looked_like() {
        assert_eq!(page_of("https://a.test/x?id=5&utm_source=n#part").as_deref(), Some("https://a.test/x?id=5"));
        assert_eq!(page_of("https://a.test/x#y").as_deref(), Some("https://a.test/x"));
        assert!(page_of("xenon://start/").is_none());
    }
}
