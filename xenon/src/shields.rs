//! Xenon Shields: network + cosmetic ad/tracker/malware blocking using Brave's
//! Rust `adblock` engine. One engine per category so the dashboard can report
//! real per-category counts.

use crate::settings;
use adblock::Engine;
use adblock::cosmetic_filter_cache::ProceduralOrActionFilter;
use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use adblock::resources::{InMemoryResourceStorage, ResourceImpl, ResourceStorageBackend};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Category {
    Malware,
    Tracker,
    Ad,
    Cookies,
}

/// (category, file name, update URL). uBlock Origin's own lists carry the fixes for sites EasyList
/// misses (YouTube, anti-adblock walls) and the exceptions that keep sites working.
pub const LISTS: &[(Category, &str, &str)] = &[
    (Category::Ad, "easylist.txt", "https://easylist.to/easylist/easylist.txt"),
    (Category::Ad, "ubo-filters.txt", ubo::FILTERS),
    (Category::Ad, "ubo-quick-fixes.txt", ubo::QUICK),
    (Category::Ad, "ubo-unbreak.txt", ubo::UNBREAK),
    (Category::Tracker, "easyprivacy.txt", "https://easylist.to/easylist/easyprivacy.txt"),
    (Category::Tracker, "ubo-privacy.txt", ubo::PRIVACY),
    (Category::Malware, "urlhaus-filter.txt", "https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-agh-online.txt"),
    (Category::Malware, "phishing-filter.txt", "https://malware-filter.gitlab.io/malware-filter/phishing-filter.txt"),
    (Category::Malware, "ubo-badware.txt", ubo::BADWARE),
    (Category::Cookies, "easylist-cookies.txt", ubo::EASYLIST_COOKIES),
    (Category::Cookies, "ubo-annoyances-cookies.txt", ubo::COOKIES),
];

mod ubo {
    pub const FILTERS: &str = "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters.txt";
    pub const QUICK: &str = "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/quick-fixes.txt";
    pub const UNBREAK: &str = "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/unbreak.txt";
    pub const PRIVACY: &str = "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/privacy.txt";
    pub const BADWARE: &str = "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/badware.txt";
    /// EasyList's cookie list as uBlock Origin ships it (easylist.to only offers a variant without scroll fixes).
    pub const EASYLIST_COOKIES: &str = "https://raw.githubusercontent.com/uBlockOrigin/uAssetsCDN/main/thirdparties/easylist-cookies.txt";
    pub const COOKIES: &str = "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/annoyances-cookies.txt";
}

/// Extra scriptlets from Brave, refreshed like the lists.
pub const RESOURCES: (&str, &str) = ("resources.json", "https://raw.githubusercontent.com/brave/adblock-resources/master/dist/resources.json");
/// uBlock Origin's scriptlets and redirect resources, which `##+js(...)` and `$redirect` rules (YouTube's
/// included) refer to. Built from uBO's source by scripts/build-ubo-resources.py and bundled.
const UBO_RESOURCES: &str = "ubo-resources.json";

struct Engines {
    by_cat: Vec<(Category, Engine)>,
    custom: Option<Engine>,
}

static ENGINES: RwLock<Option<Engines>> = RwLock::new(None);
static LIST_DIRS: Mutex<Option<(PathBuf, PathBuf)>> = Mutex::new(None);
pub static BLOCKED_ADS: AtomicU64 = AtomicU64::new(0);
pub static BLOCKED_TRACKERS: AtomicU64 = AtomicU64::new(0);
pub static BLOCKED_MALWARE: AtomicU64 = AtomicU64::new(0);
/// Blocked requests per browser (tab) id since its last main-frame navigation.
static PER_TAB: Mutex<Option<HashMap<i32, u32>>> = Mutex::new(None);

/// `bundled` = lists shipped with Xenon, `updated` = newer copies downloaded into the profile.
pub fn init(bundled: &Path, updated: &Path) {
    *LIST_DIRS.lock().unwrap() = Some((bundled.to_path_buf(), updated.to_path_buf()));
    let s = settings::get();
    BLOCKED_ADS.store(s.blocked_ads, Ordering::Relaxed);
    BLOCKED_TRACKERS.store(s.blocked_trackers, Ordering::Relaxed);
    BLOCKED_MALWARE.store(s.blocked_malware, Ordering::Relaxed);
    reload();
}

fn list_text(name: &str) -> Option<String> {
    let (bundled, updated) = LIST_DIRS.lock().unwrap().clone()?;
    std::fs::read_to_string(updated.join(name))
        .or_else(|_| std::fs::read_to_string(bundled.join(name)))
        .ok()
}

/// `trusted` lists (uBlock Origin's own) may use trusted scriptlets such as trusted-replace-xhr-response.
fn engine_from<'a>(texts: impl IntoIterator<Item = (&'a str, bool)>) -> Engine {
    let mut set = FilterSet::new(false);
    for (t, trusted) in texts {
        let permissions = adblock::resources::PermissionMask::from_bits(trusted as u8);
        set.add_filter_list(t.to_string(), ParseOptions { permissions, ..Default::default() });
    }
    Engine::new_with_filter_set(set)
}

/// Scriptlets that only remove or prevent something. The cookie lists also carry ones that click "accept"
/// or store a consent on the site's behalf: Xenon hides the question, it never answers it.
const COOKIE_SCRIPTLETS: &[&str] = &["rc", "remove-class", "rmnt", "aeld", "aopr", "aopw", "acis", "nostif", "norafif", "prevent-dialog"];

fn without_consent(list: &str) -> String {
    let keep = |l: &&str| l.split_once("+js(").is_none_or(|(_, js)| COOKIE_SCRIPTLETS.contains(&js.split([',', ')']).next().unwrap_or("").trim()));
    list.lines().filter(keep).collect::<Vec<_>>().join("\n")
}

/// One copy of the scriptlets for every engine that needs them.
#[derive(Clone)]
struct Scriptlets(Arc<InMemoryResourceStorage>);

impl ResourceStorageBackend for Scriptlets {
    fn get_resource(&self, name: &str) -> Option<ResourceImpl> {
        self.0.get_resource(name)
    }
}

fn resources() -> Vec<adblock::resources::Resource> {
    let load = |name: &str| list_text(name).and_then(|t| serde_json::from_str::<Vec<adblock::resources::Resource>>(&t).ok()).unwrap_or_default();
    let mut all = load(UBO_RESOURCES);
    let brave: Vec<_> = load(RESOURCES.0).into_iter().filter(|r| !all.iter().any(|u| u.name == r.name)).collect();
    all.extend(brave);
    all
}

/// (Re)build engines off the UI thread. Until the first build finishes requests pass through.
pub fn reload() {
    std::thread::spawn(|| {
        let s = settings::get();
        let mut by_cat = Vec::new();
        let scriptlets = Scriptlets(Arc::new(InMemoryResourceStorage::from_resources(resources())));
        // One engine per category (all of its lists together, so one list's exceptions apply to the
        // others), in this order so a phishing hit is reported as malware, then trackers, then ads.
        for (cat, on) in [(Category::Malware, s.list_malware), (Category::Tracker, s.list_trackers), (Category::Ad, s.list_ads), (Category::Cookies, s.list_cookies)] {
            let texts: Vec<(String, bool)> = LISTS.iter().filter(|l| on && l.0 == cat)
                .filter_map(|l| match cat {
                    Category::Cookies => Some((without_consent(&list_text(l.1)?), false)),
                    _ => Some((list_text(l.1)?, l.1.starts_with("ubo-"))),
                })
                .collect();
            if texts.is_empty() {
                continue;
            }
            let mut e = engine_from(texts.iter().map(|(t, trusted)| (t.as_str(), *trusted)));
            if matches!(cat, Category::Ad | Category::Cookies) {
                e.use_resource_storage(scriptlets.clone());
            }
            by_cat.push((cat, e));
        }
        let custom = (!s.custom_rules.trim().is_empty()).then(|| {
            let mut e = engine_from([(s.custom_rules.as_str(), false)]);
            e.use_resource_storage(scriptlets);
            e
        });
        *ENGINES.write().unwrap() = Some(Engines { by_cat, custom });
    });
}

pub fn store_downloaded_list(name: &str, body: &str) -> bool {
    // Sanity check so an error page never replaces a working list.
    if body.len() < 1000 || !body.lines().take(5).any(|l| l.starts_with('!') || l.starts_with('[')) {
        return false;
    }
    let Some((_, updated)) = LIST_DIRS.lock().unwrap().clone() else { return false };
    let _ = std::fs::create_dir_all(&updated);
    std::fs::write(updated.join(name), body).is_ok()
}

/// Query parameters that only exist to track clicks across sites.
const TRACKING_PARAMS: &[&str] = &[
    "fbclid", "gclid", "gclsrc", "dclid", "gbraid", "wbraid", "msclkid", "yclid", "twclid", "ttclid", "li_fat_id",
    "igshid", "mc_cid", "mc_eid", "_hsenc", "_hsmi", "hsa_acc", "hsa_cam", "hsa_grp", "hsa_ad", "hsa_src", "hsa_tgt",
    "hsa_kw", "hsa_mt", "hsa_net", "hsa_ver", "mkt_tok", "oly_anon_id", "oly_enc_id", "vero_id", "vero_conv",
    "rb_clickid", "s_cid", "__s", "_openstat", "srsltid", "epik", "irclickid", "wickedid", "ns_mchannel", "ns_source",
    "ns_campaign", "ns_linkname", "ns_fee", "__hssc", "__hstc", "__hsfp", "hsctatracking", "ml_subscriber", "ml_subscriber_hash",
    "_branch_match_id", "sc_cid", "scclid", "ysclid", "bsft_eid", "bsft_clkid", "unicorn_click_id", "igsh", "_kx", "mtm_cid", "vgo_ee",
];

/// The URL without tracking parameters, or None if there were none.
pub fn strip_tracking(url: &str) -> Option<String> {
    let (base, frag) = url.split_once('#').map_or((url, None), |(b, f)| (b, Some(f)));
    let (path, query) = base.split_once('?')?;
    let is_tracker = |k: &str| {
        let k = k.to_ascii_lowercase();
        k.starts_with("utm_") || TRACKING_PARAMS.contains(&k.as_str())
    };
    let parts: Vec<&str> = query.split('&').filter(|p| !p.is_empty()).collect();
    let kept: Vec<&str> = parts.iter().copied().filter(|p| !is_tracker(p.split('=').next().unwrap_or(""))).collect();
    if kept.len() == parts.len() {
        return None;
    }
    let mut out = path.to_string();
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if let Some(f) = frag {
        out.push('#');
        out.push_str(f);
    }
    Some(out)
}

/// Map CEF resource types to adblock request types.
pub fn request_type(cef_type: u32) -> &'static str {
    // cef_resource_type_t order: MAIN_FRAME, SUB_FRAME, STYLESHEET, SCRIPT, IMAGE, FONT_RESOURCE,
    // SUB_RESOURCE, OBJECT, MEDIA, WORKER, SHARED_WORKER, PREFETCH, FAVICON, XHR, PING,
    // SERVICE_WORKER, CSP_REPORT, PLUGIN_RESOURCE, (18 unused), NAVIGATION_PRELOAD_MAIN_FRAME,
    // NAVIGATION_PRELOAD_SUB_FRAME
    match cef_type {
        0 | 19 => "document",
        1 | 20 => "subdocument",
        2 => "stylesheet",
        3 | 9 | 10 | 15 => "script",
        4 | 12 => "image",
        5 => "font",
        7 | 17 => "object",
        8 => "media",
        13 => "xmlhttprequest",
        14 | 16 => "ping",
        _ => "other",
    }
}

/// Decide whether a request is blocked. `site` is the top-level page URL.
pub fn check(url: &str, site: &str, cef_type: u32, browser_id: i32) -> Option<Category> {
    if !(url.starts_with("http://") || url.starts_with("https://") || url.starts_with("ws")) {
        return None;
    }
    let s = settings::get();
    if !s.shields {
        return None;
    }
    if let Some(host) = settings::host_of(site) {
        if s.is_allowlisted(&host) {
            return None;
        }
    }
    let req_type = request_type(cef_type);
    let req = Request::new(url, site, req_type, "GET").ok()?;
    let guard = ENGINES.read().unwrap();
    let engines = guard.as_ref()?;
    let hit = if engines.custom.as_ref().is_some_and(|e| e.check_network_request(&req).should_block()) {
        Some(Category::Ad)
    } else {
        engines
            .by_cat
            .iter()
            .find(|(_, e)| e.check_network_request(&req).should_block())
            .map(|(c, _)| *c)
    };
    // Never cancel the top-level document for ads/trackers (that would show an error page
    // for sites users explicitly opened); malware/phishing documents are blocked.
    let hit = hit.filter(|c| req_type != "document" || *c == Category::Malware);
    if let Some(c) = hit {
        let total = match c {
            Category::Ad => Some(&BLOCKED_ADS),
            Category::Tracker => Some(&BLOCKED_TRACKERS),
            Category::Malware => Some(&BLOCKED_MALWARE),
            Category::Cookies => None, // neither an ad nor a tracker: only in the page's own count
        };
        if let Some(t) = total {
            t.fetch_add(1, Ordering::Relaxed);
        }
        *PER_TAB.lock().unwrap().get_or_insert_with(HashMap::new).entry(browser_id).or_default() += 1;
    }
    hit
}

pub fn tab_count(browser_id: i32) -> u32 {
    PER_TAB.lock().unwrap().as_ref().and_then(|m| m.get(&browser_id).copied()).unwrap_or(0)
}

pub fn reset_tab(browser_id: i32) {
    if let Some(m) = PER_TAB.lock().unwrap().as_mut() {
        m.remove(&browser_id);
    }
}

pub fn totals() -> (u64, u64, u64) {
    (
        BLOCKED_ADS.load(Ordering::Relaxed),
        BLOCKED_TRACKERS.load(Ordering::Relaxed),
        BLOCKED_MALWARE.load(Ordering::Relaxed),
    )
}

pub fn persist_totals() {
    let (a, t, m) = totals();
    settings::update(|s| {
        s.blocked_ads = a;
        s.blocked_trackers = t;
        s.blocked_malware = m;
    });
}

pub fn is_ready() -> bool {
    ENGINES.read().unwrap().is_some()
}

/// Page-specific cosmetic CSS + scriptlets for `url`, plus whether generic hiding is allowed.
pub fn cosmetic(url: &str) -> Option<(String, String, Vec<String>, bool)> {
    let s = settings::get();
    if !s.shields || settings::host_of(url).is_some_and(|h| s.is_allowlisted(&h)) {
        return None;
    }
    let guard = ENGINES.read().unwrap();
    let engines = guard.as_ref()?;
    let mut selectors = Vec::new();
    let mut styles = String::new();
    let mut script = String::new();
    let mut exceptions = Vec::new();
    let mut generic = true;
    for e in engines.by_cat.iter().map(|(_, e)| e).chain(engines.custom.iter()) {
        let r = e.url_cosmetic_resources(url);
        selectors.extend(r.hide_selectors);
        // `:style(...)` rules, e.g. to make a page scroll again once its pop-up is hidden.
        // shortcut: rules that need more than CSS (has-text, remove...) are skipped, add a content script if sites need them.
        for (sel, style) in r.procedural_actions.iter().filter_map(|a| serde_json::from_str::<ProceduralOrActionFilter>(a).ok()?.as_css()) {
            styles.push_str(&format!("{sel}{{{style}}}\n"));
        }
        script.push_str(&r.injected_script);
        exceptions.extend(r.exceptions);
        generic &= !r.generichide;
    }
    Some((css_rule(&selectors) + &styles, script, exceptions, generic))
}

/// Generic (class/id based) hide rules for the classes and ids present on a page.
pub fn generic_selectors(classes: &[String], ids: &[String], exceptions: &[String]) -> String {
    let guard = ENGINES.read().unwrap();
    let Some(engines) = guard.as_ref() else { return String::new() };
    let exc = exceptions.iter().cloned().collect();
    let mut out = Vec::new();
    for e in engines.by_cat.iter().map(|(_, e)| e).chain(engines.custom.iter()) {
        out.extend(e.hidden_class_id_selectors(classes, ids, &exc));
    }
    css_rule(&out)
}

fn css_rule<S: AsRef<str>>(selectors: impl IntoIterator<Item = S>) -> String {
    let mut css = String::new();
    // Chunked so one invalid selector only drops its own small group.
    let all: Vec<String> = selectors.into_iter().map(|s| s.as_ref().to_string()).collect();
    for chunk in all.chunks(100) {
        css.push_str(&chunk.join(","));
        css.push_str("{display:none!important}\n");
    }
    css
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_only_tracking_parameters() {
        assert_eq!(strip_tracking("https://a.test/p?utm_source=x&id=5&fbclid=abc#top").as_deref(), Some("https://a.test/p?id=5#top"));
        assert_eq!(strip_tracking("https://a.test/?UTM_Campaign=1&gclid=2").as_deref(), Some("https://a.test/"));
        assert_eq!(strip_tracking("https://a.test/?q=utm_source&page=2"), None, "values are not keys");
        assert_eq!(strip_tracking("https://a.test/plain"), None);
        assert_eq!(strip_tracking("https://a.test/?a=1&&b=2"), None);
    }

    #[test]
    fn blocks_by_category_and_respects_documents() {
        let dir = settings::test_init().join("shields");
        let _g = settings::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let b = dir.join("bundled");
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(b.join("easylist.txt"), "[Adblock Plus 2.0]\n||ads.example^\n##.banner-ad\n").unwrap();
        std::fs::write(b.join("easyprivacy.txt"), "! x\n||track.example^\n").unwrap();
        std::fs::write(b.join("urlhaus-filter.txt"), "! x\n||evil.example^\n").unwrap();
        *ENGINES.write().unwrap() = None;
        init(&b, &dir.join("updated"));
        for _ in 0..200 {
            if is_ready() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let site = "https://news.test/";
        assert_eq!(check("https://ads.example/x.js", site, 3, 1), Some(Category::Ad));
        assert_eq!(check("https://track.example/p.gif", site, 4, 1), Some(Category::Tracker));
        assert_eq!(check("https://evil.example/", site, 0, 1), Some(Category::Malware));
        assert_eq!(check("https://ads.example/", "https://ads.example/", 0, 1), None, "ad document allowed");
        assert_eq!(check("https://fine.example/a.js", site, 3, 1), None);
        assert_eq!(tab_count(1), 3);
        let (css, _, _, generic) = cosmetic("https://news.test/").unwrap();
        assert!(generic);
        assert!(css.is_empty() || css.contains("display:none"));
        let g = generic_selectors(&["banner-ad".into()], &[], &[]);
        assert!(g.contains(".banner-ad"), "{g}");
        settings::update(|s| s.allowlist.push("news.test".into()));
        assert_eq!(check("https://ads.example/x.js", site, 3, 1), None);
        assert!(store_downloaded_list("easylist.txt", &format!("[Adblock Plus]\n{}", "||x^\n".repeat(400))));
        assert!(!store_downloaded_list("easylist.txt", "<html>error</html>"));
    }

    #[test]
    fn cookie_lists_never_give_consent() {
        let kept = without_consent("a.test##+js(rc, no-scroll, body, stay)\nb.test##+js(trusted-click-element, #accept)\nc.test##+js(set-cookie, consent, true)\n##.cookie-bar\nd.test##body:style(overflow: auto !important;)");
        assert_eq!(kept, "a.test##+js(rc, no-scroll, body, stay)\n##.cookie-bar\nd.test##body:style(overflow: auto !important;)");
    }

    #[test]
    fn real_lists_block_ads_and_run_youtube_scriptlets() {
        let dir = settings::test_init().join("shields-real");
        let _g = settings::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let bundled = Path::new(env!("CARGO_MANIFEST_DIR")).join("../lists");
        *ENGINES.write().unwrap() = None; // wait for this build, not an earlier test's
        init(&bundled, &dir);
        for _ in 0..3000 {
            if is_ready() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(check("https://securepubads.g.doubleclick.net/tag/js/gpt.js", "https://news.example/", 3, 9).is_some());
        assert_eq!(check("https://www.google-analytics.com/analytics.js", "https://news.example/", 3, 9), Some(Category::Tracker));
        let (_, script, _, _) = cosmetic("https://www.youtube.com/watch?v=dQw4w9WgXcQ").unwrap();
        assert!(script.len() > 1000, "YouTube scriptlets missing ({} bytes)", script.len());
        // Some consent tools are hidden (OneTrust), others blocked (Cookiebot, Google's).
        let banner = generic_selectors(&[], &["onetrust-consent-sdk".into(), "content".into()], &[]);
        assert!(banner.contains("#onetrust-consent-sdk") && !banner.contains("#content"), "{banner}");
        for u in ["https://consent.cookiebot.com/uc.js", "https://fundingchoicesmessages.google.com/i/pub-1"] {
            assert!(check(u, "https://news.example/", 3, 9).is_some(), "{u}");
        }
        let (css, _, _, _) = cosmetic("https://io.google/").unwrap();
        assert!(css.contains("body{overflow: auto !important"), "scroll fix missing");
    }
}
