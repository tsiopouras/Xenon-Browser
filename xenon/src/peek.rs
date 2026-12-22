//! Peek: a link opened in a preview floating over its tab (Shift+click, or right-click › Peek at link).
//!
//! The preview is a full page in an overlay view. It belongs to the tab it was opened from (`Tab::peek`):
//! it hides with that tab and closes with it. While it is up it is the window's current page
//! (`Win::page`), so the toolbar, find, zoom, Shields and shortcuts act on it. It is held as a `Tab`
//! that is in no tab list, so extensions, the session file and the memory saver never see it, and
//! "Open as tab" moves the same view, with everything typed in it, into the window.

use crate::app::{on_ui, on_ui_delayed};
use crate::shell::{self, Kind, Role, Tab};
use crate::settings;
use cef::*;
use serde_json::json;

pub struct Peek {
    pub tab: Tab,
    /// The overlay `tab.view` sits in.
    page: OverlayController,
    /// The dimmed backdrop with the card and its buttons (xenon://ui/peek).
    back: (BrowserView, OverlayController),
    /// The card has opened, so the page may show.
    shown: bool,
    /// The page itself is in full screen (a video).
    full: bool,
}

impl Peek {
    pub fn back_view(&self) -> &BrowserView {
        &self.back.0
    }
}

/// Room beside the card for the buttons.
const SIDE: i32 = 52;
/// Width of the card's rim: the page's square corners stay inside its 12 px rounding.
const RIM: i32 = 4;

/// The card in an area of `w` x `h`: about 80 % of it, centred.
fn card(w: i32, h: i32) -> (i32, i32, i32, i32) {
    let cw = (w * 86 / 100).min(w - 2 * SIDE).max(80);
    let ch = (h * 92 / 100).min(h - 24).max(80);
    ((w - cw) / 2, (h - ch) / 2, cw, ch)
}

/// Links worth previewing; never Xenon's own pages from a website.
pub fn can_peek(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://") || url.starts_with("file://")
}

pub fn is_open(win_id: u32) -> bool {
    shell::win(win_id, |w| current(w).is_some()).unwrap_or(false)
}

/// The current preview has finished opening.
pub fn on_screen(win_id: u32) -> bool {
    shell::win(win_id, |w| current(w).is_some_and(|p| p.shown)).unwrap_or(false)
}

fn current(w: &mut shell::Win) -> Option<&mut Peek> {
    let active = w.active;
    w.tabs.iter_mut().find(|t| t.id == active).and_then(|t| t.peek.as_deref_mut())
}

/// Preview `url` over the current tab. From inside a preview the link opens in that same preview.
pub fn open(win_id: u32, url: &str) {
    if is_open(win_id) {
        return shell::navigate(win_id, url);
    }
    let Some(kind) = shell::window_kind(win_id) else { return };
    if let Some(view) = shell::new_page_view(win_id, kind, shell::page_account(win_id), url) {
        open_view(win_id, view, url);
    }
}

/// Preview a page that already exists (a target=_blank link that was Shift+clicked).
pub fn open_view(win_id: u32, view: BrowserView, url: &str) {
    shell::drop_overlays(win_id); // the next menu, suggestions and command bar are created above the preview
    let Some(window) = shell::win(win_id, |w| w.window.clone()).flatten() else { return };
    let id = shell::next_tab_id();
    let Some(back) = shell::new_overlay(win_id, "xenon://ui/peek", Role::PeekBack) else { return };
    crate::cmdbar::see_through(&back.0);
    // Known as a preview before it is attached: attaching asks for the keyboard (on_set_focus in app.rs).
    match view.browser() {
        Some(b) => shell::register_browser(&b, win_id, Role::Peek(id)),
        None => shell::expect_peek(Some(id)),
    }
    let page = window.add_overlay_view(Some(&mut View::from(&view)), DockingMode::CUSTOM, 1);
    shell::expect_peek(None);
    let Some(page) = page else { return shell::close_overlay(&back.0, &back.1) };
    let mut tab = crate::shell::Tab::new(id, url, "");
    tab.view = Some(view);
    tab.acct = shell::page_account(win_id);
    shell::win(win_id, |w| {
        let active = w.active;
        w.find_open = false;
        if let Some(t) = w.tabs.iter_mut().find(|t| t.id == active) {
            t.peek = Some(Box::new(Peek { tab, page, back, shown: false, full: false }));
        }
    });
    shell::relayout(win_id);
    sync(win_id);
    shell::mark_dirty(win_id);
}

/// Show the current tab's preview, hide the others, and fit it to the page area.
pub fn sync(win_id: u32) {
    type Item = (bool, bool, bool, OverlayController, (BrowserView, OverlayController));
    let Some((area, list)) = shell::win(win_id, |w| {
        let active = w.active;
        let list: Vec<Item> = w.tabs.iter().filter_map(|t| t.peek.as_ref().map(|p| (t.id == active, p.shown, p.full, p.page.clone(), p.back.clone()))).collect();
        (if list.is_empty() { None } else { w.page_area() }, list)
    }) else {
        return;
    };
    let Some(a) = area else { return };
    let (x, y, w, h) = card(a.width, a.height);
    for (on, shown, full, page, (view, back)) in list {
        if on {
            back.set_bounds(Some(&a));
            let inner = Rect { x: a.x + x + RIM, y: a.y + y + RIM, width: w - 2 * RIM, height: h - 2 * RIM };
            page.set_bounds(Some(if full { &a } else { &inner }));
            draw(win_id, &view, (x, y, w, h));
        }
        back.set_visible(on as i32);
        page.set_visible((on && shown) as i32);
    }
}

fn draw(win_id: u32, view: &BrowserView, (x, y, w, h): (i32, i32, i32, i32)) {
    let s = settings::get();
    let kind = shell::window_kind(win_id).unwrap_or(Kind::Normal);
    let p = json!({"card": [x, y, w, h], "kind": kind.name(), "theme": if s.force_dark_pages { "dark" } else { s.theme.as_str() },
        "reduced": s.reduced_motion, "key": shell::keys_for("peek_tab")});
    if let Some(f) = view.browser().and_then(|b| b.main_frame()) {
        shell::call_page(&f, "peek", p);
    }
}

/// The backdrop's card has opened: put the page on it.
pub fn shown(win_id: u32) {
    if shell::win(win_id, |w| current(w).map(|p| p.shown = true)).flatten().is_some() {
        sync(win_id);
        focus(win_id);
    }
}

/// Give the preview the keyboard. False: there is none on screen.
pub fn focus(win_id: u32) -> bool {
    let Some((under, view)) = shell::win(win_id, |w| {
        let t = w.tabs.iter().find(|t| t.id == w.active)?;
        Some((t.view.clone(), t.peek.as_ref().filter(|p| p.shown)?.tab.view.clone()?))
    })
    .flatten() else {
        return is_open(win_id);
    };
    // An overlay can lose the keyboard without its view noticing, which then ignores a plain request:
    // go through the page below.
    if let Some(u) = under {
        u.request_focus();
    }
    view.request_focus();
    if let Some(h) = view.browser().and_then(|b| b.host()) {
        h.set_focus(1);
    }
    true
}

/// The same once a window change (full screen) has settled: it takes the keyboard from the overlay.
pub fn refocus(win_id: u32) {
    if on_screen(win_id) {
        on_ui_delayed(150, move || {
            focus(win_id);
        });
    }
}

pub fn fullscreen(win_id: u32, on: bool) {
    shell::win(win_id, |w| current(w).map(|p| p.full = on));
    sync(win_id);
}

/// Close the current preview, like a tab: a page with unsaved changes may ask first. False: none open.
pub fn close(win_id: u32) -> bool {
    let Some((id, view)) = shell::win(win_id, |w| current(w).map(|p| (p.tab.id, p.tab.view.clone()))).flatten() else { return false };
    match view.and_then(|v| v.browser()).and_then(|b| b.host()) {
        Some(h) => h.close_browser(0),
        None => gone(win_id, id),
    }
    true
}

fn take(win_id: u32, id: u32) -> Option<(u32, Peek)> {
    crate::forget::tab_closed();
    shell::win(win_id, |w| w.tabs.iter_mut().find(|t| t.peek.as_ref().is_some_and(|p| p.tab.id == id)).and_then(|t| t.peek.take().map(|p| (t.id, *p)))).flatten()
}

/// The preview's page has closed: remove what is left of it.
pub fn gone(win_id: u32, id: u32) {
    let Some((_, p)) = take(win_id, id) else { return };
    shell::win(win_id, |w| {
        w.infobars.retain(|b| b.tab != id);
        w.find_open = false;
    });
    let full = p.full;
    discard(p);
    // The window was waiting for this preview to close. A page in the window asks it again by itself, one above it does not.
    if shell::win(win_id, |w| w.closing).unwrap_or(false) {
        return crate::app::on_ui_delayed(0, move || shell::close_window(win_id));
    }
    if full {
        shell::set_fullscreen(win_id, false);
    }
    shell::show_active(win_id);
    shell::mark_dirty(win_id);
}

/// Tear a preview down without asking (its tab is gone).
pub fn discard(p: Peek) {
    if let Some(v) = &p.tab.view {
        shell::close_overlay(v, &p.page);
    }
    shell::close_overlay(&p.back.0, &p.back.1);
}

/// Turn the current preview into a tab next to its own, as it is: nothing reloads.
pub fn to_tab(win_id: u32, split: bool) {
    let Some(id) = shell::win(win_id, |w| current(w).map(|p| p.tab.id)).flatten() else { return };
    let Some((under, mut p)) = take(win_id, id) else { return };
    p.page.destroy(); // hands the view back without closing its page
    shell::close_overlay(&p.back.0, &p.back.1);
    let Some(view) = p.tab.view.take() else { return };
    shell::adopt_tab(win_id, under, p.tab, view);
    if split {
        shell::start_split(win_id, under, id);
    } else {
        shell::select_tab(win_id, id);
    }
    shell::schedule_session_save();
}

/// Buttons of the backdrop page.
pub fn command(win_id: u32, cmd: &str) {
    match cmd {
        "peek_shown" => shown(win_id),
        "peek_tab" => on_ui(move || to_tab(win_id, false)),
        "peek_split" => on_ui(move || to_tab(win_id, true)),
        _ => {
            close(win_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_is_centred_and_leaves_room_for_the_buttons() {
        for (w, h) in [(1280, 732), (400, 300), (2560, 1300), (500, 900)] {
            let (x, y, cw, ch) = card(w, h);
            assert!(x >= SIDE && y >= 12 && x + cw <= w - SIDE && y + ch <= h - 12, "{w}x{h}");
            assert!((w - cw - 2 * x).abs() <= 1 && (h - ch - 2 * y).abs() <= 1, "{w}x{h}");
        }
        let (_, _, w, h) = card(1280, 732);
        assert!((75..=85).contains(&(w * h * 100 / (1280 * 732))));
        let (_, _, w, h) = card(10, 10); // never a zero or negative size
        assert!(w > 0 && h > 0);
    }

    #[test]
    fn only_web_and_file_links() {
        assert!(can_peek("https://a.example/") && can_peek("file:///tmp/a.html"));
        assert!(!can_peek("xenon://settings") && !can_peek("javascript:alert(1)") && !can_peek("mailto:a@b.c") && !can_peek(""));
    }
}
