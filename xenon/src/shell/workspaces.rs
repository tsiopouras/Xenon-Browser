//! Workspaces: a normal window can hold several named sets of tabs and shows one of them.
//! All tabs stay in `Win::tabs` and carry the id of their workspace; `arrange` keeps the tabs of a
//! workspace together. A child module of `shell`, so it can use the window manager's internals.

use super::groups::{Group, dropped, hidden};
use super::*;

/// Colours a workspace can have, with the names screen readers say. "" = the accent colour from Settings.
pub const COLORS: &[(&str, &str)] =
    &[("", "Accent colour"), ("#0a84ff", "Blue"), ("#2e9e6b", "Green"), ("#d9932b", "Amber"), ("#e05d44", "Red"), ("#c2409f", "Pink"), ("#8e6cf0", "Purple"), ("#7a8294", "Grey")];
const NAME_MAX: usize = 40;

#[derive(Clone, Debug, PartialEq)]
pub struct Workspace {
    pub id: u32,
    pub name: String,
    pub color: String,
    /// The tab to show when switching back to it (only kept up to date when leaving it).
    pub active: u32,
}

/// The workspaces of a window: always at least one, `cur` is the one on screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Spaces {
    pub list: Vec<Workspace>,
    pub cur: u32,
}

impl Default for Spaces {
    fn default() -> Self {
        Spaces { list: vec![Workspace { id: 1, name: "Main".into(), color: String::new(), active: 0 }], cur: 1 }
    }
}

impl Spaces {
    pub fn has(&self, ws: u32) -> bool {
        self.list.iter().any(|x| x.id == ws)
    }

    fn get(&mut self, ws: u32) -> Option<&mut Workspace> {
        self.list.iter_mut().find(|x| x.id == ws)
    }

    fn name(&self, ws: u32) -> String {
        self.list.iter().find(|x| x.id == ws).map(|x| x.name.clone()).unwrap_or_default()
    }

    /// Make `ws` the current workspace, remembering `active` as the tab of the one being left.
    pub fn enter(&mut self, ws: u32, active: u32) {
        if ws != self.cur && self.has(ws) {
            let cur = self.cur;
            if let Some(x) = self.get(cur) {
                x.active = active;
            }
            self.cur = ws;
        }
    }

    fn add(&mut self) -> u32 {
        let id = self.list.iter().map(|x| x.id).max().unwrap_or(0) + 1;
        // The first colour nobody uses yet.
        let color = COLORS.iter().map(|c| c.0).find(|c| self.list.iter().all(|x| x.color != *c)).unwrap_or(COLORS[1].0);
        self.list.push(Workspace { id, name: format!("Workspace {}", self.list.len() + 1), color: color.into(), active: 0 });
        id
    }
}

/// Keep the tab list in order: by workspace, pinned tabs first, tabs of a group together (where its
/// first tab is). A tab whose workspace is unknown joins the current one; pinned tabs have no group.
pub fn arrange(tabs: &mut [Tab], s: &Spaces) {
    for t in tabs.iter_mut().filter(|t| !s.has(t.ws)) {
        t.ws = s.cur;
    }
    for t in tabs.iter_mut().filter(|t| t.pinned) {
        t.group = 0;
    }
    tabs.sort_by_key(|t| (s.list.iter().position(|x| x.id == t.ws), !t.pinned)); // stable
    if tabs.iter().any(|t| t.group != 0) {
        let place: Vec<(u32, usize)> =
            tabs.iter().enumerate().map(|(i, t)| (t.id, if t.group == 0 { i } else { tabs.iter().position(|x| x.group == t.group && x.ws == t.ws).unwrap_or(i) })).collect();
        tabs.sort_by_key(|t| place.iter().find(|p| p.0 == t.id).map(|p| p.1));
    }
}

/// Move a tab to position `to` among the tabs of its workspace.
pub fn reorder(tabs: &mut Vec<Tab>, s: &Spaces, id: u32, to: usize) {
    let Some(i) = tabs.iter().position(|t| t.id == id) else { return };
    let t = tabs.remove(i);
    let first = tabs.iter().position(|x| x.ws == t.ws).unwrap_or(0);
    let n = tabs.iter().filter(|x| x.ws == t.ws).count();
    tabs.insert(first + to.min(n), t);
    dropped(tabs, id);
    arrange(tabs, s);
}

/// The tab of `ws` to show once the tab at index `i` is gone: the one to the right, else to the left,
/// and one inside a collapsed group only if there is no other.
pub fn successor(tabs: &[Tab], groups: &[Group], i: usize, ws: u32) -> Option<u32> {
    let near = |ok: &dyn Fn(&&Tab) -> bool| tabs.iter().skip(i).find(ok).or_else(|| tabs[..i].iter().rev().find(ok)).map(|t| t.id);
    near(&|t| t.ws == ws && !hidden(t, groups, 0)).or_else(|| near(&|t| t.ws == ws))
}

/// The tab to show when switching to `ws`: the one it was left on, else the last used one.
fn resume(tabs: &[Tab], s: &Spaces, ws: u32) -> Option<u32> {
    let left = s.list.iter().find(|x| x.id == ws).map_or(0, |x| x.active);
    let here = || tabs.iter().filter(|t| t.ws == ws);
    here().find(|t| t.id == left).or_else(|| here().max_by_key(|t| t.last_active)).map(|t| t.id)
}

/// Hand all tabs of `ws` to `to` (at its end) and remove `ws`. Returns the tabs that moved.
fn merge(tabs: &mut Vec<Tab>, s: &mut Spaces, ws: u32, to: u32) -> Vec<u32> {
    let (mut moved, mut rest): (Vec<Tab>, Vec<Tab>) = std::mem::take(tabs).into_iter().partition(|t| t.ws == ws);
    let ids = moved.iter().map(|t| t.id).collect();
    moved.iter_mut().for_each(|t| t.ws = to);
    rest.extend(moved);
    *tabs = rest;
    s.list.retain(|x| x.id != ws);
    if s.cur == ws {
        s.cur = to;
    }
    arrange(tabs, s);
    ids
}

// ---------------------------------------------------------------- Commands

pub fn switch(win_id: u32, ws: u32) {
    let Some(target) = win(win_id, |w| (w.spaces.cur != ws && w.spaces.has(ws)).then(|| resume(&w.tabs, &w.spaces, ws))).flatten() else { return };
    match target {
        Some(t) => select_tab(win_id, t),
        None => {
            win(win_id, |w| w.spaces.enter(ws, w.active));
            new_tab(win_id, &default_new_tab(Kind::Normal), true);
        }
    }
    schedule_session_save();
}

pub fn action(win_id: u32, action: &str) {
    if window_kind(win_id) != Some(Kind::Normal) {
        return;
    }
    if action == "new_workspace" {
        create(win_id, None);
        return;
    }
    let to = win(win_id, |w| {
        let n = w.spaces.list.len();
        let i = w.spaces.list.iter().position(|x| x.id == w.spaces.cur).unwrap_or(0);
        w.spaces.list[(i + if action == "next_workspace" { 1 } else { n - 1 }) % n].id
    });
    if let Some(ws) = to {
        switch(win_id, ws);
    }
}

/// Add a workspace (holding `tab`, or a new tab), switch to it and ask for its name.
fn create(win_id: u32, tab: Option<u32>) {
    let Some(ws) = win(win_id, |w| w.spaces.add()) else { return };
    if let Some(t) = tab {
        move_to(win_id, t, ws);
    }
    switch(win_id, ws);
    on_ui_delayed(60, move || rename(win_id, 0)); // once the toolbar shows the workspace button (see flush)
}

/// Turn a name in the toolbar into a text box: a group's, or the workspace's (`group` 0).
pub fn rename(win_id: u32, group: u32) {
    let Some(ui) = win(win_id, |w| w.ui.clone()).flatten() else { return };
    ui.request_focus();
    if let Some(f) = ui.browser().and_then(|b| b.main_frame()) {
        f.execute_java_script(Some(&cs(&format!("window.xenon&&xenon.rename({group})"))), None, 0);
    }
}

fn move_to(win_id: u32, tab: u32, ws: u32) {
    let Some(next) = win(win_id, |w| {
        let i = w.tabs.iter().position(|t| t.id == tab)?;
        if !w.spaces.has(ws) || w.tabs[i].ws == ws {
            return None;
        }
        let mut t = w.tabs.remove(i);
        t.ws = ws;
        t.group = 0;
        w.tabs.push(t);
        let next = if w.active == tab { successor(&w.tabs, &w.groups, i, w.spaces.cur) } else { Some(w.active) };
        arrange(&mut w.tabs, &w.spaces);
        if w.split.is_some_and(|(a, b)| a == tab || b == tab) {
            w.split = None;
        }
        Some(next)
    })
    .flatten() else {
        return;
    };
    match next {
        Some(t) => select_tab(win_id, t),
        None => {
            new_tab(win_id, &default_new_tab(Kind::Normal), true);
        }
    }
    schedule_session_save();
}

/// Delete a workspace. Its tabs move to `to`; with `close` they are then closed there, so a page
/// that refuses to close (unsaved changes) is still in reach.
fn delete(win_id: u32, ws: u32, to: u32, close: bool) {
    let Some((ids, stay, next)) = win(win_id, |w| {
        if ws == to || !w.spaces.has(ws) || !w.spaces.has(to) {
            return None;
        }
        let was_shown = w.spaces.cur == ws;
        let next = resume(&w.tabs, &w.spaces, to);
        Some((merge(&mut w.tabs, &mut w.spaces, ws, to), !(was_shown && close), next))
    })
    .flatten() else {
        return;
    };
    match next {
        // The page on screen stays on screen, now in its new workspace.
        _ if stay => mark_dirty(win_id),
        Some(t) => select_tab(win_id, t),
        None => {
            new_tab(win_id, &default_new_tab(Kind::Normal), true);
        }
    }
    if close {
        for t in ids {
            close_tab(win_id, t);
        }
    }
    schedule_session_save();
}

/// Commands from the toolbar and menu pages.
pub fn command(win_id: u32, cmd: &J, x: i32, y: i32) -> J {
    if let Some(r) = groups::command(win_id, cmd, x, y) {
        return r;
    }
    if window_kind(win_id) != Some(Kind::Normal) {
        return json!({"error": "normal windows only"});
    }
    match cmd["cmd"].as_str().unwrap_or("") {
        "ws_menu" => menu(win_id, x, y),
        "ws_edit" => {
            win(win_id, |w| {
                let cur = w.spaces.cur;
                if let Some(x) = w.spaces.get(cur) {
                    edit(&mut x.name, &mut x.color, cmd);
                }
            });
            mark_dirty(win_id);
            schedule_session_save();
        }
        _ => return json!({"error": "unknown command"}),
    }
    json!({"ok": true})
}

/// Apply a name (kept if left empty) and a colour from the palette.
pub fn edit(name: &mut String, color: &mut String, cmd: &J) {
    if let Some(s) = cmd["name"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
        *name = s.chars().filter(|c| !c.is_control()).take(NAME_MAX).collect();
    }
    if let Some(c) = cmd["color"].as_str().filter(|c| COLORS.iter().any(|x| x.0 == *c)) {
        *color = c.into();
    }
}

// ---------------------------------------------------------------- Menus

/// Colour dot next to a menu item (`on` = the current one).
pub(super) fn dot(b: &mut MenuBuilder, item: i32, color: &str, on: bool) {
    b.panel.get_or_insert_with(|| json!({"dots": {}}))["dots"][item.to_string()] = json!({"color": color, "on": on});
}

/// The workspace list: in the toolbar's menu and in the main menu.
fn fill(b: &mut MenuBuilder, m: &Menu, win_id: u32) {
    let Some(s) = win(win_id, |w| w.spaces.clone()) else { return };
    if s.list.len() > 1 {
        for x in &s.list {
            let ws = x.id;
            let i = b.item(m, &x.name, None, move || switch(win_id, ws));
            dot(b, i, &x.color, ws == s.cur);
        }
        m.add_separator();
    }
    b.item(m, "New workspace", keys_for("new_workspace").as_deref(), move || create(win_id, None));
    for (i, names) in PARKED.with(|p| p.borrow().iter().map(parked_names).enumerate().collect::<Vec<_>>()) {
        b.item(m, &format!("Reopen {names}"), None, move || {
            let j = PARKED.with(|p| {
                let mut p = p.borrow_mut();
                if i < p.len() { p.remove(i) } else { J::Null }
            });
            if let Some(s) = Saved::parse(&j) {
                s.open();
            }
        });
    }
}

pub(super) fn main_menu_items(b: &mut MenuBuilder, m: &Menu, win_id: u32) {
    let one = win(win_id, |w| w.kind != Kind::Normal || w.spaces.list.len() < 2).unwrap_or(true);
    if window_kind(win_id) != Some(Kind::Normal) {
        return;
    }
    if one && PARKED.with(|p| p.borrow().is_empty()) {
        fill(b, m, win_id);
    } else if let Some(sub) = b.sub(m, "Workspaces") {
        fill(b, &sub, win_id);
    }
}

/// The toolbar's menu: the list, and what can be done with the current workspace.
fn menu(win_id: u32, x: i32, y: i32) {
    let Some(mut b) = MenuBuilder::new() else { return };
    let m = b.model.clone();
    fill(&mut b, &m, win_id);
    let Some((s, blank)) = win(win_id, |w| (w.spaces.clone(), w.tabs.iter().filter(|t| t.ws == w.spaces.cur).all(|t| is_blank(&t.url)))) else { return };
    let ws = s.cur;
    m.add_separator();
    b.item(&m, &format!("Rename {}", s.name(ws)), None, move || rename(win_id, 0));
    if let Some(to) = s.list.iter().rev().map(|x| x.id).find(|i| *i < ws).or(s.list.iter().map(|x| x.id).find(|i| *i != ws)) {
        b.item(&m, &format!("Delete {}{}", s.name(ws), if blank { "" } else { "…" }), None, move || {
            if blank {
                delete(win_id, ws, to, true);
            } else {
                // Through the page: a menu reopened from its own item gets no keyboard.
                focus_page(win_id);
                on_ui_delayed(80, move || delete_menu(win_id, ws, to, x, y));
            }
        });
    }
    if let (Some(p), Some(c)) = (&mut b.panel, s.list.iter().find(|x| x.id == ws)) {
        p["colors"] = json!({"cmd": "ws_edit", "color": c.color, "all": COLORS});
    }
    show_menu(win_id, b, x, y, MenuAnchorPosition::TOPLEFT);
}

pub(super) fn tab_menu_items(b: &mut MenuBuilder, m: &Menu, win_id: u32, tab: u32) {
    let Some((Kind::Normal, s)) = win(win_id, |w| (w.kind, w.spaces.clone())) else { return };
    if s.list.len() < 2 {
        b.item(m, "Move to new workspace", None, move || create(win_id, Some(tab)));
    } else if let Some(sub) = b.sub(m, "Move to workspace") {
        for x in s.list.iter().filter(|x| x.id != s.cur) {
            let ws = x.id;
            let i = b.item(&sub, &x.name, None, move || move_to(win_id, tab, ws));
            dot(b, i, &x.color, false);
        }
        sub.add_separator();
        b.item(&sub, "New workspace", None, move || create(win_id, Some(tab)));
    }
}

fn delete_menu(win_id: u32, ws: u32, neighbour: u32, x: i32, y: i32) {
    let Some((s, n)) = win(win_id, |w| (w.spaces.clone(), w.tabs.iter().filter(|t| t.ws == ws).count())) else { return };
    let Some(mut b) = MenuBuilder::new() else { return };
    let m = b.model.clone();
    let tabs = if n == 1 { "1 tab".to_string() } else { format!("{n} tabs") };
    for t in s.list.iter().filter(|t| t.id != ws) {
        let to = t.id;
        let i = b.item(&m, &format!("Move {tabs} to {}", t.name), None, move || delete(win_id, ws, to, false));
        dot(&mut b, i, &t.color, false);
    }
    b.item(&m, &format!("Close {tabs}"), None, move || delete(win_id, ws, neighbour, true));
    m.add_separator();
    b.item(&m, "Cancel", None, || {});
    if let Some(p) = &mut b.panel {
        p["title"] = json!(format!("Delete {}?", s.name(ws)));
    }
    win(win_id, |w| w.menu_closed_at = None); // opens from the menu that just closed
    show_menu(win_id, b, x, y, MenuAnchorPosition::TOPLEFT);
}

fn is_blank(url: &str) -> bool {
    url.is_empty() || url == "about:blank" || url.starts_with("xenon://start")
}

/// What the toolbar shows: nothing while there is only one workspace.
pub fn state(s: &Spaces) -> J {
    match s.list.iter().position(|x| x.id == s.cur) {
        Some(i) if s.list.len() > 1 => json!({"i": i, "name": s.list[i].name, "color": s.list[i].color}),
        _ => J::Null,
    }
}

// ---------------------------------------------------------------- Session file

thread_local! {
    /// Closed windows that held workspaces. They stay in the session file and can be reopened:
    /// workspaces only go away when they are deleted.
    static PARKED: RefCell<Vec<J>> = const { RefCell::new(vec![]) };
}

fn parked_names(w: &J) -> String {
    w["workspaces"].as_array().into_iter().flatten().filter_map(|x| x["name"].as_str()).collect::<Vec<_>>().join(", ")
}

pub fn parked() -> Vec<J> {
    PARKED.with(|p| p.borrow().clone())
}

/// A window is closing while others stay open.
pub fn park(w: &Win) {
    if w.kind == Kind::Normal && w.spaces.list.len() > 1 {
        PARKED.with(|p| p.borrow_mut().push(save(&w.tabs, w.active, &w.spaces, &w.groups)));
    }
}

/// A window for session.json. The current workspace is the one of the active tab.
pub fn save(tabs: &[Tab], active: u32, s: &Spaces, groups: &[Group]) -> J {
    let tabs: Vec<&Tab> = tabs.iter().filter(|t| !t.url.is_empty()).collect();
    let index = |id: u32| tabs.iter().position(|t| t.id == id);
    json!({
        "tabs": tabs.iter().map(|t| json!({"url": t.url, "title": t.title, "pinned": t.pinned, "ws": t.ws, "group": t.group, "used": t.used, "acct": t.acct, "keep": t.keep.save()})).collect::<Vec<_>>(),
        "active": index(active).unwrap_or(0),
        "saved": store::now(),
        "workspaces": s.list.iter().map(|x| json!({"id": x.id, "name": x.name, "color": x.color, "active": index(x.active)})).collect::<Vec<_>>(),
        "groups": groups.iter().filter(|g| tabs.iter().any(|t| t.group == g.id)).map(Group::save).collect::<Vec<_>>(),
    })
}

/// A window read from session.json (files from before workspaces have only url and pinned).
#[derive(Default)]
struct SavedTab {
    url: String,
    title: String,
    pinned: bool,
    ws: u32,
    group: u32,
    used: u64,
    acct: u32,
    keep: crate::restore::Keep,
}

pub struct Saved {
    tabs: Vec<SavedTab>,
    active: usize,
    groups: Vec<Group>,
    /// `Workspace::active` is an index into `tabs` here, plus 1.
    spaces: Spaces,
}

impl Saved {
    pub fn parse(w: &J) -> Option<Saved> {
        let id = |j: &J| j.as_u64().unwrap_or(0) as u32;
        let mut spaces = Spaces { list: vec![], cur: 0 };
        for x in w["workspaces"].as_array().into_iter().flatten() {
            let ws = id(&x["id"]);
            if ws != 0 && !spaces.has(ws) {
                let mut s = Workspace { id: ws, name: format!("Workspace {ws}"), color: String::new(), active: x["active"].as_u64().map_or(0, |i| i as u32 + 1) };
                edit(&mut s.name, &mut s.color, x);
                spaces.list.push(s);
            }
        }
        if spaces.list.is_empty() {
            spaces = Spaces::default();
        }
        let first = spaces.list[0].id;
        let mut groups: Vec<Group> = vec![];
        for g in w["groups"].as_array().into_iter().flatten().filter_map(Group::parse) {
            if groups.iter().all(|x| x.id != g.id) {
                groups.push(g);
            }
        }
        let group = |j: &J| Some(id(&j["group"])).filter(|i| groups.iter().any(|g| g.id == *i)).unwrap_or(0);
        let now = store::now();
        let used = |t: &J| t["used"].as_u64().map_or(now, |u| crate::tidy::used_after_break(u, w["saved"].as_u64().unwrap_or(now), now));
        let accounts = crate::accounts::ids();
        let text = |j: &J| j.as_str().unwrap_or("").to_string();
        let tabs: Vec<_> = w["tabs"]
            .as_array()?
            .iter()
            .map(|t| SavedTab { url: text(&t["url"]), title: text(&t["title"]), pinned: t["pinned"].as_bool().unwrap_or(false), ws: Some(id(&t["ws"])).filter(|x| spaces.has(*x)).unwrap_or(first), group: group(t), used: used(t), acct: Some(id(&t["acct"])).filter(|a| accounts.contains(a)).unwrap_or(0), keep: crate::restore::Keep::parse(&t["keep"]) })
            .filter(|t| !t.url.is_empty())
            .collect();
        let active = (w["active"].as_u64().unwrap_or(0) as usize).min(tabs.len().checked_sub(1)?);
        spaces.cur = tabs[active].ws;
        Some(Saved { tabs, active, groups, spaces })
    }

    /// Give freshly created tabs (one per saved tab, same order) what was saved about them.
    fn apply(mut self, tabs: &mut [Tab]) -> (Spaces, Vec<Group>) {
        for x in &mut self.spaces.list {
            x.active = tabs.get((x.active as usize).wrapping_sub(1)).map_or(0, |t| t.id);
        }
        for (t, s) in tabs.iter_mut().zip(&self.tabs) {
            (t.pinned, t.ws, t.group, t.used) = (s.pinned, s.ws, s.group, s.used);
            t.keep.clone_from(&s.keep);
            // Until the page loads and tells its own.
            if t.title.is_empty() {
                t.title.clone_from(&s.title);
            }
        }
        arrange(tabs, &self.spaces);
        (self.spaces, self.groups)
    }

    pub fn len(&self) -> usize {
        self.tabs.len()
    }

    /// After a crash: it has pages to lose, and `start` does not bring it back by itself.
    pub fn worth_offering(&self) -> bool {
        self.spaces.list.len() < 2 && self.tabs.iter().any(|t| !t.url.starts_with("xenon://") && t.url != "about:blank")
    }

    /// Open the window: every tab is restored unloaded except the active one.
    pub fn open(self) -> u32 {
        let id = new_window_with(Kind::Normal, self.tabs.iter().map(|t| (t.url.clone(), t.acct)).collect(), self.active);
        win(id, |w| (w.spaces, w.groups) = self.apply(&mut w.tabs));
        mark_dirty(id);
        id
    }

    /// Put `urls` in the current workspace and show the first; ones that are already there are reused.
    fn show(&mut self, urls: &[String]) {
        for u in urls.iter().rev() {
            let same = |t: &SavedTab| t.ws == self.spaces.cur && t.url.trim_end_matches('/') == u.trim_end_matches('/');
            self.active = self.tabs.iter().position(same).unwrap_or_else(|| {
                self.tabs.push(SavedTab { url: u.clone(), ws: self.spaces.cur, used: store::now(), ..Default::default() });
                self.tabs.len() - 1
            });
        }
    }
}

/// Startup that does not continue the last session: workspaces still come back, `urls` open in front.
pub fn start(urls: Vec<String>) {
    let mut wins: Vec<Saved> = load_session().into_iter().filter(|s| s.spaces.list.len() > 1).collect();
    match wins.last_mut() {
        None => {
            new_window(Kind::Normal, urls, 0);
        }
        Some(w) => {
            w.show(&if urls.is_empty() { vec![default_new_tab(Kind::Normal)] } else { urls });
            for w in wins {
                w.open();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tabs from (id, workspace, pinned).
    fn tabs(v: &[(u32, u32, bool)]) -> Vec<Tab> {
        v.iter().map(|(id, ws, pinned)| Tab { ws: *ws, pinned: *pinned, ..Tab::new(*id, &format!("https://{id}.test/"), "") }).collect()
    }

    fn ids(t: &[Tab]) -> Vec<u32> {
        t.iter().map(|t| t.id).collect()
    }

    fn three() -> Spaces {
        let mut s = Spaces::default();
        s.add();
        s.add();
        s
    }

    #[test]
    fn tabs_stay_with_their_workspace() {
        let s = three();
        let mut t = tabs(&[(1, 2, false), (2, 1, false), (3, 1, true), (4, 9, false), (5, 3, false)]);
        arrange(&mut t, &s);
        assert_eq!(ids(&t), [3, 2, 4, 1, 5]); // 4 had an unknown workspace: joins the current one
        assert_eq!(t[2].ws, 1);
        reorder(&mut t, &s, 4, 1); // position within the workspace
        assert_eq!(ids(&t), [3, 4, 2, 1, 5]);
        reorder(&mut t, &s, 4, 0); // pinned tabs stay first
        assert_eq!(ids(&t), [3, 4, 2, 1, 5]);
        reorder(&mut t, &s, 1, 99); // cannot leave its workspace
        assert_eq!(ids(&t), [3, 4, 2, 1, 5]);
    }

    #[test]
    fn closing_stays_in_the_workspace() {
        let t = tabs(&[(1, 1, false), (2, 1, false), (3, 2, false)]);
        assert_eq!(successor(&t, &[], 1, 1), Some(2));
        assert_eq!(successor(&t, &[], 2, 1), Some(2)); // the last one closed: go left, not into workspace 2
        assert_eq!(successor(&t, &[], 2, 3), None);
        assert_eq!(successor(&t, &[], 3, 1), Some(2));
    }

    #[test]
    fn groups_stay_together() {
        let s = three();
        let mut t = tabs(&[(1, 1, false), (2, 1, false), (3, 1, false), (4, 1, false), (5, 1, false)]);
        (t[1].group, t[3].group) = (7, 7);
        arrange(&mut t, &s);
        assert_eq!(ids(&t), [1, 2, 4, 3, 5]);
        reorder(&mut t, &s, 5, 2); // between 2 and 4: joins
        assert_eq!((ids(&t), t[2].group), (vec![1, 2, 5, 4, 3], 7));
        reorder(&mut t, &s, 5, 0); // away: leaves
        assert_eq!((ids(&t), t[0].group), (vec![5, 1, 2, 4, 3], 0));
        reorder(&mut t, &s, 3, 2); // next to a group, not in it
        assert_eq!((ids(&t), t[2].group), (vec![5, 1, 3, 2, 4], 0));
        reorder(&mut t, &s, 2, 4); // within the group
        assert_eq!((ids(&t), t[4].group), (vec![5, 1, 3, 4, 2], 7));
        let g = [Group { collapsed: true, ..Group::new(7) }];
        assert_eq!(successor(&t, &g, 3, 1), Some(3)); // not into the collapsed group
        assert_eq!(successor(&t[3..], &g, 0, 1), Some(4)); // unless nothing else is left
        t[3].pinned = true;
        arrange(&mut t, &s);
        assert_eq!((ids(&t), t[0].group), (vec![4, 5, 1, 3, 2], 0));
    }

    #[test]
    fn switching_back_shows_the_same_tab() {
        let mut s = three();
        let mut t = tabs(&[(1, 1, false), (2, 1, false), (3, 2, false)]);
        s.enter(2, 1);
        assert_eq!((s.cur, resume(&t, &s, 1)), (2, Some(1)));
        t.remove(0); // closed meanwhile
        assert_eq!(resume(&t, &s, 1), Some(2));
        assert_eq!(resume(&t, &s, 3), None);
        s.enter(99, 3);
        assert_eq!(s.cur, 2);
    }

    #[test]
    fn deleting_keeps_every_tab() {
        let mut s = three();
        let mut t = tabs(&[(1, 1, false), (2, 2, true), (3, 2, false), (4, 3, false)]);
        s.cur = 2;
        assert_eq!(merge(&mut t, &mut s, 2, 3), [2, 3]);
        assert_eq!(ids(&t), [1, 2, 4, 3]);
        assert_eq!((s.cur, s.list.len()), (3, 2));
    }

    #[test]
    fn session_round_trip() {
        let mut s = three();
        let x = &mut s.list[1];
        edit(&mut x.name, &mut x.color, &json!({"name": " School\n", "color": "#2e9e6b"}));
        let x = &mut s.list[2];
        edit(&mut x.name, &mut x.color, &json!({"name": "  ", "color": "red;}"}));
        assert_eq!((s.list[1].name.as_str(), s.list[1].color.as_str(), s.list[2].name.as_str(), s.list[2].color.as_str()), ("School", "#2e9e6b", "Workspace 3", "#2e9e6b"));
        let mut t = tabs(&[(11, 1, true), (12, 1, false), (13, 2, false), (14, 2, false)]);
        t[2].group = 5;
        let groups = [Group::new(4), Group { collapsed: true, name: "Maths".into(), ..Group::new(5) }];
        s.list[0].active = 12;
        s.cur = 2;
        let j = save(&t, 14, &s, &groups);
        assert_eq!(j["groups"].as_array().map(Vec::len), Some(1)); // group 4 has no tabs
        let saved = Saved::parse(&j).unwrap();
        assert_eq!((saved.active, saved.spaces.cur), (3, 2));
        let mut fresh: Vec<Tab> = saved.tabs.iter().enumerate().map(|(i, t)| Tab::new(i as u32 + 1, &t.url, "")).collect();
        let (back, folded) = saved.apply(&mut fresh);
        assert!(folded[0] == groups[1] && hidden(&fresh[2], &folded, 4) && !hidden(&fresh[2], &folded, 3));
        assert_eq!(back.list[0].active, 2);
        assert_eq!(save(&fresh, 4, &back, &folded), j);
        assert_eq!(j["workspaces"][2]["name"], "Workspace 3"); // empty workspaces survive too
    }

    #[test]
    fn old_and_broken_session_files() {
        let old = Saved::parse(&json!({"tabs": [{"url": "https://a.test/", "pinned": true}, {"url": ""}, {"url": "https://b.test/"}], "active": 1})).unwrap();
        assert_eq!((old.tabs.len(), old.active, old.spaces.clone()), (2, 1, Spaces::default()));
        assert!(old.tabs.iter().all(|t| t.ws == 1) && old.tabs[0].pinned);
        let bad = Saved::parse(&json!({"tabs": [{"url": "https://a.test/", "ws": 7}], "active": 50, "workspaces": [{"id": 3}, {"id": 3}, 5]})).unwrap();
        assert_eq!((bad.tabs[0].ws, bad.active, bad.spaces.list.len()), (3, 0, 1));
        assert!(Saved::parse(&json!({"tabs": []})).is_none() && Saved::parse(&J::Null).is_none());
    }

    #[test]
    fn startup_pages_open_in_front_once() {
        let mut s = Saved::parse(&save(&tabs(&[(1, 1, false), (2, 2, false)]), 2, &three(), &[])).unwrap();
        let start = ["xenon://start".to_string()];
        s.show(&start);
        assert_eq!((s.tabs.len(), s.active, s.tabs[2].ws), (3, 2, 2));
        s.tabs[2].url.push('/');
        s.active = 1;
        s.show(&start);
        assert_eq!((s.tabs.len(), s.active), (3, 2));
    }
}
