//! Xenon's window manager: frameless windows built with CEF Views, Xenon's own tab
//! strip / address bar (xenon://ui) and suggestion popup (xenon://ui/popup), and one
//! Chromium page view per tab. All browser UI state lives here, in Rust, on the UI
//! thread; the UI pages only render the state Rust pushes and send commands back.
//!
//! Rule: never hold the SHELL borrow while calling into CEF (CEF may call back
//! synchronously). Helpers copy out the handles they need first.

use crate::app::{client, cs, on_ui_delayed, us};
use crate::{settings, shields, shortcuts, store, tor, vault};
use cef::*;
use serde_json::{Value as J, json};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

mod groups;
pub mod sidepanel;
pub mod usage;
pub mod workspaces;
use groups::Group;
pub use workspaces::COLORS;
use workspaces::{Saved, Spaces, arrange};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Normal,
    Incognito,
    Tor,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Normal => "normal",
            Kind::Incognito => "incognito",
            Kind::Tor => "tor",
        }
    }
}

pub struct Tab {
    pub id: u32,
    pub view: Option<BrowserView>,
    pub url: String,
    pub title: String,
    /// Address of the site's icon, and the picture itself as a data: URL.
    pub favicon: String,
    pub icon: String,
    pub loading: bool,
    pub progress: f64,
    pub can_back: bool,
    pub can_fwd: bool,
    pub pinned: bool,
    pub muted: bool,
    pub zoom: u32,
    pub last_active: Instant,
    /// The same as a clock time, which survives a restart (for `tidy`).
    pub used: u64,
    pub unloading: bool,
    pub find: (i32, i32),
    /// A video is playing (or popped out), so the pop-out button is shown.
    pub video: bool,
    /// Reader mode: 0 = nothing to read here, 1 = available, 2 = open.
    pub reader: u8,
    /// The page's language as the packs call it, or empty; and 3 while it is being translated, 2 once it is.
    pub lang: &'static str,
    pub translate: u8,
    /// Its "Restyle this site" panel is open.
    pub restyling: bool,
    /// A link preview floating over this tab.
    pub peek: Option<Box<crate::peek::Peek>>,
    /// The workspace it belongs to.
    pub ws: u32,
    /// Its tab group, 0 = none.
    pub group: u32,
    /// The account it is signed in with (`accounts`), 0 = the main one.
    pub acct: u32,
    /// Where its page was, what was typed and its Back and Forward.
    pub keep: crate::restore::Keep,
}

impl Tab {
    pub(crate) fn new(id: u32, url: &str, title: &str) -> Self {
        Tab {
            id,
            view: None,
            url: url.into(),
            title: title.into(),
            favicon: String::new(),
            icon: String::new(),
            loading: false,
            progress: 0.0,
            can_back: false,
            can_fwd: false,
            pinned: false,
            muted: false,
            zoom: 100,
            last_active: Instant::now(),
            used: store::now(),
            unloading: false,
            find: (0, 0),
            video: false,
            reader: 0,
            lang: "",
            translate: 0,
            restyling: false,
            peek: None,
            ws: 0,
            group: 0,
            acct: 0,
            keep: Default::default(),
        }
    }
}

pub struct Infobar {
    pub id: u32,
    pub text: String,
    pub actions: Vec<(&'static str, String)>,
    pub tab: u32,
    pub data: InfobarData,
}

pub enum InfobarData {
    Permission(PermissionPromptCallback, String, u32),
    Media(MediaAccessCallback, String, u32),
    Password { origin: String, user: zeroize::Zeroizing<String>, pass: zeroize::Zeroizing<String> },
    Info,
    /// The windows of a session that ended in a crash.
    Session(Vec<Saved>),
    /// "open" shows this offline copy in the tab.
    Copy(u64),
    /// The page asks before it is left; "leave" lets it go.
    Leave(JsdialogCallback),
    /// "dns" looks names up like other programs do until Xenon restarts, then loads this address again.
    PlainDns(String),
    /// "open" opens the URL: in a new Tor window for Kind::Tor (onion sites), else in a new tab.
    Open(String, Kind),
    /// "update" restarts into the new version (or opens the download page); `sure`: already confirmed.
    Update { sure: bool },
    /// "download" gets these language packs, "cancel" stops doing so.
    Translate(Vec<&'static crate::translate::Pack>),
}

#[derive(Clone)]
pub struct Suggestion {
    pub kind: &'static str,
    pub title: String,
    pub url: String,
    pub tab: u32,
}

pub struct Win {
    pub id: u32,
    pub kind: Kind,
    pub window: Option<Window>,
    pub ui: Option<BrowserView>,
    pub popup: Option<(BrowserView, OverlayController)>,
    pub content: Option<Panel>,
    /// Holds `content` and, beside it, the side panel.
    body: Option<Panel>,
    side: sidepanel::Side,
    /// Where the pages, and pages and side panel together, were last laid out.
    areas: Option<([i32; 4], [i32; 4])>,
    pub tabs: Vec<Tab>,
    pub active: u32,
    pub extent: Arc<AtomicI32>,
    pub vertical: bool,
    pub vertical_flag: Arc<std::sync::atomic::AtomicBool>,
    pub infobars: Vec<Infobar>,
    pub find_open: bool,
    pub suggestions: Vec<Suggestion>,
    pub selected: i32,
    pub suggest_text: String,
    pub spaces: Spaces,
    groups: Vec<Group>,
    /// Closed tabs: address, title, workspace.
    pub closed: Vec<(String, String, u32, u32, crate::restore::Keep)>,
    pub toast: Option<J>,
    pub focus_address: bool,
    pub fullscreen: bool,
    /// Set once the window itself is closing; see do_close.
    pub closing: bool,
    pub menu: Option<(BrowserView, OverlayController)>,
    menu_actions: Vec<MenuAction>,
    menu_json: Option<J>,
    menu_rect: Rect,
    menu_closed_at: Option<std::time::Instant>,
    menu_opened_at: Option<std::time::Instant>,
    /// Auto-hide tabs: the mouse is over the toolbar, so the tabs are shown.
    revealed: bool,
    reveal_gen: u32,
    /// Side tabs on the right edge.
    right: bool,
    /// Split view: two tabs shown side by side (left, right) while either is active.
    pub split: Option<(u32, u32)>,
    split_shown: bool,
    /// An open extension popup: (view, overlay, anchor right edge, anchor top).
    ext_popup: Option<(BrowserView, OverlayController, i32, i32)>,
    pub cmdbar: crate::cmdbar::Bar,
}

impl Win {
    /// The page the toolbar and shortcuts act on: the preview over the current tab, else the tab.
    pub fn page(&self) -> Option<&Tab> {
        if self.side.acting {
            return self.side.page();
        }
        self.tabs.iter().find(|t| t.id == self.active).map(|t| t.peek.as_ref().map_or(t, |p| &p.tab))
    }

    /// The page the find bar searches.
    fn find_page(&self) -> Option<&Tab> {
        if self.side.find { self.side.page() } else { self.page() }
    }

    /// Where the pages are, in window coordinates.
    pub fn page_area(&self) -> Option<Rect> {
        let (b, c) = (self.body.as_ref()?.bounds(), self.content.as_ref()?.bounds());
        Some(Rect { x: b.x + c.x, y: b.y + c.y, ..c })
    }

    /// Any tab, a preview or a side panel's page.
    pub fn tab_mut(&mut self, id: u32) -> Option<&mut Tab> {
        if self.side.tab_mut(id).is_some() {
            return self.side.tab_mut(id);
        }
        self.tabs.iter_mut().find_map(|t| if t.id == id { Some(t) } else { t.peek.as_mut().map(|p| &mut p.tab).filter(|p| p.id == id) })
    }

    fn infobar_shown(&self, i: &Infobar) -> bool {
        i.tab == 0 || self.page().into_iter().chain(self.side.page()).any(|t| t.id == i.tab)
    }
}

#[derive(Default)]
struct Shell {
    wins: Vec<Win>,
    next_win: u32,
    next_tab: u32,
    next_infobar: u32,
    background_popup: bool,
    /// The popup being created was Shift+clicked: show it as a preview.
    peek_popup: bool,
    /// Id of the preview whose browser is being created.
    peek_id: Option<u32>,
    flush_scheduled: bool,
    dirty: Vec<u32>,
    incognito_ctx: Option<RequestContext>,
    tor_ctx: Option<RequestContext>,
    quitting: bool,
    /// Exit was chosen (a page may still refuse to close).
    exit_at: Option<Instant>,
    /// A save is coming because a page was scrolled or typed in.
    keep_pending: bool,
    /// browser id -> (window, role), filled when CEF creates each browser.
    ids: std::collections::HashMap<i32, (u32, Role)>,
}

thread_local! {
    static SHELL: RefCell<Shell> = RefCell::new(Shell { next_win: 1, next_tab: 1, next_infobar: 1, ..Default::default() });
    static DOWNLOAD_CALLBACKS: RefCell<std::collections::HashMap<u32, DownloadItemCallback>> = RefCell::new(Default::default());
}

pub(crate) fn with_windows<R>(f: impl FnOnce(&[Win]) -> R) -> R {
    shell(|s| f(&s.wins))
}

fn shell<R>(f: impl FnOnce(&mut Shell) -> R) -> R {
    SHELL.with(|s| f(&mut s.borrow_mut()))
}

pub(crate) fn win<R>(id: u32, f: impl FnOnce(&mut Win) -> R) -> Option<R> {
    shell(|s| s.wins.iter_mut().find(|w| w.id == id).map(f))
}

pub fn window_kind(id: u32) -> Option<Kind> {
    win(id, |w| w.kind)
}

pub fn set_drag_regions(win_id: u32, regions: &[DraggableRegion]) {
    if let Some(w) = win(win_id, |w| w.window.clone()).flatten() {
        w.set_draggable_regions(Some(regions));
    }
}

pub fn window_ids() -> Vec<u32> {
    shell(|s| s.wins.iter().map(|w| w.id).collect())
}

// ---------------------------------------------------------------- Lookup

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    Ui,
    Popup,
    Menu,
    /// The command bar.
    Command,
    /// The backdrop of a link preview, and the previewed page (with the id its tab will have).
    PeekBack,
    Peek(u32),
    /// An extension's toolbar popup.
    ExtPopup,
    /// The side panel's rail, and a site in the panel.
    SideBar,
    Panel(u32),
    Tab(u32),
}

fn bid(v: &BrowserView) -> Option<i32> {
    v.browser().map(|b| b.identifier())
}

pub fn find_browser(browser_id: i32) -> Option<(u32, Role)> {
    if let Some(r) = shell(|s| s.ids.get(&browser_id).copied()) {
        return Some(r);
    }
    shell(|s| {
        for w in &s.wins {
            if w.ui.as_ref().and_then(bid) == Some(browser_id) {
                return Some((w.id, Role::Ui));
            }
            if w.popup.as_ref().and_then(|p| bid(&p.0)) == Some(browser_id) {
                return Some((w.id, Role::Popup));
            }
            if w.menu.as_ref().and_then(|p| bid(&p.0)) == Some(browser_id) {
                return Some((w.id, Role::Menu));
            }
            if w.cmdbar.browser_view().and_then(bid) == Some(browser_id) {
                return Some((w.id, Role::Command));
            }
            if w.ext_popup.as_ref().and_then(|p| bid(&p.0)) == Some(browser_id) {
                return Some((w.id, Role::ExtPopup));
            }
            if w.side.rail().and_then(bid) == Some(browser_id) {
                return Some((w.id, Role::SideBar));
            }
            if let Some(t) = w.side.tabs().find(|t| t.view.as_ref().and_then(bid) == Some(browser_id)) {
                return Some((w.id, Role::Panel(t.id)));
            }
            for t in &w.tabs {
                if let Some(p) = &t.peek {
                    if bid(p.back_view()) == Some(browser_id) {
                        return Some((w.id, Role::PeekBack));
                    }
                    if p.tab.view.as_ref().and_then(bid) == Some(browser_id) {
                        return Some((w.id, Role::Peek(p.tab.id)));
                    }
                }
                if t.view.as_ref().and_then(bid) == Some(browser_id) {
                    return Some((w.id, Role::Tab(t.id)));
                }
            }
        }
        None
    })
}

pub fn tab_of(browser: &Browser) -> Option<(u32, u32)> {
    match find_browser(browser.identifier()) {
        Some((w, Role::Tab(t) | Role::Peek(t) | Role::Panel(t))) => Some((w, t)),
        _ => None,
    }
}

pub fn kind_of_browser(browser: &Browser) -> Kind {
    find_browser(browser.identifier()).and_then(|(w, _)| win(w, |w| w.kind)).unwrap_or(Kind::Normal)
}

fn active_browser(win_id: u32) -> Option<Browser> {
    win(win_id, |w| w.page().and_then(|t| t.view.as_ref()).and_then(|v| v.browser())).flatten()
}

/// Any live page of a normal window (used for profile-wide operations like clearing cache).
pub fn any_normal_browser() -> Option<Browser> {
    shell(|s| s.wins.iter().filter(|w| w.kind == Kind::Normal).flat_map(|w| w.tabs.iter()).filter(|t| t.acct == 0).find_map(|t| t.view.as_ref().and_then(|v| v.browser())))
}

fn last_window(kind: Option<Kind>) -> Option<u32> {
    shell(|s| s.wins.iter().rev().find(|w| kind.is_none_or(|k| w.kind == k)).map(|w| w.id))
}

pub fn focused_window() -> Option<u32> {
    let ids = window_ids();
    ids.iter()
        .copied()
        .find(|id| win(*id, |w| w.window.as_ref().is_some_and(|x| x.is_active() == 1)).unwrap_or(false))
        .or_else(|| ids.last().copied())
}

// ---------------------------------------------------------------- Contexts

fn context_for(kind: Kind) -> Option<RequestContext> {
    if kind == Kind::Normal {
        return None;
    }
    if let Some(c) = shell(|s| if kind == Kind::Tor { s.tor_ctx.clone() } else { s.incognito_ctx.clone() }) {
        return Some(c);
    }
    // Empty cache_path = in-memory context: nothing is written to disk, all data is gone when its windows close.
    let ctx = request_context_create_context(Some(&RequestContextSettings::default()), None)?;
    crate::pages::register_on(&ctx);
    if kind == Kind::Tor {
        let port = tor::port();
        crate::app::set_pref(&ctx, "proxy", json!({"mode": "fixed_servers", "server": format!("socks5://127.0.0.1:{port}"), "bypass_list": "<-loopback>"})); // not even this computer's own addresses directly
        crate::app::set_pref(&ctx, "webrtc.ip_handling_policy", json!("disable_non_proxied_udp"));
        crate::app::set_pref(&ctx, "net.network_prediction_options", json!(2));
    }
    crate::https_only::apply(&ctx, kind);
    shell(|s| if kind == Kind::Tor { s.tor_ctx = Some(ctx.clone()) } else { s.incognito_ctx = Some(ctx.clone()) });
    Some(ctx)
}

/// The live contexts with their window kind, for settings that apply everywhere.
pub fn contexts() -> Vec<(RequestContext, Kind)> {
    let private = shell(|s| [(s.incognito_ctx.clone(), Kind::Incognito), (s.tor_ctx.clone(), Kind::Tor)]);
    let accounts = crate::accounts::loaded().into_iter().map(|c| (Some(c), Kind::Normal));
    std::iter::once((request_context_get_global_context(), Kind::Normal)).chain(private).chain(accounts).filter_map(|(c, k)| Some((c?, k))).collect()
}

// ---------------------------------------------------------------- View delegates

pub(crate) fn register_browser(browser: &Browser, win_id: u32, role: Role) {
    shell(|s| s.ids.insert(browser.identifier(), (win_id, role)));
}

pub(crate) fn expect_peek(id: Option<u32>) {
    shell(|s| s.peek_id = id);
}

pub fn unregister_browser(browser_id: i32) {
    crate::translate::forget(browser_id);
    shell(|s| s.ids.remove(&browser_id));
}

wrap_browser_view_delegate! {
    struct UiViewDelegate {
        extent: Arc<AtomicI32>,
        vertical: Arc<std::sync::atomic::AtomicBool>,
        win_id: u32,
        role: Role,
    }

    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            let e = self.extent.load(Ordering::Relaxed);
            if self.vertical.load(Ordering::Relaxed) { Size { width: e, height: 100 } } else { Size { width: 100, height: e } }
        }
    }

    impl BrowserViewDelegate {
        fn browser_runtime_style(&self) -> RuntimeStyle { RuntimeStyle::ALLOY }

        fn on_browser_created(&self, _browser_view: Option<&mut BrowserView>, browser: Option<&mut Browser>) {
            if let Some(b) = browser {
                register_browser(b, self.win_id, self.role);
            }
        }
    }
}

wrap_browser_view_delegate! {
    struct PageViewDelegate {
        win_id: Arc<AtomicU32>,
    }

    impl ViewDelegate {}

    impl BrowserViewDelegate {
        fn browser_runtime_style(&self) -> RuntimeStyle { RuntimeStyle::ALLOY }

        fn on_browser_created(&self, browser_view: Option<&mut BrowserView>, browser: Option<&mut Browser>) {
            let (Some(view), Some(b)) = (browser_view, browser) else { return };
            let wid = self.win_id.load(Ordering::Relaxed);
            let mut v = View::from(&*view);
            let mut is = |t: &&Tab| t.view.as_ref().is_some_and(|tv| View::from(tv).is_same(Some(&mut v)) == 1);
            let known = win(wid, |w| w.tabs.iter().find(&mut is).map(|t| Role::Tab(t.id)).or_else(|| w.side.tabs().find(&mut is).map(|t| Role::Panel(t.id)))).flatten();
            let role = known.or_else(|| shell(|s| s.peek_id.take()).map(Role::Peek));
            if let Some(r) = role {
                register_browser(b, wid, r);
                crate::inject::created(b);
            }
            if settings::get().force_dark_pages {
                apply_dark(b);
            }
        }

        fn delegate_for_popup_browser_view(&self, _browser_view: Option<&mut BrowserView>, _settings: Option<&BrowserSettings>, _client: Option<&mut Client>, _is_devtools: ::std::os::raw::c_int) -> Option<BrowserViewDelegate> {
            Some(PageViewDelegate::new(self.win_id.clone()))
        }

        fn on_popup_browser_view_created(&self, browser_view: Option<&mut BrowserView>, popup_browser_view: Option<&mut BrowserView>, is_devtools: ::std::os::raw::c_int) -> ::std::os::raw::c_int {
            if is_devtools == 1 {
                return 0; // DevTools get their own default window
            }
            let Some(view) = popup_browser_view else { return 0 };
            // window.open / target=_blank / Ctrl+click: becomes a tab (opener relationship kept).
            let wid = self.win_id.load(Ordering::Relaxed);
            let background = shell(|s| std::mem::take(&mut s.background_popup));
            let opener = browser_view.and_then(|v| v.browser()).and_then(|b| tab_of(&b)).map_or(0, |x| x.1);
            if shell(|s| std::mem::take(&mut s.peek_popup)) && !crate::peek::is_open(wid) {
                crate::peek::open_view(wid, view.clone(), "");
            } else {
                add_tab_with_view(wid, view.clone(), !background, opener);
            }
            1
        }
    }
}

wrap_window_delegate! {
    struct XenonWindowDelegate {
        win_id: u32,
    }

    impl ViewDelegate {}
    impl PanelDelegate {}

    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            if let Some(w) = window {
                build_window(self.win_id, w);
            }
        }

        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            let last = shell(|s| s.wins.len() <= 1);
            if last {
                save_session_now();
            }
            let kind = win(self.win_id, |w| {
                if !last {
                    workspaces::park(w);
                }
                w.kind
            });
            // Dropped outside the borrow: its overlays close their browsers, which calls back.
            let gone = shell(|s| s.wins.iter().position(|w| w.id == self.win_id).map(|i| s.wins.remove(i)));
            drop(gone);
            crate::forget::tab_closed();
            // Private data of incognito/Tor windows is discarded with their last window.
            if let Some(k) = kind.filter(|k| *k != Kind::Normal) {
                if last_window(Some(k)).is_none() {
                    shell(|s| if k == Kind::Tor { s.tor_ctx = None } else { s.incognito_ctx = None });
                    crate::https_only::forget(k);
                    if k == Kind::Tor {
                        tor::stop();
                    }
                }
            }
            if !last {
                schedule_session_save();
            }
            if window_ids().is_empty() {
                shell(|s| s.quitting = true);
                // Extension backgrounds are browsers too: close them, then quit once they are gone.
                crate::ext::stop_all();
                crate::translate::close_engine();
                if settings::get().signs_out() {
                    contexts().iter().for_each(|(c, _)| crate::accounts::delete_cookies(c));
                }
                crate::forget::clean(|| {
                    crate::accounts::close_all();
                    on_ui_delayed(400, quit_message_loop)
                });
            }
        }

        fn can_close(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int {
            win(self.win_id, |w| w.closing = true);
            // The suggestions overlay closes only itself, never the window, so waiting for it would leave the window open.
            if let Some((view, ctrl)) = win(self.win_id, |w| w.popup.take()).flatten() {
                if let Some(h) = view.browser().and_then(|b| b.host()) {
                    h.close_browser(1);
                }
                ctrl.destroy();
            }
            let views: Vec<BrowserView> = win(self.win_id, |w| {
                w.tabs.iter().filter_map(|t| t.view.clone()).chain(w.tabs.iter().filter_map(|t| t.peek.as_ref()?.tab.view.clone())).chain(w.side.tabs().filter_map(|t| t.view.clone())).chain(w.side.rail().cloned()).chain(w.ui.clone()).collect()
            })
            .unwrap_or_default();
            let mut all = true;
            for v in views {
                if let Some(h) = v.browser().and_then(|b| b.host()) {
                    all &= h.try_close_browser() == 1;
                }
            }
            all as i32
        }

        fn is_frameless(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int { 1 }

        fn initial_bounds(&self, _window: Option<&mut Window>) -> Rect {
            Rect { x: 0, y: 0, width: 1280, height: 820 }
        }

        fn can_resize(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int { 1 }
        fn can_maximize(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int { 1 }
        fn can_minimize(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int { 1 }
        fn window_runtime_style(&self) -> RuntimeStyle { RuntimeStyle::ALLOY }

        fn on_window_bounds_changed(&self, _window: Option<&mut Window>, _new_bounds: Option<&Rect>) {
            mark_dirty(self.win_id);
            hide_suggestions(self.win_id);
            hide_menu(self.win_id);
            crate::cmdbar::place(self.win_id);
        }

        fn on_window_activation_changed(&self, _window: Option<&mut Window>, active: ::std::os::raw::c_int) {
            if active == 0 {
                hide_menu(self.win_id);
                close_ext_popup(self.win_id);
                crate::cmdbar::close(self.win_id, true);
            } else {
                crate::sync::check_file();
            }
            mark_dirty(self.win_id);
        }
    }
}

// ---------------------------------------------------------------- Windows

/// The colour a new view shows before its page paints, so opening a page never flashes white.
pub fn dark_theme() -> bool {
    let s = settings::get();
    s.force_dark_pages || s.theme == "dark" || (s.theme == "system" && crate::winintegration::system_dark())
}

/// BrowserSettings whose background matches Xenon's surface (`ui` = the bars, else page background).
pub fn view_settings(ui: bool) -> BrowserSettings {
    let color = match (dark_theme(), ui) {
        (true, true) => 0xFF17181C,
        (true, false) => 0xFF141518,
        (false, true) => 0xFFF3F3F6,
        (false, false) => 0xFFFBFBFC,
    };
    BrowserSettings { background_color: color, ..Default::default() }
}

/// Side tabs shown as an icon column (opens to full width while the mouse is over it).
fn is_mini(w: &Win) -> bool {
    let s = settings::get();
    w.vertical && s.tabs_icons && !w.revealed && !w.fullscreen && !s.autohide_tabs
}

pub fn ui_extent(w: &Win) -> i32 {
    let s = settings::get();
    let hidden = s.autohide_tabs && !w.revealed && !w.fullscreen;
    if w.vertical {
        // Collapsed: a thin edge strip that still receives the mouse; icons-only: a favicon column.
        return if hidden { 8 } else if is_mini(w) { 56 } else { 264 };
    }
    // Collapsed: the tab row folds away (compact mode has one row, so it folds to the strip).
    let base = match (s.compact, hidden) {
        (true, true) => 6,
        (true, false) | (false, true) => 48,
        (false, false) => 88,
    };
    let has_marks = store::bookmarks_read(|b| !b.roots[0].children.is_empty());
    let bar = if s.show_bookmarks_bar && has_marks && w.kind != Kind::Tor && !w.fullscreen { 32 } else { 0 };
    base + bar + 40 * w.infobars.iter().filter(|i| w.infobar_shown(i)).count() as i32 + if w.find_open { 40 } else { 0 }
}

/// Open a new Xenon window. `urls` = tabs to open (first one active), empty = start page.
/// `active` = index of the tab to show (and load) first; the other tabs load when selected.
pub fn new_window(kind: Kind, urls: Vec<String>, active: usize) -> u32 {
    new_window_with(kind, urls.into_iter().map(|u| (u, 0)).collect(), active)
}

/// A window with tabs given as address and account.
pub fn new_window_with(kind: Kind, urls: Vec<(String, u32)>, active: usize) -> u32 {
    if kind == Kind::Tor {
        if let Err(e) = tor::start() {
            let msg = format!("xenon://tor/?error={}", crate::pages::url_encode(&e));
            return match last_window(Some(Kind::Normal)) {
                Some(w) => {
                    new_tab(w, &msg, true);
                    w
                }
                None => new_window(Kind::Normal, vec![msg], 0),
            };
        }
    }
    let vertical = settings::get().vertical_tabs;
    let id = shell(|s| {
        let id = s.next_win;
        s.next_win += 1;
        s.wins.push(Win {
            id,
            kind,
            window: None,
            ui: None,
            popup: None,
            content: None,
            body: None,
            side: Default::default(),
            areas: None,
            tabs: vec![],
            active: 0,
            extent: Arc::new(AtomicI32::new(84)),
            vertical,
            vertical_flag: Arc::new(std::sync::atomic::AtomicBool::new(vertical)),
            infobars: vec![],
            find_open: false,
            suggestions: vec![],
            selected: -1,
            suggest_text: String::new(),
            spaces: Spaces::default(),
            groups: vec![],
            closed: vec![],
            toast: None,
            focus_address: false,
            fullscreen: false,
            closing: false,
            menu: None,
            menu_actions: vec![],
            menu_json: None,
            menu_rect: Rect::default(),
            menu_closed_at: None,
            menu_opened_at: None,
            revealed: false,
            reveal_gen: 0,
            right: vertical && settings::get().tabs_right,
            split: None,
            split_shown: false,
            ext_popup: None,
            cmdbar: Default::default(),
        });
        id
    });
    let start = default_new_tab(kind);
    let urls = if urls.is_empty() { vec![(start, 0)] } else { urls };
    // Tabs are registered before the window exists; views are created in build_window.
    let mut first = None;
    for (i, (u, acct)) in urls.iter().enumerate() {
        let tid = push_tab(id, u, "");
        set_account(id, tid, *acct);
        if i == active.min(urls.len() - 1) {
            first = Some(tid);
        }
    }
    win(id, |w| {
        w.active = first.unwrap_or(0);
        w.extent.store(ui_extent(w), Ordering::Relaxed);
    });
    window_create_top_level(Some(&mut XenonWindowDelegate::new(id)));
    id
}

pub fn default_new_tab(kind: Kind) -> String {
    match kind {
        Kind::Tor => "xenon://tor".into(),
        _ if settings::get().new_tab == "blank" => "about:blank".into(),
        _ => "xenon://start".into(),
    }
}

pub(crate) fn next_tab_id() -> u32 {
    shell(|s| {
        s.next_tab += 1;
        s.next_tab - 1
    })
}

fn push_tab(win_id: u32, url: &str, title: &str) -> u32 {
    let id = next_tab_id();
    win(win_id, |w| {
        w.tabs.push(Tab { ws: w.spaces.cur, ..Tab::new(id, url, title) });
        arrange(&mut w.tabs, &w.spaces);
    });
    id
}

wrap_panel_delegate! {
    struct ContentDelegate {
        win_id: u32,
    }

    impl ViewDelegate {
        // The page area moved or resized (window, toolbar rows, tab layout): a preview follows it.
        fn on_layout_changed(&self, _view: Option<&mut View>, _new_bounds: Option<&Rect>) {
            // Chromium also reports layouts that moved nothing, and showing a preview again takes its keyboard away.
            let areas = |w: &mut Win| {
                let r = |r: Rect| [r.x, r.y, r.width, r.height];
                let now = w.page_area().zip(w.body.as_ref()).map(|(a, b)| (r(a), r(b.bounds())));
                std::mem::replace(&mut w.areas, now) != now
            };
            if win(self.win_id, areas) != Some(true) {
                return;
            }
            sidepanel::resized(self.win_id);
            crate::peek::sync(self.win_id);
        }
    }

    impl PanelDelegate {}
}

fn build_window(win_id: u32, window: &mut Window) {
    let Some((kind, extent, vertical, vflag)) = win(win_id, |w| (w.kind, w.extent.clone(), w.vertical, w.vertical_flag.clone())) else { return };
    let mut ctx = context_for(kind);
    let layout_settings = BoxLayoutSettings { horizontal: vertical as i32, cross_axis_alignment: AxisAlignment::STRETCH, ..Default::default() };
    let Some(layout) = window.set_to_box_layout(Some(&layout_settings)) else { return };
    let mut c = client();
    let ui = browser_view_create(
        Some(&mut c),
        Some(&cs("xenon://ui/")),
        Some(&view_settings(true)),
        None,
        ctx.as_mut(),
        Some(&mut UiViewDelegate::new(extent, vflag, win_id, Role::Ui)),
    );
    let content = panel_create(Some(&mut ContentDelegate::new(win_id)));
    let body = panel_create(Some(&mut ContentDelegate::new(win_id)));
    let (Some(ui), Some(content), Some(body)) = (ui, content, body) else { return };
    content.set_to_fill_layout();
    body.set_to_fill_layout();
    body.add_child_view(Some(&mut View::from(&content)));
    window.add_child_view(Some(&mut View::from(&ui)));
    window.add_child_view(Some(&mut View::from(&body)));
    layout.set_flex_for_view(Some(&mut View::from(&body)), 1);
    if win(win_id, |w| w.right).unwrap_or(false) {
        window.reorder_child_view(Some(&mut View::from(&ui)), -1);
    }
    window.set_title(Some(&cs("Xenon")));
    set_icon(window);
    win(win_id, |w| {
        w.window = Some(window.clone());
        w.ui = Some(ui);
        w.content = Some(content);
        w.body = Some(body);
    });
    // Only the active tab gets a live page now; the others load when first selected.
    let active = win(win_id, |w| w.active).unwrap_or(0);
    ensure_view(win_id, active);
    window.center_window(Some(&Size { width: 1280, height: 820 }));
    window.show();
}

fn set_icon(window: &Window) {
    if let Some(img) = image_create() {
        img.add_png(1.0, Some(crate::icons::current()));
        window.set_window_icon(Some(&mut img.clone()));
        window.set_window_app_icon(Some(&mut img.clone()));
    }
}

fn set_account(win_id: u32, tab_id: u32, acct: u32) {
    win(win_id, |w| w.tabs.iter_mut().filter(|t| t.id == tab_id).for_each(|t| t.acct = acct));
}

/// The account of the current tab.
pub(crate) fn page_account(win_id: u32) -> u32 {
    win(win_id, |w| w.active).map_or(0, |t| account_of(win_id, t))
}

pub(crate) fn account_of(win_id: u32, tab_id: u32) -> u32 {
    win(win_id, |w| w.tabs.iter().find(|t| t.id == tab_id).map(|t| t.acct)).flatten().unwrap_or(0)
}

/// A web page of this window, in its private or Tor context or in an account that is loaded.
pub(crate) fn new_page_view(win_id: u32, kind: Kind, acct: u32, url: &str) -> Option<BrowserView> {
    let mut delegate = PageViewDelegate::new(Arc::new(AtomicU32::new(win_id)));
    // An account that is not ready must never fall back to the main one.
    let mut ctx = if acct != 0 { Some(crate::accounts::ready(acct)?) } else { context_for(kind) };
    browser_view_create(Some(&mut client()), Some(&cs(url)), Some(&view_settings(false)), crate::inject::extra_info(kind).as_mut(), ctx.as_mut(), Some(&mut delegate))
}

/// Create the page view of a tab if it has none (new, restored or unloaded tab).
fn ensure_view(win_id: u32, tab_id: u32) {
    let Some((url, has_view, content, kind, acct)) = win(win_id, |w| {
        let t = w.tabs.iter().find(|t| t.id == tab_id)?;
        Some((t.url.clone(), t.view.is_some(), w.content.clone(), w.kind, t.acct))
    })
    .flatten() else {
        return;
    };
    if has_view {
        return;
    }
    let Some(content) = content else { return };
    if acct != 0 && crate::accounts::ready(acct).is_none() {
        return crate::accounts::with(acct, move |_| ensure_view(win_id, tab_id));
    }
    let url = if url.is_empty() { default_new_tab(kind) } else { url };
    let Some(view) = new_page_view(win_id, kind, acct, &url) else { return };
    content.add_child_view(Some(&mut View::from(&view)));
    win(win_id, |w| {
        if let Some(t) = w.tabs.iter_mut().find(|t| t.id == tab_id) {
            t.keep.fresh();
            t.view = Some(view.clone());
        }
    });
    show_active(win_id);
}

fn add_tab_with_view(win_id: u32, view: BrowserView, activate: bool, opener: u32) {
    let tid = push_tab(win_id, "", "");
    set_account(win_id, tid, account_of(win_id, opener));
    if let Some(b) = view.browser() {
        register_browser(&b, win_id, Role::Tab(tid));
    }
    let content = win(win_id, |w| {
        if let Some(t) = w.tabs.iter_mut().find(|t| t.id == tid) {
            t.view = Some(view.clone());
        }
        place_after(w, tid, opener);
        w.content.clone()
    })
    .flatten();
    let activate = activate && in_shown_workspace(win_id, tid);
    if let Some(c) = content {
        c.add_child_view(Some(&mut View::from(&view)));
    }
    if activate {
        select_tab(win_id, tid);
    } else {
        show_active(win_id);
    }
}

/// Put a finished preview into the tab list, right after the tab it was opened from.
pub(crate) fn adopt_tab(win_id: u32, after: u32, mut tab: Tab, view: BrowserView) {
    if let Some(b) = view.browser() {
        register_browser(&b, win_id, Role::Tab(tab.id));
    }
    tab.view = Some(view.clone());
    let content = win(win_id, |w| {
        let at = w.tabs.iter().position(|t| t.id == after).map_or(w.tabs.len(), |i| i + 1);
        if let Some(from) = w.tabs.iter().find(|t| t.id == after) {
            (tab.ws, tab.group) = (from.ws, from.group);
        }
        w.tabs.insert(at, tab);
        arrange(&mut w.tabs, &w.spaces);
        w.content.clone()
    })
    .flatten();
    if let Some(c) = content {
        c.add_child_view(Some(&mut View::from(&view)));
    }
}

/// New tabs open right after the tab they come from (`opener`, 0 = just the current tab), in its workspace
/// and group.
fn place_after(w: &mut Win, tid: u32, opener: u32) {
    // A side panel is no tab: its links open after the current one.
    let opener = if w.side.tab_mut(opener).is_some() { 0 } else { opener };
    let after = if opener != 0 { opener } else { w.active };
    if let (Some(cur), Some(newi)) = (w.tabs.iter().position(|t| t.id == after), w.tabs.iter().position(|t| t.id == tid)) {
        if opener != 0 {
            (w.tabs[newi].ws, w.tabs[newi].group) = (w.tabs[cur].ws, w.tabs[cur].group);
        }
        let t = w.tabs.remove(newi);
        let cur = if newi < cur { cur - 1 } else { cur };
        w.tabs.insert(cur + 1, t);
        arrange(&mut w.tabs, &w.spaces);
    }
}

/// A page in a hidden workspace may open tabs there, but not pull the user over to them.
fn in_shown_workspace(win_id: u32, tab: u32) -> bool {
    win(win_id, |w| w.tabs.iter().any(|t| t.id == tab && t.ws == w.spaces.cur)).unwrap_or(false)
}

pub fn new_tab(win_id: u32, url: &str, activate: bool) -> u32 {
    new_tab_from(win_id, url, activate, 0)
}

fn new_tab_from(win_id: u32, url: &str, activate: bool, opener: u32) -> u32 {
    let tid = push_tab(win_id, url, "");
    set_account(win_id, tid, account_of(win_id, opener));
    // Ctrl+T tabs go to the end, like every browser.
    if !(url.starts_with("xenon://start") || url == "about:blank") {
        win(win_id, |w| place_after(w, tid, opener));
    }
    if activate && in_shown_workspace(win_id, tid) {
        select_tab(win_id, tid);
        if url.starts_with("xenon://start") || url == "about:blank" {
            focus_address(win_id);
        }
    } else {
        ensure_view(win_id, tid);
    }
    tid
}

/// Show only the active tab's view; everything else stays hidden (and may be unloaded).
pub(crate) fn show_active(win_id: u32) {
    let Some((views, active, title, pair, was_split)) = win(win_id, |w| {
        // In split view both tabs of the pair are visible while either of them is active.
        let pair = w.split.filter(|(a, b)| w.active == *a || w.active == *b);
        let views: Vec<(BrowserView, bool, u32)> =
            w.tabs.iter().filter_map(|t| t.view.clone().map(|v| (v, t.id == w.active || pair.is_some_and(|(a, b)| t.id == a || t.id == b), t.id))).collect();
        let title = w.tabs.iter().find(|t| t.id == w.active).map(|t| t.title.clone()).unwrap_or_default();
        let was = std::mem::replace(&mut w.split_shown, pair.is_some());
        (views, w.active, title, pair, was)
    }) else {
        return;
    };
    for (v, on, _) in &views {
        v.set_visible(*on as i32);
    }
    if let Some(content) = win(win_id, |w| w.content.clone()).flatten() {
        match pair {
            Some((left, right)) => {
                // Side by side: a horizontal box (hidden tabs take no space), left pane first.
                let settings = BoxLayoutSettings { horizontal: 1, between_child_spacing: 6, cross_axis_alignment: AxisAlignment::STRETCH, default_flex: 1, ..Default::default() };
                content.set_to_box_layout(Some(&settings));
                content.set_background_color(if dark_theme() { 0xFF0E0F12 } else { 0xFFDCDDE3 });
                for (v, _, id) in &views {
                    if *id == left {
                        content.reorder_child_view(Some(&mut View::from(v)), 0);
                    } else if *id == right {
                        content.reorder_child_view(Some(&mut View::from(v)), 1);
                    }
                }
            }
            None if was_split => {
                content.set_to_fill_layout();
            }
            None => {}
        }
    }
    crate::peek::sync(win_id);
    if let (false, Some((v, _, _))) = (crate::peek::focus(win_id), views.iter().find(|(_, _, id)| *id == active)) {
        v.request_focus();
    }
    if let Some(window) = win(win_id, |w| w.window.clone()).flatten() {
        window.set_title(Some(&cs(&if title.is_empty() { "Xenon".to_string() } else { format!("{title} — Xenon") })));
        if let Some(c) = win(win_id, |w| w.content.clone()).flatten() {
            c.layout();
        }
    }
    let _ = active;
    relayout(win_id);
}

pub fn select_tab(win_id: u32, tab_id: u32) {
    let partner = win(win_id, |w| w.split.and_then(|(a, b)| if a == tab_id { Some(b) } else if b == tab_id { Some(a) } else { None })).flatten();
    if let Some(p) = partner {
        ensure_view(win_id, p);
    }
    win(win_id, |w| {
        if let Some(ws) = w.tabs.iter().find(|t| t.id == tab_id).map(|t| t.ws) {
            w.spaces.enter(ws, w.active);
            // The tab being left was in use until now: its idle time starts here.
            let left = std::mem::replace(&mut w.active, tab_id);
            for id in [left, tab_id] {
                if let Some(t) = w.tabs.iter_mut().find(|t| t.id == id) {
                    t.last_active = Instant::now();
                    t.used = store::now();
                }
            }
            w.find_open = false;
        }
    });
    ensure_view(win_id, tab_id);
    show_active(win_id);
    mark_dirty(win_id);
    if let Some(t) = tab_json(tab_id) {
        crate::ext::tab_event("onActivated", t, J::Null);
    }
}

/// Recompute the UI view size (rows for bookmarks bar, info bars, find bar) and relayout.
pub fn relayout(win_id: u32) {
    let Some((changed, window, ui)) = win(win_id, |w| {
        let e = ui_extent(w);
        let changed = w.extent.swap(e, Ordering::Relaxed) != e;
        (changed, w.window.clone(), w.ui.clone())
    }) else {
        return;
    };
    if let (true, Some(window)) = (changed, window) {
        // Views caches preferred sizes: drop the toolbar's so the new extent is measured.
        if let Some(ui) = ui {
            View::from(&ui).invalidate_layout();
        }
        window.layout();
    }
}

pub fn close_tab(win_id: u32, tab_id: u32) {
    let Some((view, pinned_only)) = win(win_id, |w| {
        let t = w.tabs.iter().find(|t| t.id == tab_id)?;
        Some((t.view.clone(), w.tabs.len() == 1))
    })
    .flatten() else {
        return;
    };
    match view.and_then(|v| v.browser()).and_then(|b| b.host()) {
        // Page tabs are removed in on_before_close, after any beforeunload prompt.
        Some(h) => h.close_browser(0),
        None => remove_tab(win_id, tab_id),
    }
    let _ = pinned_only;
}

/// Called when a tab's browser has closed (or for tabs without a page).
pub fn remove_tab(win_id: u32, tab_id: u32) {
    let Some((view, content, unloading, empty, window)) = win(win_id, |w| {
        let i = w.tabs.iter().position(|t| t.id == tab_id)?;
        if w.tabs[i].unloading {
            w.tabs[i].unloading = false;
            let v = w.tabs[i].view.take();
            return Some((v, w.content.clone(), true, false, w.window.clone()));
        }
        let t = w.tabs.remove(i);
        let gone = t.id;
        crate::forget::tab_closed();
        on_ui_delayed(0, move || crate::ext::tab_event("onRemoved", json!({"id": gone, "windowId": win_id}), J::Null));
        if w.split.is_some_and(|(a, b)| a == t.id || b == t.id) {
            w.split = None;
        }
        if w.kind == Kind::Normal && t.url.starts_with("http") {
            w.closed.push((t.url.clone(), t.title.clone(), t.ws, t.acct, t.keep.clone()));
        }
        w.infobars.retain(|b| b.tab != tab_id);
        if w.active == tab_id {
            // Like other browsers: activate the tab to the right, else the left one.
            w.active = workspaces::successor(&w.tabs, &w.groups, i, w.spaces.cur).unwrap_or(0);
        }
        if let Some(p) = t.peek {
            crate::app::on_ui(move || crate::peek::discard(*p));
        }
        Some((t.view, w.content.clone(), false, w.tabs.is_empty() && w.spaces.list.len() < 2, w.window.clone()))
    })
    .flatten() else {
        return;
    };
    if let (Some(v), Some(c)) = (view, content) {
        c.remove_child_view(Some(&mut View::from(&v)));
    }
    if unloading {
        mark_dirty(win_id);
        return;
    }
    if empty {
        if let Some(w) = window {
            w.close();
        }
        return;
    }
    match win(win_id, |w| (w.active, w.kind)) {
        // The last tab of a workspace: it stays, with a new tab.
        Some((0, kind)) => {
            new_tab(win_id, &default_new_tab(kind), true);
        }
        Some((active, _)) => select_tab(win_id, active),
        None => {}
    }
    schedule_session_save();
}

/// Take background tabs that are not loaded out of the window, without touching the current one or its focus.
pub fn drop_unloaded(win_id: u32, ids: &[u32]) -> Vec<Tab> {
    if ids.is_empty() {
        return vec![];
    }
    let gone: Vec<Tab> = win(win_id, |w| w.tabs.extract_if(.., |t| ids.contains(&t.id) && t.view.is_none() && t.id != w.active).collect()).unwrap_or_default();
    for t in &gone {
        crate::ext::tab_event("onRemoved", json!({"id": t.id, "windowId": win_id}), J::Null);
    }
    crate::forget::tab_closed();
    mark_dirty(win_id);
    schedule_session_save();
    gone
}

pub fn restore_closed_tab(win_id: u32) {
    if let Some((url, _, ws, acct, keep)) = win(win_id, |w| w.closed.pop()).flatten() {
        // Back where it was closed, if that workspace still exists.
        win(win_id, |w| w.spaces.enter(ws, w.active));
        let t = open_in_account(win_id, &url, acct, 0);
        win(win_id, |w| {
            if let Some(tab) = w.tab_mut(t) {
                tab.keep = keep;
                tab.keep.fresh();
            }
        });
    }
}

/// Open `url` in a new tab of an account, next to `beside` (0 = at the end).
fn open_in_account(win_id: u32, url: &str, acct: u32, beside: u32) -> u32 {
    let t = push_tab(win_id, url, "");
    set_account(win_id, t, acct);
    win(win_id, |w| place_after(w, t, beside));
    select_tab(win_id, t);
    t
}

/// An account is being removed: its tabs close, and closed ones can no longer come back.
pub fn close_account(acct: u32) {
    for w in window_ids() {
        for t in win(w, |w| {
            w.closed.retain(|c| c.3 != acct);
            w.tabs.iter().filter(|t| t.acct == acct).map(|t| t.id).collect::<Vec<_>>()
        })
        .unwrap_or_default()
        {
            close_tab(w, t);
        }
        win(w, |w| w.closed.retain(|c| c.3 != acct));
    }
}

pub fn move_tab(win_id: u32, tab_id: u32, to: usize) {
    win(win_id, |w| {
        workspaces::reorder(&mut w.tabs, &w.spaces, tab_id, to);
    });
    mark_dirty(win_id);
    schedule_session_save();
}

/// Unload a background tab: its page is closed to free memory; it reloads when selected.
pub fn unload_tab(win_id: u32, tab_id: u32) {
    let host = win(win_id, |w| {
        let i = w.tabs.iter().position(|t| t.id == tab_id)?;
        if !usage::in_background(w, &w.tabs[i]) {
            return None;
        }
        let t = &mut w.tabs[i];
        let h = t.view.as_ref().and_then(|v| v.browser()).and_then(|b| b.host())?;
        t.unloading = true;
        Some(h)
    })
    .flatten();
    if let Some(h) = host {
        h.close_browser(1);
    }
}

/// The page said it is neither playing nor being typed in.
pub fn unload_if_idle(b: &Browser) {
    if let Some((w, t)) = tab_of(b) {
        sidepanel::unload(w, t);
        unload_tab(w, t); // does nothing if it came on screen meanwhile
    }
}

/// Memory saver: unload tabs that have been in the background for a while.
pub fn unload_idle_tabs() {
    let s = settings::get();
    if s.memory_saver {
        let limit = s.unload_after_minutes.max(1) * 60;
        let candidates: Vec<(u32, u32)> = shell(|sh| {
            sh.wins
                .iter()
                .flat_map(|w| {
                    w.tabs
                        .iter()
                        .filter(|t| usage::in_background(w, t) && !t.loading && t.last_active.elapsed().as_secs() > limit)
                        .map(|t| (w.id, t.id))
                        .collect::<Vec<_>>()
                })
                .collect()
        });
        for (_, t) in candidates {
            // The page answers (unload_if_idle) unless it plays media or holds unsaved typing.
            if let Some((_, b)) = tab_browser(t) {
                crate::inject::ask_idle(&b);
            }
        }
    }
    crate::tidy::run();
    on_ui_delayed(60_000, unload_idle_tabs);
}

// ---------------------------------------------------------------- Navigation

/// Turn address-bar text into a URL: real URLs and hostnames are opened, anything else is searched.
pub fn resolve_input(text: &str, search_url: &str) -> String {
    let t = text.trim();
    // "!yt cats": a shortcut straight to that site's search.
    if let Some((bang, q)) = t.strip_prefix('!').map(|r| r.split_once(char::is_whitespace).unwrap_or((r, ""))) {
        if let Some(url) = bang_url(&bang.to_ascii_lowercase()) {
            return url.replace("%s", &url_encode(q.trim()));
        }
    }
    let lower = t.to_ascii_lowercase();
    let has_scheme = ["http://", "https://", "file://", "xenon://", "about:", "chrome://", "view-source:", "data:"].iter().any(|s| lower.starts_with(s));
    if has_scheme {
        return t.to_string();
    }
    let no_space = !t.contains(char::is_whitespace);
    let host = lower.split(['/', '?', '#']).next().unwrap_or("");
    let host_no_port = host.rsplit_once(':').filter(|(_, p)| p.chars().all(|c| c.is_ascii_digit())).map_or(host, |h| h.0);
    let is_ip = host_no_port.parse::<std::net::IpAddr>().is_ok() || host_no_port.starts_with('[');
    let is_local = host_no_port == "localhost" || host_no_port.ends_with(".localhost");
    let tld = host_no_port.rsplit('.').next().unwrap_or("");
    let looks_domain = host_no_port.contains('.')
        && !host_no_port.starts_with('.')
        && !host_no_port.ends_with('.')
        && tld.len() >= 2
        && tld.chars().all(|c| c.is_ascii_alphabetic())
        && host_no_port.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    if no_space && (is_ip || is_local) {
        return format!("http://{t}");
    }
    // Onion services are end-to-end encrypted by Tor and most serve only http, as in Tor Browser.
    if no_space && host_no_port.ends_with(".onion") {
        return format!("http://{t}");
    }
    if no_space && looks_domain {
        return format!("https://{t}");
    }
    search_url.replace("%s", &url_encode(t))
}

fn url_encode(t: &str) -> String {
    t.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Address-bar bangs, as in DuckDuckGo and Helium.
pub const BANGS: &[(&str, &str)] = &[
    ("g", "https://www.google.com/search?q=%s"),
    ("i", "https://www.google.com/search?tbm=isch&q=%s"),
    ("maps", "https://www.google.com/maps/search/%s"),
    ("yt", "https://www.youtube.com/results?search_query=%s"),
    ("w", "https://en.wikipedia.org/w/index.php?search=%s"),
    ("gh", "https://github.com/search?q=%s"),
    ("r", "https://www.reddit.com/search/?q=%s"),
    ("a", "https://www.amazon.com/s?k=%s"),
    ("so", "https://stackoverflow.com/search?q=%s"),
    ("mdn", "https://developer.mozilla.org/en-US/search?q=%s"),
    ("npm", "https://www.npmjs.com/search?q=%s"),
    ("crates", "https://crates.io/search?q=%s"),
    ("ddg", "https://duckduckgo.com/?q=%s"),
];

fn bang_url(bang: &str) -> Option<&'static str> {
    BANGS.iter().find(|(b, _)| *b == bang).map(|(_, u)| *u)
}

pub fn navigate(win_id: u32, url: &str) {
    let (tab, kind) = match win(win_id, |w| (w.active, w.kind)) {
        Some(x) => x,
        None => return,
    };
    let _ = kind;
    let browser = active_browser(win_id);
    match browser.and_then(|b| b.main_frame()) {
        Some(f) => f.load_url(Some(&cs(url))),
        None => {
            win(win_id, |w| {
                if let Some(t) = w.tabs.iter_mut().find(|t| t.id == tab) {
                    t.url = url.into();
                }
            });
            ensure_view(win_id, tab);
        }
    }
    if let Some(b) = active_browser(win_id) {
        if let Some(h) = b.host() {
            h.set_focus(1);
        }
    }
    hide_suggestions(win_id);
}

/// One of Xenon's own pages: the tab that has it already, or a new one.
fn open_page(win_id: u32, url: &str) {
    let open = win(win_id, |w| w.tabs.iter().find(|t| t.ws == w.spaces.cur && t.url.trim_end_matches('/').split('#').next().is_some_and(|u| u.trim_end_matches('/') == url.trim_end_matches('/'))).map(|t| t.id)).flatten();
    match open {
        Some(id) => select_tab(win_id, id),
        None => {
            new_tab(win_id, url, true);
        }
    }
}

pub fn open_url(url: &str) {
    match focused_window() {
        Some(w) => {
            new_tab(w, url, true);
        }
        None => {
            new_window(Kind::Normal, vec![url.into()], 0);
        }
    }
}

pub fn open_in_new_tab_of(browser: &Browser, url: &str, activate: bool) {
    let opener = tab_of(browser).map_or(0, |x| x.1);
    let wid = find_browser(browser.identifier()).map(|x| x.0).or_else(focused_window);
    match wid {
        Some(w) => {
            new_tab_from(w, url, activate, opener);
        }
        None => {
            new_window(Kind::Normal, vec![url.into()], 0);
        }
    }
}

/// Give the keyboard to the current page.
pub fn focus_page(win_id: u32) {
    if crate::peek::focus(win_id) {
        return;
    }
    if let Some(h) = active_browser(win_id).and_then(|b| b.host()) {
        h.set_focus(1);
    }
}

pub fn focus_address(win_id: u32) {
    let ui = win(win_id, |w| {
        w.focus_address = true;
        w.ui.clone()
    })
    .flatten();
    if let Some(ui) = ui {
        ui.request_focus();
    }
    mark_dirty(win_id);
}

// ---------------------------------------------------------------- State push

thread_local! {
    /// Xenon's own pages (browser id) that have not confirmed a push yet: what they should be showing, and its number.
    static UNHEARD: RefCell<std::collections::HashMap<i32, (u64, &'static str, J)>> = RefCell::default();
    /// Pages that have: pushes reach them.
    static LIVE: RefCell<std::collections::HashSet<i32>> = RefCell::default();
    static CALLS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Call `xenon.<name>(arg)` in one of Xenon's own pages. A page that is not reachable yet fetches it (pages/live.js).
pub(crate) fn call_page(frame: &Frame, name: &'static str, arg: J) {
    frame.execute_java_script(Some(&cs(&format!("window.xenon&&(xenon.live=1,xenon.{name}({arg}))"))), None, 0);
    if let Some(id) = frame.browser().map(|b| b.identifier()).filter(|id| LIVE.with_borrow(|l| !l.contains(id))) {
        CALLS.set(CALLS.get() + 1);
        UNHEARD.with_borrow_mut(|u| u.insert(id, (CALLS.get(), name, arg)));
    }
}

fn page_call(browser_id: i32, cmd: &J) -> Option<J> {
    match cmd["cmd"].as_str()? {
        "live" => {
            UNHEARD.with_borrow_mut(|u| u.remove(&browser_id));
            LIVE.with_borrow_mut(|l| l.insert(browser_id));
            Some(J::Null)
        }
        "pull" => Some(UNHEARD.with_borrow(|u| u.get(&browser_id).filter(|c| Some(c.0) != cmd["seq"].as_u64()).map_or(J::Null, |(seq, name, arg)| json!({"seq": seq, "fn": name, "arg": arg})))),
        _ => None,
    }
}

pub fn mark_dirty(win_id: u32) {
    let schedule = shell(|s| {
        if !s.dirty.contains(&win_id) {
            s.dirty.push(win_id);
        }
        !std::mem::replace(&mut s.flush_scheduled, true)
    });
    if schedule {
        // Coalesce bursts of events (loading, title, favicon...) into one UI update per frame.
        on_ui_delayed(16, flush);
    }
}

fn flush() {
    let ids = shell(|s| {
        s.flush_scheduled = false;
        std::mem::take(&mut s.dirty)
    });
    for id in ids {
        let Some((state, ui)) = win(id, |w| (state_json(w), w.ui.clone())) else { continue };
        sidepanel::push(id);
        win(id, |w| w.focus_address = false);
        if let Some(frame) = ui.and_then(|u| u.browser()).and_then(|b| b.main_frame()) {
            call_page(&frame, "state", state);
        }
    }
}

fn display_url(url: &str) -> String {
    if url.starts_with("xenon://start") || url == "about:blank" {
        return String::new();
    }
    url.to_string()
}

fn state_json(w: &Win) -> J {
    let s = crate::themes::now();
    let active = w.page();
    let url = active.map(|t| t.url.clone()).unwrap_or_default();
    let host = settings::host_of(&url).unwrap_or_default();
    let saved = crate::offline::at(&url);
    // The lock is for what Chromium checked, not for an address that begins with https: a warning or error page has none.
    let tls = match active.and_then(|t| t.view.as_ref()?.browser()?.host()?.visible_navigation_entry()?.sslstatus()) {
        Some(s) if s.is_secure_connection() == 1 && s.cert_status().get_raw() as u32 & 0xFFFF == 0 => "secure",
        Some(s) if s.cert_status().get_raw() as u32 & 0xFFFF != 0 => "insecure",
        _ => "local",
    };
    let blocked = active.and_then(|t| t.view.as_ref()).and_then(|v| v.browser()).map(|b| shields::tab_count(b.identifier())).unwrap_or(0);
    let bookmarked = store::bookmarks_read(|b| b.find_url(&url).is_some());
    let bar: Vec<J> = if s.show_bookmarks_bar && w.kind != Kind::Tor {
        store::bookmarks_read(|b| {
            b.roots[0]
                .children
                .iter()
                .take(40)
                .map(|c| json!({"id": c.id, "title": c.title, "url": c.url, "folder": c.url.is_none()}))
                .collect()
        })
    } else {
        vec![]
    };
    let dls = store::downloads();
    let active_dl: Vec<&store::Download> = dls.iter().filter(|d| d.state == "in_progress").collect();
    let (recv, total) = active_dl.iter().fold((0i64, 0i64), |a, d| (a.0 + d.received, a.1 + d.total.max(0)));
    json!({
        "win": {
            "kind": w.kind.name(),
            "vertical": w.vertical,
            "right": w.right,
            "compact": s.compact,
            "peek": s.autohide_tabs && !w.revealed && !w.fullscreen,
            "mini": is_mini(w),
            "liquid": s.liquid_tab && !s.reduced_motion,
            "theme": s.theme,
            "accent": s.accent,
            "tint": s.tint,
            "maximized": w.window.as_ref().is_some_and(|x| x.is_maximized() == 1),
            "active": w.window.as_ref().is_some_and(|x| x.is_active() == 1),
            "fullscreen": w.fullscreen,
            "menu": w.menu_json.is_some(),
            "platform": if cfg!(windows) { "windows" } else { "other" },
            "reduced_motion": s.reduced_motion,
            "dark_pages": s.force_dark_pages,
        },
        "exts": if w.kind == Kind::Normal { crate::ext::toolbar_json() } else { json!([]) },
        "ws": workspaces::state(&w.spaces),
        "groups": groups::shown(&w.tabs, &w.groups, w.spaces.cur).map(Group::save).collect::<Vec<_>>(),
        "tabs": w.tabs.iter().filter(|t| t.ws == w.spaces.cur).map(|t| json!({
            "id": t.id,
            "title": if t.title.is_empty() { tab_fallback_title(&t.url) } else { t.title.clone() },
            "url": t.url,
            "favicon": t.icon,
            "loading": t.loading,
            "pinned": t.pinned,
            "split": w.split.is_some_and(|(a, b)| a == t.id || b == t.id),
            "muted": t.muted,
            "group": t.group,
            "acct": if t.acct == 0 { J::Null } else { crate::accounts::label(t.acct) },
            "active": t.id == w.active,
            "unloaded": t.view.is_none(),
        })).collect::<Vec<_>>(),
        "page": {
            "url": saved.as_ref().map_or_else(|| display_url(&url), |c| c.url.clone()),
            "saved": saved.is_some(),
            "host": host,
            "secure": if url.starts_with("https://") { tls } else if url.starts_with("http://") { "insecure" } else if url.starts_with("xenon://") { "xenon" } else { "local" },
            "loading": active.is_some_and(|t| t.loading),
            "progress": active.map(|t| t.progress).unwrap_or(0.0),
            "can_back": active.is_some_and(|t| t.can_back),
            "can_fwd": active.is_some_and(|t| t.can_fwd),
            "bookmarked": bookmarked,
            "zoom": active.map(|t| t.zoom).unwrap_or(100),
            "blocked": blocked,
            "video": active.is_some_and(|t| t.video),
            "reader": active.map_or(0, |t| t.reader),
            "translate": active.map_or(0, |t| t.translate.max(crate::translate::offers(&s, t.lang) as u8)),
            "shields": s.shields && !s.is_allowlisted(&host),
            "find": w.find_page().map(|t| json!({"count": t.find.0, "index": t.find.1})),
        },
        "bookmarks_bar": bar,
        "infobars": w.infobars.iter().filter(|i| w.infobar_shown(i)).map(|i| json!({
            "id": i.id, "text": i.text, "actions": i.actions.iter().map(|(id, l)| json!({"id": id, "label": l})).collect::<Vec<_>>()
        })).collect::<Vec<_>>(),
        "find_open": w.find_open,
        "find_panel": w.side.find,
        "focus_address": w.focus_address,
        "suggest_selected": w.suggestions.get(w.selected.max(0) as usize).filter(|_| w.selected >= 0).map(|s| s.url.clone()),
        "downloads": {
            "active": active_dl.len(),
            "progress": if total > 0 { recv as f64 / total as f64 } else { -1.0 },
            "any": !dls.is_empty(),
            "toast": w.toast,
        },
        "tor": if w.kind == Kind::Tor { json!(format!("{:?}", tor::status())) } else { J::Null },
    })
}

fn tab_fallback_title(url: &str) -> String {
    if url.starts_with("xenon://start") || url.is_empty() {
        "New tab".into()
    } else {
        settings::host_of(url).unwrap_or_else(|| url.to_string())
    }
}

// ---------------------------------------------------------------- Suggestions popup

pub fn suggest(win_id: u32, text: &str, x: i32, y: i32, width: i32) {
    let s = settings::get();
    let kind = win(win_id, |w| w.kind).unwrap_or(Kind::Normal);
    let t = text.trim();
    if t.is_empty() {
        hide_suggestions(win_id);
        return;
    }
    let search = settings::search_url(kind == Kind::Tor);
    let first_url = resolve_input(t, &search);
    let is_search = first_url.starts_with(&search.replace("%s", "").split('?').next().unwrap_or("")) && !t.contains("://");
    let engine = settings::search_name(kind == Kind::Tor);
    let mut items = vec![Suggestion {
        kind: if is_search { "search" } else { "url" },
        title: if is_search { format!("{t} — {engine}") } else { first_url.clone() },
        url: first_url,
        tab: 0,
    }];
    let q = t.to_lowercase();
    // Open tabs ("search tabs")
    let tabs: Vec<Suggestion> = shell(|sh| {
        sh.wins
            .iter()
            .filter(|w| w.kind == kind) // private tabs stay out of normal windows
            .flat_map(|w| w.tabs.iter().filter(|tb| !(w.id == win_id && tb.id == w.active)).map(move |tb| (w.id, tb)))
            .filter(|(_, tb)| tb.title.to_lowercase().contains(&q) || tb.url.to_lowercase().contains(&q))
            .filter(|(_, tb)| !tb.url.starts_with("xenon://start"))
            .take(3)
            .map(|(_, tb)| Suggestion { kind: "tab", title: tb.title.clone(), url: tb.url.clone(), tab: tb.id })
            .collect()
    });
    items.extend(tabs);
    if kind != Kind::Tor {
        for b in store::bookmarks_read(|b| b.search(t)).into_iter().take(3) {
            items.push(Suggestion { kind: "bookmark", title: b.title, url: b.url.unwrap_or_default(), tab: 0 });
        }
        for (u, title) in store::history_suggest(t, 6) {
            if !items.iter().any(|i| i.url == u) {
                items.push(Suggestion { kind: "history", title, url: u, tab: 0 });
            }
        }
    }
    items.truncate(8);
    win(win_id, |w| {
        w.suggestions = items;
        w.selected = 0;
        w.suggest_text = t.to_string();
    });
    show_popup(win_id, x, y, width);
    if s.search_suggestions && kind == Kind::Normal && is_search {
        fetch_remote_suggestions(win_id, t.to_string());
    }
}

fn show_popup(win_id: u32, x: i32, y: i32, width: i32) {
    let Some((popup, n)) = win(win_id, |w| (w.popup.as_ref().map(|p| p.1.clone()), w.suggestions.len())) else { return };
    let ctrl = match popup {
        Some(c) => c,
        None => {
            let Some((view, ctrl)) = new_overlay(win_id, "xenon://ui/popup", Role::Popup) else { return };
            win(win_id, |w| w.popup = Some((view, ctrl.clone())));
            ctrl
        }
    };
    let h = (n as i32) * 38 + 12;
    ctrl.set_bounds(Some(&Rect { x, y, width: width.max(320), height: h }));
    ctrl.set_visible(1);
    push_popup(win_id);
}

fn push_popup(win_id: u32) {
    let Some((items, sel, view)) = win(win_id, |w| {
        (
            w.suggestions.iter().map(|s| json!({"kind": s.kind, "title": s.title, "url": s.url})).collect::<Vec<_>>(),
            w.selected,
            w.popup.as_ref().map(|p| p.0.clone()),
        )
    }) else {
        return;
    };
    let s = crate::themes::now();
    let p = json!({"items": items, "selected": sel, "theme": if s.force_dark_pages { "dark" } else { s.theme.as_str() }, "accent": s.accent});
    if let Some(f) = view.and_then(|v| v.browser()).and_then(|b| b.main_frame()) {
        call_page(&f, "popup", p);
    }
    mark_dirty(win_id);
}

pub fn hide_suggestions(win_id: u32) {
    let ctrl = win(win_id, |w| {
        w.suggestions.clear();
        w.selected = -1;
        w.popup.as_ref().map(|p| p.1.clone())
    })
    .flatten();
    if let Some(c) = ctrl {
        if c.is_visible() == 1 {
            c.set_visible(0);
        }
    }
}

pub fn suggest_move(win_id: u32, delta: i32) {
    win(win_id, |w| {
        let n = w.suggestions.len() as i32;
        if n > 0 {
            w.selected = (w.selected + delta).rem_euclid(n);
        }
    });
    push_popup(win_id);
}

/// Use suggestion `index` (or the typed text if there is none).
pub fn suggest_pick(win_id: u32, index: i32, text: &str) {
    let pick = win(win_id, |w| w.suggestions.get(index.max(0) as usize).filter(|_| index >= 0).cloned()).flatten();
    hide_suggestions(win_id);
    match pick {
        Some(s) if s.kind == "tab" && s.tab != 0 => jump_to_tab(s.tab),
        Some(s) => navigate(win_id, &s.url),
        None if !text.trim().is_empty() => navigate(win_id, &resolve_input(text, settings::search_url(win(win_id, |w| w.kind) == Some(Kind::Tor)))),
        None => {}
    }
}

/// Show a tab, in whichever window it is.
pub fn jump_to_tab(tab_id: u32) {
    let Some(o) = tab_window(tab_id) else { return };
    select_tab(o, tab_id);
    if let Some(w) = win(o, |w| w.window.clone()).flatten() {
        w.activate();
    }
}

fn fetch_remote_suggestions(win_id: u32, text: String) {
    // Only normal windows ask for suggestions (see suggest()), so this is always Google.
    let tmpl = "https://suggestqueries.google.com/complete/search?client=firefox&q=";
    let url = format!("{tmpl}{}", crate::pages::url_encode(&text));
    crate::pages::http_get(&url, move |body| {
        let Ok(v) = serde_json::from_slice::<J>(&body) else { return };
        let words: Vec<String> = v.get(1).and_then(|a| a.as_array()).into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).take(4).collect();
        let search = settings::SEARCH_URL;
        let still = win(win_id, |w| w.suggest_text == text && !w.suggestions.is_empty()).unwrap_or(false);
        if !still {
            return;
        }
        let bounds = win(win_id, |w| {
            for word in words {
                let url = resolve_input(&word, &search);
                if !w.suggestions.iter().any(|s| s.url == url) && w.suggestions.len() < 9 {
                    w.suggestions.push(Suggestion { kind: "search", title: word, url, tab: 0 });
                }
            }
            w.popup.as_ref().map(|p| p.1.bounds())
        })
        .flatten();
        if let Some(b) = bounds {
            show_popup(win_id, b.x, b.y, b.width);
        }
    });
}

// ---------------------------------------------------------------- Info bars

pub fn add_infobar(win_id: u32, tab: u32, text: String, actions: Vec<(&'static str, String)>, data: InfobarData) -> u32 {
    let id = shell(|s| {
        let id = s.next_infobar;
        s.next_infobar += 1;
        id
    });
    win(win_id, |w| {
        // One info bar of a kind per tab: a newer password prompt replaces the older one.
        if matches!(data, InfobarData::Password { .. }) {
            w.infobars.retain(|b| !(b.tab == tab && matches!(b.data, InfobarData::Password { .. })));
        }
        if matches!(data, InfobarData::Translate(_)) {
            w.infobars.retain(|b| !(b.tab == tab && matches!(b.data, InfobarData::Translate(_))));
        }
        w.infobars.push(Infobar { id, text, actions, tab, data });
    });
    relayout(win_id);
    mark_dirty(win_id);
    id
}

/// A line of text above the page of the window in front, until it is closed.
pub fn notice(text: &str) {
    if let Some(w) = last_window(None) {
        add_infobar(w, 0, text.into(), vec![("close", "✕".into())], InfobarData::Info);
    }
}

pub fn set_infobar_text(win_id: u32, id: u32, text: String) {
    win(win_id, |w| w.infobars.iter_mut().filter(|b| b.id == id).for_each(|b| b.text = text.clone()));
    mark_dirty(win_id);
}

pub fn remove_infobar(win_id: u32, id: u32) {
    win(win_id, |w| w.infobars.retain(|b| b.id != id));
    relayout(win_id);
    mark_dirty(win_id);
}

/// The one bar about updates (update.rs), in `win_id` or the newest normal window.
pub fn update_bar(win_id: Option<u32>, text: String, action: Option<&str>, sure: bool) {
    let Some(w) = win_id.or_else(|| last_window(Some(Kind::Normal))) else { return };
    for id in window_ids() {
        if win(id, |w| w.infobars.extract_if(.., |b| matches!(b.data, InfobarData::Update { .. })).count()).unwrap_or(0) > 0 {
            relayout(id);
            mark_dirty(id);
        }
    }
    let actions = action.map(|a| ("update", a.to_string())).into_iter().chain([("close", "✕".to_string())]).collect();
    add_infobar(w, 0, text, actions, InfobarData::Update { sure });
}

/// Private windows are not restored after a restart, and running downloads stop.
pub fn restart_loses_something() -> bool {
    shell(|s| s.wins.iter().any(|w| w.kind != Kind::Normal)) || store::downloads().iter().any(|d| d.state == "in_progress")
}

/// Onion sites only exist inside Tor: offer to reopen one in a Tor window instead of failing.
pub fn offer_tor(win_id: u32, tab: u32, url: &str) {
    let host = settings::host_of(url).unwrap_or_default();
    if tor::available() {
        add_infobar(win_id, tab, format!("{host} is an onion site. It only opens over Tor."), vec![("open", "Open in Tor window".into())], InfobarData::Open(url.to_string(), Kind::Tor));
    } else {
        add_infobar(win_id, tab, format!("{host} is an onion site and needs Tor, which is missing from this installation."), vec![], InfobarData::Info);
    }
}

/// A page with unsaved changes is about to be left or closed. The page waits for the answer.
pub fn ask_leave(browser: &Browser, cb: JsdialogCallback) -> bool {
    let Some((win_id, role)) = find_browser(browser.identifier()) else { return false };
    let tab = match role {
        Role::Tab(t) => {
            if win(win_id, |w| w.active) != Some(t) {
                select_tab(win_id, t);
            }
            t
        }
        Role::Peek(t) => t,
        _ => return false,
    };
    win(win_id, |w| w.infobars.retain(|b| !(b.tab == tab && matches!(b.data, InfobarData::Leave(_)))));
    add_infobar(win_id, tab, "Leave this page? What you entered may be lost.".into(), vec![("stay", "Stay".into()), ("leave", "Leave".into())], InfobarData::Leave(cb));
    true
}

/// Passwords for which "Save" was pressed while the vault was locked or did not exist.
static WAITING: Mutex<Vec<(u32, u32)>> = Mutex::new(vec![]);

pub fn save_waiting_passwords() {
    let list = std::mem::take(&mut *WAITING.lock().unwrap());
    for (win_id, id) in list {
        infobar_action(win_id, id, "save");
    }
}

/// An address has no entry. With encrypted lookups that can be a name only the network at home or work knows.
pub fn name_not_found(browser: &Browser, url: &str) {
    let (Some((win_id, Role::Tab(tab))), Some(host)) = (find_browser(browser.identifier()), settings::host_of(url)) else { return };
    if settings::get().dns == "system" || window_kind(win_id) == Some(Kind::Tor) {
        return;
    }
    win(win_id, |w| w.infobars.retain(|b| !(b.tab == tab && matches!(b.data, InfobarData::PlainDns(_)))));
    let text = format!("The encrypted lookup does not know {host}. It may only exist in your own network.");
    add_infobar(win_id, tab, text, vec![("dns", "Look it up without, until Xenon restarts".into()), ("close", "✕".into())], InfobarData::PlainDns(url.into()));
}

pub fn infobar_action(win_id: u32, id: u32, action: &str) {
    let Some(mut bar) = win(win_id, |w| w.infobars.iter().position(|b| b.id == id).map(|i| w.infobars.remove(i))).flatten() else { return };
    let mut keep = false;
    if let InfobarData::Session(sess) = &mut bar.data {
        if action == "restore" {
            bring_back(win_id, std::mem::take(sess));
        }
        return;
    }
    match &bar.data {
        InfobarData::Leave(cb) => {
            cb.cont((action == "leave") as i32, None);
            if action != "leave" {
                win(win_id, |w| w.closing = false);
                shell(|s| s.exit_at = None);
            }
        }
        InfobarData::PlainDns(url) => {
            if action == "dns" {
                crate::app::apply_dns(true);
                navigate(win_id, url);
            }
        }
        InfobarData::Permission(cb, origin, perms) => {
            let allow = action == "allow";
            if action != "close" {
                remember_permission(origin, *perms, allow);
            }
            cb.cont(if action == "close" { PermissionRequestResult::DISMISS } else if allow { PermissionRequestResult::ACCEPT } else { PermissionRequestResult::DENY });
        }
        InfobarData::Media(cb, origin, perms) => {
            if action == "allow" {
                remember_permission(origin, *perms << 24, true);
                cb.cont(*perms);
            } else {
                if action == "block" {
                    remember_permission(origin, *perms << 24, false);
                }
                cb.cancel();
            }
        }
        InfobarData::Password { origin, user, pass } => match action {
            "save" => match vault::save_login(origin, user, pass) {
                Ok(_) => {}
                Err(_) => {
                    keep = true; // locked: keep the prompt and open the vault page to unlock
                    WAITING.lock().unwrap().push((win_id, id));
                    open_url("xenon://passwords");
                }
            },
            "never" => {
                if vault::never_save(origin).is_err() {
                    keep = true;
                    open_url("xenon://passwords");
                }
            }
            _ => {}
        },
        InfobarData::Info | InfobarData::Session(_) => {}
        InfobarData::Copy(id) => {
            if let Some((_, b)) = tab_browser(bar.tab).filter(|_| action == "open") {
                crate::offline::show_in(&b, *id);
            }
        }
        InfobarData::Translate(packs) => crate::translate::bar_action(win_id, action, packs),
        InfobarData::Update { sure } => {
            if action == "update" {
                crate::update::act(win_id, *sure);
            }
        }
        InfobarData::Open(url, kind) => {
            if action == "open" {
                if *kind == Kind::Tor {
                    new_window(Kind::Tor, vec![url.clone()], 0);
                } else {
                    new_tab(win_id, url, true);
                }
            }
        }
    }
    if keep {
        win(win_id, |w| w.infobars.push(bar));
    }
    relayout(win_id);
    mark_dirty(win_id);
}

fn remember_permission(origin: &str, perms: u32, allow: bool) {
    let origin = origin.to_string();
    settings::update(|s| {
        let e = s.site_permissions.entry(origin).or_default();
        e.retain(|(p, _)| *p != perms);
        e.push((perms, allow));
    });
}

pub fn remembered_permission(origin: &str, perms: u32) -> Option<bool> {
    settings::get().site_permissions.get(origin).and_then(|v| v.iter().find(|(p, _)| *p == perms).map(|x| x.1))
}

pub fn permission_label(perms: u32) -> String {
    let names = [
        (1 << 2, "use your camera"),
        (1 << 12, "use your microphone"),
        (1 << 8, "know your location"),
        (1 << 15, "show notifications"),
        (1 << 4, "read your clipboard"),
        (1 << 13, "use MIDI devices"),
        (1 << 14, "download multiple files"),
        (1 << 23, "manage windows"),
        (1 << 24, "edit files on your device"),
        (1 << 28, "use motion sensors"),
        (1 << 7, "use your local fonts"),
        (1 << 19, "handle links"),
        (1 << 20, "use cookies"),
        (1 << 21, "use VR"),
        (1 << 0, "use AR"),
        (1 << 16, "lock the keyboard"),
        (1 << 17, "lock the mouse pointer"),
        (1 << 18, "play protected content"),
    ];
    let v: Vec<&str> = names.iter().filter(|(b, _)| perms & b != 0).map(|x| x.1).collect();
    if v.is_empty() { "use a device feature".into() } else { v.join(" and ") }
}

pub fn media_label(perms: u32) -> String {
    let mut v = vec![];
    if perms & 2 != 0 {
        v.push("use your camera");
    }
    if perms & 1 != 0 {
        v.push("use your microphone");
    }
    if perms & 12 != 0 {
        v.push("share your screen");
    }
    v.join(" and ")
}

// ---------------------------------------------------------------- Find

fn find_browser_in(win_id: u32) -> Option<Browser> {
    win(win_id, |w| w.find_page().and_then(|t| t.view.clone())).flatten()?.browser()
}

pub fn find(win_id: u32, text: &str, forward: bool, next: bool) {
    if let Some(h) = find_browser_in(win_id).and_then(|b| b.host()) {
        if text.is_empty() {
            h.stop_finding(1);
        } else {
            h.find(Some(&cs(text)), forward as i32, 0, next as i32);
        }
    }
}

pub fn find_toggle(win_id: u32, open: bool) {
    win(win_id, |w| {
        w.find_open = open;
        if open {
            w.side.find = w.side.acting;
        }
    });
    if !open {
        if let Some(h) = find_browser_in(win_id).and_then(|b| b.host()) {
            h.stop_finding(1);
        }
    }
    relayout(win_id);
    mark_dirty(win_id);
}

// ---------------------------------------------------------------- Zoom

const ZOOMS: &[u32] = &[25, 33, 50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300, 400, 500];

pub fn zoom(win_id: u32, dir: i32) {
    let Some((tab, cur)) = win(win_id, |w| w.page().map_or((0, 100), |t| (t.id, t.zoom))) else { return };
    let i = ZOOMS.iter().position(|z| *z == cur).unwrap_or(7) as i32;
    let next = if dir == 0 { 100 } else { ZOOMS[(i + dir).clamp(0, ZOOMS.len() as i32 - 1) as usize] };
    if let Some(h) = active_browser(win_id).and_then(|b| b.host()) {
        // Chromium zoom levels are logarithmic: level = log_1.2(percent / 100)
        h.set_zoom_level((next as f64 / 100.0).ln() / 1.2f64.ln());
    }
    win(win_id, |w| {
        if let Some(t) = w.tab_mut(tab) {
            t.zoom = next;
        }
    });
    mark_dirty(win_id);
}

// ---------------------------------------------------------------- Page events (from app.rs handlers)

pub fn on_address(browser: &Browser, url: &str) {
    let Some((w, t)) = tab_of(browser) else { return };
    crate::gestures::shown(browser);
    let s = settings::get();
    if s.force_dark_pages && !s.dark_exceptions.is_empty() {
        apply_dark(browser); // per-site exceptions depend on the new address
    }
    win(w, |w| {
        let kind = w.kind;
        if let Some(tab) = w.tab_mut(t) {
            if settings::host_of(&tab.url) != settings::host_of(url) {
                tab.zoom = 100;
                if kind == Kind::Normal {
                    crate::forget::tab_moved(t, &tab.url, url);
                }
            }
            tab.url = url.into();
            tab.find = (0, 0);
        }
        let _ = ();
        // Permission prompts belong to the page that asked.
        w.infobars.retain(|b| b.tab != t || matches!(b.data, InfobarData::Password { .. }));
    });
    note_history(browser);
    crate::marks::page_ready(browser); // single-page sites change only the address
    relayout(w);
    mark_dirty(w);
    schedule_session_save();
}

/// Bring the tab's Back and Forward up to date with Chromium's.
fn note_history(browser: &Browser) {
    let Some((w, t)) = tab_of(browser) else { return };
    let (list, at) = crate::restore::entries(browser);
    // Xenon's crash page stands in for the page that crashed.
    if list.get(at).is_none_or(|e| e.0.starts_with("xenon://crashed")) {
        return;
    }
    win(w, |w| {
        if let Some(tab) = w.tab_mut(t) {
            tab.keep.seen(list, at);
            (tab.can_back, tab.can_fwd) = (tab.keep.can(-1), tab.keep.can(1));
        }
    });
}

/// Back (-1) or Forward (1), also past the point where the tab was restored.
fn go(browser: &Browser, by: isize) {
    let Some((w, t)) = tab_of(browser) else { return };
    match win(w, |w| w.tab_mut(t).and_then(|t| t.keep.go(by))).flatten() {
        Some(crate::restore::Go::Load(url)) => {
            if let Some(f) = browser.main_frame() {
                f.load_url(Some(&cs(&url)));
            }
        }
        Some(crate::restore::Go::Native) if by < 0 => browser.go_back(),
        Some(crate::restore::Go::Native) => browser.go_forward(),
        None => {}
    }
}

/// The page told where it is scrolled to and what was typed.
pub fn set_page_kept(browser: &Browser, page: String) {
    let Some((w, t)) = tab_of(browser) else { return };
    win(w, |w| w.tab_mut(t).map(|t| t.keep.page = page));
    // Not at every pause in scrolling: a crash loses at most these seconds.
    if !shell(|s| std::mem::replace(&mut s.keep_pending, true)) {
        on_ui_delayed(5000, || {
            shell(|s| s.keep_pending = false);
            schedule_session_save();
        });
    }
}

/// What a page that starts at `url` gets back, once.
pub fn take_page_kept(browser: &Browser, url: &str) -> Option<String> {
    let (w, t) = tab_of(browser)?;
    win(w, |w| {
        let keep = &mut w.tab_mut(t)?.keep;
        let same = std::mem::take(&mut keep.back) && serde_json::from_str::<J>(&keep.page).is_ok_and(|p| p["u"] == url);
        same.then(|| keep.page.clone())
    })
    .flatten()
}

pub fn page_crashed(browser: &Browser) {
    if let Some((w, t)) = tab_of(browser) {
        win(w, |w| w.tab_mut(t).map(|t| t.keep.back = true));
    }
}

/// After a crash: the tabs of the last session, for the taking.
pub fn offer_session(sess: Vec<Saved>) {
    let Some(w) = last_window(Some(Kind::Normal)) else { return };
    let n: usize = sess.iter().map(Saved::len).sum();
    let what = if n == 1 { "Bring back 1 tab".to_string() } else { format!("Bring back {n} tabs") };
    add_infobar(w, 0, "Your tabs from last time are still here.".into(), vec![("restore", what), ("close", "✕".into())], InfobarData::Session(sess));
}

fn bring_back(win_id: u32, sess: Vec<Saved>) {
    for w in sess {
        w.open();
    }
    // The window that asked was only there to start with.
    let only_start = win(win_id, |w| w.tabs.len() == 1 && w.spaces.list.len() < 2 && w.tabs[0].url.trim_end_matches('/') == "xenon://start").unwrap_or(false);
    match win(win_id, |w| w.active) {
        Some(t) if only_start => close_tab(win_id, t),
        _ => {
            relayout(win_id);
            mark_dirty(win_id);
        }
    }
}

pub fn on_title(browser: &Browser, title: &str) {
    let Some((w, t)) = tab_of(browser) else { return };
    note_history(browser);
    let (url, kind) = win(w, |w| {
        let tab = w.tab_mut(t);
        let url = tab.map(|tab| {
            tab.title = title.into();
            tab.url.clone()
        });
        (url, w.kind)
    })
    .unwrap_or((None, Kind::Normal));
    if let (Some(url), Kind::Normal) = (url, kind) {
        store::history_title(&url, title);
    }
    mark_dirty(w);
}

wrap_download_image_callback! {
    struct IconLoaded {
        browser: Browser,
        url: String,
    }

    impl DownloadImageCallback {
        fn on_download_image_finished(&self, _image_url: Option<&CefString>, _http_status_code: ::std::os::raw::c_int, image: Option<&mut Image>) {
            let Some(png) = image.and_then(|i| i.as_png(1.0, 1, Some(&mut 0), Some(&mut 0))) else { return };
            let mut bytes = vec![0; png.size()];
            png.data(Some(&mut bytes), 0);
            let data = format!("data:image/png;base64,{}", CefString::from(&base64_encode(Some(&bytes))));
            let Some((w, t)) = tab_of(&self.browser) else { return };
            win(w, |w| {
                // Not if the tab went to another page meanwhile.
                if let Some(tab) = w.tab_mut(t).filter(|t| t.favicon == self.url) {
                    tab.icon = data;
                }
            });
            mark_dirty(w);
        }
    }
}

/// The tab itself fetches its icon, so it goes the way the page went (Tor, private windows);
/// the toolbar only ever gets the finished picture.
pub fn on_favicon(browser: &Browser, url: &str) {
    let Some((w, t)) = tab_of(browser) else { return };
    win(w, |w| w.tab_mut(t).map(|x| x.favicon = url.into()));
    if let Some(h) = browser.host() {
        h.download_image(Some(&cs(url)), 1, 32, 0, Some(&mut IconLoaded::new(browser.clone(), url.into())));
    }
}

pub fn on_loading(browser: &Browser, loading: bool, back: bool, fwd: bool) {
    let Some((w, t)) = tab_of(browser) else { return };
    win(w, |w| {
        if let Some(tab) = w.tab_mut(t) {
            tab.loading = loading;
            // Ours reach further back than Chromium's in a restored tab.
            tab.can_back = if tab.keep.list.is_empty() { back } else { tab.keep.can(-1) };
            tab.can_fwd = if tab.keep.list.is_empty() { fwd } else { tab.keep.can(1) };
        }
    });
    mark_dirty(w);
    if let Some(tab) = tab_json(t) {
        crate::ext::tab_event("onUpdated", tab, json!({"status": if loading { "loading" } else { "complete" }}));
    }
}

/// A new page (not a frame inside it) starts: what belonged to the old one goes.
pub fn on_new_page(browser: &Browser) {
    crate::translate::forget(browser.identifier());
    if let Some((w, t)) = tab_of(browser) {
        win(w, |w| {
            if let Some(tab) = w.tab_mut(t) {
                tab.video = false;
                (tab.lang, tab.translate) = ("", 0);
                tab.restyling = false;
                tab.favicon.clear();
                tab.icon.clear();
            }
        });
        mark_dirty(w);
    }
}

pub fn on_progress(browser: &Browser, p: f64) {
    let Some((w, t)) = tab_of(browser) else { return };
    win(w, |w| {
        if let Some(tab) = w.tab_mut(t) {
            tab.progress = p;
        }
    });
    mark_dirty(w);
}

pub fn on_find_result(browser: &Browser, count: i32, index: i32) {
    let Some((w, t)) = tab_of(browser) else { return };
    win(w, |w| {
        if let Some(tab) = w.tab_mut(t) {
            tab.find = (count, index);
        }
    });
    mark_dirty(w);
}

/// Escape leaves full screen (a video's or F11). Returns whether it did.
pub fn escape_fullscreen(win_id: u32) -> bool {
    if !win(win_id, |w| w.fullscreen).unwrap_or(false) {
        return false;
    }
    if let Some(h) = sidepanel::full_browser(win_id).or_else(|| active_browser(win_id)).and_then(|b| b.host()) {
        h.exit_fullscreen(1);
    }
    set_fullscreen(win_id, false);
    true
}

/// A link opened "in a new tab" (Ctrl/middle-click) or "in a new window" (Shift-click: a preview).
pub fn open_from_tab(browser: &Browser, url: &str, disposition: WindowOpenDisposition) -> bool {
    let Some((w, opener)) = tab_of(browser) else { return false };
    if disposition == WindowOpenDisposition::NEW_BACKGROUND_TAB || disposition == WindowOpenDisposition::NEW_FOREGROUND_TAB {
        new_tab_from(w, url, disposition == WindowOpenDisposition::NEW_FOREGROUND_TAB, opener);
    } else if disposition == WindowOpenDisposition::NEW_WINDOW && crate::peek::can_peek(url) {
        crate::peek::open(w, url);
    } else if disposition == WindowOpenDisposition::NEW_WINDOW {
        let kind = win(w, |x| x.kind).unwrap_or(Kind::Normal);
        new_window_with(kind, vec![(url.to_string(), account_of(w, opener))], 0);
    } else {
        return false;
    }
    true
}

pub fn on_fullscreen(browser: &Browser, fs: bool) {
    let Some((w, role)) = find_browser(browser.identifier()) else { return };
    if let Role::Peek(_) = role {
        crate::peek::fullscreen(w, fs);
    }
    sidepanel::fullscreen(w, fs && matches!(role, Role::Panel(_)));
    set_fullscreen(w, fs);
}

pub fn set_fullscreen(win_id: u32, fs: bool) {
    let Some((window, ui)) = win(win_id, |w| {
        w.fullscreen = fs;
        (w.window.clone(), w.ui.clone())
    }) else {
        return;
    };
    if let Some(ui) = ui {
        ui.set_visible((!fs) as i32);
    }
    if let Some(window) = window {
        window.set_fullscreen(fs as i32);
        window.layout();
    }
    if !fs {
        sidepanel::fullscreen(win_id, false);
    }
    sidepanel::arrange(win_id);
    mark_dirty(win_id);
    crate::peek::refocus(win_id);
}

/// CEF's default for a closing browser is to close its whole top-level window, which on Windows
/// took every other tab and the app down with one tab. Only let that happen while the window
/// itself is closing (can_close ran); otherwise just the one browser goes away.
/// shortcut: a beforeunload prompt cancelled during window close leaves `closing` set, so the next
/// tab close closes the window; track the cancel if that ever matters.
/// Returning 1 means "the app destroys the view": for a tab, its BrowserView leaves the window on
/// the next UI tick, and dropping it destroys the browser (on_before_close then finds no tab).
pub fn do_close(browser: &Browser) -> i32 {
    let Some((w, role)) = find_browser(browser.identifier()) else { return 0 };
    if win(w, |w| w.closing).unwrap_or(true) {
        return 0;
    }
    if let Role::Tab(t) = role {
        crate::app::on_ui(move || remove_tab(w, t));
    } else if let Role::Peek(t) = role {
        crate::app::on_ui(move || crate::peek::gone(w, t));
    } else if let Role::Panel(t) = role {
        crate::app::on_ui(move || sidepanel::gone(w, t));
    }
    1
}

pub fn on_before_close(browser: &Browser) {
    UNHEARD.with_borrow_mut(|u| u.remove(&browser.identifier()));
    LIVE.with_borrow_mut(|l| l.remove(&browser.identifier()));
    let r = tab_of(browser);
    unregister_browser(browser.identifier());
    if let Some((w, t)) = r {
        remove_tab(w, t);
        crate::peek::gone(w, t);
        sidepanel::gone(w, t);
    }
}

pub fn set_popup_target(bg: bool, peek: bool) {
    shell(|s| (s.background_popup, s.peek_popup) = (bg, peek));
}

/// Websites open in normal windows, for the phone. Waits for the UI thread.
pub fn on_ui_open_tabs() -> Vec<(String, String)> {
    crate::app::on_ui_sync(|| shell(|s| s.wins.iter().filter(|w| w.kind == Kind::Normal).flat_map(|w| &w.tabs).filter(|t| t.url.starts_with("http")).map(|t| (t.url.clone(), t.title.clone())).take(200).collect())).unwrap_or_default()
}

pub fn window_of(browser: &Browser) -> u32 {
    find_browser(browser.identifier()).map_or(0, |x| x.0)
}

pub fn set_toast(win_id: u32, toast: J) {
    win(win_id, |w| w.toast = Some(toast));
    mark_dirty(win_id);
    on_ui_delayed(6000, move || {
        win(win_id, |w| w.toast = None);
        mark_dirty(win_id);
    });
}

/// The menus and the like are loaded anew in the new colours; the toolbar fetches them itself.
/// Typed on one of Xenon's own pages: the same as in the address bar.
pub fn go_typed(browser_id: i32, text: &str) {
    if let Some((win_id, Role::Tab(_))) = find_browser(browser_id) {
        suggest_pick(win_id, -1, text);
    }
}

/// Open start pages show dark pages and focus mode too.
pub fn start_changed() {
    for (b, _) in page_browsers() {
        if let Some(f) = b.main_frame().filter(|f| us(&f.url()).starts_with("xenon://start")) {
            f.execute_java_script(Some(&cs("dispatchEvent(new Event('xenon'))")), None, 0);
        }
    }
}

pub fn theme_changed() {
    for id in window_ids() {
        drop_overlays(id);
        mark_dirty(id);
        on_ui_delayed(1000, move || warm_overlays(id));
    }
}

/// A living theme moved on. An open menu stays open; it has the new colour the next time.
pub fn recolour() {
    for id in window_ids() {
        if !menu_open(id) && !crate::cmdbar::is_open(id) && !ext_popup_open(id) {
            drop_overlays(id);
            on_ui_delayed(1000, move || warm_overlays(id));
        }
        mark_dirty(id);
    }
}

pub fn icon_changed() {
    for w in window_ids().into_iter().filter_map(|id| win(id, |w| w.window.clone()).flatten()) {
        set_icon(&w);
    }
    crate::icons::apply_to_shortcuts();
}

pub fn close_window(win_id: u32) {
    if let Some(w) = win(win_id, |w| w.window.clone()).flatten() {
        w.close();
    }
}

pub fn refresh_all() {
    let vertical = settings::get().vertical_tabs;
    for id in window_ids() {
        set_orientation(id, vertical);
        relayout(id);
        mark_dirty(id);
    }
    apply_dark_all();
}

/// Switch a window between tabs on top and tabs in a side bar, live.
pub fn set_orientation(win_id: u32, vertical: bool) {
    let right = vertical && settings::get().tabs_right;
    let Some((window, body, ui, changed)) = win(win_id, |w| {
        let changed = w.vertical != vertical || w.right != right;
        w.vertical = vertical;
        w.right = right;
        w.vertical_flag.store(vertical, Ordering::Relaxed);
        (w.window.clone(), w.body.clone(), w.ui.clone(), changed)
    }) else {
        return;
    };
    if let (true, Some(window), Some(body)) = (changed, window, body) {
        let settings = BoxLayoutSettings { horizontal: vertical as i32, cross_axis_alignment: AxisAlignment::STRETCH, ..Default::default() };
        if let Some(layout) = window.set_to_box_layout(Some(&settings)) {
            layout.set_flex_for_view(Some(&mut View::from(&body)), 1);
        }
        // Tabs on the right: the toolbar view comes after the page.
        if let Some(ui) = ui {
            window.reorder_child_view(Some(&mut View::from(&ui)), if right { -1 } else { 0 });
        }
        if let Some(ui) = win(win_id, |w| w.ui.clone()).flatten() {
            View::from(&ui).invalidate_layout();
        }
        window.layout();
        sidepanel::arrange(win_id);
    }
}

/// Forced dark mode for light-only sites: Chromium's auto-dark renderer, switched per tab via DevTools.
pub fn apply_dark(browser: &Browser) {
    let s = settings::get();
    let url = browser.main_frame().map(|f| us(&f.url())).unwrap_or_default();
    let excluded = settings::host_of(&url).is_some_and(|h| s.dark_exceptions.iter().any(|e| h == *e || h.ends_with(&format!(".{e}"))));
    let Some(h) = browser.host() else { return };
    let Some(params) = dictionary_value_create() else { return };
    // The reader brings its own colours: darkening them again would turn its light and sepia dark.
    if s.force_dark_pages && !excluded && reader_state(browser) != 2 {
        params.set_bool(Some(&cs("enabled")), 1);
    }
    // No "enabled" key = clear the override (the page decides).
    h.execute_dev_tools_method(0, Some(&cs("Emulation.setAutoDarkModeOverride")), Some(&mut params.clone()));
}

pub fn apply_dark_all() {
    for (b, _) in page_browsers() {
        apply_dark(&b);
        crate::reader::restyle(&b);
    }
    for id in window_ids() {
        crate::peek::sync(id); // its card follows the theme
    }
}

// ---------------------------------------------------------------- Downloads

pub fn store_download_callback(id: u32, cb: DownloadItemCallback) {
    DOWNLOAD_CALLBACKS.with(|m| m.borrow_mut().insert(id, cb));
}

pub fn download_control(id: u32, action: &str) -> bool {
    DOWNLOAD_CALLBACKS.with(|m| {
        let m = m.borrow();
        let Some(cb) = m.get(&id) else { return false };
        match action {
            "pause" => cb.pause(),
            "resume" => cb.resume(),
            "cancel" => cb.cancel(),
            _ => return false,
        }
        true
    })
}

pub fn forget_download_callback(id: u32) {
    DOWNLOAD_CALLBACKS.with(|m| m.borrow_mut().remove(&id));
}

// ---------------------------------------------------------------- Actions & menus

pub fn run_action(win_id: u32, action: &str) -> bool {
    let browser = active_browser(win_id);
    let host = browser.as_ref().and_then(|b| b.host());
    let kind = win(win_id, |w| w.kind).unwrap_or(Kind::Normal);
    let active = win(win_id, |w| w.active).unwrap_or(0);
    match action {
        "none" => {}
        "new_tab" => {
            new_tab(win_id, &default_new_tab(kind), true);
        }
        "new_window" => {
            new_window(Kind::Normal, vec![], 0);
        }
        "new_incognito_window" => {
            new_window(Kind::Incognito, vec![], 0);
        }
        "tor_window" => {
            new_window(Kind::Tor, vec![], 0);
        }
        "close_tab" => {
            if !crate::peek::close(win_id) {
                close_tab(win_id, active);
            }
        }
        "toggle_panel" => sidepanel::toggle(win_id),
        "music" => sidepanel::open(win_id, sidepanel::MUSIC, sidepanel::MUSIC_ICON),
        "open_in_panel" => {
            if let Some(t) = win(win_id, |w| w.page().map(|t| t.id)).flatten() {
                sidepanel::open_tab(win_id, t);
            }
        }
        "peek_tab" => crate::peek::to_tab(win_id, false),
        "peek_split" => crate::peek::to_tab(win_id, true),
        "close_window" => close_window(win_id),
        "translate_page" => {
            if let Some(b) = &browser {
                crate::translate::toggle(b);
            }
        }
        "save_offline" => {
            if let Some(b) = &browser {
                crate::offline::save(win_id, b);
            }
        }
        "offline" => open_url("xenon://offline"),
        "screenshot" => {
            if let Some(b) = &browser {
                crate::capture::page(win_id, b);
            }
        }
        "highlight" => {
            if let Some(b) = &browser {
                crate::marks::add(win_id, b);
            }
        }
        "highlights" => open_url("xenon://highlights"),
        "listen" => {
            if let Some(b) = &browser {
                crate::listen::toggle(b);
            }
        }
        "focus_mode" => {
            if crate::focus::on() {
                crate::focus::stop();
            } else {
                let m = settings::get().focus_minutes;
                crate::focus::start(m);
                set_toast(win_id, json!({"text": format!("Focus mode: {m} minutes"), "ok": false}));
            }
            start_changed();
        }
        "send_to_phone" => {
            let url = win(win_id, |w| w.page().map(|t| t.url.clone())).flatten().unwrap_or_default();
            if url.starts_with("http") {
                phone_code(win_id, &url);
            }
        }
        "restyle" => {
            if let Some(b) = &browser {
                crate::restyle::toggle(win_id, b);
            }
        }
        "reader_mode" => {
            if let Some(b) = &browser {
                crate::reader::toggle(win_id, b);
            }
        }
        "popout_video" => {
            if let Some(b) = &browser {
                popout_video(b);
            }
        }
        "restore_tab" => restore_closed_tab(win_id),
        "duplicate_tab" => {
            let url = win(win_id, |w| w.page().map(|t| t.url.clone())).flatten().unwrap_or_default();
            new_tab_from(win_id, &url, true, active);
        }
        "next_tab" | "previous_tab" | "last_tab" | "tab_1" | "tab_2" | "tab_3" | "tab_4" | "tab_5" | "tab_6" | "tab_7" | "tab_8" => {
            let target = win(win_id, |w| {
                let tabs: Vec<&Tab> = w.tabs.iter().filter(|t| t.ws == w.spaces.cur && !groups::hidden(t, &w.groups, w.active)).collect();
                let n = tabs.len();
                let i = tabs.iter().position(|t| t.id == w.active).unwrap_or(0);
                let recent = (action == "next_tab" && settings::get().ctrl_tab_recent)
                    .then(|| tabs.iter().enumerate().filter(|(_, t)| t.id != w.active).max_by_key(|(_, t)| t.last_active).map(|(k, _)| k))
                    .flatten();
                let j = match action {
                    _ if recent.is_some() => recent.unwrap_or(i),
                    "next_tab" => (i + 1) % n.max(1),
                    "previous_tab" => (i + n.max(1) - 1) % n.max(1),
                    "last_tab" => n.saturating_sub(1),
                    a => a[4..].parse::<usize>().unwrap_or(1).saturating_sub(1).min(n.saturating_sub(1)),
                };
                tabs.get(j).map(|t| t.id)
            })
            .flatten();
            if let Some(t) = target {
                select_tab(win_id, t);
            }
        }
        "command_bar" => crate::cmdbar::toggle(win_id),
        "focus_address_bar" => focus_address(win_id),
        "bookmark_page" => toggle_bookmark(win_id),
        "toggle_bookmarks_bar" => {
            settings::update(|s| s.show_bookmarks_bar = !s.show_bookmarks_bar);
            refresh_all();
        }
        "history" => {
            open_page(win_id, "xenon://history");
        }
        "tab_usage" => {
            open_page(win_id, "xenon://usage");
        }
        "downloads" => {
            open_page(win_id, "xenon://downloads");
        }
        "bookmarks" => {
            open_page(win_id, "xenon://bookmarks");
        }
        "passwords" => {
            open_page(win_id, "xenon://passwords");
        }
        "extensions" => {
            open_page(win_id, "xenon://extensions");
        }
        "xenon_settings" => {
            open_page(win_id, "xenon://settings");
        }
        "privacy_dashboard" => {
            new_tab(win_id, "xenon://settings/#shields", true);
        }
        "clear_browsing_data" => {
            new_tab(win_id, "xenon://settings/#clear", true);
        }
        "reload" => {
            if let Some(b) = &browser {
                b.reload()
            }
        }
        "reload_hard" => {
            if let Some(b) = &browser {
                b.reload_ignore_cache()
            }
        }
        "stop" => {
            if let Some(b) = &browser {
                b.stop_load()
            }
        }
        "back" => {
            if let Some(b) = &browser {
                go(b, -1)
            }
        }
        "forward" => {
            if let Some(b) = &browser {
                go(b, 1)
            }
        }
        "home" => navigate(win_id, &settings::get().homepage),
        "fullscreen" => {
            let fs = !win(win_id, |w| w.fullscreen).unwrap_or(false);
            set_fullscreen(win_id, fs);
        }
        "find" => {
            find_toggle(win_id, true);
            if let Some(ui) = win(win_id, |w| w.ui.clone()).flatten() {
                ui.request_focus();
            }
        }
        "print" => {
            if let Some(h) = &host {
                h.print()
            }
        }
        "save_page" => {
            let url = win(win_id, |w| w.page().map(|t| t.url.clone())).flatten().unwrap_or_default();
            if let (Some(h), true) = (&host, url.starts_with("http")) {
                crate::app::ASK_WHERE.store(true, Ordering::Relaxed);
                h.start_download(Some(&cs(&url)));
            }
        }
        "view_source" => {
            let url = win(win_id, |w| w.page().map(|t| t.url.clone())).flatten().unwrap_or_default();
            if url.starts_with("http") {
                new_tab(win_id, &format!("view-source:{url}"), true);
            }
        }
        "dev_tools" => {
            if let Some(h) = &host {
                let wi = WindowInfo::default();
                h.show_dev_tools(Some(&wi), None, Some(&BrowserSettings::default()), None);
            }
        }
        "zoom_in" => zoom(win_id, 1),
        "zoom_out" => zoom(win_id, -1),
        "zoom_reset" => zoom(win_id, 0),
        "toggle_shields" => {
            if let Some(b) = &browser {
                crate::app::toggle_shields(b);
            }
            mark_dirty(win_id);
        }
        "forget_site" => {
            if let (Some(b), Kind::Normal) = (&browser, kind) {
                crate::forget::toggle(&b.main_frame().map(|f| us(&f.url())).unwrap_or_default());
            }
        }
        "mute_tab" => toggle_mute(win_id, win(win_id, |w| w.page().map(|t| t.id)).flatten().unwrap_or(active)),
        "toggle_dark_pages" => {
            settings::update(|s| s.force_dark_pages = !s.force_dark_pages);
            start_changed();
            apply_dark_all();
            mark_dirty(win_id);
        }
        "toggle_tab_layout" => {
            settings::update(|s| s.vertical_tabs = !s.vertical_tabs);
            refresh_all();
        }
        "toggle_autohide_tabs" => {
            settings::update(|s| s.autohide_tabs = !s.autohide_tabs);
            refresh_all();
        }
        "pin_tab" => toggle_pin(win_id, active),
        "new_workspace" | "next_workspace" | "previous_workspace" => workspaces::action(win_id, action),
        "exit" => {
            // Windows close one after the other: keep the session with all of them, not what is left at the end.
            save_session_now();
            shell(|s| s.exit_at = Some(Instant::now()));
            for id in window_ids() {
                if let Some(w) = win(id, |w| w.window.clone()).flatten() {
                    w.close();
                }
            }
        }
        "minimize" => {
            if let Some(w) = win(win_id, |w| w.window.clone()).flatten() {
                w.minimize();
            }
        }
        "maximize" => {
            if let Some(w) = win(win_id, |w| w.window.clone()).flatten() {
                if w.is_maximized() == 1 { w.restore() } else { w.maximize() }
            }
            mark_dirty(win_id);
        }
        "tor_new_identity" => crate::app::tor_new_identity(),
        _ => return false,
    }
    true
}

pub fn toggle_bookmark(win_id: u32) {
    let Some((url, title)) = win(win_id, |w| w.page().map(|t| (t.url.clone(), t.title.clone()))).flatten() else { return };
    if url.is_empty() || url.starts_with("xenon://start") {
        return;
    }
    store::bookmarks(|b| match b.find_url(&url) {
        Some(id) => {
            b.delete(id);
        }
        None => {
            let _ = b.add(store::BAR, if title.is_empty() { &url } else { &title }, Some(&url));
        }
    });
    refresh_all();
}

pub fn toggle_mute(win_id: u32, tab_id: u32) {
    let host = win(win_id, |w| {
        let t = w.tab_mut(tab_id)?;
        t.muted = !t.muted;
        t.view.as_ref().and_then(|v| v.browser()).and_then(|b| b.host()).map(|h| (h, t.muted))
    })
    .flatten();
    if let Some((h, m)) = host {
        h.set_audio_muted(m as i32);
    }
    mark_dirty(win_id);
}

pub fn on_video(browser: &Browser, on: bool) {
    let Some((w, t)) = tab_of(browser) else { return };
    win(w, |w| w.tab_mut(t).map(|x| x.video = on));
    mark_dirty(w);
}

pub fn reader_state(browser: &Browser) -> u8 {
    tab_of(browser).and_then(|(w, t)| win(w, |w| w.tab_mut(t).map(|x| x.reader)).flatten()).unwrap_or(0)
}

pub fn set_reader_state(browser: &Browser, state: u8) {
    let Some((w, t)) = tab_of(browser) else { return };
    let was = win(w, |w| w.tab_mut(t).map(|x| std::mem::replace(&mut x.reader, state))).flatten().unwrap_or(0);
    if settings::get().force_dark_pages && (was == 2) != (state == 2) {
        apply_dark(browser);
    }
    mark_dirty(w);
}

fn page_tab<R>(browser: &Browser, f: impl FnOnce(&mut Tab) -> R) -> Option<R> {
    let (w, t) = tab_of(browser)?;
    let r = win(w, |w| w.tab_mut(t).map(f)).flatten();
    mark_dirty(w);
    r
}

pub fn title_of(browser: &Browser) -> String {
    page_tab(browser, |t| t.title.clone()).unwrap_or_default()
}

pub fn page_lang(browser: &Browser) -> String {
    page_tab(browser, |t| t.lang.to_string()).unwrap_or_default()
}

pub fn set_page_lang(browser: &Browser, lang: &'static str) {
    page_tab(browser, |t| t.lang = lang);
}

pub fn is_restyling(browser: &Browser) -> bool {
    page_tab(browser, |t| t.restyling).unwrap_or(false)
}

pub fn set_restyling(browser: &Browser, on: bool) {
    page_tab(browser, |t| t.restyling = on);
}

pub fn translate_state(browser: &Browser) -> u8 {
    page_tab(browser, |t| t.translate).unwrap_or(0)
}

pub fn set_translate_state(browser: &Browser, state: u8) {
    page_tab(browser, |t| t.translate = state);
}

/// The menu entry for this page, if translating it makes sense.
pub fn translate_label(browser: &Browser) -> Option<&'static str> {
    if translate_state(browser) >= 2 {
        return Some("Show original page");
    }
    crate::translate::offers(&settings::get(), &page_lang(browser)).then_some("Translate page")
}

/// The browser of the page being looked at.
pub fn page_browser(win_id: u32) -> Option<Browser> {
    active_browser(win_id)
}

/// Float the page's video above other windows, or put it back.
pub fn popout_video(browser: &Browser) {
    let (Some(h), Some(params)) = (browser.host(), dictionary_value_create()) else { return };
    params.set_string(Some(&cs("expression")), Some(&cs(crate::inject::POPOUT_JS)));
    // Chromium only allows this in response to the user, which this is.
    params.set_bool(Some(&cs("userGesture")), 1);
    h.execute_dev_tools_method(0, Some(&cs("Runtime.evaluate")), Some(&mut params.clone()));
}

pub fn toggle_pin(win_id: u32, tab_id: u32) {
    win(win_id, |w| {
        if let Some(t) = w.tabs.iter_mut().find(|t| t.id == tab_id) {
            t.pinned = !t.pinned;
        }
        arrange(&mut w.tabs, &w.spaces);
    });
    mark_dirty(win_id);
    schedule_session_save();
}

/// side: 0 = every other tab, 1 = tabs to the right, -1 = tabs to the left.
fn close_others(win_id: u32, keep: u32, side: i8) {
    let ids: Vec<u32> = win(win_id, |w| {
        let i = w.tabs.iter().position(|t| t.id == keep).unwrap_or(0);
        w.tabs.iter().enumerate().filter(|(j, t)| t.id != keep && t.ws == w.spaces.cur && !t.pinned && (side == 0 || (side > 0 && *j > i) || (side < 0 && *j < i))).map(|(_, t)| t.id).collect()
    })
    .unwrap_or_default();
    for t in ids {
        close_tab(win_id, t);
    }
}

fn move_to_new_window(win_id: u32, tab_id: u32) {
    let url = win(win_id, |w| w.tabs.iter().find(|t| t.id == tab_id).map(|t| (t.url.clone(), t.acct))).flatten();
    let kind = win(win_id, |w| w.kind).unwrap_or(Kind::Normal);
    if let Some(u) = url {
        close_tab(win_id, tab_id);
        new_window_with(kind, vec![u], 0);
    }
}

// Menus are drawn by Xenon itself in an overlay inside the window (xenon://ui/menu), not as native
// popups: native ones are placed in screen coordinates, which drift on scaled Windows displays.

enum MenuItem {
    Item { id: i32, label: String, keys: Option<String>, checked: Option<bool>, enabled: bool },
    Sep,
    Sub { label: String, menu: Menu },
}

#[derive(Clone, Default)]
struct Menu(Rc<RefCell<Vec<MenuItem>>>);

impl Menu {
    fn add_separator(&self) {
        self.0.borrow_mut().push(MenuItem::Sep);
    }

    fn set_enabled(&self, id: i32, on: i32) {
        for it in self.0.borrow_mut().iter_mut() {
            if let MenuItem::Item { id: i, enabled, .. } = it {
                if *i == id {
                    *enabled = on != 0;
                }
            }
        }
    }

    fn to_json(&self) -> J {
        J::Array(
            self.0
                .borrow()
                .iter()
                .map(|it| match it {
                    MenuItem::Item { id, label, keys, checked, enabled } => json!({"id": id, "label": label, "keys": keys, "checked": checked, "enabled": enabled}),
                    MenuItem::Sep => json!({"sep": true}),
                    MenuItem::Sub { label, menu } => json!({"label": label, "items": menu.to_json()}),
                })
                .collect(),
        )
    }
}

type MenuAction = (i32, Rc<dyn Fn()>);

struct MenuBuilder {
    model: Menu,
    actions: Vec<MenuAction>,
    next: i32,
    /// Optional custom layout for menu.html (e.g. the Shields panel); actions still use item ids.
    panel: Option<J>,
}

impl MenuBuilder {
    fn new() -> Option<Self> {
        Some(MenuBuilder { model: Menu::default(), actions: vec![], next: 1, panel: None })
    }

    fn item(&mut self, menu: &Menu, label: &str, accel: Option<&str>, f: impl Fn() + 'static) -> i32 {
        self.push(menu, label, accel, None, f)
    }

    fn check(&mut self, menu: &Menu, label: &str, checked: bool, f: impl Fn() + 'static) {
        self.push(menu, label, None, Some(checked), f);
    }

    fn push(&mut self, menu: &Menu, label: &str, accel: Option<&str>, checked: Option<bool>, f: impl Fn() + 'static) -> i32 {
        let id = self.next;
        self.next += 1;
        menu.0.borrow_mut().push(MenuItem::Item { id, label: label.to_string(), keys: accel.map(str::to_string), checked, enabled: true });
        self.actions.push((id, Rc::new(f)));
        id
    }

    fn sub(&mut self, menu: &Menu, label: &str) -> Option<Menu> {
        let sub = Menu::default();
        menu.0.borrow_mut().push(MenuItem::Sub { label: label.to_string(), menu: sub.clone() });
        Some(sub)
    }
}

pub(crate) fn keys_for(action: &str) -> Option<String> {
    shortcuts::effective(&settings::get().shortcuts).into_iter().find(|(_, a)| a == action).map(|(k, _)| k)
}

const MENU_WIDTH: i32 = 272;

/// A Xenon page drawn above the web page, hidden until placed.
pub(crate) fn new_overlay(win_id: u32, url: &str, role: Role) -> Option<(BrowserView, OverlayController)> {
    let (window, kind) = win(win_id, |w| (w.window.clone(), w.kind))?;
    let mut delegate = UiViewDelegate::new(Arc::new(AtomicI32::new(0)), Arc::new(std::sync::atomic::AtomicBool::new(false)), win_id, role);
    let view = browser_view_create(Some(&mut client()), Some(&cs(url)), Some(&view_settings(true)), None, context_for(kind).as_mut(), Some(&mut delegate))?;
    // The suggestions never take the keyboard from the address bar.
    let ctrl = window?.add_overlay_view(Some(&mut View::from(&view)), DockingMode::CUSTOM, (role != Role::Popup) as i32)?;
    Some((view, ctrl))
}

pub(crate) fn close_overlay(view: &BrowserView, ctrl: &OverlayController) {
    ctrl.set_visible(0);
    if let Some(h) = view.browser().and_then(|b| b.host()) {
        h.close_browser(1);
    }
    ctrl.destroy();
}

/// Close the menu, suggestions and command bar for good. Overlays stack in the order they were
/// created and cannot be raised, so new ones made after this sit above whatever is added now.
pub(crate) fn drop_overlays(win_id: u32) {
    hide_menu(win_id);
    hide_suggestions(win_id);
    crate::cmdbar::close(win_id, false);
    close_ext_popup(win_id);
    let old = win(win_id, |w| [w.menu.take(), w.popup.take(), w.cmdbar.take_view()]);
    for (view, ctrl) in old.into_iter().flatten().flatten() {
        close_overlay(&view, &ctrl);
    }
}

/// Load the suggestions and menu pages before they are needed. For its first seconds a new page's requests can get
/// stuck when the PC is busy: a menu loaded on the first click then stays empty.
fn warm_overlays(win_id: u32) {
    if win(win_id, |w| w.popup.is_none()).unwrap_or(false) {
        if let Some(o) = new_overlay(win_id, "xenon://ui/popup", Role::Popup) {
            win(win_id, |w| w.popup = Some(o));
        }
    }
    if win(win_id, |w| w.menu.is_none()).unwrap_or(false) {
        if let Some(o) = new_overlay(win_id, "xenon://ui/menu", Role::Menu) {
            win(win_id, |w| w.menu = Some(o));
        }
    }
}

/// Open a Xenon menu. (x, y) is the anchor in UI-view coordinates, which are window coordinates
/// because the UI view sits at the window's origin in both tab layouts.
fn show_menu(win_id: u32, b: MenuBuilder, x: i32, y: i32, anchor: MenuAnchorPosition) {
    // A click on the button that opened the menu first closes it (blur); don't reopen at once.
    if win(win_id, |w| w.menu_closed_at.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(250))).unwrap_or(false) {
        return;
    }
    let Some((window, menu)) = win(win_id, |w| (w.window.clone(), w.menu.clone())) else { return };
    let Some(window) = window else { return };
    let new = menu.is_none();
    let Some((view, ctrl)) = menu.or_else(|| new_overlay(win_id, "xenon://ui/menu", Role::Menu)) else { return };
    if new {
        win(win_id, |w| w.menu = Some((view.clone(), ctrl.clone())));
    }
    let items = json!({"items": b.model.to_json(), "panel": b.panel});
    let wb = window.bounds();
    let x = if anchor == MenuAnchorPosition::TOPRIGHT { x - MENU_WIDTH } else { x };
    let x = x.clamp(4, (wb.width - MENU_WIDTH - 4).max(4));
    let max_h = (wb.height - y - 8).max(120);
    win(win_id, |w| {
        w.menu_actions = b.actions;
        w.menu_json = Some(items);
        w.menu_opened_at = Some(Instant::now());
        w.menu_rect = Rect { x, y, width: MENU_WIDTH, height: max_h };
    });
    hide_suggestions(win_id);
    // Real height comes from the page (menu_size); start at a guess so it never flashes huge.
    ctrl.set_bounds(Some(&Rect { x, y, width: MENU_WIDTH, height: 40.min(max_h) }));
    ctrl.set_visible(1);
    // A new menu gets its items and the keyboard when its page is ready.
    if !new {
        push_menu(win_id);
    }
    mark_dirty(win_id);
}

fn push_menu(win_id: u32) {
    let Some((items, view, kind)) = win(win_id, |w| (w.menu_json.clone(), w.menu.as_ref().map(|m| m.0.clone()), w.kind)) else { return };
    let (Some(items), Some(view)) = (items, view) else { return };
    let s = crate::themes::now();
    let kind = match kind { Kind::Normal => "normal", Kind::Incognito => "incognito", Kind::Tor => "tor" };
    let mut p = items;
    p["theme"] = json!(if s.force_dark_pages { "dark" } else { s.theme.as_str() });
    p["accent"] = json!(s.accent);
    p["kind"] = json!(kind);
    if let Some(f) = view.browser().and_then(|b| b.main_frame()) {
        call_page(&f, "menu", p);
    }
    focus_menu(win_id);
}

fn menu_just_opened(win_id: u32) -> bool {
    win(win_id, |w| w.menu_json.is_some() && w.menu_opened_at.is_some_and(|t| t.elapsed().as_millis() < 300)).unwrap_or(false)
}

/// Keyboard navigation and Escape.
fn focus_menu(win_id: u32) {
    let Some(view) = win(win_id, |w| w.menu_json.as_ref().and(w.menu.as_ref()).map(|m| m.0.clone())).flatten() else { return };
    View::from(&view).request_focus();
    if let Some(h) = view.browser().and_then(|b| b.host()) {
        h.set_focus(1);
    }
}

/// The menu page reports how tall its current level is.
fn menu_size(win_id: u32, h: i32) {
    let Some((ctrl, r)) = win(win_id, |w| (w.menu.as_ref().map(|m| m.1.clone()), w.menu_rect.clone())) else { return };
    if let Some(c) = ctrl {
        c.set_bounds(Some(&Rect { height: h.clamp(20, r.height), ..r }));
    }
}

/// Auto-hide tabs: show at once when the mouse arrives, hide a moment after it leaves
/// (unless a Xenon menu or the address suggestions are open).
/// shortcut: the toolbar resizes the page instead of overlaying it; use an overlay view if the jump bothers.
fn set_revealed(win_id: u32, on: bool) {
    let s = settings::get();
    if !(s.autohide_tabs || (s.tabs_icons && s.vertical_tabs)) {
        return;
    }
    let ticket = win(win_id, |w| {
        w.reveal_gen += 1;
        w.reveal_gen
    })
    .unwrap_or(0);
    let apply = move |on: bool| {
        win(win_id, |w| w.revealed = on);
        relayout(win_id);
        mark_dirty(win_id);
    };
    if on {
        apply(true);
        return;
    }
    on_ui_delayed(450, move || {
        let keep = win(win_id, |w| w.reveal_gen != ticket || w.menu_json.is_some() || !w.suggestions.is_empty()).unwrap_or(true);
        if !keep {
            apply(false);
        }
    });
}

pub fn menu_open(win_id: u32) -> bool {
    win(win_id, |w| w.menu_json.is_some()).unwrap_or(false)
}

pub fn hide_menu(win_id: u32) {
    let ctrl = win(win_id, |w| {
        if w.menu_json.take().is_none() {
            return None;
        }
        w.menu_actions.clear();
        w.menu_closed_at = Some(std::time::Instant::now());
        w.menu.as_ref().map(|m| m.1.clone())
    })
    .flatten();
    if let Some(c) = ctrl {
        c.set_visible(0);
        mark_dirty(win_id);
    }
}

/// Show `left` and `right` side by side (the current tab and another).
pub fn start_split(win_id: u32, left: u32, right: u32) {
    if left == right {
        return;
    }
    win(win_id, |w| w.split = Some((left, right)));
    select_tab(win_id, left);
}

pub fn end_split(win_id: u32) {
    win(win_id, |w| w.split = None);
    show_active(win_id);
    mark_dirty(win_id);
}

pub fn on_browser_focus(browser: &Browser) {
    // Clicking into the other half of a split view makes that tab the current one.
    if let Some((w, Role::Tab(t))) = find_browser(browser.identifier()) {
        // Only while the split is on screen (a pane being hidden can still report focus).
        let switch = win(w, |x| {
            let in_pair = |id: u32| x.split.is_some_and(|(a, b)| a == id || b == id);
            x.split_shown && x.active != t && in_pair(t) && in_pair(x.active)
        })
        .unwrap_or(false);
        if switch {
            win(w, |x| x.active = t);
            mark_dirty(w);
        }
    }
    if let Some((w, role)) = find_browser(browser.identifier()) {
        sidepanel::focus_moved(w, role);
        if role != Role::Menu {
            // The click that opens a menu can hand the toolbar its focus just afterwards: the menu takes it back.
            if matches!(role, Role::Ui | Role::SideBar) && menu_just_opened(w) {
                on_ui_delayed(0, move || focus_menu(w));
            } else {
                hide_menu(w);
            }
        }
        if role != Role::ExtPopup {
            close_ext_popup(w);
        }
        if role != Role::Command {
            crate::cmdbar::close(w, false);
        }
    }
}

fn menu_pick(win_id: u32, id: i32) {
    let f = win(win_id, |w| w.menu_actions.iter().find(|(i, _)| *i == id).map(|(_, f)| f.clone())).flatten();
    hide_menu(win_id);
    // The keyboard was in the menu. Give it back first, so that shortcuts work and what was picked can take it again.
    focus_page(win_id);
    if let Some(f) = f {
        f();
    }
}

pub fn main_menu(win_id: u32, x: i32, y: i32) {
    let Some(mut b) = MenuBuilder::new() else { return };
    let m = b.model.clone();
    macro_rules! act {
        ($label:expr, $action:expr) => {{
            let k = keys_for($action);
            b.item(&m, $label, k.as_deref(), move || {
                run_action(win_id, $action);
            });
        }};
    }
    act!("New tab", "new_tab");
    act!("New window", "new_window");
    act!("New private window", "new_incognito_window");
    if tor::available() {
        act!("New Tor window", "tor_window");
    }
    workspaces::main_menu_items(&mut b, &m, win_id);
    m.add_separator();
    act!("Command bar", "command_bar");
    act!("Music", "music");
    let phone = if win(win_id, |w| w.kind) == Some(Kind::Normal) { crate::phone::tabs() } else { vec![] };
    if !phone.is_empty() {
        if let Some(p) = b.sub(&m, "Tabs on your phone") {
            for (url, title) in phone.into_iter().take(40) {
                let label: String = if title.is_empty() { url.clone() } else { title }.chars().take(60).collect();
                b.item(&p, &label, None, move || {
                    new_tab(win_id, &url, true);
                });
            }
        }
    }
    if let Some(bm) = b.sub(&m, "Bookmarks") {
        let k = keys_for("bookmark_page");
        b.item(&bm, "Bookmark this page", k.as_deref(), move || toggle_bookmark(win_id));
        let shown = settings::get().show_bookmarks_bar;
        b.check(&bm, "Show bookmarks bar", shown, move || {
            run_action(win_id, "toggle_bookmarks_bar");
        });
        let k = keys_for("bookmarks");
        b.item(&bm, "Bookmark manager", k.as_deref(), move || {
            run_action(win_id, "bookmarks");
        });
        b.item(&bm, "Highlights and notes", None, move || {
            run_action(win_id, "highlights");
        });
        let marks = store::bookmarks_read(|x| x.flat());
        if !marks.is_empty() {
            bm.add_separator();
        }
        for mk in marks.into_iter().take(20) {
            let url = mk.url.unwrap_or_default();
            let title: String = mk.title.chars().take(48).collect();
            b.item(&bm, &title, None, move || navigate(win_id, &url));
        }
    }
    act!("History", "history");
    act!("Downloads", "downloads");
    act!("Offline pages", "offline");
    act!("Passwords", "passwords");
    act!("Extensions", "extensions");
    m.add_separator();
    let dark = settings::get().force_dark_pages;
    b.check(&m, "Dark pages", dark, move || {
        run_action(win_id, "toggle_dark_pages");
    });
    let vert = settings::get().vertical_tabs;
    b.check(&m, "Tabs on the side", vert, move || {
        run_action(win_id, "toggle_tab_layout");
    });
    let hide = settings::get().autohide_tabs;
    b.check(&m, "Hide tabs until needed", hide, move || {
        run_action(win_id, "toggle_autohide_tabs");
    });
    b.check(&m, "Focus mode", crate::focus::on(), move || {
        run_action(win_id, "focus_mode");
    });
    m.add_separator();
    if win(win_id, |w| w.page().is_some_and(|t| t.video)).unwrap_or(false) {
        act!("Pop out video", "popout_video");
    }
    match win(win_id, |w| w.page().map_or(0, |t| t.reader)).unwrap_or(0) {
        0 => {}
        1 => act!("Reader mode", "reader_mode"),
        _ => act!("Leave reader mode", "reader_mode"),
    }
    if let Some(label) = active_browser(win_id).and_then(|b| translate_label(&b)) {
        act!(label, "translate_page");
    }
    act!("Find in page…", "find");
    if win(win_id, |w| w.page().is_some_and(|t| t.url.starts_with("http"))).unwrap_or(false) {
        if let Some(page) = b.sub(&m, "This page") {
            for (label, action) in [("Screenshot", "screenshot"), ("Listen", "listen"), ("Send to phone", "send_to_phone"), ("Save for offline", "save_offline")] {
                let k = keys_for(action);
                b.item(&page, label, k.as_deref(), move || {
                    run_action(win_id, action);
                });
            }
        }
    }
    if let Some(zoom) = b.sub(&m, "Zoom") {
        for (label, action) in [("Zoom in", "zoom_in"), ("Zoom out", "zoom_out"), ("Actual size", "zoom_reset")] {
            let k = keys_for(action);
            b.item(&zoom, label, k.as_deref(), move || {
                run_action(win_id, action);
            });
        }
    }
    if let Some(more) = b.sub(&m, "More tools") {
        sidepanel::main_menu_items(&mut b, &more, win_id);
        for (label, action) in [("Print…", "print"), ("Save page as…", "save_page"), ("View page source", "view_source"), ("Developer tools", "dev_tools"), ("Restyle this site", "restyle"), ("Tab usage", "tab_usage"), ("Clear browsing…", "clear_browsing_data"), ("Full screen", "fullscreen")] {
            let k = keys_for(action);
            b.item(&more, label, k.as_deref(), move || {
                run_action(win_id, action);
            });
        }
    }
    m.add_separator();
    act!("Settings", "xenon_settings");
    b.item(&m, "Exit", None, move || {
        run_action(win_id, "exit");
    });
    show_menu(win_id, b, x, y, MenuAnchorPosition::TOPRIGHT);
}

pub fn tab_menu(win_id: u32, tab_id: u32, x: i32, y: i32) {
    let Some(mut b) = MenuBuilder::new() else { return };
    let m = b.model.clone();
    let Some((pinned, muted, kind)) = win(win_id, |w| w.tabs.iter().find(|t| t.id == tab_id).map(|t| (t.pinned, t.muted, w.kind))).flatten() else { return };
    let (active, in_split) = win(win_id, |w| (w.active, w.split.is_some_and(|(a, b)| a == tab_id || b == tab_id))).unwrap_or((0, false));
    if in_split {
        b.item(&m, "End split view", None, move || end_split(win_id));
    } else if tab_id != active {
        b.item(&m, "Split view with current tab", None, move || start_split(win_id, active, tab_id));
    } else {
        b.item(&m, "Open new tab in split view", None, move || {
            let t = push_tab(win_id, &default_new_tab(kind), "");
            start_split(win_id, tab_id, t);
        });
    }
    m.add_separator();
    b.item(&m, "New tab to the right", None, move || {
        let t = push_tab(win_id, &default_new_tab(kind), "");
        win(win_id, |w| place_after(w, t, tab_id));
        select_tab(win_id, t);
    });
    m.add_separator();
    b.item(&m, "Reload", None, move || {
        select_tab(win_id, tab_id);
        run_action(win_id, "reload");
    });
    b.item(&m, "Duplicate", None, move || {
        let url = win(win_id, |w| w.tabs.iter().find(|t| t.id == tab_id).map(|t| t.url.clone())).flatten().unwrap_or_default();
        new_tab_from(win_id, &url, true, tab_id);
    });
    if kind == Kind::Normal {
        account_items(&mut b, &m, win_id, tab_id);
    }
    b.item(&m, if pinned { "Unpin" } else { "Pin" }, None, move || toggle_pin(win_id, tab_id));
    b.item(&m, if muted { "Unmute site" } else { "Mute site" }, None, move || toggle_mute(win_id, tab_id));
    b.item(&m, "Move to new window", None, move || move_to_new_window(win_id, tab_id));
    if kind == Kind::Normal && win(win_id, |w| w.tab_mut(tab_id).is_some_and(|t| t.acct == 0 && sidepanel::can_open(&t.url))).unwrap_or(false) {
        b.item(&m, "Open in side panel", None, move || sidepanel::open_tab(win_id, tab_id));
    }
    groups::tab_menu_items(&mut b, &m, win_id, tab_id);
    workspaces::tab_menu_items(&mut b, &m, win_id, tab_id);
    if tab_id != active && win(win_id, |w| w.tabs.iter().any(|t| t.id == tab_id && t.view.is_some() && t.peek.is_none())).unwrap_or(false) {
        b.item(&m, "Unload to free memory", None, move || unload_tab(win_id, tab_id));
    }
    m.add_separator();
    b.item(&m, "Close", keys_for("close_tab").as_deref(), move || close_tab(win_id, tab_id));
    b.item(&m, "Close other tabs", None, move || close_others(win_id, tab_id, 0));
    b.item(&m, "Close tabs to the left", None, move || close_others(win_id, tab_id, -1));
    b.item(&m, "Close tabs to the right", None, move || close_others(win_id, tab_id, 1));
    m.add_separator();
    b.item(&m, "Reopen closed tab", keys_for("restore_tab").as_deref(), move || restore_closed_tab(win_id));
    show_menu(win_id, b, x, y, MenuAnchorPosition::TOPLEFT);
}

pub fn translate_menu(win_id: u32, x: i32, y: i32) {
    let (Some(mut b), Some(page)) = (MenuBuilder::new(), active_browser(win_id)) else { return };
    let m = b.model.clone();
    let (label, always) = crate::translate::menu(&page);
    let keys = keys_for("translate_page");
    b.item(&m, &label, keys.as_deref(), move || {
        run_action(win_id, "translate_page");
    });
    if let Some((lang, label)) = always {
        let on = settings::get().translate_always.iter().any(|l| l == lang);
        b.check(&m, &label, on, move || crate::translate::toggle_always(&page, lang));
    }
    b.item(&m, "Translation settings", None, move || open_url("xenon://settings/#translation"));
    show_menu(win_id, b, x, y, MenuAnchorPosition::TOPRIGHT);
}

/// "Open in account": the same page again, signed in as someone else.
fn account_items(b: &mut MenuBuilder, m: &Menu, win_id: u32, tab: u32) {
    let Some(sub) = b.sub(m, "Open in account") else { return };
    let (url, now) = win(win_id, |w| w.tabs.iter().find(|t| t.id == tab).map(|t| (t.url.clone(), t.acct))).flatten().unwrap_or_default();
    let main = crate::accounts::Account { id: 0, name: "Main account".into(), ..Default::default() };
    for a in std::iter::once(main).chain(settings::get().accounts).filter(|a| a.id != now) {
        let url = url.clone();
        let i = b.item(&sub, &a.name, None, move || {
            open_in_account(win_id, &url, a.id, tab);
        });
        workspaces::dot(b, i, &a.color, false);
    }
    sub.add_separator();
    b.item(&sub, "New account", None, move || {
        let id = crate::accounts::create();
        open_in_account(win_id, &url, id, tab);
    });
}

pub fn shields_menu(win_id: u32, x: i32, y: i32) {
    let Some(mut b) = MenuBuilder::new() else { return };
    let m = b.model.clone();
    let browser = active_browser(win_id);
    let url = browser.as_ref().and_then(|b| b.main_frame()).map(|f| us(&f.url())).unwrap_or_default();
    let host = settings::host_of(&url).unwrap_or_default();
    let n = browser.as_ref().map(|b| shields::tab_count(b.identifier())).unwrap_or(0);
    let s = settings::get();
    let site = url.starts_with("http") && s.shields;
    let on = site && !s.is_allowlisted(&host);
    let toggle = if site { b.item(&m, "Shields for this site", None, move || { run_action(win_id, "toggle_shields"); }) } else { 0 };
    // Private windows forget everything anyway, and nothing about them may be saved.
    let forget = if url.starts_with("http") && win(win_id, |w| w.kind) == Some(Kind::Normal) { b.item(&m, "Forget this site when I close it", None, move || { run_action(win_id, "forget_site"); }) } else { 0 };
    let dash = b.item(&m, "Privacy dashboard", None, move || { run_action(win_id, "privacy_dashboard"); });
    let (ads, trackers, malware) = shields::totals();
    b.panel = Some(json!({"kind": "shields", "host": host, "site": site, "global": s.shields, "on": on, "page": n,
        "totals": [ads, trackers, malware], "toggle": toggle, "forget": forget, "forgetting": crate::forget::listed(&url), "dashboard": dash}));
    show_menu(win_id, b, x, y, MenuAnchorPosition::TOPRIGHT);
}

/// "Send to phone": the address as a QR code, which every phone's camera opens. Nothing goes over the network.
pub fn phone_code(win_id: u32, url: &str) {
    let Some(mut b) = MenuBuilder::new() else { return };
    let m = b.model.clone();
    let url = shields::strip_tracking(url).unwrap_or_else(|| url.to_string());
    let copy = b.item(&m, "Copy address", None, {
        let url = url.clone();
        move || crate::winintegration::set_clipboard(&url)
    });
    let tor = win(win_id, |w| w.kind) == Some(Kind::Tor);
    let code = qr_path(&url);
    b.panel = Some(json!({"kind": "phone", "host": settings::host_of(&url), "code": code.map(|(size, path)| json!({"size": size, "path": path})), "tor": tor, "copy": copy}));
    let Some((x, y)) = win(win_id, |w| {
        // Opened from a menu that has just closed.
        w.menu_closed_at = None;
        w.page_area().map(|r| (r.x + r.width - 12, r.y + 8))
    })
    .flatten() else {
        return;
    };
    // The menu this was picked from still counts as having the keyboard, and asking for it again would do nothing.
    focus_page(win_id);
    show_menu(win_id, b, x, y, MenuAnchorPosition::TOPRIGHT);
}

/// A QR code as an SVG path of unit squares, and its size with the blank edge scanners need.
/// None when the address is so long that a phone could not read the code off a screen.
pub fn qr_path(text: &str) -> Option<(i32, String)> {
    if text.len() > 900 {
        return None;
    }
    let q = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Low).ok()?;
    let mut path = String::new();
    for y in 0..q.size() {
        for x in 0..q.size() {
            if q.get_module(x, y) {
                path.push_str(&format!("M{} {}h1v1h-1z", x + 4, y + 4));
            }
        }
    }
    Some((q.size() + 8, path))
}

pub fn bookmark_folder_menu(win_id: u32, folder: u64, x: i32, y: i32) {
    let Some(mut b) = MenuBuilder::new() else { return };
    let m = b.model.clone();
    let items = store::bookmarks_read(|bm| {
        fn find(n: &store::Bookmark, id: u64) -> Option<store::Bookmark> {
            if n.id == id {
                return Some(n.clone());
            }
            n.children.iter().find_map(|c| find(c, id))
        }
        bm.roots.iter().find_map(|r| find(r, folder))
    });
    fn fill(b: &mut MenuBuilder, m: &Menu, node: &store::Bookmark, win_id: u32) {
        for c in &node.children {
            let title: String = c.title.chars().take(48).collect();
            match &c.url {
                Some(u) => {
                    let u = u.clone();
                    b.item(m, &title, None, move || navigate(win_id, &u));
                }
                None => {
                    if let Some(sub) = b.sub(m, &title) {
                        fill(b, &sub, c, win_id);
                    }
                }
            }
        }
    }
    if let Some(node) = items {
        fill(&mut b, &m, &node, win_id);
        if node.children.is_empty() {
            let id = b.item(&m, "(empty)", None, || {});
            m.set_enabled(id, 0);
        }
    }
    show_menu(win_id, b, x, y, MenuAnchorPosition::TOPLEFT);
}

// ---------------------------------------------------------------- UI commands (from xenon://ui)

pub fn ui_command(browser_id: i32, cmd: &J) -> J {
    if let Some(r) = page_call(browser_id, cmd) {
        return r;
    }
    let Some((win_id, role)) = find_browser(browser_id) else { return json!({"error": "no window"}) };
    if role == Role::SideBar {
        return sidepanel::command(win_id, cmd);
    }
    let s = |k: &str| cmd[k].as_str().unwrap_or("").to_string();
    // The toolbar sends its own coordinates; with the side bar on the right it does not start at the window's left edge.
    let left = win(win_id, |w| w.window.as_ref().filter(|_| w.right).map_or(0, |x| x.bounds().width - w.extent.load(Ordering::Relaxed))).unwrap_or(0);
    let n = |k: &str| cmd[k].as_i64().unwrap_or(0) as i32 + if k == "x" { left } else { 0 };
    match cmd["cmd"].as_str().unwrap_or("") {
        "ready" => {
            if role == Role::Popup {
                push_popup(win_id);
            } else if role == Role::Menu {
                push_menu(win_id);
            } else if role == Role::Command {
                crate::cmdbar::ready(win_id);
            } else if role == Role::PeekBack {
                crate::peek::sync(win_id);
            } else {
                mark_dirty(win_id);
                if role == Role::Ui {
                    on_ui_delayed(1000, move || warm_overlays(win_id));
                }
            }
        }
        "tab_select" => {
            // Clicking the tab under a preview goes back to it.
            if win(win_id, |w| w.active) == Some(n("id") as u32) {
                crate::peek::close(win_id);
            }
            select_tab(win_id, n("id") as u32)
        }
        c @ ("peek_shown" | "peek_close" | "peek_tab" | "peek_split") if role == Role::PeekBack => crate::peek::command(win_id, c),
        "tab_close" => close_tab(win_id, n("id") as u32),
        "tab_move" => move_tab(win_id, n("id") as u32, n("to").max(0) as usize),
        "tab_menu" => tab_menu(win_id, n("id") as u32, n("x"), n("y")),
        "menu" => main_menu(win_id, n("x"), n("y")),
        "translate_menu" => translate_menu(win_id, n("x"), n("y")),
        "shields_menu" => shields_menu(win_id, n("x"), n("y")),
        "reveal" => set_revealed(win_id, cmd["on"].as_bool().unwrap_or(false)),
        "ext_action" => ext_action(win_id, &s("id"), n("x"), n("y")),
        "menu_pick" => menu_pick(win_id, n("id")),
        // The toolbar sends this on every mouse press, and it can arrive after the request to open a menu from the same click.
        "menu_close" if cmd["press"] == true && menu_just_opened(win_id) => {}
        "menu_close" => hide_menu(win_id),
        "menu_size" => menu_size(win_id, n("h")),
        "folder_menu" => bookmark_folder_menu(win_id, cmd["id"].as_u64().unwrap_or(0), n("x"), n("y")),
        "navigate" => {
            let text = s("text");
            // -100 = "whatever is highlighted", unless the suggestions are for older text (fast typing).
            let idx = match n("selected") {
                -100 => win(win_id, |w| if w.suggest_text == text.trim() { w.selected } else { -1 }).unwrap_or(-1),
                i => i,
            };
            suggest_pick(win_id, idx, &text);
        }
        "open" => navigate(win_id, &s("url")),
        "open_new_tab" => {
            new_tab(win_id, &s("url"), true);
        }
        "suggest" => suggest(win_id, &s("text"), n("x"), n("y"), n("w")),
        "suggest_move" => suggest_move(win_id, n("delta")),
        "suggest_hide" => hide_suggestions(win_id),
        "suggest_pick" => suggest_pick(win_id, n("index"), ""),
        "find" => find(win_id, &s("text"), cmd["forward"].as_bool().unwrap_or(true), cmd["next"].as_bool().unwrap_or(false)),
        "find_close" => find_toggle(win_id, false),
        "infobar" => infobar_action(win_id, n("id") as u32, &s("action")),
        "focus_page" => focus_page(win_id),
        "command_query" => return crate::cmdbar::query(win_id, &s("text")),
        "command_pick" => crate::cmdbar::pick(win_id, &s("text"), n("index")),
        "command_close" => crate::cmdbar::close(win_id, cmd["refocus"].as_bool().unwrap_or(false)),
        "action" => {
            run_action(win_id, &s("name"));
        }
        _ => return workspaces::command(win_id, cmd, n("x"), n("y")),
    }
    json!({"ok": true})
}

// ---------------------------------------------------------------- Extensions

/// Every page browser (tabs, previews and side panels) with its window kind.
pub fn page_browsers() -> Vec<(Browser, Kind)> {
    shell(|s| s.wins.iter().flat_map(|w| w.tabs.iter().flat_map(|t| std::iter::once(t).chain(t.peek.as_ref().map(|p| &p.tab))).chain(w.side.tabs()).filter_map(move |t| t.view.as_ref().and_then(|v| v.browser()).map(|b| (b, w.kind)))).collect())
}

/// (tab, address) of every tab, preview and side panel in normal windows, loaded or not.
pub fn normal_tabs() -> Vec<(u32, String)> {
    shell(|s| s.wins.iter().filter(|w| w.kind == Kind::Normal).flat_map(|w| w.tabs.iter().flat_map(|t| std::iter::once(t).chain(t.peek.as_ref().map(|p| &p.tab))).chain(w.side.tabs()).map(|t| (t.id, t.url.clone()))).collect())
}

/// Page browsers plus extension popups.
pub fn all_browsers() -> Vec<Browser> {
    let mut v: Vec<Browser> = page_browsers().into_iter().map(|x| x.0).collect();
    v.extend(shell(|s| s.wins.iter().filter_map(|w| w.ext_popup.as_ref().and_then(|p| p.0.browser())).collect::<Vec<_>>()));
    v
}

pub fn browser_by_id(id: i32) -> Option<Browser> {
    all_browsers().into_iter().find(|b| b.identifier() == id)
}

/// A tab the way chrome.tabs describes it (normal windows only).
pub fn tab_json(tab_id: u32) -> Option<J> {
    shell(|s| {
        s.wins.iter().filter(|w| w.kind == Kind::Normal).find_map(|w| {
            let i = w.tabs.iter().position(|t| t.id == tab_id)?;
            let t = &w.tabs[i];
            Some(json!({
                "id": t.id, "index": i, "windowId": w.id, "url": t.url, "title": if t.title.is_empty() { tab_fallback_title(&t.url) } else { t.title.clone() },
                "active": w.active == t.id, "highlighted": w.active == t.id, "pinned": t.pinned, "incognito": false, "audible": false,
                "mutedInfo": {"muted": t.muted}, "status": if t.loading { "loading" } else { "complete" }, "favIconUrl": t.favicon, "discarded": t.view.is_none(), "groupId": if t.group == 0 { -1 } else { t.group as i64 },
            }))
        })
    })
}

pub fn tabs_json() -> Vec<J> {
    let ids: Vec<u32> = shell(|s| s.wins.iter().filter(|w| w.kind == Kind::Normal).flat_map(|w| w.tabs.iter().map(|t| t.id)).collect());
    ids.into_iter().filter_map(tab_json).collect()
}

pub fn tab_browser(tab_id: u32) -> Option<(u32, Browser)> {
    shell(|s| s.wins.iter().find_map(|w| w.tabs.iter().find(|t| t.id == tab_id).and_then(|t| t.view.as_ref()).and_then(|v| v.browser()).map(|b| (w.id, b))))
}

fn tab_window(tab_id: u32) -> Option<u32> {
    shell(|s| s.wins.iter().find(|w| w.tabs.iter().any(|t| t.id == tab_id)).map(|w| w.id))
}

pub fn active_window_id() -> Option<u32> {
    focused_window().filter(|w| window_kind(*w) == Some(Kind::Normal)).or_else(|| last_window(Some(Kind::Normal)))
}

pub fn active_tab_id() -> Option<u32> {
    active_window_id().and_then(|w| win(w, |x| x.active))
}

/// chrome.tabs.create: a tab in the current normal window (or a new window).
pub fn ext_new_tab(url: &str, active: bool) -> Option<u32> {
    match active_window_id() {
        Some(w) => Some(new_tab(w, url, active)),
        None => {
            let w = new_window(Kind::Normal, vec![url.to_string()], 0);
            win(w, |x| x.active)
        }
    }
}

pub fn navigate_tab(tab_id: u32, url: &str) {
    match tab_browser(tab_id).and_then(|(_, b)| b.main_frame()) {
        Some(f) => f.load_url(Some(&cs(url))),
        None => {
            if let Some(w) = tab_window(tab_id) {
                win(w, |x| {
                    if let Some(t) = x.tabs.iter_mut().find(|t| t.id == tab_id) {
                        t.url = url.to_string();
                    }
                });
            }
        }
    }
}

pub fn focus_tab(tab_id: u32) {
    if let Some(w) = tab_window(tab_id) {
        select_tab(w, tab_id);
    }
}

pub fn close_tab_id(tab_id: u32) {
    if let Some(w) = tab_window(tab_id) {
        close_tab(w, tab_id);
    }
}

/// An extension's toolbar button: open its popup under the button, or tell its background.
pub fn ext_action(win_id: u32, id: &str, x: i32, y: i32) {
    if win(win_id, |w| w.ext_popup.is_some()).unwrap_or(false) {
        close_ext_popup(win_id);
        return;
    }
    match crate::ext::popup_url(id) {
        Some(url) => show_ext_popup(win_id, &url, x, y),
        None => crate::ext::action_clicked(id, active_tab_id().and_then(tab_json)),
    }
}

fn show_ext_popup(win_id: u32, url: &str, x: i32, y: i32) {
    let Some(window) = win(win_id, |w| w.window.clone()).flatten() else { return };
    close_ext_popup(win_id);
    let sep = if url.contains('?') { '&' } else { '?' };
    let mut c = client();
    let Some(view) = browser_view_create(Some(&mut c), Some(&cs(&format!("{url}{sep}xenon_popup=1"))), Some(&BrowserSettings { background_color: 0xFFFFFFFF, ..Default::default() }), None, None, Some(&mut UiViewDelegate::new(Arc::new(AtomicI32::new(0)), Arc::new(std::sync::atomic::AtomicBool::new(false)), win_id, Role::ExtPopup))) else { return };
    let Some(ctrl) = window.add_overlay_view(Some(&mut View::from(&view)), DockingMode::CUSTOM, 0) else { return };
    win(win_id, |w| w.ext_popup = Some((view.clone(), ctrl.clone(), x, y)));
    place_ext_popup(win_id, 320, 200);
    ctrl.set_visible(1);
    View::from(&view).request_focus();
}

fn place_ext_popup(win_id: u32, w: i32, h: i32) {
    let Some((ctrl, x, y, wb)) = win(win_id, |win| Some((win.ext_popup.as_ref()?.1.clone(), win.ext_popup.as_ref()?.2, win.ext_popup.as_ref()?.3, win.window.as_ref()?.bounds()))).flatten() else { return };
    // Chrome limits popups to 800 x 600.
    let (w, h) = (w.clamp(25, 800), h.clamp(25, 600).min(wb.height - y - 8));
    let left = (x - w).clamp(4, (wb.width - w - 4).max(4));
    ctrl.set_bounds(Some(&Rect { x: left, y, width: w, height: h }));
}

pub fn ext_popup_size(browser_id: i32, w: i32, h: i32) {
    if let Some((win_id, Role::ExtPopup)) = find_browser(browser_id) {
        place_ext_popup(win_id, w, h);
    }
}

pub fn ext_popup_close(browser_id: i32) {
    if let Some((win_id, Role::ExtPopup)) = find_browser(browser_id) {
        close_ext_popup(win_id);
    }
}

pub fn close_ext_popup(win_id: u32) {
    let Some((view, ctrl, _, _)) = win(win_id, |w| w.ext_popup.take()).flatten() else { return };
    close_overlay(&view, &ctrl);
}

pub fn ext_popup_open(win_id: u32) -> bool {
    win(win_id, |w| w.ext_popup.is_some()).unwrap_or(false)
}

/// chrome.action.openPopup: under the extension's button in the current window.
pub fn open_ext_popup_anywhere(id: &str) {
    let (Some(w), Some(url)) = (active_window_id(), crate::ext::popup_url(id)) else { return };
    let x = win(w, |x| x.window.as_ref().map(|w| w.bounds().width - 60)).flatten().unwrap_or(600);
    show_ext_popup(w, &url, x, 88);
}

// ---------------------------------------------------------------- Session

fn session_file() -> std::path::PathBuf {
    crate::profile_root().join("session.json")
}

pub fn load_session() -> Vec<Saved> {
    let v = std::fs::read(session_file()).ok().and_then(|b| serde_json::from_slice::<J>(&b).ok()).unwrap_or(J::Null);
    v.as_array().into_iter().flatten().filter_map(Saved::parse).collect()
}

fn session_json() -> J {
    let open: Vec<J> = shell(|s| s.wins.iter().filter(|w| w.kind == Kind::Normal).map(|w| workspaces::save(&w.tabs, w.active, &w.spaces, &w.groups)).collect());
    J::Array(workspaces::parked().into_iter().chain(open).collect())
}

pub fn save_session_now() {
    if shell(|s| s.exit_at).is_some_and(|t| t.elapsed().as_secs() < 120) {
        return;
    }
    let j = session_json();
    store::write_atomic("session.json", j.to_string().as_bytes());
}

static SESSION_GEN: AtomicU32 = AtomicU32::new(0);

/// Debounced so that quitting (all tabs closing at once) never overwrites the session.
pub fn schedule_session_save() {
    if shell(|s| s.quitting) {
        return;
    }
    let g = SESSION_GEN.fetch_add(1, Ordering::Relaxed) + 1;
    on_ui_delayed(1500, move || {
        if SESSION_GEN.load(Ordering::Relaxed) == g && !shell(|s| s.quitting) {
            save_session_now();
        }
    });
}

/// Recreate the previous session: every tab is restored unloaded except the active one.
pub fn restore_session() -> bool {
    let sess = load_session();
    let any = !sess.is_empty();
    for w in sess {
        w.open();
    }
    any
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_bar_input() {
        let s = "https://duckduckgo.com/?q=%s";
        assert_eq!(resolve_input("example.com", s), "https://example.com");
        assert_eq!(resolve_input("example.com/path?x=1", s), "https://example.com/path?x=1");
        assert_eq!(resolve_input("localhost:8080", s), "http://localhost:8080");
        assert_eq!(resolve_input("192.168.1.1", s), "http://192.168.1.1");
        assert_eq!(resolve_input("https://x.test/a b", s), "https://x.test/a b");
        assert_eq!(resolve_input("rust lang", s), "https://duckduckgo.com/?q=rust+lang");
        assert_eq!(resolve_input("c++", s), "https://duckduckgo.com/?q=c%2B%2B");
        assert_eq!(resolve_input("file.txt", s), "https://file.txt"); // .txt looks like a TLD, as in other browsers
        assert_eq!(resolve_input("what is 1.5", s), "https://duckduckgo.com/?q=what+is+1.5");
        assert_eq!(resolve_input("!yt lofi beats", s), "https://www.youtube.com/results?search_query=lofi+beats");
        assert_eq!(resolve_input("!GH xenon", s), "https://github.com/search?q=xenon");
        assert_eq!(resolve_input("!nope x", s), "https://duckduckgo.com/?q=%21nope+x");
        assert_eq!(resolve_input("abcdef.onion", s), "http://abcdef.onion");
        assert_eq!(resolve_input("xenon://settings", s), "xenon://settings");
        assert_eq!(resolve_input("v1.2", s), "https://duckduckgo.com/?q=v1.2");
    }

    #[test]
    fn accelerator_parsing_for_menus() {
    }

    #[test]
    fn phone_codes() {
        let (size, path) = qr_path("https://example.com/").unwrap();
        assert_eq!((size, path.starts_with("M4 4h1v1h-1z")), (25 + 8, true)); // version 2, the corner square starts after the blank edge
        assert!(qr_path(&format!("https://example.com/{}", "a".repeat(900))).is_none());
    }

    #[test]
    fn permission_labels() {
        assert_eq!(permission_label((1 << 2) | (1 << 12)), "use your camera and use your microphone");
        assert_eq!(media_label(3), "use your camera and use your microphone");
    }
}
