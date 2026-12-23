//! CEF application and the browser client: process setup and every page hook.
//! Window/tab logic lives in `shell`; this file translates CEF callbacks into it.

use crate::shell::{self, InfobarData, Kind};
use crate::{settings, shields, shortcuts, store, tor, vault};
use cef::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

macro_rules! debug {
    ($($t:tt)*) => { if std::env::var_os("XENON_DEBUG").is_some() { eprintln!("[xenon] {}", format!($($t)*)); } };
}

pub fn cs(s: &str) -> CefString {
    CefString::from(s)
}

pub fn us(s: &CefStringUserfree) -> String {
    CefString::from(s).to_string()
}

// ---------------------------------------------------------------- UI-thread tasks

type Job = Arc<Mutex<Option<Box<dyn FnOnce() + Send>>>>;

wrap_task! {
    struct FnTask {
        job: Job,
    }
    impl Task {
        fn execute(&self) {
            if let Some(f) = self.job.lock().unwrap().take() {
                f();
            }
        }
    }
}

/// Run `f` on the browser UI thread (where CEF requires window, view and pref calls).
pub fn on_ui(f: impl FnOnce() + Send + 'static) {
    let mut task = FnTask::new(Arc::new(Mutex::new(Some(Box::new(f)))));
    post_task(ThreadId::UI, Some(&mut task));
}

/// For disk work and downloads that must not hold up the UI.
pub fn on_file_thread(f: impl FnOnce() + Send + 'static) {
    let mut task = FnTask::new(Arc::new(Mutex::new(Some(Box::new(f)))));
    post_task(ThreadId::FILE_BACKGROUND, Some(&mut task));
}

pub fn on_ui_delayed(ms: i64, f: impl FnOnce() + Send + 'static) {
    let mut task = FnTask::new(Arc::new(Mutex::new(Some(Box::new(f)))));
    post_delayed_task(ThreadId::UI, Some(&mut task), ms);
}

/// Run `f` on the UI thread and wait for its result (used by the xenon:// API worker threads).
pub fn on_ui_sync<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> Option<R> {
    let (tx, rx) = std::sync::mpsc::channel();
    on_ui(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(std::time::Duration::from_secs(10)).ok()
}

thread_local! {
    static CLIENT: RefCell<Option<Client>> = const { RefCell::new(None) };
    static DOWNLOAD_STARTED: RefCell<HashMap<u32, u64>> = RefCell::new(HashMap::new());
}

/// One shared client for every browser (UI pages, tabs, popups).
pub fn client() -> Client {
    CLIENT.with(|c| c.borrow_mut().get_or_insert_with(new_client).clone())
}

// ---------------------------------------------------------------- Preferences

pub fn set_pref(ctx: &impl ImplPreferenceManager, name: &str, value: serde_json::Value) {
    let Some(mut v) = parse_json(Some(&cs(&value.to_string())), JsonParserOptions::default()) else { return };
    let mut err = cs(""); // must be non-null: CEF rejects a null out-param
    if ctx.set_preference(Some(&cs(name)), Some(&mut v), Some(&mut err)) == 0 {
        debug!("pref {name}: {err}");
    }
}

fn parse_color(hex: &str) -> u32 {
    u32::from_str_radix(hex.trim_start_matches('#'), 16).map(|rgb| 0xFF00_0000 | rgb).unwrap_or(0)
}

/// The next download is a "Save page as…", which asks for the place.
pub static ASK_WHERE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Who looks up the addresses of websites. Encrypted, the network you are in cannot read or change them; it also cannot
/// answer for names that only exist inside it, so `plain` goes back to the computer's own way until Xenon restarts.
pub fn apply_dns(plain: bool) {
    let Some(p) = preference_manager_get_global() else { return };
    let url = match settings::get().dns.as_str() {
        _ if plain => "",
        "system" => "",
        "mullvad" => "https://dns.mullvad.net/dns-query",
        "cloudflare" => "https://cloudflare-dns.com/dns-query",
        _ => "https://dns.quad9.net/dns-query",
    };
    set_pref(&p, "dns_over_https.templates", url.into());
    set_pref(&p, "dns_over_https.mode", if url.is_empty() { "automatic" } else { "secure" }.into());
}

/// Maximum privacy: websites see UTC and the usual display preferences instead of this computer's. Xenon's own pages
/// (the clock on the start page) keep the real ones.
fn hide_system(browser: &Browser, web: bool) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static USED: AtomicBool = AtomicBool::new(false);
    let on = web && settings::get().max_privacy;
    if !on && !USED.load(Ordering::Relaxed) {
        return;
    }
    USED.store(true, Ordering::Relaxed);
    let Some(h) = browser.host() else { return };
    let send = |method: &str, params: serde_json::Value| {
        let mut d = parse_json(Some(&cs(&params.to_string())), JsonParserOptions::default()).and_then(|v| v.dictionary());
        h.execute_dev_tools_method(0, Some(&cs(method)), d.as_mut());
    };
    let usual = ["prefers-reduced-motion", "prefers-contrast", "prefers-reduced-transparency"].map(|n| serde_json::json!({"name": n, "value": if on { "no-preference" } else { "" }}));
    send("Emulation.setTimezoneOverride", serde_json::json!({"timezoneId": if on { "UTC" } else { "" }}));
    send("Emulation.setEmulatedMedia", serde_json::json!({"features": usual}));
}

/// Settings that Chromium itself enforces for web content.
pub fn apply_prefs(ctx: &RequestContext) {
    use serde_json::json;
    let s = settings::get();
    set_pref(ctx, "profile.cookie_controls_mode", json!(if s.block_third_party_cookies { 1 } else { 0 }));
    set_pref(ctx, "webrtc.ip_handling_policy", json!(if s.webrtc_protect { "default_public_interface_only" } else { "default" }));
    set_pref(ctx, "enable_do_not_track", json!(s.do_not_track));
    // No DNS prefetching or preconnecting to sites you have not opened.
    set_pref(ctx, "net.network_prediction_options", json!(2));
    set_pref(ctx, "translate.enabled", json!(false)); // Google Translate: fetches its model from Google
    set_pref(ctx, "safebrowsing.enabled", json!(false)); // needs Google API keys; Shields' lists are used instead
    // Chromium's internal default engine only drives its background features; Xenon's address bar
    // searches with Google itself. With Google here Chromium starts an "AI Mode" eligibility request
    // (www.google.com/async/folae) at startup, so this stays a quiet engine that triggers nothing.
    let url = "https://duckduckgo.com/?q={searchTerms}".to_string();
    let (keyword, name) = ("ddg.xenon", "DuckDuckGo");
    set_pref(
        ctx,
        "default_search_provider_data.template_url_data",
        json!({"short_name": name, "keyword": keyword, "url": url, "suggestions_url": "", "favicon_url": "",
               "safe_for_autoreplace": false, "id": "0", "prepopulate_id": 0, "input_encodings": ["UTF-8"],
               "synced_guid": "xenon-default-search"}),
    );
    let mode = match s.theme.as_str() {
        "light" => ColorVariant::LIGHT,
        "dark" => ColorVariant::DARK,
        _ => ColorVariant::SYSTEM,
    };
    ctx.set_chrome_color_scheme(mode, parse_color(&s.accent));
    vault::set_timeout_minutes(s.vault_lock_minutes);
}

pub fn toggle_shields(browser: &Browser) {
    let Some(frame) = browser.main_frame() else { return };
    let Some(host) = settings::host_of(&us(&frame.url())) else { return };
    settings::update(|s| {
        if s.is_allowlisted(&host) {
            s.allowlist.retain(|a| !(host == *a || host.ends_with(&format!(".{a}"))));
        } else {
            s.allowlist.push(host.clone());
        }
    });
    browser.reload();
}

/// New Tor identity: close all Tor windows (their in-memory data and circuits go with them), then open a fresh one.
pub fn tor_new_identity() {
    for id in shell::window_ids() {
        if shell::window_kind(id) == Some(Kind::Tor) {
            shell::run_action(id, "close_window");
        }
    }
    on_ui_delayed(1200, || {
        let _ = tor::restart();
        shell::new_window(Kind::Tor, vec![], 0);
    });
}

// ---------------------------------------------------------------- App

wrap_app! {
    pub struct XenonApp {
        initial_url: Option<String>,
    }

    impl App {
        fn on_before_command_line_processing(&self, process_type: Option<&CefString>, command_line: Option<&mut CommandLine>) {
            let is_browser = process_type.is_none_or(|p| p.to_string().is_empty());
            let Some(cl) = command_line else { return };
            if is_browser {
                if !settings::get().hardware_acceleration {
                    cl.append_switch(Some(&cs("disable-gpu")));
                }
                cl.append_switch(Some(&cs("no-first-run")));
                cl.append_switch(Some(&cs("no-default-browser-check")));
                // Privacy: no hyperlink-auditing pings, no reliability reports to Google, no network-time
                // queries, no Google search warm-up/prefetch, no optimization hints, no autofill server or
                // media-router discovery traffic. Measured with --log-net-log (docs/PRIVACY.md).
                cl.append_switch(Some(&cs("no-pings")));
                // Extensions Chromium brings along that run in the background, such as "Gemini in Chrome", which Google's sites can talk to.
                cl.append_switch(Some(&cs("disable-component-extensions-with-background-pages")));
                // The computer's own voices, for "Listen to this page" (Windows has them without asking).
                #[cfg(target_os = "linux")]
                cl.append_switch(Some(&cs("enable-speech-dispatcher")));
                cl.append_switch(Some(&cs("disable-domain-reliability")));
                // Lightweight (measured, docs/PERFORMANCE.md): no spare renderer kept warm, no navigation
                // predictor, prerender, prewarming or ad tagging, no AI/lens/caption services.
                cl.append_switch_with_value(
                    Some(&cs("disable-features")),
                    Some(&cs("Translate,TranslateRankerQuery,TranslateRankerEnforcement,HttpDiskCachePrewarming,NetworkTimeServiceQuerying,PreconnectToSearch,SearchPrefetchServicePrefetching,OptimizationHints,AutofillServerCommunication,MediaRouter,\
                              SpareRendererForSitePerProcess,NavigationPredictor,Prerender2,Prewarm,AdTagging,PreloadTopChromeWebUI,FencedFrames,\
                              LensOverlay,Glic,EnableCompose,LiveCaption,ChromeStructuredMetrics")),
                );
                let max = settings::get().max_privacy;
                // Maximum privacy: the same frame inside two websites gets two processes, because images, styles, scripts and
                // fonts in the memory of one are shared. Costs memory.
                let features = format!("ClearCrossSiteCrossBrowsingContextGroupWindowName{}", if max { ",DisableProcessReuse" } else { "" });
                // A tab's name does not travel along to another site (Chromium has this built in, but off).
                cl.append_switch_with_value(Some(&cs("enable-features")), Some(&cs(&features)));
                // Tabs of the same site share one renderer; different sites stay isolated from each other.
                if !max {
                    cl.append_switch(Some(&cs("process-per-site")));
                }
                if !settings::get().google_components {
                    // Component updates (Widevine, CRLSet) come from Google servers; opt-in in Settings › Privacy.
                    cl.append_switch(Some(&cs("disable-component-update")));
                    cl.append_switch(Some(&cs("disable-background-networking")));
                }
                #[cfg(target_os = "linux")]
                if std::env::var_os("XENON_NO_SANDBOX").is_some() {
                    cl.append_switch(Some(&cs("no-sandbox")));
                }
            }
        }

        fn on_register_custom_schemes(&self, registrar: Option<&mut SchemeRegistrar>) {
            if let Some(r) = registrar {
                let opts = SchemeOptions::STANDARD.get_raw() as i32
                    | SchemeOptions::SECURE.get_raw() as i32
                    | SchemeOptions::CORS_ENABLED.get_raw() as i32
                    | SchemeOptions::FETCH_ENABLED.get_raw() as i32;
                r.add_custom_scheme(Some(&cs("xenon")), opts);
            }
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(XenonBrowserProcess::new(self.initial_url.clone()))
        }

        fn render_process_handler(&self) -> Option<RenderProcessHandler> {
            Some(crate::inject::render_handler())
        }
    }
}

pub fn new_app(initial_url: Option<String>) -> App {
    XenonApp::new(initial_url)
}

wrap_browser_process_handler! {
    struct XenonBrowserProcess {
        initial_url: Option<String>,
    }

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            let Some(global) = request_context_get_global_context() else { return };
            crate::pages::register_on(&global);
            apply_prefs(&global);
            crate::https_only::apply(&global, Kind::Normal);
            apply_dns(false);
            crate::accounts::erase_removed();
            let url = self.initial_url.clone();
            // Sites a crash kept from being forgotten are cleared before any tab can open them.
            crate::forget::clean(move || open_first_window(url));
            on_ui_delayed(20_000, || crate::pages::update_filter_lists(false));
            on_ui_delayed(60_000, shell::unload_idle_tabs);
            crate::focus::watch();
            crate::themes::living();
            std::thread::spawn(crate::phone::start);
            on_ui_delayed(60_000, shell::usage::watch_limit);
            on_ui_delayed(30_000, crate::update::auto);
            on_ui_delayed(1_500, crate::ext::start_all);
            on_ui_delayed(2_000, crate::sync::start);
            schedule_stats_flush();
        }

        fn default_client(&self) -> Option<Client> {
            Some(client())
        }

        fn on_already_running_app_relaunch(&self, command_line: Option<&mut CommandLine>, _current_directory: Option<&CefString>) -> ::std::os::raw::c_int {
            // A second Xenon.exe was started (e.g. a link clicked in another app): open it here.
            let mut args = CefStringList::new();
            let mut failed = false;
            if let Some(cl) = command_line {
                failed = cl.has_switch(Some(&cs("update-failed"))) == 1;
                cl.arguments(Some(&mut args));
            }
            let mut argv = vec![String::new()];
            argv.extend(args);
            if failed {
                // The installer gave up because this Xenon was running again.
                update_failed();
                return 1;
            }
            match crate::url_from_args(&argv) {
                Some(u) => shell::open_url(&u),
                None => {
                    shell::new_window(Kind::Normal, vec![], 0);
                }
            }
            1
        }
    }
}

fn update_failed() {
    shell::update_bar(None, "The update could not be installed; nothing was changed. Close all Xenon windows and profiles, then try again.".into(), None, false);
}

/// What Xenon shows when it starts: the asked-for page, the last session or the start page.
fn open_first_window(initial_url: Option<String>) {
    let s = settings::get();
    // After an update every window and tab comes back, whatever the startup setting.
    let restore = std::env::args().any(|a| a == "--restore-session");
    // After a crash the last session is offered, unless it comes back anyway.
    let crashed = crate::restore::CRASHED.get() == Some(&true) && !restore && s.first_run_done && (s.startup != "restore" || initial_url.is_some());
    let lost = crashed.then(shell::load_session).filter(|s| s.iter().any(|w| w.worth_offering()));
    match (&initial_url, s.first_run_done) {
        (None, _) if restore && shell::restore_session() => {}
        (Some(u), _) => shell::workspaces::start(vec![u.clone()]),
        (None, false) => {
            shell::new_window(Kind::Normal, vec!["xenon://welcome".into()], 0);
        }
        (None, true) => match s.startup.as_str() {
            "restore" => {
                if !shell::restore_session() {
                    shell::new_window(Kind::Normal, vec![], 0);
                }
            }
            "urls" if !s.startup_urls.is_empty() => shell::workspaces::start(s.startup_urls.clone()),
            "blank" => shell::workspaces::start(vec!["about:blank".into()]),
            _ => shell::workspaces::start(vec![]),
        },
    }
    if std::env::args().any(|a| a == "--update-failed") {
        update_failed();
    }
    if let Some(sess) = lost {
        shell::offer_session(sess);
    }
}

fn schedule_stats_flush() {
    on_ui_delayed(60_000, || {
        shields::persist_totals();
        settings::flush();
        schedule_stats_flush();
    });
}

// ---------------------------------------------------------------- Client

fn new_client() -> Client {
    XenonClient::new(
        XenonRequestHandler::new(XenonResourceHandler::new()),
        XenonKeyboardHandler::new(),
        XenonContextMenu::new(),
        XenonLoadHandler::new(),
        XenonLifeSpan::new(),
        XenonDisplay::new(),
        XenonDownloads::new(),
        XenonPermissions::new(),
        XenonFind::new(),
        XenonDrag::new(),
        XenonFocus::new(),
    )
}

wrap_focus_handler! {
    struct XenonFocus;

    impl FocusHandler {
        // A new overlay grabs focus while still loading: the suggestions would take it from the address
        // bar, and a menu or the command bar would be focused but get no keys. Those two get the keyboard
        // when their page is ready instead (push_menu, cmdbar::push).
        fn on_set_focus(&self, browser: Option<&mut Browser>, source: FocusSource) -> ::std::os::raw::c_int {
            let overlay = browser.is_some_and(|b| match shell::find_browser(b.identifier()) {
                Some((_, shell::Role::Popup | shell::Role::Menu | shell::Role::Command | shell::Role::PeekBack)) => true,
                // A preview still opening gets the keyboard when it is shown.
                Some((w, shell::Role::Peek(_))) => !crate::peek::on_screen(w),
                // Nor may a site loading in the side panel take it from the tab.
                Some((w, shell::Role::Panel(_))) => !shell::sidepanel::focused(w),
                _ => false,
            });
            (overlay && source == FocusSource::NAVIGATION) as i32
        }

        // Focus moving anywhere else (a page, the toolbar) closes an open Xenon menu.
        fn on_got_focus(&self, browser: Option<&mut Browser>) {
            if let Some(b) = browser {
                shell::on_browser_focus(b);
            }
        }
    }
}

wrap_client! {
    struct XenonClient {
        request: RequestHandler,
        keyboard: KeyboardHandler,
        menu: ContextMenuHandler,
        load: LoadHandler,
        life: LifeSpanHandler,
        display: DisplayHandler,
        downloads: DownloadHandler,
        permissions: PermissionHandler,
        find: FindHandler,
        drag: DragHandler,
        focus: FocusHandler,
    }

    impl Client {
        fn request_handler(&self) -> Option<RequestHandler> { Some(self.request.clone()) }
        fn keyboard_handler(&self) -> Option<KeyboardHandler> { Some(self.keyboard.clone()) }
        fn context_menu_handler(&self) -> Option<ContextMenuHandler> { Some(self.menu.clone()) }
        fn jsdialog_handler(&self) -> Option<JsdialogHandler> { Some(XenonDialogs::new()) }
        fn load_handler(&self) -> Option<LoadHandler> { Some(self.load.clone()) }
        fn life_span_handler(&self) -> Option<LifeSpanHandler> { Some(self.life.clone()) }
        fn display_handler(&self) -> Option<DisplayHandler> { Some(self.display.clone()) }
        fn download_handler(&self) -> Option<DownloadHandler> { Some(self.downloads.clone()) }
        fn permission_handler(&self) -> Option<PermissionHandler> { Some(self.permissions.clone()) }
        fn find_handler(&self) -> Option<FindHandler> { Some(self.find.clone()) }
        fn drag_handler(&self) -> Option<DragHandler> { Some(self.drag.clone()) }
        fn focus_handler(&self) -> Option<FocusHandler> { Some(self.focus.clone()) }

        fn on_process_message_received(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, _source_process: ProcessId, message: Option<&mut ProcessMessage>) -> ::std::os::raw::c_int {
            let (Some(b), Some(m)) = (browser, message) else { return 0 };
            (crate::inject::from_renderer(b, m) || crate::ext::from_renderer(b, frame, m)) as i32
        }
    }
}

fn is_ui_browser(b: &Browser) -> bool {
    matches!(shell::find_browser(b.identifier()), Some((_, shell::Role::Ui | shell::Role::Popup | shell::Role::Menu | shell::Role::Command | shell::Role::PeekBack | shell::Role::SideBar)))
}

wrap_request_handler! {
    struct XenonRequestHandler {
        resources: ResourceRequestHandler,
    }

    impl RequestHandler {
        fn on_before_browse(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, request: Option<&mut Request>, _user_gesture: ::std::os::raw::c_int, _is_redirect: ::std::os::raw::c_int) -> ::std::os::raw::c_int {
            let (Some(browser), Some(frame), Some(request)) = (browser, frame, request) else { return 0 };
            let target = us(&request.url());
            if frame.is_main() == 1 {
                crate::inject::refresh_if_stale(browser);
                hide_system(browser, !target.starts_with("xenon://"));
            }
            let current = us(&frame.url());
            // The browser UI pages never navigate away.
            if is_ui_browser(browser) && !target.starts_with("xenon://ui") {
                return 1;
            }
            if frame.is_main() == 1 {
                crate::https_only::navigating(browser, &target);
            }
            // Websites may not link into xenon:// pages (typed addresses and Xenon's own pages may).
            let link = (request.transition_type().get_raw() as u32 & 0xFF) == 0;
            if target.starts_with("xenon://") && link && (current.starts_with("http") || current.starts_with("file")) {
                return 1;
            }
            if target.starts_with("xenon://ui") && matches!(shell::find_browser(browser.identifier()), Some((_, shell::Role::Tab(_) | shell::Role::Peek(_) | shell::Role::Panel(_)))) {
                return 1;
            }
            if frame.is_main() == 1 && crate::focus::blocks(browser, &target) {
                return 1;
            }
            // Outside Tor windows an .onion address can never load: offer a Tor window instead.
            if frame.is_main() == 1 && target.starts_with("http") && settings::host_of(&target).is_some_and(|h| h.ends_with(".onion")) && shell::kind_of_browser(browser) != shell::Kind::Tor {
                if let Some((w, t)) = shell::tab_of(browser) {
                    on_ui(move || shell::offer_tor(w, t, &target));
                    return 1;
                }
            }
            0
        }

        fn resource_request_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
            _is_navigation: ::std::os::raw::c_int,
            _is_download: ::std::os::raw::c_int,
            _request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut ::std::os::raw::c_int>,
        ) -> Option<ResourceRequestHandler> {
            // No per-request hook at all while Shields are off: zero filtering overhead.
            let s = settings::get();
            (s.shields || s.strip_tracking_params).then(|| self.resources.clone())
        }

        fn on_render_process_terminated(&self, browser: Option<&mut Browser>, status: TerminationStatus, error_code: ::std::os::raw::c_int, _error_string: Option<&CefString>) {
            let Some(b) = browser else { return };
            // The browser UI itself just reloads; a crashed tab shows Xenon's crash page instead of Chromium's.
            if is_ui_browser(b) {
                b.reload();
                return;
            }
            let Some(f) = b.main_frame() else { return };
            let url = us(&f.url());
            if url.starts_with("xenon://crashed") {
                return;
            }
            shell::page_crashed(b);
            let why = if status == TerminationStatus::PROCESS_OOM { "oom" } else { "crash" };
            f.load_url(Some(&cs(&format!("xenon://crashed/?why={why}&code={error_code}&url={}", crate::pages::url_encode(&url)))));
        }

        fn on_render_view_ready(&self, browser: Option<&mut Browser>) {
            // A new renderer for this page gets the creation-time config from CEF, which may be stale.
            if let Some(b) = browser {
                crate::inject::refresh(b);
            }
        }

        fn on_open_urlfrom_tab(&self, browser: Option<&mut Browser>, _frame: Option<&mut Frame>, target_url: Option<&CefString>, target_disposition: WindowOpenDisposition, _user_gesture: ::std::os::raw::c_int) -> ::std::os::raw::c_int {
            // Ctrl/middle-click: open the link in a background tab and stay where you are.
            let (Some(b), Some(u)) = (browser, target_url) else { return 0 };
            shell::open_from_tab(b, &u.to_string(), target_disposition) as i32
        }
    }
}

/// Requests that pass through Xenon get their cookies from CEF, which does not know about blocked third-party cookies.
fn cookies_allowed(browser: Option<&mut Browser>, request: Option<&mut Request>) -> i32 {
    let Some(r) = request else { return 0 };
    if r.resource_type().get_raw() as u32 == 0 {
        return 1;
    }
    let first = us(&r.first_party_for_cookies());
    let own = |u: &str| u.starts_with("xenon://");
    let same = crate::forget::site_of(&first).is_some_and(|s| crate::forget::site_of(&us(&r.url())) == Some(s));
    // Empty: a frame of another site. Xenon's own pages and extensions are nobody's third party.
    (same || own(&first) || first.is_empty() && browser.and_then(|b| b.main_frame()).is_some_and(|f| own(&us(&f.url())))) as i32
}

wrap_cookie_access_filter! {
    struct FirstPartyCookies;

    impl CookieAccessFilter {
        fn can_send_cookie(&self, browser: Option<&mut Browser>, _frame: Option<&mut Frame>, request: Option<&mut Request>, _cookie: Option<&Cookie>) -> ::std::os::raw::c_int {
            cookies_allowed(browser, request)
        }

        fn can_save_cookie(&self, browser: Option<&mut Browser>, _frame: Option<&mut Frame>, request: Option<&mut Request>, _response: Option<&mut Response>, _cookie: Option<&Cookie>) -> ::std::os::raw::c_int {
            cookies_allowed(browser, request)
        }
    }
}

wrap_resource_request_handler! {
    struct XenonResourceHandler;

    impl ResourceRequestHandler {
        fn cookie_access_filter(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _request: Option<&mut Request>) -> Option<CookieAccessFilter> {
            settings::get().block_third_party_cookies.then(|| FirstPartyCookies::new())
        }

        fn on_before_resource_load(&self, browser: Option<&mut Browser>, _frame: Option<&mut Frame>, request: Option<&mut Request>, _callback: Option<&mut Callback>) -> ReturnValue {
            let (Some(browser), Some(request)) = (browser, request) else { return ReturnValue::CONTINUE };
            let url = us(&request.url());
            let rtype = request.resource_type().get_raw() as u32;
            if settings::get().global_privacy_control {
                request.set_header_by_name(Some(&cs("Sec-GPC")), Some(&cs("1")), 1);
            }
            // The computer's model and system version are only sent when a site asks for them; it gets the usual answer.
            for (name, value) in [("Sec-CH-UA-Arch", "\"x86\""), ("Sec-CH-UA-Bitness", "\"64\""), ("Sec-CH-UA-Platform-Version", "\"15.0.0\""), ("Sec-CH-UA-Model", "\"\""), ("Sec-CH-Device-Memory", "8"), ("Device-Memory", "8")] {
                if settings::get().fingerprint_noise && !us(&request.header_by_name(Some(&cs(name)))).is_empty() {
                    request.set_header_by_name(Some(&cs(name)), Some(&cs(value)), 1);
                }
            }
            // Maximum privacy: a site does not learn which other site had the link to it.
            if matches!(rtype, 0 | 1) && settings::get().max_privacy {
                let from = us(&request.referrer_url());
                if !from.is_empty() && crate::forget::site_of(&from) != crate::forget::site_of(&url) {
                    request.set_referrer(None, ReferrerPolicy::NO_REFERRER);
                }
            }
            // Navigations (main frame / sub frame): drop click-tracking parameters before the request leaves.
            if matches!(rtype, 0 | 1) && settings::get().strip_tracking_params {
                if let Some(clean) = shields::strip_tracking(&url) {
                    request.set_url(Some(&cs(&clean)));
                    return ReturnValue::CONTINUE;
                }
            }
            if !settings::get().shields {
                return ReturnValue::CONTINUE;
            }
            let site = if rtype == 0 { url.clone() } else { browser.main_frame().map(|f| us(&f.url())).unwrap_or_default() };
            match shields::check(&url, &site, rtype, browser.identifier()) {
                Some(_) => ReturnValue::CANCEL,
                None => ReturnValue::CONTINUE,
            }
        }
    }
}

#[cfg(windows)]
type OsEvent = cef::sys::MSG;
#[cfg(not(windows))]
type OsEvent = cef::sys::XEvent;

wrap_keyboard_handler! {
    struct XenonKeyboardHandler;

    impl KeyboardHandler {
        fn on_pre_key_event(&self, browser: Option<&mut Browser>, event: Option<&KeyEvent>, _os_event: Option<&mut OsEvent>, _is_keyboard_shortcut: Option<&mut ::std::os::raw::c_int>) -> ::std::os::raw::c_int {
            let (Some(browser), Some(event)) = (browser, event) else { return 0 };
            if event.type_ != KeyEventType::RAWKEYDOWN {
                return 0;
            }
            // Escape closes an open Xenon menu or the command bar, else leaves full screen, wherever keyboard focus is.
            if event.windows_key_code == 0x1B {
                if let Some((win, role)) = shell::find_browser(browser.identifier()) {
                    if shell::menu_open(win) {
                        on_ui(move || {
                            shell::hide_menu(win);
                            shell::focus_page(win);
                        });
                        return 1;
                    }
                    if crate::cmdbar::is_open(win) {
                        on_ui(move || crate::cmdbar::close(win, true));
                        return 1;
                    }
                    if shell::ext_popup_open(win) {
                        on_ui(move || shell::close_ext_popup(win));
                        return 1;
                    }
                    if shell::escape_fullscreen(win) {
                        return 1;
                    }
                    if matches!(role, shell::Role::Tab(_) | shell::Role::Peek(_) | shell::Role::Panel(_)) && (crate::restyle::escape(browser) || crate::reader::close(browser)) {
                        return 1;
                    }
                    // Not from the toolbar: there Escape leaves the address or find box.
                    if !matches!(role, shell::Role::Ui | shell::Role::Panel(_) | shell::Role::SideBar) && crate::peek::is_open(win) {
                        on_ui(move || {
                            crate::peek::close(win);
                        });
                        return 1;
                    }
                }
            }
            let Some(acc) = shortcuts::accelerator(event.modifiers, event.windows_key_code) else { return 0 };
            let map = shortcuts::effective(&settings::get().shortcuts);
            let Some(action) = map.get(&acc) else { return 0 };
            let Some((win, role)) = shell::find_browser(browser.identifier()) else { return 0 };
            let action = action.clone();
            // Run after the key event returns (actions may close this browser).
            on_ui(move || {
                if matches!(role, shell::Role::Panel(_) | shell::Role::SideBar) {
                    shell::sidepanel::run_action(win, &action);
                } else {
                    shell::run_action(win, &action);
                }
            });
            1
        }
    }
}

const M_NEW_TAB: i32 = 26501;
const M_NEW_WINDOW: i32 = 26502;
const M_INCOGNITO: i32 = 26503;
const M_ALIAS: i32 = 26531;
const M_TOR: i32 = 26504;
const M_COPY_LINK: i32 = 26505;
const M_PEEK: i32 = 26506;
const M_PANEL: i32 = 26507;
const M_PHONE: i32 = 26508;
const M_MARK: i32 = 26509;
const M_IMAGE_TAB: i32 = 26510;
const M_IMAGE_SAVE: i32 = 26511;
const M_IMAGE_COPY: i32 = 26512;
const M_VIDEO: i32 = 26515;
const M_TRANSLATE: i32 = 26516;
const M_SEARCH: i32 = 26520;
const M_GENERATE: i32 = 26530;
const M_SHIELDS: i32 = 26540;
const M_INSPECT: i32 = 26550;

struct SendFrame(Frame);
// SAFETY: CEF frames are reference counted; this one is only used on the UI thread again.
unsafe impl Send for SendFrame {}

wrap_context_menu_handler! {
    struct XenonContextMenu;

    impl ContextMenuHandler {
        fn on_before_context_menu(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, params: Option<&mut ContextMenuParams>, model: Option<&mut MenuModel>) {
            let (Some(browser), Some(params), Some(model)) = (browser, params, model) else { return };
            if is_ui_browser(browser) {
                // The address bar keeps cut/copy/paste; everything else in the UI is Xenon's own.
                if params.is_editable() == 0 {
                    model.clear();
                }
                return;
            }
            let link = us(&params.link_url());
            let src = us(&params.source_url());
            let sel = us(&params.selection_text());
            let mut at = 0usize;
            let mut add = |id: i32, label: &str| {
                model.insert_item_at(at, id, Some(&cs(label)));
                at += 1;
            };
            if !link.is_empty() {
                add(M_NEW_TAB, "Open link in new tab");
                if crate::peek::can_peek(&link) {
                    add(M_PEEK, "Peek at link");
                }
                if shell::kind_of_browser(browser) == Kind::Normal && shell::sidepanel::can_open(&link) && shell::tab_of(browser).is_none_or(|(w, t)| shell::account_of(w, t) == 0) {
                    add(M_PANEL, "Open link in side panel");
                }
                add(M_NEW_WINDOW, "Open link in new window");
                add(M_INCOGNITO, "Open link in private window");
                if tor::available() {
                    add(M_TOR, "Open link in Tor window");
                }
                add(M_COPY_LINK, "Copy link address");
                if link.starts_with("http") {
                    add(M_PHONE, "Send link to phone");
                }
            }
            if params.media_type() == ContextMenuMediaType::IMAGE && !src.is_empty() {
                add(M_IMAGE_TAB, "Open image in new tab");
                add(M_IMAGE_SAVE, "Save image as…");
                add(M_IMAGE_COPY, "Copy image address");
            }
            if params.media_type() == ContextMenuMediaType::VIDEO && frame.is_some_and(|f| f.is_main() == 1) {
                add(M_VIDEO, "Pop out video");
            }
            if !sel.trim().is_empty() && link.is_empty() {
                let short: String = sel.trim().chars().take(24).collect();
                let engine = settings::search_name(shell::kind_of_browser(browser) == shell::Kind::Tor);
                add(M_SEARCH, &format!("Search {engine} for “{short}”"));
                if shell::kind_of_browser(browser) == Kind::Normal && params.is_editable() == 0 && us(&params.page_url()).starts_with("http") {
                    add(M_MARK, "Highlight");
                }
            }
            if params.is_editable() == 1 {
                add(M_GENERATE, "Generate strong password");
                add(M_ALIAS, "New email alias");
            }
            if let Some(label) = crate::shell::translate_label(browser) {
                add(M_TRANSLATE, label);
            }
            if at > 0 {
                model.insert_separator_at(at);
            }
            let page = us(&params.page_url());
            model.add_separator();
            if page.starts_with("http") && settings::get().shields {
                if let Some(host) = settings::host_of(&page) {
                    let on = !settings::get().is_allowlisted(&host);
                    model.add_check_item(M_SHIELDS, Some(&cs(&format!("Shields for {host}"))));
                    model.set_checked(M_SHIELDS, on as i32);
                }
            }
            model.add_item(M_INSPECT, Some(&cs("Inspect")));
        }

        fn run_context_menu(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _params: Option<&mut ContextMenuParams>, _model: Option<&mut MenuModel>, callback: Option<&mut RunContextMenuCallback>) -> ::std::os::raw::c_int {
            let drop = crate::gestures::drop_menu();
            if let (true, Some(c)) = (drop, callback) {
                c.cancel();
            }
            drop as i32
        }

        fn on_context_menu_command(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, params: Option<&mut ContextMenuParams>, command_id: ::std::os::raw::c_int, _event_flags: EventFlags) -> ::std::os::raw::c_int {
            let (Some(browser), Some(params)) = (browser, params) else { return 0 };
            let link = us(&params.link_url());
            let src = us(&params.source_url());
            match command_id {
                M_NEW_TAB => shell::open_in_new_tab_of(browser, &link, false),
                M_PANEL => {
                    if let Some((w, _)) = shell::find_browser(browser.identifier()) {
                        shell::sidepanel::open(w, &link, "");
                    }
                }
                M_PEEK => {
                    if let Some((w, _)) = shell::tab_of(browser) {
                        crate::peek::open(w, &link);
                    }
                }
                M_NEW_WINDOW => {
                    let acct = shell::tab_of(browser).map_or(0, |(w, t)| shell::account_of(w, t));
                    shell::new_window_with(shell::kind_of_browser(browser), vec![(link, acct)], 0);
                }
                M_INCOGNITO => {
                    shell::new_window(Kind::Incognito, vec![link], 0);
                }
                M_TOR => {
                    shell::new_window(Kind::Tor, vec![link], 0);
                }
                M_COPY_LINK => crate::winintegration::set_clipboard(&link),
                M_MARK => {
                    if let Some((w, _)) = shell::tab_of(browser) {
                        crate::marks::add(w, browser);
                    }
                }
                M_PHONE => {
                    if let Some((w, _)) = shell::tab_of(browser) {
                        shell::phone_code(w, &link);
                    }
                }
                M_IMAGE_TAB => shell::open_in_new_tab_of(browser, &src, true),
                M_IMAGE_SAVE => {
                    if let Some(h) = browser.host() {
                        h.start_download(Some(&cs(&src)));
                    }
                }
                M_IMAGE_COPY => crate::winintegration::set_clipboard(&src),
                M_VIDEO => shell::popout_video(browser),
                M_TRANSLATE => crate::translate::toggle(browser),
                M_SEARCH => {
                    let q = us(&params.selection_text());
                    let url = settings::search_url(shell::kind_of_browser(browser) == shell::Kind::Tor).replace("%s", &crate::pages::url_encode(q.trim()));
                    shell::open_in_new_tab_of(browser, &url, true);
                }
                M_GENERATE => {
                    let pw = vault::generate(20, true, true, true);
                    crate::winintegration::set_clipboard(&pw);
                    if let Some(f) = frame {
                        let js = format!("(function(v){{var e=document.activeElement;if(!e)return;var s=Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set;s.call(e,v);e.dispatchEvent(new Event('input',{{bubbles:true}}));e.dispatchEvent(new Event('change',{{bubbles:true}}));}})({})", serde_json::Value::from(pw));
                        f.execute_java_script(Some(&cs(&js)), None, 0);
                    }
                }
                M_ALIAS => {
                    let Some(f) = frame.map(|f| SendFrame(f.clone())) else { return 1 };
                    let (win_id, site) = (shell::window_of(browser), settings::host_of(&us(&f.0.url())).unwrap_or_default());
                    std::thread::spawn(move || {
                        let r = crate::alias::new(&site);
                        on_ui(move || {
                            let f = f;
                            match r {
                                Ok(a) => f.0.execute_java_script(Some(&cs(&format!("document.execCommand('insertText',false,{})", serde_json::Value::from(a)))), None, 0),
                                Err(e) => shell::set_toast(win_id, serde_json::json!({"text": if e.contains("locked") { "Unlock the password vault first".into() } else { e }, "ok": false})),
                            }
                        });
                    });
                }
                M_SHIELDS => toggle_shields(browser),
                M_INSPECT => {
                    if let Some(h) = browser.host() {
                        let p = Point { x: params.xcoord(), y: params.ycoord() };
                        h.show_dev_tools(Some(&WindowInfo::default()), None, Some(&BrowserSettings::default()), Some(&p));
                    }
                }
                _ => return 0,
            }
            1
        }
    }
}

const COSMETIC_JS: &str = r#"(function(css, script, generic){
  try {
    var id = 'xenon-shields-css', el = document.getElementById(id);
    if (css) { if (!el) { el = document.createElement('style'); el.id = id; (document.head || document.documentElement).appendChild(el); } el.textContent = css; }
    // Scriptlets are inlined by inject_cosmetics (new Function would be blocked by strict page CSPs).
    if (generic && !window.__xenonGeneric) {
      window.__xenonGeneric = 1;
      var seen = new Set(), added = [document], timer = 0;
      var scan = function(){
        var c = [], i = [], roots = added;
        added = []; timer = 0;
        var look = function(n){
          if (n.id && !seen.has('#'+n.id)) { seen.add('#'+n.id); i.push(n.id); }
          if (typeof n.className === 'string') n.className.split(/\s+/).forEach(function(k){ if (k && !seen.has('.'+k)) { seen.add('.'+k); c.push(k); } });
        };
        roots.forEach(function(r){ look(r); r.querySelectorAll('[class],[id]').forEach(look); });
        if (c.length || i.length) console.debug('__xenon_cg__' + JSON.stringify({c: c.slice(0, 4000), i: i.slice(0, 4000)}));
      };
      scan();
      // Cookie pop-ups and ads often arrive after the page: look at what gets added, in batches.
      new MutationObserver(function(ms){
        ms.forEach(function(m){ m.addedNodes.forEach(function(n){ if (n.nodeType === 1) added.push(n); }); });
        if (added.length && !timer) timer = setTimeout(scan, 100);
      }).observe(document, {childList: true, subtree: true});
    }
  } catch (e) {}
})"#;

/// Password capture: reports a submitted username/password to the browser process.
const PW_CAPTURE_JS: &str = r#"(function(){
  if (window.__xenonPw) return; window.__xenonPw = 1;
  function grab(root){
    try {
      root = root || document;
      var p = root.querySelector('input[type=password]');
      if (!p || !p.value) return;
      var inputs = [].slice.call((p.form || root).querySelectorAll('input')), i = inputs.indexOf(p), u = '';
      for (var j = i - 1; j >= 0; j--) { var t = (inputs[j].type || 'text').toLowerCase(); if ((t === 'text' || t === 'email' || t === 'tel') && inputs[j].value) { u = inputs[j].value; break; } }
      console.debug('__xenon_pw__' + JSON.stringify({u: u, p: p.value}));
    } catch (e) {}
  }
  document.addEventListener('submit', function(e){ grab(e.target); }, true);
  document.addEventListener('click', function(e){ var b = e.target.closest && e.target.closest('button,input[type=submit]'); if (b) grab(b.form || b.closest('form') || document); }, true);
  document.addEventListener('keydown', function(e){ if (e.key === 'Enter' && e.target && e.target.type === 'password') grab(e.target.form || document); }, true);
})();"#;

/// The field sites ask the two-step code in.
const CODE_FILL_JS: &str = "(c=>{const e=document.querySelector('input[autocomplete=one-time-code]');if(e&&!e.value){Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(e,c);for(const t of ['input','change'])e.dispatchEvent(new Event(t,{bubbles:true}))}})";
const PW_FILL_JS: &str = r#"(function(user, pass){
  var p = document.querySelector('input[type=password]');
  if (!p || p.value) return;
  var set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
  function fill(el, v){ set.call(el, v); el.dispatchEvent(new Event('input', {bubbles: true})); el.dispatchEvent(new Event('change', {bubbles: true})); }
  var inputs = [].slice.call((p.form || document).querySelectorAll('input')), i = inputs.indexOf(p);
  for (var j = i - 1; j >= 0; j--) { var t = (inputs[j].type || 'text').toLowerCase(); if (t === 'text' || t === 'email' || t === 'tel') { if (!inputs[j].value) fill(inputs[j], user); break; } }
  fill(p, pass);
})"#;

fn inject_cosmetics(frame: &Frame, url: &str) {
    if let Some((css, script, _, generic)) = shields::cosmetic(url) {
        // Scriptlets run first and once per document, inlined so the page's CSP cannot block them.
        let scriptlets = if script.is_empty() { String::new() } else { format!("if(!window.__xenonScriptlets){{window.__xenonScriptlets=1;try{{\n{script}\n}}catch(e){{}}}}\n") };
        let js = format!("{scriptlets}{COSMETIC_JS}({},'',{});", serde_json::Value::from(css), generic && frame.is_main() == 1);
        frame.execute_java_script(Some(&cs(&js)), Some(&cs("xenon://shields")), 0);
    }
}

// Only for "Leave this page?": without this, pages that ask before closing are closed without a question.
wrap_jsdialog_handler! {
    struct XenonDialogs;

    impl JsdialogHandler {
        fn on_before_unload_dialog(&self, browser: Option<&mut Browser>, _message_text: Option<&CefString>, _is_reload: ::std::os::raw::c_int, callback: Option<&mut JsdialogCallback>) -> ::std::os::raw::c_int {
            let (Some(b), Some(cb)) = (browser, callback) else { return 0 };
            shell::ask_leave(b, cb.clone()) as i32
        }
    }
}

wrap_load_handler! {
    struct XenonLoadHandler;

    impl LoadHandler {
        fn on_loading_state_change(&self, browser: Option<&mut Browser>, is_loading: ::std::os::raw::c_int, can_go_back: ::std::os::raw::c_int, can_go_forward: ::std::os::raw::c_int) {
            if let Some(b) = browser {
                shell::on_loading(b, is_loading == 1, can_go_back == 1, can_go_forward == 1);
            }
        }

        fn on_load_start(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, _transition_type: TransitionType) {
            let (Some(browser), Some(frame)) = (browser, frame) else { return };
            if frame.is_main() == 1 {
                shields::reset_tab(browser.identifier());
                shell::on_new_page(browser);
                shell::set_reader_state(browser, 0);
                crate::inject::refresh_if_stale(browser);
                crate::restore::page_started(browser, frame);
                crate::marks::page_ready(browser);
            }
            let url = us(&frame.url());
            if url.starts_with("http") {
                if shell::kind_of_browser(browser) == Kind::Normal {
                    crate::forget::frame_loaded(&url, &browser.main_frame().map(|f| us(&f.url())).unwrap_or_default());
                }
                inject_cosmetics(frame, &url);
            }
        }

        fn on_load_error(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, error_code: Errorcode, _error_text: Option<&CefString>, failed_url: Option<&CefString>) {
            let (Some(browser), Some(frame), Some(url)) = (browser, frame, failed_url) else { return };
            if frame.is_main() == 1 {
                // Error pages do not report an address: without this the previous site's stays in the bar.
                if error_code != Errorcode::ABORTED {
                    shell::on_address(browser, &url.to_string());
                }
                crate::offline::load_failed(browser, error_code, &url.to_string());
                crate::https_only::load_failed(browser, frame, error_code, &url.to_string());
                if error_code == Errorcode::NAME_NOT_RESOLVED {
                    shell::name_not_found(browser, &url.to_string());
                }
            }
        }

        fn on_load_end(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, _http_status_code: ::std::os::raw::c_int) {
            let (Some(browser), Some(frame)) = (browser, frame) else { return };
            let url = us(&frame.url());
            if !url.starts_with("http") {
                return;
            }
            inject_cosmetics(frame, &url);
            if frame.is_main() != 1 {
                return;
            }
            let kind = shell::kind_of_browser(browser);
            if kind == Kind::Normal {
                store::history_add(&url, "");
                settings::update_quiet(|s| s.record_visit(&url, ""));
            }
            if kind != Kind::Tor {
                frame.execute_java_script(Some(&cs(PW_CAPTURE_JS)), Some(&cs("xenon://passwords")), 0);
                if let Some(l) = vault::logins_for(&url).into_iter().next() {
                    let js = format!("{PW_FILL_JS}({},{});", serde_json::Value::from(l.username), serde_json::Value::from(l.password));
                    frame.execute_java_script(Some(&cs(&js)), Some(&cs("xenon://passwords")), 0);
                    if let Some((code, _)) = crate::otp::code(&l.totp, store::now()) {
                        frame.execute_java_script(Some(&cs(&format!("{CODE_FILL_JS}('{code}');"))), Some(&cs("xenon://passwords")), 0);
                    }
                }
            }
        }
    }
}

wrap_life_span_handler! {
    struct XenonLifeSpan;

    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: ::std::os::raw::c_int,
            _target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            _user_gesture: ::std::os::raw::c_int,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            settings: Option<&mut BrowserSettings>,
            extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            if browser.as_ref().is_some_and(|b| is_ui_browser(b)) {
                return 1;
            }
            if let Some(s) = settings {
                s.background_color = shell::view_settings(false).background_color; // no white flash
            }
            if let (Some(slot), Some(b)) = (extra_info, browser.as_ref()) {
                *slot = crate::inject::extra_info(shell::kind_of_browser(b));
            }
            // The popup becomes a tab (see PageViewDelegate); Ctrl/middle-click opens it in the background.
            shell::set_popup_target(target_disposition == WindowOpenDisposition::NEW_BACKGROUND_TAB, target_disposition == WindowOpenDisposition::NEW_WINDOW);
            0
        }

        fn do_close(&self, browser: Option<&mut Browser>) -> ::std::os::raw::c_int {
            browser.map_or(0, |b| shell::do_close(b))
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
            if let Some(b) = browser {
                shields::reset_tab(b.identifier());
                shell::on_before_close(b);
            }
        }
    }
}

wrap_display_handler! {
    struct XenonDisplay;

    impl DisplayHandler {
        fn on_address_change(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, url: Option<&CefString>) {
            if let (Some(b), Some(f), Some(u)) = (browser, frame, url) {
                if f.is_main() == 1 {
                    shell::on_address(b, &u.to_string());
                }
            }
        }

        fn on_title_change(&self, browser: Option<&mut Browser>, title: Option<&CefString>) {
            let (Some(b), Some(title)) = (browser, title) else { return };
            let title = title.to_string();
            shell::on_title(b, &title);
            if shell::kind_of_browser(b) == Kind::Normal {
                let url = b.main_frame().map(|f| us(&f.url())).unwrap_or_default();
                if let Some(host) = settings::host_of(&url) {
                    settings::update_quiet(|s| {
                        if let Some(t) = s.top_sites.iter_mut().find(|t| t.host == host) {
                            t.title = title.clone();
                        }
                    });
                }
            }
        }

        fn on_favicon_urlchange(&self, browser: Option<&mut Browser>, icon_urls: Option<&mut CefStringList>) {
            let (Some(b), Some(list)) = (browser, icon_urls) else { return };
            let urls: Vec<String> = std::mem::take(list).into_iter().collect();
            if let Some(u) = urls.into_iter().find(|u| u.starts_with("http") || u.starts_with("data:")) {
                shell::on_favicon(b, &u);
            }
        }

        fn on_loading_progress_change(&self, browser: Option<&mut Browser>, progress: f64) {
            if let Some(b) = browser {
                shell::on_progress(b, progress);
            }
        }

        fn on_fullscreen_mode_change(&self, browser: Option<&mut Browser>, fullscreen: ::std::os::raw::c_int) {
            if let Some(b) = browser {
                shell::on_fullscreen(b, fullscreen == 1);
            }
        }

        fn on_console_message(&self, browser: Option<&mut Browser>, _level: LogSeverity, message: Option<&CefString>, _source: Option<&CefString>, _line: ::std::os::raw::c_int) -> ::std::os::raw::c_int {
            let (Some(b), Some(msg)) = (browser, message) else { return 0 };
            let msg = msg.to_string();
            if let Some(json) = msg.strip_prefix("__xenon_cg__") {
                generic_cosmetics(b, json);
                return 1;
            }
            if let Some(json) = msg.strip_prefix("__xenon_pw__") {
                password_submitted(b, json);
                return 1;
            }
            0
        }
    }
}

fn generic_cosmetics(b: &Browser, json: &str) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return };
    let list = |k: &str| -> Vec<String> { v[k].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default() };
    let Some(frame) = b.main_frame() else { return };
    let url = us(&frame.url());
    let Some((_, _, exceptions, true)) = shields::cosmetic(&url) else { return };
    let css = shields::generic_selectors(&list("c"), &list("i"), &exceptions);
    if !css.is_empty() {
        let js = format!("(function(c){{var e=document.createElement('style');e.textContent=c;(document.head||document.documentElement).appendChild(e);}})({});", serde_json::Value::from(css));
        frame.execute_java_script(Some(&cs(&js)), Some(&cs("xenon://shields")), 0);
    }
}

/// A page submitted a password: offer to save it (normal windows only; never in Tor/incognito).
fn password_submitted(b: &Browser, json: &str) {
    if shell::kind_of_browser(b) != Kind::Normal {
        return;
    }
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return };
    let user = zeroize::Zeroizing::new(v["u"].as_str().unwrap_or("").to_string());
    let pass = zeroize::Zeroizing::new(v["p"].as_str().unwrap_or("").to_string());
    let url = b.main_frame().map(|f| us(&f.url())).unwrap_or_default();
    if pass.is_empty() || !url.starts_with("http") || !vault::needs_save(&url, &user, &pass) {
        return;
    }
    let Some((win, tab)) = shell::tab_of(b) else { return };
    let host = settings::host_of(&url).unwrap_or_default();
    let who = if user.is_empty() { String::new() } else { format!(" for {}", &*user) };
    let text = if vault::is_unlocked() {
        format!("Save password{who} on {host}?")
    } else if vault::exists() {
        format!("Save password{who} on {host}? Unlock your vault first.")
    } else {
        format!("Save password{who} on {host}? Set up the Xenon password vault first.")
    };
    shell::add_infobar(
        win,
        tab,
        text,
        vec![("save", "Save".into()), ("never", "Never for this site".into()), ("close", "✕".into())],
        InfobarData::Password { origin: url, user, pass },
    );
}

wrap_download_handler! {
    struct XenonDownloads;

    impl DownloadHandler {
        fn can_download(&self, _browser: Option<&mut Browser>, _url: Option<&CefString>, _request_method: Option<&CefString>) -> ::std::os::raw::c_int {
            1
        }

        fn on_before_download(&self, _browser: Option<&mut Browser>, _download_item: Option<&mut DownloadItem>, suggested_name: Option<&CefString>, callback: Option<&mut BeforeDownloadCallback>) -> ::std::os::raw::c_int {
            let Some(cb) = callback else { return 0 };
            let s = settings::get();
            let dir = if s.download_dir.is_empty() { crate::default_downloads() } else { s.download_dir.clone().into() };
            let _ = std::fs::create_dir_all(&dir);
            let name = suggested_name.map(|n| n.to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| "download".into());
            let path = unique_path(&dir, &sanitize_file_name(&name));
            // show_dialog = the operating system's "Save as" dialog (folder + file name, or cancel).
            cb.cont(Some(&cs(&path.to_string_lossy())), (s.ask_download || ASK_WHERE.swap(false, std::sync::atomic::Ordering::Relaxed)) as i32);
            1
        }

        fn on_download_updated(&self, browser: Option<&mut Browser>, download_item: Option<&mut DownloadItem>, callback: Option<&mut DownloadItemCallback>) {
            let Some(item) = download_item else { return };
            let id = item.id();
            if let Some(cb) = callback {
                shell::store_download_callback(id, cb.clone());
            }
            let started = DOWNLOAD_STARTED.with(|m| *m.borrow_mut().entry(id).or_insert_with(store::now));
            let path = us(&item.full_path());
            let state = if item.is_complete() == 1 {
                "complete"
            } else if item.is_canceled() == 1 {
                "canceled"
            } else if item.is_interrupted() == 1 {
                "interrupted"
            } else if item.is_paused() == 1 {
                "paused"
            } else {
                "in_progress"
            };
            let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| us(&item.suggested_file_name()));
            let prev = store::downloads().into_iter().find(|d| d.id == id && d.started == started).map(|d| d.state);
            store::download_update(store::Download {
                id,
                url: us(&item.url()),
                name: name.clone(),
                path: path.clone(),
                total: item.total_bytes(),
                received: item.received_bytes(),
                speed: item.current_speed(),
                state: state.into(),
                started,
            });
            if path.is_empty() && state == "in_progress" {
                return; // still waiting for the Save-as dialog
            }
            let finished = matches!(state, "complete" | "interrupted" | "canceled");
            if finished {
                shell::forget_download_callback(id);
            }
            let win = browser.and_then(|b| shell::find_browser(b.identifier()).map(|x| x.0)).or_else(shell::focused_window);
            if prev.as_deref() != Some(state) {
                if let Some(w) = win {
                    match state {
                        "complete" => shell::set_toast(w, serde_json::json!({"text": format!("{name} downloaded"), "path": path, "ok": true})),
                        "interrupted" => shell::set_toast(w, serde_json::json!({"text": format!("{name} failed"), "ok": false})),
                        _ => {}
                    }
                }
            }
            for w in shell::window_ids() {
                shell::mark_dirty(w);
            }
        }
    }
}

pub fn sanitize_file_name(name: &str) -> String {
    let n: String = name.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c }).collect();
    let n = n.trim().trim_matches('.').to_string();
    if n.is_empty() { "download".into() } else { n }
}

pub fn unique_path(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let p = dir.join(name);
    if !p.exists() {
        return p;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    (1..10_000).map(|i| dir.join(format!("{stem} ({i}){ext}"))).find(|p| !p.exists()).unwrap_or(p)
}

wrap_permission_handler! {
    struct XenonPermissions;

    impl PermissionHandler {
        fn on_request_media_access_permission(&self, browser: Option<&mut Browser>, _frame: Option<&mut Frame>, requesting_origin: Option<&CefString>, requested_permissions: u32, callback: Option<&mut MediaAccessCallback>) -> ::std::os::raw::c_int {
            let (Some(b), Some(cb)) = (browser, callback) else { return 0 };
            let origin = requesting_origin.map(|o| o.to_string()).unwrap_or_default();
            if requested_permissions == 0 {
                return 0;
            }
            if let Some(allow) = shell::remembered_permission(&origin, requested_permissions << 24) {
                if allow { cb.cont(requested_permissions) } else { cb.cancel() }
                return 1;
            }
            let Some((win, tab)) = shell::tab_of(b) else { return 0 };
            let host = settings::host_of(&origin).unwrap_or(origin.clone());
            shell::add_infobar(
                win,
                tab,
                format!("{host} wants to {}", shell::media_label(requested_permissions)),
                vec![("allow", "Allow".into()), ("block", "Block".into())],
                InfobarData::Media(cb.clone(), origin, requested_permissions),
            );
            1
        }

        fn on_show_permission_prompt(&self, browser: Option<&mut Browser>, _prompt_id: u64, requesting_origin: Option<&CefString>, requested_permissions: u32, callback: Option<&mut PermissionPromptCallback>) -> ::std::os::raw::c_int {
            let (Some(b), Some(cb)) = (browser, callback) else { return 0 };
            let origin = requesting_origin.map(|o| o.to_string()).unwrap_or_default();
            // Xenon's own pages never need a permission; never ask the user on their behalf.
            if origin.starts_with("xenon://") {
                cb.cont(PermissionRequestResult::DENY);
                return 1;
            }
            if let Some(allow) = shell::remembered_permission(&origin, requested_permissions) {
                cb.cont(if allow { PermissionRequestResult::ACCEPT } else { PermissionRequestResult::DENY });
                return 1;
            }
            let Some((win, tab)) = shell::tab_of(b) else { return 0 };
            let host = settings::host_of(&origin).unwrap_or(origin.clone());
            shell::add_infobar(
                win,
                tab,
                format!("{host} wants to {}", shell::permission_label(requested_permissions)),
                vec![("allow", "Allow".into()), ("block", "Block".into())],
                InfobarData::Permission(cb.clone(), origin, requested_permissions),
            );
            1
        }
    }
}

wrap_find_handler! {
    struct XenonFind;

    impl FindHandler {
        fn on_find_result(&self, browser: Option<&mut Browser>, _identifier: ::std::os::raw::c_int, count: ::std::os::raw::c_int, _selection_rect: Option<&Rect>, active_match_ordinal: ::std::os::raw::c_int, _final_update: ::std::os::raw::c_int) {
            if let Some(b) = browser {
                shell::on_find_result(b, count, active_match_ordinal);
            }
        }
    }
}

wrap_drag_handler! {
    struct XenonDrag;

    impl DragHandler {
        fn on_draggable_regions_changed(&self, browser: Option<&mut Browser>, _frame: Option<&mut Frame>, regions: Option<&[DraggableRegion]>) {
            // Frameless window: the UI page marks its empty bar areas as window-drag regions.
            let (Some(b), Some(regions)) = (browser, regions) else { return };
            if let Some((win, shell::Role::Ui)) = shell::find_browser(b.identifier()) {
                shell::set_drag_regions(win, regions);
            }
        }
    }
}
