//! The command bar: one box over the page that jumps to an open tab, bookmark, history page or
//! setting, or runs any browser action by name. Drawn by xenon://ui/command in an overlay like
//! the menus; the matching and everything it can do live here.

use crate::app::cs;
use crate::shell::{self, Kind, Role, Win};
use crate::{pages, settings, shortcuts, store, tor};
use cef::*;
use serde_json::{Value as J, json};

/// What Enter on a row does.
#[derive(Clone, Debug, PartialEq)]
enum Go {
    Tab(u32),
    Action(&'static str),
    Url(String),
}

#[derive(Clone, Debug)]
struct Item {
    kind: &'static str,
    title: String,
    /// Muted text after the title.
    sub: String,
    /// Right side: a shortcut, or what the row is.
    hint: String,
    icon: String,
    go: Go,
}

/// The command bar of one window.
#[derive(Default)]
pub struct Bar {
    view: Option<(BrowserView, OverlayController)>,
    open: bool,
    /// The page has loaded.
    ready: bool,
    text: String,
    items: Vec<Item>,
}

impl Bar {
    pub fn take_view(&mut self) -> Option<(BrowserView, OverlayController)> {
        self.ready = false;
        self.view.take()
    }

    pub fn browser_view(&self) -> Option<&BrowserView> {
        self.view.as_ref().map(|v| &v.0)
    }
}

const WIDTH: i32 = 640;
const HEAD: i32 = 56;
const ROW: i32 = 42;
const PAD: i32 = 13;
const MAX_ROWS: usize = 8;

/// Actions shown before anything is typed, after the recent tabs.
const FIRST: &[&str] = &["restore_tab", "new_tab", "toggle_dark_pages", "history", "xenon_settings", "downloads"];

/// Actions that work but have no default shortcut row in Settings.
const MORE: &[(&str, &str)] = &[
    ("extensions", "Extensions"),
    ("toggle_autohide_tabs", "Hide tabs until needed"),
    ("tor_new_identity", "New Tor identity"),
    ("minimize", "Minimize window"),
    ("maximize", "Maximize / restore window"),
    ("exit", "Exit Xenon"),
];

// ---------------------------------------------------------------- Matching

fn words(t: &str) -> impl Iterator<Item = &str> {
    t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty())
}

/// How well `q` (lowercase, trimmed) matches `text`: the whole text, its start, starts of its words,
/// anywhere in it, then (`fuzzy`) letters in order: first letters ("ntw"), or a word missing some ("setings").
fn score(q: &str, text: &str, fuzzy: bool) -> Option<i32> {
    let t = text.to_lowercase();
    if t == q {
        return Some(130);
    }
    if t.starts_with(q) {
        return Some(100);
    }
    let mut parts = q.split_whitespace();
    if words(q).next().is_some() && words(q).all(|p| words(&t).any(|w| w.starts_with(p))) {
        return Some(80);
    }
    let n = q.chars().count();
    if n > 1 && parts.all(|p| t.contains(p)) {
        return Some(60);
    }
    if !fuzzy || n < 2 || q.contains(char::is_whitespace) {
        return None;
    }
    let (q, t): (Vec<char>, Vec<char>) = (q.chars().collect(), t.chars().take(200).collect());
    let starts = |i: usize| t[i].is_alphanumeric() && (i == 0 || !t[i - 1].is_alphanumeric());
    // Every letter either starts a word or follows the previous one (`after` = where the letters so far can end).
    let mut after: Vec<usize> = vec![];
    let initials = q.iter().all(|c| {
        let from = after.first().copied().unwrap_or(0);
        after = (from..t.len()).filter(|i| t[*i] == *c && (starts(*i) || after.contains(i))).map(|i| i + 1).collect();
        !after.is_empty()
    });
    if initials {
        return Some(40);
    }
    let close = (0..t.len()).filter(|i| starts(*i) && t[*i] == q[0]).any(|i| {
        let mut rest = q.iter().peekable();
        t[i..].iter().take(q.len() + 2).for_each(|c| {
            rest.next_if_eq(&c);
        });
        rest.peek().is_none()
    });
    (n > 3 && close).then_some(20)
}

fn bare(url: &str) -> &str {
    url.split_once("://").map_or(url, |x| x.1).trim_start_matches("www.").trim_end_matches('/')
}

/// The better of title and address; words may be spread over both.
fn score_page(q: &str, title: &str, url: &str, fuzzy: bool) -> Option<i32> {
    let q_url = bare(q);
    [score(q, title, fuzzy), score(q_url, bare(url), false).map(|s| s - 3), score(q, &format!("{title} {}", bare(url)), false).map(|s| s.min(80) - 5)].into_iter().flatten().max()
}

// ---------------------------------------------------------------- What a window can do

/// The current tab and window, as far as actions depend on them.
#[derive(Default)]
struct Ctx {
    tor: bool,
    private: bool,
    tor_installed: bool,
    url: String,
    back: bool,
    forward: bool,
    pinned: bool,
    muted: bool,
    zoom: u32,
    tabs: usize,
    closed: bool,
    fullscreen: bool,
    bookmarked: bool,
    bar_marks: bool,
    peek: bool,
    /// The page may be opened in the side panel (main account only).
    panel: bool,
}

/// The label of an action here and now, and On/Off if it is a switch. None: it would do nothing.
fn action_label(id: &str, label: &str, c: &Ctx, s: &settings::Settings) -> Option<(String, Option<bool>)> {
    let web = c.url.starts_with("http");
    let ok = match id {
        "command_bar" | "tab_1" | "tab_2" | "tab_3" | "tab_4" | "tab_5" | "tab_6" | "tab_7" | "tab_8" => false,
        "last_tab" | "next_tab" | "previous_tab" => c.tabs > 1,
        "tor_window" => c.tor_installed,
        "tor_new_identity" => c.tor,
        "restore_tab" => c.closed,
        "back" => c.back,
        "peek_tab" | "peek_split" => c.peek,
        "pin_tab" => !c.peek,
        "open_in_panel" => c.panel && web,
        "toggle_panel" => !c.private && (c.panel && web || shell::sidepanel::any_saved()),
        "forward" => c.forward,
        "save_page" | "view_source" | "send_to_phone" | "listen" | "screenshot" => web,
        "restyle" | "highlight" | "save_offline" => web && !c.private,
        "toggle_shields" => web && s.shields,
        "forget_site" => web && !c.private,
        "zoom_reset" => c.zoom != 100,
        "zoom_in" => c.zoom < 500,
        "zoom_out" => c.zoom > 25,
        "bookmark_page" => !c.url.is_empty() && !c.url.starts_with("xenon://start"),
        "toggle_bookmarks_bar" => !c.tor && c.bar_marks,
        // The toolbar is hidden in full screen, and so are the address and find boxes.
        "focus_address_bar" | "find" => !c.fullscreen,
        _ => true,
    };
    if !ok {
        return None;
    }
    Some(match id {
        "pin_tab" => (if c.pinned { "Unpin tab" } else { "Pin tab" }.into(), None),
        "mute_tab" => (if c.muted { "Unmute tab" } else { "Mute tab" }.into(), None),
        "bookmark_page" => (if c.bookmarked { "Remove bookmark" } else { "Bookmark page" }.into(), None),
        "toggle_dark_pages" => ("Dark pages".into(), Some(s.force_dark_pages)),
        "toggle_bookmarks_bar" => ("Bookmarks bar".into(), Some(s.show_bookmarks_bar)),
        "toggle_tab_layout" => ("Tabs on the side".into(), Some(s.vertical_tabs)),
        "toggle_autohide_tabs" => (label.into(), Some(s.autohide_tabs)),
        "toggle_shields" => ("Shields for this site".into(), Some(!s.is_allowlisted(&settings::host_of(&c.url).unwrap_or_default()))),
        "forget_site" => (label.into(), Some(crate::forget::listed(&c.url))),
        "fullscreen" => ("Full screen".into(), Some(c.fullscreen)),
        "focus_mode" => (label.into(), Some(crate::focus::on())),
        _ => (label.into(), None),
    })
}

fn actions(c: &Ctx, s: &settings::Settings) -> Vec<Item> {
    let keys = shortcuts::effective(&s.shortcuts);
    let key = |id: &str| {
        // The usual key of an action first (Ctrl+T), then whatever the user set.
        let usual = shortcuts::DEFAULTS.iter().find(|(k, a)| *a == id && keys.get(*k).is_some_and(|x| x == id)).map(|(k, _)| k.to_string());
        usual.or_else(|| keys.iter().find(|(_, a)| *a == id).map(|(k, _)| k.clone())).unwrap_or_default()
    };
    shortcuts::ACTIONS
        .iter()
        .chain(MORE)
        .filter_map(|(id, l)| {
            let (title, on) = action_label(id, l, c, s)?;
            let sub = on.map_or("", |on| if on { "On" } else { "Off" }).to_string();
            Some(Item { kind: "action", title, sub, hint: key(id), icon: String::new(), go: Go::Action(id) })
        })
        .collect()
}

// ---------------------------------------------------------------- Results

/// The rows for `text`. `tabs` = the other open tabs of this kind of window, most recent first.
fn results(text: &str, kind: Kind, tabs: Vec<Item>, ctx: &Ctx, s: &settings::Settings) -> Vec<Item> {
    let q = text.trim().to_lowercase();
    let actions = actions(ctx, s);
    if q.is_empty() {
        let mut out: Vec<Item> = tabs.into_iter().take(5).collect();
        out.extend(FIRST.iter().filter_map(|id| actions.iter().find(|a| a.go == Go::Action(id)).cloned()));
        out.truncate(MAX_ROWS);
        return out;
    }
    let mut found: Vec<(i32, Item)> = vec![];
    let url_of = |i: &Item| i.sub.clone();
    let open: Vec<String> = tabs.iter().map(url_of).chain([ctx.url.clone()]).collect();
    // Within one kind of match: open tabs, then actions, settings, bookmarks, history.
    found.extend(tabs.into_iter().filter_map(|i| score_page(&q, &i.title, &i.sub, true).map(|n| (n + 25, i))));
    found.extend(actions.into_iter().filter_map(|i| score(&q, &i.title, true).map(|n| (n + 15, i))));
    for (id, label) in pages::settings_sections() {
        if let Some(n) = score(&q, label, true).max(score(&q, &format!("Settings {label}"), false).filter(|_| q.contains(' '))) {
            let go = Go::Url(format!("xenon://settings/#{id}"));
            found.push((n + 10, Item { kind: "setting", title: label.into(), sub: String::new(), hint: "Settings".into(), icon: String::new(), go }));
        }
    }
    let page = |kind, hint: &str, title: &str, url: &str| Item {
        kind,
        title: if title.is_empty() { bare(url).into() } else { title.into() },
        sub: url.into(),
        hint: hint.into(),
        icon: String::new(),
        go: Go::Url(url.into()),
    };
    // Tor windows show neither, private windows no history.
    if kind != Kind::Tor {
        let mut marks: Vec<(i32, Item)> = store::bookmarks_read(|b| b.flat())
            .into_iter()
            .filter_map(|b| {
                let url = b.url?;
                let n = score_page(&q, &b.title, &url, false).filter(|_| !open.contains(&url))?;
                Some((n + 5, page("bookmark", "Bookmark", &b.title, &url)))
            })
            .collect();
        marks.sort_by_key(|m| -m.0);
        found.extend(marks.into_iter().take(3));
    }
    if kind == Kind::Normal {
        for (url, title) in store::history_suggest(&q, 6) {
            if !open.contains(&url) && !found.iter().any(|(_, i)| i.sub == url) {
                found.push((score_page(&q, &title, &url, false).unwrap_or(55), page("history", "History", &title, &url)));
            }
        }
    }
    // The typed text itself: an address comes before looser matches, a search is always the last row.
    let t = text.trim();
    let search = settings::search_url(kind == Kind::Tor);
    let url = shell::resolve_input(t, search);
    let is_search = url.starts_with(search.split("%s").next().unwrap_or(search)) && !t.contains("://");
    let typed = if is_search {
        Item { kind: "search", title: t.into(), sub: String::new(), hint: format!("Search {}", settings::search_name(kind == Kind::Tor)), icon: String::new(), go: Go::Url(url) }
    } else {
        Item { kind: "url", title: bare(&url).into(), sub: String::new(), hint: "Go to address".into(), icon: String::new(), go: Go::Url(url) }
    };
    if !is_search {
        found.retain(|(_, i)| i.go != typed.go);
    }
    found.sort_by_key(|f| -f.0); // stable: recent tabs and frequent pages stay first among equals
    found.truncate(MAX_ROWS - 1);
    let at = if is_search { found.len() } else { found.iter().position(|f| f.0 < 110).unwrap_or(found.len()) };
    found.insert(at, (0, typed));
    found.into_iter().map(|f| f.1).collect()
}

/// Search again for the window's bar.
fn refresh(win_id: u32, text: &str) {
    let Some((kind, mut ctx)) = shell::win(win_id, |w| (w.kind, context(w))) else { return };
    ctx.tor_installed = tor::available();
    store::bookmarks_read(|b| {
        ctx.bookmarked = b.find_url(&ctx.url).is_some();
        ctx.bar_marks = !b.roots[0].children.is_empty();
    });
    // Only tabs of the same kind: private tabs never show in normal windows, nor the other way round.
    let items = results(text, kind, shell::with_windows(|wins| other_tabs(wins, win_id, kind)), &ctx, &settings::get());
    shell::win(win_id, |w| {
        w.cmdbar.items = items;
        w.cmdbar.text = text.to_string();
    });
}

fn context(w: &Win) -> Ctx {
    let mut c = Ctx { panel: w.kind == Kind::Normal && w.page().is_some_and(|t| t.acct == 0), tor: w.kind == Kind::Tor, private: w.kind != Kind::Normal, tabs: w.tabs.len(), closed: !w.closed.is_empty(), fullscreen: w.fullscreen, zoom: 100, peek: w.tabs.iter().any(|t| t.id == w.active && t.peek.is_some()), ..Default::default() };
    if let Some(t) = w.page() {
        (c.url, c.back, c.forward, c.pinned, c.muted, c.zoom) = (t.url.clone(), t.can_back, t.can_fwd, t.pinned, t.muted, t.zoom);
    }
    c
}

fn other_tabs(wins: &[Win], win_id: u32, kind: Kind) -> Vec<Item> {
    let mut tabs: Vec<_> = wins
        .iter()
        .filter(|w| w.kind == kind)
        .flat_map(|w| w.tabs.iter().filter(move |t| !(w.id == win_id && t.id == w.active)))
        .filter(|t| !t.url.is_empty() && !t.url.starts_with("xenon://start") && t.url != "about:blank")
        .collect();
    tabs.sort_by_key(|t| std::cmp::Reverse(t.last_active));
    tabs.into_iter()
        .map(|t| Item { kind: "tab", title: if t.title.is_empty() { bare(&t.url).into() } else { t.title.clone() }, sub: t.url.clone(), hint: "Switch to tab".into(), icon: t.favicon.clone(), go: Go::Tab(t.id) })
        .collect()
}

// ---------------------------------------------------------------- Showing it

pub fn is_open(win_id: u32) -> bool {
    shell::win(win_id, |w| w.cmdbar.open).unwrap_or(false)
}

pub fn toggle(win_id: u32) {
    if is_open(win_id) {
        return close(win_id, true);
    }
    shell::hide_menu(win_id);
    shell::hide_suggestions(win_id);
    shell::close_ext_popup(win_id);
    let (_, ctrl) = match shell::win(win_id, |w| w.cmdbar.view.clone()).flatten() {
        Some(v) => v,
        None => {
            let Some(v) = shell::new_overlay(win_id, "xenon://ui/command", Role::Command) else { return };
            shell::win(win_id, |w| w.cmdbar.view = Some(v.clone()));
            see_through(&v.0);
            v
        }
    };
    refresh(win_id, "");
    shell::win(win_id, |w| w.cmdbar.open = true);
    place(win_id);
    ctrl.set_visible(1);
    push(win_id);
}

/// No page background, so the box has really round corners (without it they are just square).
pub fn see_through(view: &BrowserView) {
    let (Some(h), Some(params), Some(color)) = (view.browser().and_then(|b| b.host()), dictionary_value_create(), dictionary_value_create()) else { return };
    for c in ["r", "g", "b", "a"] {
        color.set_int(Some(&cs(c)), 0);
    }
    params.set_dictionary(Some(&cs("color")), Some(&mut color.clone()));
    h.execute_dev_tools_method(0, Some(&cs("Emulation.setDefaultBackgroundColorOverride")), Some(&mut params.clone()));
}

/// Hide the bar. `refocus` gives the keyboard back to the page (not when a click already moved it).
pub fn close(win_id: u32, refocus: bool) {
    let Some((view, ctrl)) = shell::win(win_id, |w| {
        if !std::mem::take(&mut w.cmdbar.open) {
            return None;
        }
        w.cmdbar.items.clear();
        w.cmdbar.text.clear();
        w.cmdbar.view.clone()
    })
    .flatten() else {
        return;
    };
    if let Some(f) = view.browser().and_then(|b| b.main_frame()) {
        shell::call_page(&f, "close", J::Null);
    }
    ctrl.set_visible(0);
    if refocus {
        shell::focus_page(win_id);
    }
}

/// Centre the bar in the upper part of the window, whatever its size is now.
pub fn place(win_id: u32) {
    let Some((ctrl, window, n)) = shell::win(win_id, |w| w.cmdbar.open.then(|| Some((w.cmdbar.view.clone()?.1, w.window.clone()?, w.cmdbar.items.len() as i32))).flatten()).flatten() else { return };
    let wb = window.bounds();
    let width = WIDTH.min(wb.width - 24).max(200);
    let y = (wb.height / 6).min(150);
    let height = HEAD + if n > 0 { n * ROW + PAD } else { 0 };
    ctrl.set_bounds(Some(&Rect { x: (wb.width - width) / 2, y, width, height: height.min(wb.height - y - 12).max(HEAD) }));
}

/// The bar's page finished loading.
pub fn ready(win_id: u32) {
    shell::win(win_id, |w| w.cmdbar.ready = true);
    push(win_id);
}

/// Tell the page the bar was opened (also when it finishes loading: the first time it opens).
fn push(win_id: u32) {
    let Some((true, ready, view, rows, kind)) = shell::win(win_id, |w| (w.cmdbar.open, w.cmdbar.ready, w.cmdbar.view.as_ref().map(|v| v.0.clone()), rows(&w.cmdbar), w.kind)) else { return };
    let s = settings::get();
    let p = json!({"rows": rows, "kind": kind.name(), "theme": if s.force_dark_pages { "dark" } else { s.theme.as_str() }, "accent": s.accent, "reduced": s.reduced_motion});
    let Some(view) = view else { return };
    // Only a loaded page can take the keyboard (see on_set_focus in app.rs).
    let Some(b) = view.browser().filter(|_| ready) else { return };
    View::from(&view).request_focus();
    if let Some(f) = b.main_frame() {
        shell::call_page(&f, "open", p);
    }
    if let Some(h) = b.host() {
        h.set_focus(1);
    }
}

fn rows(b: &Bar) -> J {
    b.items.iter().map(|i| json!({"kind": i.kind, "title": i.title, "sub": bare(&i.sub), "hint": i.hint, "icon": i.icon})).collect()
}

/// The user typed: new rows for the page, and a box that fits them.
pub fn query(win_id: u32, text: &str) -> J {
    if !is_open(win_id) {
        return json!({"rows": []});
    }
    refresh(win_id, text);
    place(win_id);
    shell::win(win_id, |w| json!({"rows": rows(&w.cmdbar)})).unwrap_or_default()
}

/// Run row `index` of the results for `text`.
pub fn pick(win_id: u32, text: &str, index: i32) {
    if !is_open(win_id) {
        return;
    }
    // Enter right after the last letter: the rows on screen may be for older text.
    if shell::win(win_id, |w| w.cmdbar.text != text).unwrap_or(false) {
        refresh(win_id, text);
    }
    let Some(go) = shell::win(win_id, |w| usize::try_from(index).ok().and_then(|i| w.cmdbar.items.get(i)).map(|i| i.go.clone())).flatten() else { return };
    close(win_id, true);
    match go {
        Go::Tab(id) => shell::jump_to_tab(id),
        Go::Action(id) => {
            shell::run_action(win_id, id);
        }
        // An empty tab is reused; a page the user is on stays open.
        Go::Url(url) => {
            let here = shell::win(win_id, |w| w.page().map(|t| t.url.clone())).flatten().unwrap_or_default();
            if here.is_empty() || here == "about:blank" || here.starts_with("xenon://start") || here.starts_with("xenon://tor") {
                shell::navigate(win_id, &url);
            } else {
                shell::new_tab(win_id, &url, true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_ranks_prefix_then_word_then_letters() {
        let s = |q, t| score(q, t, true);
        assert!(s("history", "History") > s("hist", "History") && s("hist", "History") > s("hist", "Search history"));
        assert!(s("man", "Bookmark manager") > s("ark", "Bookmark manager") && s("ark", "Bookmark manager") > s("bm", "Bookmark manager"));
        assert_eq!(s("pin tab", "Unpin tab"), Some(60));
        assert!(s("ntw", "New Tor window").is_some() && s("setings", "Settings").is_some());
        assert_eq!(s("weather", "Settings"), None);
        assert_eq!(score("setings", "Settings", false), None);
        // A hostile page title must not make matching slow.
        let t = std::time::Instant::now();
        assert_eq!(s("aaaaaaaaaaaaaaaab", &"a ".repeat(5000)), None);
        assert!(t.elapsed().as_millis() < 500);
    }

    #[test]
    fn rows_for_each_kind_of_window() {
        settings::test_init();
        let set = settings::Settings::default();
        let ctx = Ctx { url: "https://a.example/".into(), tabs: 2, zoom: 100, ..Default::default() };
        let tab = Item { kind: "tab", title: "New York weather".into(), sub: "https://ny.example/w".into(), hint: String::new(), icon: String::new(), go: Go::Tab(7) };
        let run = |q: &str, k| results(q, k, vec![tab.clone()], &ctx, &set);
        assert_eq!(run("", Kind::Normal)[0].go, Go::Tab(7));
        assert_eq!(run("york", Kind::Normal)[0].go, Go::Tab(7));
        assert_eq!(run("pin tab", Kind::Normal)[0].go, Go::Action("pin_tab"));
        assert_eq!(run("dark pages", Kind::Normal)[0].go, Go::Action("toggle_dark_pages"));
        assert_eq!(run("appearance", Kind::Normal)[0].go, Go::Url("xenon://settings/#appearance".into()));
        assert_eq!(run("example.org/x", Kind::Normal)[0].go, Go::Url("https://example.org/x".into()));
        let last = run("zebra crossing", Kind::Normal);
        assert_eq!((last.len(), last[0].kind), (1, "search"));
        assert!(matches!(&run("zebra", Kind::Tor)[0].go, Go::Url(u) if u.contains(".onion/")));
        // Nothing to go back to, reopen, or shield: those rows stay away.
        for (q, id) in [("back", "back"), ("reopen", "restore_tab"), ("actual size", "zoom_reset"), ("tor window", "tor_window"), ("command bar", "command_bar")] {
            assert!(!run(q, Kind::Normal).iter().any(|i| i.go == Go::Action(id)), "{q}");
        }
    }

    #[test]
    fn settings_sections_come_from_the_page() {
        let all: Vec<_> = pages::settings_sections().collect();
        assert!(all.len() > 15 && all.contains(&("appearance", "Appearance")) && all.contains(&("shortcuts", "Keyboard shortcuts")), "{all:?}");
    }
}
