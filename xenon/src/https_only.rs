//! "Always use secure connections": Chromium's own HTTPS-only mode does the work (upgrading http://
//! addresses and noticing when a site cannot do https; certificate checks are untouched). Xenon shows
//! its own page in place of Chromium's warning and keeps the sites the user continued to anyway.

use crate::app::{cs, set_pref};
use crate::settings;
use crate::shell::{self, Kind};
use cef::*;
use serde_json::json;
use std::cell::RefCell;

thread_local! {
    /// Hosts allowed without encryption until Xenon closes (private windows: until the last one closes).
    static ALLOWED: RefCell<Vec<(Kind, String)>> = const { RefCell::new(vec![]) };
    /// The last http:// address a page was sent to: (browser, address).
    static ASKED: RefCell<Option<(i32, String)>> = const { RefCell::new(None) };
}

/// Set up a window kind's context, at start and whenever a setting or exception changes.
pub fn apply(ctx: &RequestContext, kind: Kind) {
    set_pref(ctx, "https_only_mode_enabled", json!(settings::get().https_only));
    // Onion services are end-to-end encrypted by Tor and mostly serve only http, so an upgrade
    // attempt costs a slow failed circuit before falling back, as in Tor Browser.
    let mut hosts = vec!["[*.]onion".to_string()];
    ALLOWED.with(|a| hosts.extend(a.borrow().iter().filter(|(k, _)| *k == kind).map(|(_, h)| h.clone())));
    set_pref(ctx, "https_upgrades.policy.http_allowlist", json!(hosts));
}

/// The last window of a private kind closed: its exceptions go too.
pub fn forget(kind: Kind) {
    ALLOWED.with(|a| a.borrow_mut().retain(|(k, _)| *k != kind));
}

/// A page is about to open `url`.
pub fn navigating(browser: &Browser, url: &str) {
    if url.starts_with("http://") && settings::get().https_only {
        ASKED.with(|a| *a.borrow_mut() = Some((browser.identifier(), url.to_string())));
    }
}

/// A page did not load. If that is Chromium refusing to go on without https, take over.
pub fn load_failed(browser: &Browser, frame: &Frame, error: Errorcode, url: &str) {
    if !settings::get().https_only {
        return;
    }
    // Chromium gives up on an https server that never answers, but reports only the timeout.
    let asked = ASKED.with(|a| a.borrow().clone()).filter(|(b, _)| *b == browser.identifier()).map(|x| x.1).unwrap_or_default();
    let timed_out = error == Errorcode::TIMED_OUT && url.strip_prefix("https://").is_some_and(|u| asked.strip_prefix("http://") == Some(u));
    let url = if timed_out { asked.as_str() } else { url };
    if !(timed_out || error == Errorcode::BLOCKED_BY_CLIENT) || !url.starts_with("http://") {
        return;
    }
    let Some(host) = host(url) else { return };
    if is_local(&host) {
        // Nothing to eavesdrop on, and home devices rarely have certificates.
        allow(browser, url);
    } else {
        frame.load_url(Some(&cs(&format!("xenon://insecure/?url={}", crate::pages::url_encode(url)))));
    }
}

/// Go on to `url` without encryption, and stop asking about its host.
pub fn allow(browser: &Browser, url: &str) {
    let (Some(host), true) = (host(url), url.starts_with("http://")) else { return };
    let kind = shell::kind_of_browser(browser);
    ALLOWED.with(|a| a.borrow_mut().push((kind, host)));
    if let Some(ctx) = browser.host().and_then(|h| h.request_context()) {
        apply(&ctx, kind);
    }
    if let Some(f) = browser.main_frame() {
        f.load_url(Some(&cs(url)));
    }
}

/// The host exactly as in the address, without the port ("[::1]" keeps its brackets).
fn host(url: &str) -> Option<String> {
    let h = url.split_once("://")?.1.split(['/', '?', '#']).next()?.rsplit('@').next()?;
    let h = if h.starts_with('[') { h.split_inclusive(']').next()? } else { h.split(':').next()? };
    (!h.is_empty()).then(|| h.to_ascii_lowercase())
}

/// This computer or something on the home network.
fn is_local(host: &str) -> bool {
    use std::net::IpAddr;
    match host.trim_matches(['[', ']']).parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        Ok(IpAddr::V6(ip)) => ip.is_loopback() || (ip.segments()[0] & 0xfe00) == 0xfc00 || (ip.segments()[0] & 0xffc0) == 0xfe80,
        Err(_) => !host.contains('.') || [".localhost", ".local", ".lan", ".internal", ".home.arpa"].iter().any(|s| host.ends_with(s)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_hosts() {
        for u in ["http://localhost:8080/", "http://192.168.1.1/", "http://10.0.0.5", "http://172.20.1.1/", "http://[::1]:3000/", "http://[fd00::1]/", "http://printer.local/", "http://nas/", "http://127.0.0.1/"] {
            assert!(is_local(&host(u).unwrap()), "{u}");
        }
        for u in ["http://example.com/", "http://8.8.8.8/", "http://172.32.0.1/", "http://localhost.evil.com/", "http://192.168.1.1.evil.com/", "http://x@evil.com/", "http://[2001:db8::1]/"] {
            assert!(!is_local(&host(u).unwrap()), "{u}");
        }
    }
}
