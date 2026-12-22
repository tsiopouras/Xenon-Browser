//! Accounts: the same site signed in twice, side by side. Each account is a Chromium profile of its own
//! ("Chromium/Account 2"), so cookies, storage and cache never mix. Tabs carry the account's number and
//! what they open stays in it; 0 is the main account. Private windows have no accounts.

use crate::app::apply_prefs;
use crate::settings;
use crate::shell::{COLORS, Kind};
use cef::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value as J, json};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub id: u32,
    pub name: String,
    pub color: String,
}

type Then = Box<dyn FnOnce(&RequestContext)>;

/// Chromium loads a profile in the background; until then its tabs wait.
#[derive(Default)]
struct Profile {
    ctx: Option<RequestContext>,
    ready: bool,
    waiting: Vec<Then>,
}

static ROOT: OnceLock<PathBuf> = OnceLock::new();

thread_local! {
    static OPEN: RefCell<BTreeMap<u32, Profile>> = const { RefCell::new(BTreeMap::new()) };
}

pub fn init(chromium_root: PathBuf) {
    let _ = ROOT.set(chromium_root);
}

fn dir(id: u32) -> Option<PathBuf> {
    Some(ROOT.get()?.join(format!("Account {id}")))
}

pub fn dirs() -> Vec<PathBuf> {
    settings::get().accounts.iter().filter_map(|a| dir(a.id)).collect()
}

pub fn ids() -> Vec<u32> {
    settings::get().accounts.iter().map(|a| a.id).collect()
}

/// For the toolbar: name and colour, null for the main account.
pub fn label(id: u32) -> J {
    settings::get().accounts.iter().find(|a| a.id == id).map_or(J::Null, |a| json!({"name": a.name, "color": a.color}))
}

pub fn create() -> u32 {
    let mut id = 0;
    settings::update(|s| {
        // A removed account's folder may still be there, so its number is not used again.
        id = s.accounts.iter().map(|a| a.id).chain(s.accounts_removed.iter().copied()).max().unwrap_or(1) + 1;
        while dir(id).is_some_and(|d| d.exists()) {
            id += 1;
        }
        let color = COLORS.iter().skip(1).map(|c| c.0).find(|c| s.accounts.iter().all(|a| a.color != *c)).unwrap_or(COLORS[1].0);
        s.accounts.push(Account { id, name: format!("Account {id}"), color: color.into() });
    });
    id
}

pub fn rename(id: u32, name: &str) {
    let name: String = name.trim().chars().take(40).collect();
    if !name.is_empty() {
        settings::update(|s| s.accounts.iter_mut().filter(|a| a.id == id).for_each(|a| a.name = name.clone()));
        crate::shell::refresh_all();
    }
}

/// Close its tabs and sign out everywhere at once; the folder goes at the next start, when nothing uses it.
pub fn remove(id: u32) {
    if !ids().contains(&id) {
        return;
    }
    crate::shell::close_account(id);
    settings::update(|s| {
        s.accounts.retain(|a| a.id != id);
        s.accounts_removed.push(id);
    });
    OPEN.with(|o| {
        if let Some(m) = o.borrow_mut().remove(&id).and_then(|p| p.ctx).and_then(|c| c.cookie_manager(None)) {
            m.delete_cookies(None, None, None);
        }
    });
    crate::shell::refresh_all();
}

/// At start, before any account is loaded.
pub fn erase_removed() {
    if settings::get().accounts_removed.is_empty() {
        return;
    }
    settings::update(|s| s.accounts_removed.retain(|id| dir(*id).is_some_and(|d| d.exists() && std::fs::remove_dir_all(d).is_err())));
}

pub fn ready(id: u32) -> Option<RequestContext> {
    OPEN.with(|o| o.borrow().get(&id).filter(|p| p.ready).and_then(|p| p.ctx.clone()))
}

/// Run `f` with the account's context, loading its profile first if needed. Never runs for an account that does not exist.
pub fn with(id: u32, f: impl FnOnce(&RequestContext) + 'static) {
    if id == 0 {
        if let Some(c) = request_context_get_global_context() {
            f(&c);
        }
        return;
    }
    if let Some(c) = ready(id) {
        return f(&c);
    }
    if !ids().contains(&id) {
        return;
    }
    let load = OPEN.with(|o| {
        let mut o = o.borrow_mut();
        let p = o.entry(id).or_default();
        p.waiting.push(Box::new(f));
        p.waiting.len() == 1
    });
    let Some(path) = dir(id).filter(|_| load) else { return };
    let s = RequestContextSettings { cache_path: CefString::from(path.to_string_lossy().as_ref()), persist_session_cookies: 1, ..Default::default() };
    let ctx = request_context_create_context(Some(&s), Some(&mut Loaded::new(id)));
    OPEN.with(|o| {
        if let Some(p) = o.borrow_mut().get_mut(&id) {
            p.ctx = ctx;
        }
    });
}

wrap_request_context_handler! {
    struct Loaded {
        id: u32,
    }

    impl RequestContextHandler {
        fn on_request_context_initialized(&self, request_context: Option<&mut RequestContext>) {
            let Some(ctx) = request_context else { return };
            crate::pages::register_on(ctx);
            apply_prefs(ctx);
            crate::https_only::apply(ctx, Kind::Normal);
            let waiting = OPEN.with(|o| {
                o.borrow_mut().get_mut(&self.id).map(|p| {
                    p.ready = true;
                    p.ctx = Some(ctx.clone());
                    std::mem::take(&mut p.waiting)
                })
            });
            for f in waiting.into_iter().flatten() {
                f(ctx);
            }
        }
    }
}

// `clear_http_cache` crashes without a callback.
wrap_completion_callback! {
    pub struct Ignore;

    impl CompletionCallback {}
}

pub fn loaded() -> Vec<RequestContext> {
    OPEN.with(|o| o.borrow().values().filter(|p| p.ready).filter_map(|p| p.ctx.clone()).collect())
}

/// Before Chromium shuts down: it must not outlive its contexts.
pub fn close_all() {
    OPEN.with(|o| o.borrow_mut().clear());
}

/// Every cookie of the account, written out at once (Xenon is closing).
pub fn delete_cookies(ctx: &RequestContext) {
    if let Some(m) = ctx.cookie_manager(None) {
        m.delete_cookies(None, None, None);
        m.flush_store(None);
    }
}
