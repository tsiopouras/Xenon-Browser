//! Page restoration: a tab that comes back (after a restart, a crash, having been unloaded or closed) is scrolled to
//! where it was, still holds what was typed into it, and its Back and Forward go where they used to.
//! pages/restore.js reports from the page and puts things back; what it reports is only ever given to the same address.

use crate::app::{cs, us};
use crate::shell;
use crate::{settings, vault, winintegration};
use cef::*;
use serde_json::{Value as J, json};
use std::cell::RefCell;
use std::rc::Rc;

pub const MSG: &str = "xenon_restore";
const JS: &str = include_str!("../pages/restore.js");
/// Entries of Back and Forward kept per tab, as many as Chromium keeps; on disk fewer.
const MOST: usize = 50;
const ON_DISK: usize = 25;

/// Xenon was not closed properly last time (set once at start).
pub static CRASHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

/// What is remembered about a tab's page.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Keep {
    /// restore.js's report: {u: address, y, x, s: scrolled boxes, f: typed text}.
    pub page: String,
    /// The tab's view is new (or its page crashed): give `page` back when its address loads.
    pub back: bool,
    /// Every page of Back and Forward as (address, title), and which one is shown.
    pub list: Vec<(String, String)>,
    pub at: usize,
    /// The list Chromium has for the current view (it starts empty with each view), and its position.
    native: Vec<String>,
    native_at: usize,
    /// Going to this entry of `list` by loading its address.
    going: Option<usize>,
}

/// How to get to a neighbour in `list`.
#[derive(Debug, PartialEq)]
pub enum Go {
    /// Chromium has it: its own Back or Forward, which is instant.
    Native,
    Load(String),
}

impl Keep {
    /// A new view: Chromium's list starts over, ours stays.
    pub fn fresh(&mut self) {
        (self.native, self.native_at, self.going) = (vec![], 0, None);
        self.back = true;
    }

    /// Chromium's list changed.
    pub fn seen(&mut self, native: Vec<(String, String)>, at: usize) {
        let Some((url, title)) = native.get(at).cloned() else { return };
        let old = (std::mem::take(&mut self.native), self.native_at);
        let first = old.0.is_empty();
        let is = |k: &Keep, i: usize| k.list.get(i).is_some_and(|e| e.0 == url);
        // Chromium's list is full: everything moved up one place.
        let shifted = native.len() == old.0.len() && at == old.1 && at + 1 >= MOST && native[at - 1].0 == old.0[at];
        let moved = shifted || native.len() != old.0.len() || at != old.1;
        let new_entry = shifted || native.len() > old.0.len() || (at == old.1 + 1 && native.len() == at + 1);
        if self.list.is_empty() {
            self.list.push((url, title));
            self.at = 0;
        } else if let Some(i) = self.going.filter(|_| moved || old.0.get(at) != Some(&url)) {
            // Arrived where Back or Forward went; the site may have redirected.
            self.at = i.min(self.list.len() - 1);
            self.list[self.at] = (url, title);
            self.going = None;
        } else if first || !moved || (new_entry && is(self, self.at)) {
            // The same entry: a redirect, a replaced address, a new title, or opened again after a crash.
            self.list[self.at] = (url, title);
        } else if !new_entry || is(self, self.at + 1) {
            // Chromium's own Back or Forward.
            let to = (self.at + at).saturating_sub(old.1);
            let by_distance = |i: &usize| i.abs_diff(to);
            self.at = (0..self.list.len()).filter(|i| is(self, *i)).min_by_key(by_distance).unwrap_or(to.min(self.list.len() - 1));
            self.list[self.at] = (url, title);
        } else {
            // A new page: what was ahead is gone.
            self.list.truncate(self.at + 1);
            self.list.push((url, title));
            if self.list.len() > MOST {
                self.list.drain(..self.list.len() - MOST);
            }
            self.at = self.list.len() - 1;
        }
        self.native = native.into_iter().map(|e| e.0).collect();
        self.native_at = at;
    }

    pub fn can(&self, by: isize) -> bool {
        self.at.checked_add_signed(by).is_some_and(|i| i < self.list.len())
    }

    /// Back (-1) or Forward (1).
    pub fn go(&mut self, by: isize) -> Option<Go> {
        let i = self.at.checked_add_signed(by)?;
        let url = &self.list.get(i)?.0;
        if self.native_at.checked_add_signed(by).and_then(|n| self.native.get(n)) == Some(url) {
            return Some(Go::Native);
        }
        self.going = Some(i);
        Some(Go::Load(url.clone()))
    }

    pub fn save(&self) -> J {
        // shortcut: without the setting nothing typed is written to disk; scroll positions are.
        let page = if settings::get().restore_text { self.page.clone() } else { without_text(&self.page) };
        let locked = page.contains("\"f\":[[").then(|| winintegration::protect(page.as_bytes())).flatten().map(|b| vault::hex(&b));
        let from = (self.at + ON_DISK / 5).min(self.list.len()).saturating_sub(ON_DISK);
        let list = &self.list[from..self.list.len().min(from + ON_DISK)];
        json!({"at": self.at - from, "list": list, "page": if locked.is_some() { String::new() } else { page }, "locked": locked})
    }

    pub fn parse(j: &J) -> Keep {
        let list: Vec<(String, String)> = serde_json::from_value(j["list"].clone()).unwrap_or_default();
        let locked = j["locked"].as_str().and_then(|h| vault::unhex(h).ok()).and_then(|b| winintegration::unprotect(&b)).and_then(|b| String::from_utf8(b).ok());
        let at = (j["at"].as_u64().unwrap_or(0) as usize).min(list.len().saturating_sub(1));
        Keep { page: locked.unwrap_or_else(|| j["page"].as_str().unwrap_or("").into()), back: true, list, at, ..Default::default() }
    }
}

fn without_text(page: &str) -> String {
    let Ok(mut j) = serde_json::from_str::<J>(page) else { return String::new() };
    j["f"] = json!([]);
    j.to_string()
}

// ---------------------------------------------------------------- Browser process

/// restore.js reported.
pub fn on_page(b: &Browser, m: &ProcessMessage) {
    let text = m.argument_list().map(|a| us(&a.string(0))).unwrap_or_default();
    // Only what the script itself sends: an object about the page that is open, of limited size.
    let ok = text.len() < 120_000 && serde_json::from_str::<J>(&text).is_ok_and(|j| j["u"].is_string() && j["y"].is_number() && j["x"].is_number() && j["s"].is_array() && j["f"].is_array());
    if ok {
        shell::set_page_kept(b, text);
    }
}

wrap_navigation_entry_visitor! {
    struct Entries {
        found: Rc<RefCell<(Vec<(String, String)>, usize)>>,
    }

    impl NavigationEntryVisitor {
        fn visit(&self, entry: Option<&mut NavigationEntry>, current: ::std::os::raw::c_int, index: ::std::os::raw::c_int, _total: ::std::os::raw::c_int) -> ::std::os::raw::c_int {
            let Some(e) = entry else { return 0 };
            let mut f = self.found.borrow_mut();
            f.0.push((us(&e.url()), us(&e.title())));
            if current == 1 {
                f.1 = index.max(0) as usize;
            }
            1
        }
    }
}

/// Chromium's Back and Forward list of a page. The visitor runs before this returns (we are on the UI thread).
pub fn entries(b: &Browser) -> (Vec<(String, String)>, usize) {
    let found = Rc::new(RefCell::new((vec![], 0)));
    if let Some(h) = b.host() {
        h.navigation_entries(Some(&mut Entries::new(found.clone())), 0);
    }
    found.take()
}

/// A page starts: hand it what its tab remembers. Sent before the page's scripts can have run far; the script waits for
/// the page to load anyway.
pub fn page_started(b: &Browser, f: &Frame) {
    let url = us(&f.url());
    if !url.starts_with("http") && !url.starts_with("file:") {
        return;
    }
    let page = shell::take_page_kept(b, &url).unwrap_or_default();
    let put = serde_json::from_str::<J>(&page).unwrap_or(J::Null);
    if let Some(mut msg) = process_message_create(Some(&cs(MSG))) {
        if let Some(a) = msg.argument_list() {
            a.set_string(0, Some(&cs(&put.to_string())));
        }
        f.send_process_message(ProcessId::RENDERER, Some(&mut msg));
    }
}

// ---------------------------------------------------------------- Renderer process

wrap_v8_handler! {
    struct Tell {
        frame: Frame,
    }

    impl V8Handler {
        fn execute(&self, _name: Option<&CefString>, _object: Option<&mut V8Value>, arguments: Option<&[Option<V8Value>]>, _retval: Option<&mut Option<V8Value>>, _exception: Option<&mut CefString>) -> ::std::os::raw::c_int {
            let Some(text) = arguments.and_then(|a| a.first()?.as_ref()).filter(|v| v.is_string() == 1).map(|v| us(&v.string_value())) else { return 1 };
            if let Some(mut msg) = process_message_create(Some(&cs(MSG))) {
                if let Some(a) = msg.argument_list() {
                    a.set_string(0, Some(&cs(&text)));
                }
                self.frame.send_process_message(ProcessId::BROWSER, Some(&mut msg));
            }
            1
        }
    }
}

/// The browser process says what to put back (null: nothing); start watching the page.
pub fn on_browser(f: &Frame, m: &ProcessMessage) {
    let Some(ctx) = f.v8_context() else { return };
    let put = m.argument_list().map(|a| us(&a.string(0))).unwrap_or_default();
    // `put` is JSON that was parsed and written again by serde_json; U+2028 and U+2029 are legal in JavaScript strings.
    let js = format!("(tell=>({JS})(tell,{}))", if put.is_empty() { "null" } else { &put });
    if ctx.enter() == 0 {
        return;
    }
    let (mut start, mut exc) = (None, None);
    ctx.eval(Some(&cs(&js)), Some(&cs("xenon://restore")), 1, Some(&mut start), Some(&mut exc));
    if let (Some(start), Some(tell)) = (start, v8_value_create_function(Some(&cs("tell")), Some(&mut Tell::new(f.clone())))) {
        start.execute_function(None, Some(&[Some(tell)]));
    }
    ctx.exit();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(urls: &[&str]) -> Vec<(String, String)> {
        urls.iter().map(|u| (u.to_string(), String::new())).collect()
    }

    fn shown(k: &Keep) -> (String, usize) {
        (k.list.iter().map(|e| e.0.as_str()).collect::<Vec<_>>().join(""), k.at)
    }

    #[test]
    fn follows_chromium() {
        let mut k = Keep::default();
        k.seen(n(&["a"]), 0);
        k.seen(n(&["a", "b"]), 1);
        k.seen(n(&["a", "b", "c"]), 2);
        assert_eq!(shown(&k), ("abc".into(), 2));
        assert_eq!(k.go(-1), Some(Go::Native));
        k.seen(n(&["a", "b", "c"]), 1);
        assert_eq!((shown(&k), k.can(1), k.can(-1)), (("abc".into(), 1), true, true));
        k.seen(n(&["a", "b", "d"]), 2); // a new page instead of forward
        assert_eq!((shown(&k), k.can(1)), (("abd".into(), 2), false));
        k.seen(n(&["a", "b", "e"]), 2); // replaced
        assert_eq!(shown(&k), ("abe".into(), 2));
        k.seen(n(&["a", "b", "e"]), 0); // two back at once
        assert_eq!(shown(&k), ("abe".into(), 0));
    }

    #[test]
    fn goes_on_after_a_restart() {
        let mut k = Keep { list: n(&["a", "b", "c"]), at: 1, ..Default::default() };
        k.fresh();
        k.seen(n(&["b"]), 0);
        assert_eq!((shown(&k), k.can(-1), k.can(1)), (("abc".into(), 1), true, true));
        assert_eq!(k.go(-1), Some(Go::Load("a".into())));
        k.seen(n(&["b"]), 0); // a title arrives meanwhile
        assert_eq!(k.at, 1);
        k.seen(n(&["b", "a"]), 1);
        assert_eq!((shown(&k), k.can(-1)), (("abc".into(), 0), false));
        assert_eq!(k.go(1), Some(Go::Load("b".into()))); // Chromium has b behind it, not ahead
        k.seen(n(&["b", "a", "b"]), 2);
        assert_eq!(shown(&k), ("abc".into(), 1));
        assert_eq!(k.go(1), Some(Go::Load("c".into())));
        k.seen(n(&["b", "a", "b", "c2"]), 3); // redirected
        assert_eq!(shown(&k), ("abc2".into(), 2));
        assert_eq!(k.go(-1), Some(Go::Native));
        k.seen(n(&["b", "a", "b", "c2"]), 2);
        k.seen(n(&["b", "a", "b", "x"]), 3);
        assert_eq!((shown(&k), k.can(1)), (("abx".into(), 2), false));
    }

    #[test]
    fn long_lists_are_cut_and_files_survive() {
        let mut k = Keep::default();
        let all: Vec<String> = (0..70).map(|i| format!("p{i}")).collect();
        for i in 0..70usize {
            let from = (i + 1).saturating_sub(MOST);
            k.seen(all[from..=i].iter().map(|u| (u.clone(), "T".into())).collect(), i - from);
        }
        assert_eq!((k.list.len(), k.at, k.list[0].0.as_str(), k.list[49].0.as_str()), (MOST, MOST - 1, "p20", "p69"));
        k.page = r##"{"f":[["#a","hi"]],"s":[],"u":"p69","x":0,"y":900}"##.into();
        let back = Keep::parse(&k.save());
        assert_eq!((&back.page, back.list.len(), back.list[back.at].0.as_str(), back.back), (&k.page, ON_DISK, "p69", true));
        k.at = 10;
        let back = Keep::parse(&k.save());
        assert_eq!((back.list.len(), back.at, back.list[back.at].0.as_str(), back.can(1)), (ON_DISK, 10, "p30", true));
        assert_eq!(Keep::parse(&J::Null), Keep { back: true, ..Default::default() });
        assert!(!without_text(&k.page).contains("hi") && without_text(&k.page).contains("900"));
    }
}
