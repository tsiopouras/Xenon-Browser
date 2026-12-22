//! Focus mode: for a chosen time the sites on a list do not open. Tabs that are already on one show Xenon's focus page
//! (pages/focus.html) instead and go back by themselves when the time is up. The end is a clock time in the settings, so
//! restarting Xenon does not end it.

use crate::app::{cs, on_ui, on_ui_delayed, us};
use crate::{settings, shell, store};
use cef::*;

pub const PAGE: &str = "xenon://focus/";

fn now() -> u64 {
    store::now()
}

pub fn on() -> bool {
    settings::get().focus_until > now()
}

/// `site` as typed: "https://www.reddit.com/r/x" is reddit.com.
fn bare(site: &str) -> String {
    let s = site.trim().to_lowercase();
    let host = settings::host_of(&s).unwrap_or_else(|| s.split('/').next().unwrap_or("").to_string());
    host.trim_start_matches("www.").trim_matches('.').to_string()
}

fn listed(sites: &[String], url: &str) -> bool {
    let Some(host) = settings::host_of(url).filter(|_| url.starts_with("http")) else { return false };
    let host = host.to_lowercase();
    sites.iter().map(|s| bare(s)).any(|s| !s.is_empty() && (host == s || host.ends_with(&format!(".{s}"))))
}

/// A page is about to open `url`: true if it must not, and the focus page opens instead.
pub fn blocks(browser: &Browser, url: &str) -> bool {
    let s = settings::get();
    if s.focus_until <= now() || !listed(&s.focus_sites, url) {
        return false;
    }
    let (b, page) = (browser.clone(), format!("{PAGE}?url={}", crate::pages::url_encode(url)));
    on_ui(move || {
        if let Some(f) = b.main_frame() {
            f.load_url(Some(&cs(&page)));
        }
    });
    true
}

pub fn start(minutes: u64) {
    let minutes = minutes.clamp(1, 24 * 60);
    settings::update(|s| {
        s.focus_minutes = minutes;
        s.focus_until = now() + minutes * 60;
    });
    let sites = settings::get().focus_sites;
    for (b, _) in shell::page_browsers() {
        let url = b.main_frame().map(|f| us(&f.url())).unwrap_or_default();
        if listed(&sites, &url) {
            shell::page_crashed(&b); // its scroll position and text are given back when the site returns
            blocks(&b, &url);
        }
    }
    watch();
    shell::refresh_all();
}

pub fn stop() {
    settings::update(|s| s.focus_until = 0);
    shell::refresh_all();
}

/// Say when the time is up (also after a restart in between).
pub fn watch() {
    let until = settings::get().focus_until;
    let Some(left) = until.checked_sub(now()).filter(|l| *l > 0) else { return };
    // Never far ahead: the clock can be changed and the PC can sleep.
    on_ui_delayed((left.min(20) * 1000) as i64, move || {
        let s = settings::get();
        if s.focus_until != until {
            return; // ended or started anew
        }
        if until > now() {
            return watch();
        }
        stop();
        let many = if s.focus_minutes == 1 { "" } else { "s" };
        shell::notice(&format!("Focus time is over: {} minute{many} done.", s.focus_minutes));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sites_as_people_type_them() {
        let list: Vec<String> = ["YouTube.com", "https://www.reddit.com/r/all", " x.com ", ""].iter().map(|s| s.to_string()).collect();
        for u in ["https://youtube.com/", "https://m.youtube.com/watch?v=1", "http://old.reddit.com/r/rust", "https://X.com/home"] {
            assert!(listed(&list, u), "{u}");
        }
        for u in ["https://notyoutube.com/", "https://example.com/?u=x.com", "https://netflix.com/", "xenon://start/", "about:blank", "file:///x.com"] {
            assert!(!listed(&list, u), "{u}");
        }
    }
}
