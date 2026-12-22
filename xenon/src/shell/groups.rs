//! Tab groups: tabs with a shared name and colour that stay next to each other and can be folded
//! away behind the group's label. `Tab::group` is the group's id, 0 = none.

use super::workspaces::{COLORS, dot, edit, rename};
use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub id: u32,
    pub name: String,
    pub color: String,
    pub collapsed: bool,
}

impl Group {
    pub fn new(id: u32) -> Self {
        Group { id, name: "Group".into(), color: COLORS[1 + (id as usize - 1) % (COLORS.len() - 1)].0.into(), collapsed: false }
    }

    pub fn save(&self) -> J {
        json!({"id": self.id, "name": self.name, "color": self.color, "collapsed": self.collapsed})
    }

    pub fn parse(j: &J) -> Option<Self> {
        let mut g = Group::new(j["id"].as_u64().filter(|i| (1..u32::MAX as u64).contains(i))? as u32);
        edit(&mut g.name, &mut g.color, j);
        g.collapsed = j["collapsed"] == true;
        Some(g)
    }
}

/// Folded away: in a collapsed group. The active tab always stays visible.
pub fn hidden(t: &Tab, groups: &[Group], active: u32) -> bool {
    t.id != active && groups.iter().any(|g| g.id == t.group && g.collapsed)
}

/// The groups that have tabs in workspace `ws`.
pub fn shown<'a>(tabs: &'a [Tab], groups: &'a [Group], ws: u32) -> impl Iterator<Item = &'a Group> {
    groups.iter().filter(move |g| tabs.iter().any(|t| t.group == g.id && t.ws == ws))
}

/// A tab was dropped between others: between two tabs of a group it joins that group, away from its
/// own group it leaves it.
pub fn dropped(tabs: &mut [Tab], id: u32) {
    let Some(i) = tabs.iter().position(|t| t.id == id) else { return };
    let near = |j: Option<usize>| j.and_then(|j| tabs.get(j)).filter(|t| t.ws == tabs[i].ws).map_or(0, |t| t.group);
    let (left, right, own) = (near(i.checked_sub(1)), near(Some(i + 1)), tabs[i].group);
    let alone = !tabs.iter().any(|t| t.group == own && t.id != id);
    if left == right && left != 0 {
        tabs[i].group = left;
    } else if own != left && own != right && !alone {
        tabs[i].group = 0;
    }
}

fn tabs_of(win_id: u32, group: u32) -> Vec<u32> {
    win(win_id, |w| w.tabs.iter().filter(|t| t.group == group).map(|t| t.id).collect()).unwrap_or_default()
}

fn changed(win_id: u32) {
    win(win_id, |w| arrange(&mut w.tabs, &w.spaces));
    mark_dirty(win_id);
    schedule_session_save();
}

/// Put a tab at the end of a group (0 = take it out of its group).
fn put(win_id: u32, tab: u32, group: u32) {
    win(win_id, |w| {
        let Some(i) = w.tabs.iter().position(|t| t.id == tab) else { return };
        let own = std::mem::replace(&mut w.tabs[i].group, group);
        // Next to the group's last tab: the new one, or the one it leaves.
        let near = if group != 0 { group } else { own };
        if let Some(last) = w.tabs.iter().rposition(|t| t.group == near && t.id != tab) {
            let t = w.tabs.remove(i);
            w.tabs.insert(if last < i { last + 1 } else { last }, t);
        }
    });
    changed(win_id);
}

fn create(win_id: u32, tab: u32) {
    let Some(id) = win(win_id, |w| {
        let id = w.groups.iter().map(|g| g.id).max().unwrap_or(0) + 1;
        w.groups.push(Group::new(id));
        id
    }) else {
        return;
    };
    put(win_id, tab, id);
    on_ui_delayed(60, move || rename(win_id, id)); // once the label is drawn (see flush)
}

pub(super) fn tab_menu_items(b: &mut MenuBuilder, m: &Menu, win_id: u32, tab: u32) {
    let Some((own, groups)) = win(win_id, |w| {
        let t = w.tabs.iter().find(|t| t.id == tab && !t.pinned)?;
        Some((t.group, shown(&w.tabs, &w.groups, t.ws).filter(|g| g.id != t.group).cloned().collect::<Vec<_>>()))
    })
    .flatten() else {
        return;
    };
    if groups.is_empty() {
        b.item(m, "Add to new group", None, move || create(win_id, tab));
    } else if let Some(sub) = b.sub(m, "Add to group") {
        for g in groups {
            let i = b.item(&sub, &g.name, None, move || put(win_id, tab, g.id));
            dot(b, i, &g.color, false);
        }
        sub.add_separator();
        b.item(&sub, "New group", None, move || create(win_id, tab));
    }
    if own != 0 {
        b.item(m, "Remove from group", None, move || put(win_id, tab, 0));
    }
}

fn menu(win_id: u32, id: u32, x: i32, y: i32) {
    let Some(g) = win(win_id, |w| w.groups.iter().find(|g| g.id == id).cloned()).flatten() else { return };
    let Some(mut b) = MenuBuilder::new() else { return };
    let m = b.model.clone();
    let n = tabs_of(win_id, id).len();
    b.item(&m, "New tab in group", None, move || {
        let kind = window_kind(win_id).unwrap_or(Kind::Normal);
        let t = push_tab(win_id, &default_new_tab(kind), "");
        if let Some(last) = tabs_of(win_id, id).last() {
            win(win_id, |w| place_after(w, t, *last));
        }
        select_tab(win_id, t);
        focus_address(win_id);
    });
    b.item(&m, "Rename", None, move || rename(win_id, id));
    m.add_separator();
    b.item(&m, "Ungroup", None, move || {
        win(win_id, |w| w.tabs.iter_mut().filter(|t| t.group == id).for_each(|t| t.group = 0));
        changed(win_id);
    });
    b.item(&m, &if n == 1 { "Close 1 tab".to_string() } else { format!("Close {n} tabs") }, None, move || {
        for t in tabs_of(win_id, id) {
            close_tab(win_id, t);
        }
    });
    b.panel = Some(json!({"colors": {"cmd": "group_edit", "id": id, "color": g.color, "all": &COLORS[1..]}}));
    show_menu(win_id, b, x, y, MenuAnchorPosition::TOPLEFT);
}

/// Commands from the toolbar. None = not one of these.
pub fn command(win_id: u32, cmd: &J, x: i32, y: i32) -> Option<J> {
    let id = cmd["id"].as_u64().unwrap_or(0) as u32;
    let change = |f: &dyn Fn(&mut Group)| {
        win(win_id, |w| w.groups.iter_mut().filter(|g| g.id == id).for_each(f));
        changed(win_id);
    };
    match cmd["cmd"].as_str().unwrap_or("") {
        "group_toggle" => change(&|g| g.collapsed = !g.collapsed),
        "group_edit" => change(&|g| edit(&mut g.name, &mut g.color, cmd)),
        "group_menu" => menu(win_id, id, x, y),
        _ => return None,
    }
    Some(json!({"ok": true}))
}
