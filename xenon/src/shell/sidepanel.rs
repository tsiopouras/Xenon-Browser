//! Side panel: a site (chat, music, notes) kept open in a narrow column beside the page, across tabs.
//!
//! Each normal window has its own panel; the list of saved sites and the width are shared (panels.json).
//! A panel's page is held as a `Tab` that is in no tab list, so extensions, the session file and the
//! memory saver never see it. The column's rail (xenon://ui/panel) exists only while a panel is open.
//! A closed panel's page is unloaded after a few minutes unless it plays sound, holds unsaved typing,
//! or the user chose to keep it running.

use super::*;
use serde::{Deserialize, Serialize};

#[derive(Default)]
pub struct Side {
    /// The column beside the pages, made when a panel is first opened.
    view: Option<Panel>,
    rail: Option<BrowserView>,
    pages: Vec<Page>,
    /// The site on screen, and the one the shortcut brings back.
    open: Option<u32>,
    last: Option<u32>,
    /// The panel's page is in full screen (a video).
    full: bool,
    /// It has the keyboard.
    focused: bool,
    /// The find bar searches the panel instead of the tab.
    pub(super) find: bool,
    /// A shortcut pressed in the panel is running: it acts on the panel's page (`Win::page`).
    pub(super) acting: bool,
}

struct Page {
    site: u32,
    tab: Tab,
    /// Since when it is out of sight.
    hidden: Option<Instant>,
}

impl Side {
    /// The page in the open panel.
    pub(super) fn page(&self) -> Option<&Tab> {
        self.pages.iter().find(|p| Some(p.site) == self.open).map(|p| &p.tab)
    }

    pub(super) fn tabs(&self) -> impl Iterator<Item = &Tab> {
        self.pages.iter().map(|p| &p.tab)
    }

    pub(super) fn tab_mut(&mut self, id: u32) -> Option<&mut Tab> {
        self.pages.iter_mut().map(|p| &mut p.tab).find(|t| t.id == id)
    }

    pub(super) fn rail(&self) -> Option<&BrowserView> {
        self.rail.as_ref()
    }
}

// ---------------------------------------------------------------- Saved sites

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
struct Site {
    id: u32,
    url: String,
    /// The site's icon as a data: URL, so the rail has it before the site is loaded.
    icon: String,
    /// Keep running while closed.
    keep: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    width: i32,
    sites: Vec<Site>,
}

impl Default for Saved {
    fn default() -> Self {
        Saved { width: 420, sites: vec![Site { id: 1, url: MUSIC.into(), icon: MUSIC_ICON.into(), keep: true }] }
    }
}

impl Saved {
    fn parse(bytes: &[u8]) -> Self {
        let mut s: Saved = serde_json::from_slice(bytes).unwrap_or_default();
        s.sites.retain(|x| can_open(&x.url));
        s
    }

    /// The saved site `url` belongs to, added if it is new.
    fn site_for(&mut self, url: &str) -> u32 {
        if let Some(s) = self.sites.iter().find(|s| authority(&s.url) == authority(url)) {
            return s.id;
        }
        let id = self.sites.iter().map(|s| s.id).max().unwrap_or(0) + 1;
        self.sites.push(Site { id, url: url.into(), ..Default::default() });
        id
    }
}

const FILE: &str = "panels.json";

thread_local! {
    static SAVED: RefCell<Option<Saved>> = const { RefCell::new(None) };
}

fn saved<R>(f: impl FnOnce(&mut Saved) -> R) -> R {
    SAVED.with(|s| f(s.borrow_mut().get_or_insert_with(|| std::fs::read(crate::profile_root().join(FILE)).map(|b| Saved::parse(&b)).unwrap_or_default())))
}

fn save() {
    if let Ok(b) = saved(|s| serde_json::to_vec(s)) {
        store::write_atomic(FILE, &b);
    }
}

fn site(id: u32) -> Option<Site> {
    saved(|s| s.sites.iter().find(|x| x.id == id).cloned())
}

/// The one page of Xenon's own that can be a panel. It is there from the start.
pub const MUSIC: &str = "xenon://music";
pub const MUSIC_ICON: &str = "data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'><rect width='24' height='24' rx='6' fill='%231e6be5'/><path d='M10 16.5V7.5l7-1.5v8.5' fill='none' stroke='white' stroke-width='1.8'/><circle cx='8.2' cy='16.5' r='2' fill='white'/><circle cx='15.2' cy='14.5' r='2' fill='white'/></svg>";

/// Websites, and otherwise never Xenon's own pages.
pub fn can_open(url: &str) -> bool {
    url == MUSIC || (url.starts_with("https://") || url.starts_with("http://")) && !authority(url).is_empty()
}

/// Host and port, which is what makes two addresses the same panel.
fn authority(url: &str) -> &str {
    let a = url.split_once("://").map_or("", |x| x.1).split(['/', '?', '#']).next().unwrap_or("");
    let a = a.rsplit_once('@').map_or(a, |x| x.1);
    a.strip_prefix("www.").unwrap_or(a)
}

// ---------------------------------------------------------------- Layout

const RAIL: i32 = 40;
const MIN_WIDTH: i32 = 260;

/// The column's width in an area of `area`: the page beside it always keeps some room.
fn fit(width: i32, area: i32) -> i32 {
    width.max(MIN_WIDTH).min((area - MIN_WIDTH).max(area / 2)).max(0)
}

fn width_in(win_id: u32) -> i32 {
    let area = win(win_id, |w| w.body.clone()).flatten().map_or(0, |b| b.bounds().width);
    fit(saved(|s| s.width), area)
}

wrap_panel_delegate! {
    struct SideDelegate {
        win_id: u32,
    }

    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: width_in(self.win_id), height: 100 }
        }
    }

    impl PanelDelegate {}
}

/// The page area changed size: measure the column again.
pub(super) fn resized(win_id: u32) {
    if let Some(v) = win(win_id, |w| w.side.view.clone().filter(|_| w.side.open.is_some())).flatten() {
        v.invalidate_layout();
    }
}

/// Put the column on the side away from the tabs, and show what should be on screen.
pub(super) fn arrange(win_id: u32) {
    let Some((body, content, view, rail, pages, on, full, left)) = win(win_id, |w| {
        let s = &w.side;
        let pages: Vec<(BrowserView, bool)> = s.pages.iter().filter_map(|p| Some((p.tab.view.clone()?, Some(p.site) == s.open))).collect();
        Some((w.body.clone()?, w.content.clone()?, s.view.clone()?, s.rail.clone(), pages, s.open.is_some() && (!w.fullscreen || s.full), s.full, w.right))
    })
    .flatten() else {
        return;
    };
    for (v, open) in &pages {
        v.set_visible((*open && on) as i32);
    }
    if let Some(r) = rail {
        r.set_visible(!full as i32);
        view.reorder_child_view(Some(&mut View::from(&r)), if left { -1 } else { 0 });
    }
    view.set_visible(on as i32);
    content.set_visible(!full as i32);
    body.reorder_child_view(Some(&mut View::from(&view)), if left { 0 } else { -1 });
    let settings = BoxLayoutSettings { horizontal: 1, cross_axis_alignment: AxisAlignment::STRETCH, ..Default::default() };
    if let Some(l) = body.set_to_box_layout(Some(&settings)) {
        l.set_flex_for_view(Some(&mut View::from(&content)), 1);
        l.set_flex_for_view(Some(&mut View::from(&view)), full as i32);
    }
    let settings = BoxLayoutSettings { horizontal: 1, cross_axis_alignment: AxisAlignment::STRETCH, ..Default::default() };
    if let Some(l) = view.set_to_box_layout(Some(&settings)) {
        for (v, _) in &pages {
            l.set_flex_for_view(Some(&mut View::from(v)), 1);
        }
    }
    view.invalidate_layout();
    body.layout();
}

// ---------------------------------------------------------------- Open, close, switch

/// Open `url` in the side panel; its site is kept in the list. `icon` if it is already known.
pub fn open(win_id: u32, url: &str, icon: &str) {
    if window_kind(win_id) != Some(Kind::Normal) || !can_open(url) {
        return;
    }
    let id = saved(|s| {
        let id = s.site_for(url);
        if let Some(x) = s.sites.iter_mut().find(|x| x.id == id).filter(|_| !icon.is_empty()) {
            x.icon = icon.into();
        }
        id
    });
    save();
    // Already loaded, at another address.
    let loaded = win(win_id, |w| w.side.pages.iter().find(|p| p.site == id && p.tab.url != url).and_then(|p| p.tab.view.clone())).flatten();
    show(win_id, id, url);
    if let Some(f) = loaded.and_then(|v| v.browser()).and_then(|b| b.main_frame()) {
        f.load_url(Some(&cs(url)));
    }
}

/// Open the site of a tab.
pub fn open_tab(win_id: u32, tab: u32) {
    // Panels are signed in as the main account.
    if let Some((url, icon)) = win(win_id, |w| w.tab_mut(tab).filter(|t| t.acct == 0).map(|t| (t.url.clone(), t.icon.clone()))).flatten() {
        open(win_id, &url, &icon);
    }
}

fn show(win_id: u32, id: u32, url: &str) {
    let Some((body, view, rail, has_page)) = win(win_id, |w| Some((w.body.clone()?, w.side.view.clone(), w.side.rail.is_some(), w.side.pages.iter().any(|p| p.site == id)))).flatten() else { return };
    let view = match view {
        Some(v) => v,
        None => {
            let Some(v) = panel_create(Some(&mut SideDelegate::new(win_id))) else { return };
            v.set_visible(0);
            body.add_child_view(Some(&mut View::from(&v)));
            win(win_id, |w| w.side.view = Some(v.clone()));
            v
        }
    };
    if !rail {
        let mut delegate = UiViewDelegate::new(Arc::new(AtomicI32::new(RAIL)), Arc::new(std::sync::atomic::AtomicBool::new(true)), win_id, Role::SideBar);
        let Some(r) = browser_view_create(Some(&mut client()), Some(&cs("xenon://ui/panel")), Some(&view_settings(true)), None, None, Some(&mut delegate)) else { return };
        win(win_id, |w| w.side.rail = Some(r.clone()));
        view.add_child_view(Some(&mut View::from(&r)));
    }
    if !has_page {
        let Some(p) = new_page_view(win_id, Kind::Normal, 0, url) else { return };
        let mut tab = Tab::new(next_tab_id(), url, "");
        tab.view = Some(p.clone());
        // Known before it is attached, which creates its browser.
        win(win_id, |w| w.side.pages.push(Page { site: id, tab, hidden: None }));
        view.add_child_view(Some(&mut View::from(&p)));
    }
    leave(win_id, Some(id));
    win(win_id, |w| {
        w.side.last = Some(id);
        w.side.focused = true;
    });
    arrange(win_id);
    focus(win_id);
    relayout(win_id); // its permission prompts
    mark_dirty(win_id);
}

/// Switch from the site on screen to `next`; the one left starts its time to unload.
fn leave(win_id: u32, next: Option<u32>) {
    let left = win(win_id, |w| {
        if w.side.find && w.side.open != next {
            w.find_open = false;
            w.side.find = false;
        }
        let old = std::mem::replace(&mut w.side.open, next).filter(|o| Some(*o) != next);
        w.side.pages.iter_mut().find(|p| Some(p.site) == next).map(|p| p.hidden = None);
        w.side.pages.iter_mut().find(|p| Some(p.site) == old).map(|p| {
            p.hidden = Some(Instant::now());
            p.tab.id
        })
    })
    .flatten();
    if let Some(t) = left {
        unload_later(win_id, t, UNLOAD_MS);
    }
}

/// Close the panel: its page goes out of sight (see `unload_later`).
pub fn hide(win_id: u32) {
    if win(win_id, |w| w.side.open.is_none()).unwrap_or(true) {
        return;
    }
    leave(win_id, None);
    let (rail, view) = win(win_id, |w| {
        w.side.focused = false;
        (w.side.rail.take(), w.side.view.clone())
    })
    .unwrap_or_default();
    if let (Some(r), Some(v)) = (rail, view) {
        v.remove_child_view(Some(&mut View::from(&r))); // dropping it closes its browser
    }
    arrange(win_id);
    relayout(win_id);
    focus_page(win_id);
    mark_dirty(win_id);
}

/// The shortcut: close the panel, or bring back the last one. Without any saved, the current site.
pub fn toggle(win_id: u32) {
    if window_kind(win_id) != Some(Kind::Normal) {
        return;
    }
    let Some((open, last, page)) = win(win_id, |w| (w.side.open.is_some(), w.side.last, w.page().filter(|t| t.acct == 0).map(|t| (t.url.clone(), t.icon.clone())))) else { return };
    if open {
        return hide(win_id);
    }
    if let Some(s) = last.and_then(site).or_else(|| saved(|s| s.sites.first().cloned())) {
        return show(win_id, s.id, &s.url);
    }
    match page.filter(|p| can_open(&p.0)) {
        Some((url, icon)) => self::open(win_id, &url, &icon),
        None => set_toast(win_id, json!({"text": "Open a website first, then its side panel", "ok": false})),
    }
}

pub fn focus(win_id: u32) {
    if let Some(v) = win(win_id, |w| w.side.page().and_then(|t| t.view.clone())).flatten() {
        v.request_focus();
        if let Some(h) = v.browser().and_then(|b| b.host()) {
            h.set_focus(1);
        }
    }
}

/// The keyboard went to a browser of this window.
pub(super) fn focus_moved(win_id: u32, role: Role) {
    if role != Role::Menu {
        win(win_id, |w| w.side.focused = matches!(role, Role::Panel(_) | Role::SideBar));
    }
}

/// A page loading in a panel may not take the keyboard from the tab.
pub fn focused(win_id: u32) -> bool {
    win(win_id, |w| w.side.focused).unwrap_or(false)
}

/// Move the panel's page into the tabs, as it is: nothing reloads.
fn to_tab(win_id: u32) {
    let Some((page, side, active)) = win(win_id, |w| {
        let i = w.side.pages.iter().position(|p| Some(p.site) == w.side.open)?;
        Some((w.side.pages.remove(i), w.side.view.clone()?, w.active))
    })
    .flatten() else {
        return;
    };
    let mut tab = page.tab;
    let Some(view) = tab.view.take() else { return };
    side.remove_child_view(Some(&mut View::from(&view)));
    hide(win_id);
    let id = tab.id;
    adopt_tab(win_id, active, tab, view);
    select_tab(win_id, id);
    schedule_session_save();
}

/// Take a site off the list, in every window.
fn remove(id: u32) {
    saved(|s| s.sites.retain(|x| x.id != id));
    save();
    for w in window_ids() {
        if win(w, |w| w.side.open == Some(id)).unwrap_or(false) {
            hide(w);
        }
        let page = win(w, |w| w.side.pages.iter().find(|p| p.site == id).and_then(|p| p.tab.view.clone())).flatten();
        close(page);
        mark_dirty(w);
    }
}

fn close(view: Option<BrowserView>) {
    if let Some(h) = view.and_then(|v| v.browser()).and_then(|b| b.host()) {
        h.close_browser(1);
    }
}

/// A panel's page has closed (unloaded, or closed itself): remove what is left of it.
pub(super) fn gone(win_id: u32, tab: u32) {
    let Some((page, side, open, full)) = win(win_id, |w| {
        let i = w.side.pages.iter().position(|p| p.tab.id == tab)?;
        let p = w.side.pages.remove(i);
        w.infobars.retain(|b| b.tab != tab);
        let open = w.side.open == Some(p.site);
        Some((p, w.side.view.clone(), open, w.side.full))
    })
    .flatten() else {
        return;
    };
    if let (Some(v), Some(s)) = (page.tab.view, side) {
        s.remove_child_view(Some(&mut View::from(&v)));
    }
    if open {
        if full {
            set_fullscreen(win_id, false);
        }
        hide(win_id);
    }
    mark_dirty(win_id);
}

// ---------------------------------------------------------------- Unloading

const UNLOAD_MS: i64 = 3 * 60_000;

/// The page answers (`unload`) unless it plays media or holds unsaved typing; then it is asked again.
/// shortcut: sound made without a media element (Web Audio) in a page that does not announce it is not noticed; "Keep running" covers those.
fn unload_later(win_id: u32, tab: u32, ms: i64) {
    let Some(since) = win(win_id, |w| w.side.pages.iter().find(|p| p.tab.id == tab).and_then(|p| p.hidden)).flatten() else { return };
    on_ui_delayed(ms, move || {
        let page = win(win_id, |w| w.side.pages.iter().find(|p| p.tab.id == tab && p.hidden == Some(since)).map(|p| (p.site, p.tab.view.clone()))).flatten();
        let Some((id, view)) = page else { return };
        if site(id).is_some_and(|s| s.keep) {
            return;
        }
        if let Some(b) = view.and_then(|v| v.browser()) {
            crate::inject::ask_idle(&b);
        }
        unload_later(win_id, tab, 60_000);
    });
}

/// The page said it is idle.
pub(super) fn unload(win_id: u32, tab: u32) {
    let page = win(win_id, |w| w.side.pages.iter().find(|p| p.tab.id == tab && p.hidden.is_some()).map(|p| (p.site, p.tab.view.clone()))).flatten();
    if let Some((_, view)) = page.filter(|(id, _)| !site(*id).is_some_and(|s| s.keep)) {
        close(view);
    }
}

// ---------------------------------------------------------------- Commands

/// A shortcut pressed while the panel has the keyboard: it is about the panel, not the tab beside it.
pub fn run_action(win_id: u32, action: &str) {
    let Some(page) = win(win_id, |w| w.side.page().map(|t| (t.id, w.side.open))).flatten() else {
        super::run_action(win_id, action);
        return;
    };
    match action {
        "close_tab" => hide(win_id),
        "mute_tab" => mute(win_id, page.0),
        "home" => {
            let f = win(win_id, |w| w.side.page().and_then(|t| t.view.clone())).flatten().and_then(|v| v.browser()).and_then(|b| b.main_frame());
            if let (Some(f), Some(s)) = (f, page.1.and_then(site)) {
                f.load_url(Some(&cs(&s.url)));
            }
        }
        // These would change the tab beside it.
        "pin_tab" | "open_in_panel" => {}
        "back" | "forward" | "reload" | "reload_hard" | "stop" | "find" | "print" | "save_page" | "view_source" | "dev_tools" | "zoom_in" | "zoom_out" | "zoom_reset" | "popout_video" | "reader_mode" | "restyle"
        | "toggle_shields" | "bookmark_page" | "duplicate_tab" | "send_to_phone" | "listen" | "highlight" | "screenshot" | "save_offline" => {
            win(win_id, |w| w.side.acting = true);
            super::run_action(win_id, action);
            win(win_id, |w| w.side.acting = false);
        }
        _ => {
            super::run_action(win_id, action);
        }
    }
}

fn mute(win_id: u32, tab: u32) {
    let host = win(win_id, |w| {
        let t = w.side.tab_mut(tab)?;
        t.muted = !t.muted;
        Some((t.view.as_ref()?.browser()?.host()?, t.muted))
    })
    .flatten();
    if let Some((h, m)) = host {
        h.set_audio_muted(m as i32);
    }
}

pub(super) fn fullscreen(win_id: u32, on: bool) {
    win(win_id, |w| w.side.full = on && w.side.open.is_some());
}

/// Its page, if that is what fills the screen.
pub(super) fn full_browser(win_id: u32) -> Option<Browser> {
    win(win_id, |w| w.side.page().filter(|_| w.side.full).and_then(|t| t.view.clone())).flatten()?.browser()
}

/// Buttons of the rail.
pub(super) fn command(win_id: u32, cmd: &J) -> J {
    let n = |k: &str| cmd[k].as_i64().unwrap_or(0) as i32;
    let id = n("id") as u32;
    match cmd["cmd"].as_str().unwrap_or("") {
        "ready" => push(win_id),
        "panel_close" => crate::app::on_ui(move || hide(win_id)), // after answering the rail, which goes away
        "panel_tab" => crate::app::on_ui(move || to_tab(win_id)),
        c @ ("panel_back" | "panel_reload") => {
            run_action(win_id, &c[6..]);
            focus(win_id);
        }
        "panel_open" => {
            if let Some(s) = site(id) {
                show(win_id, id, &s.url);
            }
        }
        "panel_menu" => menu(win_id, id, n("x"), n("y")),
        "panel_width" => {
            saved(|s| s.width = n("w").clamp(MIN_WIDTH, 4000));
            if cmd["done"] == true {
                save();
            }
            arrange(win_id);
            mark_dirty(win_id);
        }
        _ => return json!({"error": "unknown command"}),
    }
    json!({"ok": true})
}

fn menu(win_id: u32, id: u32, x: i32, y: i32) {
    let Some(s) = site(id) else { return };
    let Some((origin, tab)) = win(win_id, |w| {
        let (b, v, r) = (w.body.as_ref()?.bounds(), w.side.view.as_ref()?.bounds(), w.side.rail.as_ref()?.bounds());
        let tab = w.side.pages.iter().find(|p| p.site == id).map(|p| (p.tab.id, p.tab.muted));
        Some(((b.x + v.x + r.x, b.y + v.y + r.y, b.y + b.height), tab))
    })
    .flatten() else {
        return;
    };
    let Some(mut b) = MenuBuilder::new() else { return };
    let m = b.model.clone();
    b.check(&m, "Keep running when closed", s.keep, move || {
        saved(|s| s.sites.iter_mut().filter(|x| x.id == id).for_each(|x| x.keep = !x.keep));
        save();
        // One that is already closed goes back to being unloaded (if it is kept, this does nothing).
        for w in window_ids() {
            if let Some(t) = win(w, |w| w.side.pages.iter().find(|p| p.site == id && p.hidden.is_some()).map(|p| p.tab.id)).flatten() {
                unload_later(w, t, UNLOAD_MS);
            }
            mark_dirty(w);
        }
    });
    if let Some((t, muted)) = tab {
        b.item(&m, if muted { "Unmute site" } else { "Mute site" }, None, move || mute(win_id, t));
    }
    m.add_separator();
    b.item(&m, "Remove from side panel", None, move || remove(id));
    // Low on the rail, leave the menu room to open.
    show_menu(win_id, b, origin.0 + x, (origin.1 + y).min(origin.2 - 130).max(origin.1), MenuAnchorPosition::TOPLEFT);
}

/// "Side panel" entries of the main menu.
pub(super) fn main_menu_items(b: &mut MenuBuilder, m: &Menu, win_id: u32) {
    let Some((Kind::Normal, open, web)) = win(win_id, |w| (w.kind, w.side.open.is_some(), w.page().is_some_and(|t| t.acct == 0 && can_open(&t.url)))) else { return };
    if web {
        b.item(m, "Open in side panel", keys_for("open_in_panel").as_deref(), move || {
            super::run_action(win_id, "open_in_panel");
        });
    }
    if any_saved() {
        b.item(m, if open { "Close side panel" } else { "Show side panel" }, keys_for("toggle_panel").as_deref(), move || toggle(win_id));
    }
}

pub fn any_saved() -> bool {
    saved(|s| !s.sites.is_empty())
}

/// Send the rail its state (with every update of the toolbar; there is no rail while the panel is closed).
pub(super) fn push(win_id: u32) {
    let Some((rail, page, open, loaded, left)) = win(win_id, |w| {
        let page = w.side.page().map(|t| (t.url.clone(), t.title.clone(), t.loading, t.can_back));
        let loaded: Vec<(u32, String)> = w.side.pages.iter().map(|p| (p.site, p.tab.icon.clone())).collect();
        Some((w.side.rail.clone()?, page, w.side.open, loaded, w.right))
    })
    .flatten() else {
        return;
    };
    let new_icon = saved(|s| {
        let mut new = false;
        for x in s.sites.iter_mut().filter(|x| x.icon.is_empty()) {
            if let Some((_, icon)) = loaded.iter().find(|(id, i)| *id == x.id && !i.is_empty()) {
                x.icon = icon.clone();
                new = true;
            }
        }
        new
    });
    if new_icon {
        save();
    }
    let s = crate::themes::now();
    let (url, title, loading, back) = page.unwrap_or_default();
    let sites: Vec<J> = saved(|s| {
        s.sites
            .iter()
            .map(|x| {
                let live = loaded.iter().find(|(id, _)| *id == x.id);
                let icon = live.map(|l| &l.1).filter(|i| !i.is_empty()).unwrap_or(&x.icon);
                json!({"id": x.id, "name": if x.url == MUSIC { "Music" } else { authority(&x.url) }, "icon": icon, "open": Some(x.id) == open, "loaded": live.is_some(), "keep": x.keep})
            })
            .collect()
    });
    let p = json!({
        "theme": if s.force_dark_pages { "dark" } else { s.theme.as_str() }, "accent": s.accent, "tint": s.tint, "reduced": s.reduced_motion, "left": left,
        "width": width_in(win_id), "name": if url.starts_with(MUSIC) { "" } else { authority(&url) }, "secure": url.starts_with("https://"), "title": title, "loading": loading, "back": back,
        "sites": sites, "key": keys_for("toggle_panel"), "minutes": UNLOAD_MS / 60_000,
    });
    if let Some(f) = rail.browser().and_then(|b| b.main_frame()) {
        call_page(&f, "panel", p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_always_leaves_room_for_the_page() {
        assert_eq!(fit(420, 1280), 420);
        assert_eq!(fit(10, 1280), MIN_WIDTH);
        assert_eq!(fit(5000, 1280), 1280 - MIN_WIDTH);
        assert_eq!(fit(420, 400), 200);
        assert_eq!(fit(420, 0), 0);
    }

    #[test]
    fn one_panel_per_site_and_only_websites() {
        let mut s = Saved::default();
        let a = s.site_for("https://www.chat.example/channels/1");
        assert_eq!(s.site_for("https://chat.example/other?x"), a);
        let b = s.site_for("http://localhost:8080/");
        assert_ne!(s.site_for("http://localhost:9090/"), b);
        assert_eq!(s.sites.len(), 4, "Music is there from the start");
        assert!(can_open(MUSIC) && !can_open("xenon://music/../settings") && !can_open("xenon://settings") && !can_open("javascript:alert(1)") && !can_open("file:///etc/passwd") && !can_open("https://"));
        assert_eq!(authority("https://good.example@evil.example/x"), "evil.example");
        // A damaged or edited file never opens anything but websites.
        assert_eq!(Saved::parse(b"{oops").sites.len(), 1);
        assert_eq!(Saved::parse(br#"{"sites":[{"id":1,"url":"xenon://settings"},{"id":2,"url":"https://a.example/"}]}"#).sites.len(), 1);
    }
}
