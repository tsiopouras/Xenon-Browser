//! "Forget this site when I close it": once the last tab of a listed site is gone, its cookies and
//! stored data go too, for the site and its subdomains. Signing in survives as long as a tab is open.
//!
//! `Settings::forget_sites` maps each site to the origins seen since it was last cleaned. That list is
//! what gets cleared and doubles as the "still to do" mark: anything left in it at start is cleaned
//! before the first tab opens. Private windows never get here; their data is in memory only.

use crate::app::{cs, on_ui_delayed};
use crate::{settings, shell, store};
use cef::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Signing in through another site (Google, a bank) leaves and comes back: wait this long before
/// treating a tab that moved on to another site as closed.
const AWAY: Duration = Duration::from_secs(5 * 60);
/// Everything a site can store except cookies, which are matched by domain.
const STORAGE: &str = "local_storage,indexeddb,cache_storage,service_workers,file_systems,websql,shared_storage,storage_buckets";

thread_local! {
    /// Tabs that left a listed site for another one: (tab, site, when).
    static LEFT: RefCell<Vec<(u32, String, Instant)>> = const { RefCell::new(vec![]) };
}

/// The registrable domain of a web page ("https://mail.example.co.uk/x" -> "example.co.uk").
pub fn site_of(url: &str) -> Option<String> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return None;
    }
    let host = origin_of(url)?.split_once("://")?.1.to_string();
    let name = if host.starts_with('[') { host.split_inclusive(']').next()?.to_string() } else { host.split(':').next()?.to_string() };
    if name.starts_with('[') || name.parse::<std::net::IpAddr>().is_ok() {
        return Some(name);
    }
    Some(adblock::url_parser::parse_url(&format!("https://{name}/"))?.domain().to_string()).filter(|d| !d.is_empty())
}

fn origin_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let host = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?.to_ascii_lowercase();
    (!host.is_empty()).then(|| format!("{scheme}://{host}"))
}

pub fn listed(url: &str) -> bool {
    let s = settings::get();
    !s.forget_sites.is_empty() && site_of(url).is_some_and(|site| s.forget_sites.contains_key(&site))
}

/// Add the site of `url` to the list, or take it off.
pub fn toggle(url: &str) {
    let Some(site) = site_of(url) else { return };
    if listed(url) {
        remove(&site);
        return;
    }
    // Data stored before today counts too, as far as history knows where it is.
    let mut origins: Vec<String> = store::history_search("", 100_000).iter().map(|v| v.url.as_str()).chain([url]).filter(|u| site_of(u).as_ref() == Some(&site)).filter_map(origin_of).collect();
    origins.sort();
    origins.dedup();
    settings::update(|s| {
        s.forget_sites.insert(site, origins);
    });
}

pub fn remove(site: &str) {
    settings::update(|s| {
        s.forget_sites.remove(site);
    });
}

/// A page or frame of a normal window loaded: remember its origin if the page's site is listed.
pub fn frame_loaded(url: &str, page: &str) {
    if !listed(page) {
        return;
    }
    let (Some(site), Some(origin)) = (site_of(url), origin_of(url)) else { return };
    if site_of(page).as_ref() == Some(&site) && settings::get().forget_sites.get(&site).is_some_and(|o| !o.contains(&origin)) {
        settings::update(|s| if let Some(o) = s.forget_sites.get_mut(&site) { o.push(origin) });
    }
}

/// A tab closed, or a window with its tabs.
pub fn tab_closed() {
    if !settings::get().forget_sites.is_empty() {
        // After the page's last requests, and after a tab moving to a new window has arrived there.
        on_ui_delayed(1000, clean_closed);
    }
}

/// A tab of a normal window went from `old` to `new`.
pub fn tab_moved(tab: u32, old: &str, new: &str) {
    if listed(old) && site_of(old) != site_of(new) {
        LEFT.with(|l| l.borrow_mut().push((tab, site_of(old).unwrap_or_default(), Instant::now())));
        on_ui_delayed(AWAY.as_millis() as i64 + 1000, clean_closed);
    }
}

fn in_use() -> Vec<String> {
    let tabs = shell::normal_tabs();
    LEFT.with(|l| {
        let mut l = l.borrow_mut();
        l.retain(|(t, _, at)| at.elapsed() < AWAY && tabs.iter().any(|(id, _)| id == t));
        tabs.iter().filter_map(|(_, url)| site_of(url)).chain(l.iter().map(|x| x.1.clone())).collect()
    })
}

fn clean_closed() {
    // While quitting, on_window_destroyed does it and waits for it.
    if !shell::window_ids().is_empty() {
        clean(|| {});
    }
}

/// Clear every listed site that has no open tab, then call `done` (at once if there is nothing to do).
pub fn clean(done: impl FnOnce() + 'static) {
    let open = in_use();
    let todo: Vec<(String, Vec<String>)> = settings::get().forget_sites.into_iter().filter(|(s, o)| !o.is_empty() && !open.contains(s)).collect();
    if todo.is_empty() {
        return done();
    }
    let sites: Vec<String> = todo.iter().map(|x| x.0.clone()).collect();
    let origins: Vec<String> = todo.into_iter().flat_map(|x| x.1).collect();
    // The site may have been open in any account.
    let accounts: Vec<u32> = std::iter::once(0).chain(crate::accounts::ids()).collect();
    let (left, all_ok, done) = (Rc::new(Cell::new(accounts.len())), Rc::new(Cell::new(true)), Rc::new(RefCell::new(Some(done))));
    for a in accounts {
        let (left, all_ok, done, s) = (left.clone(), all_ok.clone(), done.clone(), sites.clone());
        wipe(a, Some(sites.clone()), origins.clone(), move |ok| {
            all_ok.set(all_ok.get() && ok);
            left.set(left.get() - 1);
            if left.get() > 0 {
                return;
            }
            if all_ok.get() {
                // Reopened meanwhile: it is in use again, so it stays marked.
                let open = in_use();
                settings::update(|st| {
                    for (_, o) in st.forget_sites.iter_mut().filter(|(k, _)| s.contains(k) && !open.contains(k)) {
                        o.clear();
                    }
                });
            }
            if let Some(done) = done.borrow_mut().take() {
                done();
            }
        });
    }
}

/// Delete the cookies of `sites` (`None` = all) and what `origins` stored, in one account.
/// `done` always runs, with false if Chromium did not confirm in time.
pub fn wipe(account: u32, sites: Option<Vec<String>>, origins: Vec<String>, done: impl FnOnce(bool) + 'static) {
    let job = Rc::new(Job { left: Cell::new(origins.len() + 1), cookies: RefCell::new(None), browser: RefCell::new(None), watch: RefCell::new(None), done: RefCell::new(Some(Box::new(done))) });
    // Never let a lost answer keep Xenon from starting or quitting.
    let slow = UiOnly(Rc::downgrade(&job));
    on_ui_delayed(4000, move || {
        let slow = slow;
        if let Some(j) = slow.0.upgrade() {
            j.finish(false);
        }
    });
    // The timer only knows the job while someone holds it, and an account may still be loading.
    crate::accounts::with(account, move |ctx| {
        // Cookies: the visitor is dropped once every cookie was looked at, and a flush after that is
        // answered when the deletions are on disk.
        *job.cookies.borrow_mut() = ctx.cookie_manager(None);
        let all_seen = Rc::new(Finished(job.clone()));
        if let Some(m) = ctx.cookie_manager(None) {
            m.visit_all_cookies(Some(&mut SiteCookies::new(sites, all_seen)));
        }
        // DevTools commands need a page; an off-screen blank one exists even when no tab does.
        let Some(browser) = crate::ext::hidden_browser_in("about:blank", Some(&mut ctx.clone())) else { return };
        *job.browser.borrow_mut() = Some(browser.clone());
        if let Some(h) = browser.host() {
            *job.watch.borrow_mut() = h.add_dev_tools_message_observer(Some(&mut Cleared::new(job.clone())));
            for o in &origins {
                if let Some(d) = dictionary_value_create() {
                    d.set_string(Some(&cs("origin")), Some(&cs(o)));
                    d.set_string(Some(&cs("storageTypes")), Some(&cs(STORAGE)));
                    h.execute_dev_tools_method(0, Some(&cs("Storage.clearDataForOrigin")), Some(&mut d.clone()));
                }
            }
        }
    });
}

struct UiOnly<T>(T);
// SAFETY: created, run and dropped on the UI thread; on_ui_delayed only asks for Send because it can be called from others.
unsafe impl<T> Send for UiOnly<T> {}

struct Job {
    left: Cell<usize>,
    cookies: RefCell<Option<CookieManager>>,
    browser: RefCell<Option<Browser>>,
    watch: RefCell<Option<Registration>>,
    done: RefCell<Option<Box<dyn FnOnce(bool)>>>,
}

impl Job {
    fn step(self: &Rc<Self>) {
        self.left.set(self.left.get().saturating_sub(1));
        if self.left.get() == 0 {
            // Not here: Chromium is still inside the callback of the browser and observer this lets go.
            let job = UiOnly(self.clone());
            on_ui_delayed(0, move || {
                let job = job;
                job.0.finish(true);
            });
        }
    }

    fn finish(&self, ok: bool) {
        let Some(done) = self.done.borrow_mut().take() else { return };
        self.watch.borrow_mut().take();
        if let Some(h) = self.browser.borrow_mut().take().and_then(|b| b.host()) {
            h.close_browser(1);
        }
        done(ok);
    }
}

struct Finished(Rc<Job>);

impl Drop for Finished {
    fn drop(&mut self) {
        let flushing = self.0.cookies.borrow().as_ref().is_some_and(|m| m.flush_store(Some(&mut Flushed::new(self.0.clone()))) == 1);
        if !flushing {
            self.0.step();
        }
    }
}

wrap_completion_callback! {
    struct Flushed {
        job: Rc<Job>,
    }

    impl CompletionCallback {
        fn on_complete(&self) {
            self.job.step();
        }
    }
}

wrap_cookie_visitor! {
    struct SiteCookies {
        sites: Option<Vec<String>>,
        seen: Rc<Finished>,
    }

    impl CookieVisitor {
        fn visit(&self, cookie: Option<&Cookie>, _count: ::std::os::raw::c_int, _total: ::std::os::raw::c_int, delete_cookie: Option<&mut ::std::os::raw::c_int>) -> ::std::os::raw::c_int {
            if let (Some(c), Some(del)) = (cookie, delete_cookie) {
                *del = self.sites.as_ref().is_none_or(|s| in_sites(&c.domain.to_string(), s)) as i32;
            }
            1
        }
    }
}

/// Whether a cookie domain (".example.com", "a.example.com") belongs to one of `sites`.
fn in_sites(domain: &str, sites: &[String]) -> bool {
    let d = domain.trim_start_matches('.');
    sites.iter().any(|s| d == s || d.strip_suffix(s.as_str()).is_some_and(|sub| sub.ends_with('.')))
}

wrap_dev_tools_message_observer! {
    struct Cleared {
        job: Rc<Job>,
    }

    impl DevToolsMessageObserver {
        fn on_dev_tools_method_result(&self, _browser: Option<&mut Browser>, _message_id: ::std::os::raw::c_int, _success: ::std::os::raw::c_int, _result: Option<&[u8]>) {
            self.job.step();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sites_and_their_cookies() {
        let site = |u: &str| site_of(u).unwrap_or_default();
        assert_eq!(site("https://user@Mail.Example.co.uk:8443/x?y#z"), "example.co.uk");
        assert_eq!(site("http://www.example.com"), "example.com");
        assert_eq!(site("https://someone.github.io/"), "someone.github.io", "shared hosting: not the neighbours");
        assert_eq!(site("http://127.0.0.1:8080/"), "127.0.0.1");
        assert_eq!(site("http://[::1]:80/"), "[::1]");
        assert_eq!(site("http://localhost:1/"), "localhost");
        assert_eq!(site_of("xenon://start"), None);
        let s = ["example.com".to_string()];
        assert!(in_sites(".example.com", &s) && in_sites("a.b.example.com", &s) && in_sites("example.com", &s));
        assert!(!in_sites("badexample.com", &s) && !in_sites("example.com.evil.net", &s) && !in_sites("com", &s));
    }
}
