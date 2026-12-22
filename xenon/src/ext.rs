//! Chrome extensions, run by Xenon itself.
//!
//! CEF dropped extension support for the browser views Xenon's interface is built on, so Xenon
//! implements the parts of the extension platform most extensions use:
//!
//! * install from the Chrome Web Store (a link or an ID) or a .crx/.zip file; unpacked into the profile
//! * content scripts and CSS (matches, exclude_matches, run_at, all_frames), injected by the renderer
//!   before page scripts, talking to Xenon through a native function the page cannot reach
//! * `chrome.storage` (local, sync, session, onChanged), `runtime` messaging, `i18n`, `tabs`, `action`
//!   (badge, title, popup), `scripting`, `alarms`, `permissions`, basic `windows`
//! * the background page or service worker, run in a hidden off-screen browser
//! * popups in Xenon's in-window overlay, options pages in a tab
//!
//! Not provided (an extension that needs them shows which in xenon://extensions): webRequest,
//! declarativeNetRequest, contextMenus, cookies, downloads, history, bookmarks, notifications,
//! identity, proxy, native messaging, offscreen documents, side panels, devtools pages, ports.
//!
//! Limits: content scripts share the page's JavaScript world (Chrome isolates them), so a hostile
//! page can interfere with an extension's scripts on that page. Extensions run in normal windows
//! only, never in private or Tor windows. Updates are installed by installing again.

use crate::app::{cs, on_ui, us};
use crate::shell::{self, Kind};
use cef::*;
use serde_json::{Map, Value as J, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const CHROME_JS: &str = include_str!("../pages/ext-chrome.js");
const MSG_FROM_CONTENT: &str = "xext";
const MSG_REPLY: &str = "xext_reply";
const MSG_EVENT: &str = "xext_event";

/// APIs Xenon does not provide; extensions asking for them are flagged in the manager.
const UNSUPPORTED: &[&str] = &[
    "webRequest", "webRequestBlocking", "declarativeNetRequest", "declarativeNetRequestWithHostAccess", "declarativeNetRequestFeedback",
    "contextMenus", "menus", "cookies", "downloads", "history", "bookmarks", "notifications", "identity", "proxy", "nativeMessaging",
    "offscreen", "sidePanel", "debugger", "management", "privacy", "webNavigation", "tabGroups", "sessions", "topSites", "tts",
    "ttsEngine", "fontSettings", "pageCapture", "desktopCapture", "tabCapture", "declarativeContent", "contentSettings", "browsingData",
    "gcm", "enterprise.platformKeys", "vpnProvider", "readingList", "userScripts",
];

// ---------------------------------------------------------------- Installed extensions

#[derive(Clone)]
pub struct Ext {
    pub id: String,
    pub enabled: bool,
    pub dir: PathBuf,
    pub manifest: J,
    pub messages: J,
    /// Loaded from this folder (Reload copies it again).
    pub source: Option<String>,
    /// Made in Xenon's editor (can be edited there).
    pub custom: bool,
}

static ROOT: Mutex<Option<PathBuf>> = Mutex::new(None);
static EXTS: Mutex<Option<Vec<Ext>>> = Mutex::new(None);

pub fn init(profile: &Path) {
    let root = profile.join("Extensions");
    let _ = std::fs::create_dir_all(root.join("storage"));
    *ROOT.lock().unwrap() = Some(root);
    *EXTS.lock().unwrap() = None;
}

fn root() -> PathBuf {
    ROOT.lock().unwrap().clone().unwrap_or_else(|| PathBuf::from("Extensions"))
}

fn index_path() -> PathBuf {
    root().join("extensions.json")
}

pub fn all() -> Vec<Ext> {
    if let Some(v) = EXTS.lock().unwrap().as_ref() {
        return v.clone();
    }
    let index: Vec<J> = std::fs::read(index_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let list: Vec<Ext> = index
        .iter()
        .filter_map(|e| {
            let id = e["id"].as_str()?.to_string();
            let dir = root().join(&id);
            let manifest = read_json(&dir.join("manifest.json"))?;
            let messages = load_messages(&dir, &manifest);
            Some(Ext { id, enabled: e["enabled"].as_bool().unwrap_or(true), dir, manifest, messages, source: e["source"].as_str().map(String::from), custom: e["custom"] == true })
        })
        .collect();
    *EXTS.lock().unwrap() = Some(list.clone());
    list
}

pub fn get(id: &str) -> Option<Ext> {
    all().into_iter().find(|e| e.id == id)
}

fn save_index(list: &[Ext]) {
    let v: Vec<J> = list.iter().map(|e| json!({"id": e.id, "enabled": e.enabled, "source": e.source, "custom": e.custom})).collect();
    let _ = std::fs::write(index_path(), serde_json::to_vec_pretty(&v).unwrap_or_default());
    *EXTS.lock().unwrap() = None;
}

fn read_json(p: &Path) -> Option<J> {
    let b = std::fs::read(p).ok()?;
    let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(&b);
    serde_json::from_slice(b).ok()
}

/// messages.json of the extension's default locale, keys lower-cased (lookups are case-insensitive).
fn load_messages(dir: &Path, manifest: &J) -> J {
    let loc = manifest["default_locale"].as_str().unwrap_or("en");
    let raw = read_json(&dir.join("_locales").join(loc).join("messages.json")).unwrap_or(json!({}));
    J::Object(raw.as_object().map(|m| m.iter().map(|(k, v)| (k.to_lowercase(), v.clone())).collect()).unwrap_or_default())
}

impl Ext {
    /// A manifest string with __MSG_name__ resolved.
    pub fn text(&self, key: &str) -> String {
        let s = self.manifest[key].as_str().unwrap_or("");
        match s.strip_prefix("__MSG_").and_then(|x| x.strip_suffix("__")) {
            Some(k) => self.messages[k.to_lowercase()]["message"].as_str().unwrap_or(s).to_string(),
            None => s.to_string(),
        }
    }

    fn action(&self) -> &J {
        if self.manifest["action"].is_object() { &self.manifest["action"] } else if self.manifest["browser_action"].is_object() { &self.manifest["browser_action"] } else { &self.manifest["page_action"] }
    }

    pub fn has_action(&self) -> bool {
        self.action().is_object()
    }

    /// Largest icon path from an icons object or a plain path.
    fn icon_from(v: &J) -> Option<String> {
        if let Some(s) = v.as_str() {
            return Some(s.to_string());
        }
        v.as_object()?.iter().filter_map(|(k, p)| Some((k.parse::<u32>().ok()?, p.as_str()?.to_string()))).max_by_key(|x| x.0).map(|x| x.1)
    }

    pub fn icon(&self) -> Option<String> {
        Self::icon_from(&self.action()["default_icon"]).or_else(|| Self::icon_from(&self.manifest["icons"]))
    }

    pub fn origin(&self) -> String {
        format!("xenon://ext-{}/", self.id)
    }

    fn options_page(&self) -> Option<String> {
        self.manifest["options_ui"]["page"].as_str().or(self.manifest["options_page"].as_str()).map(String::from)
    }

    fn background(&self) -> bool {
        let b = &self.manifest["background"];
        b["service_worker"].is_string() || b["scripts"].is_array() || b["page"].is_string()
    }

    fn permissions(&self) -> Vec<String> {
        ["permissions", "optional_permissions", "host_permissions"]
            .iter()
            .flat_map(|k| self.manifest[*k].as_array().cloned().unwrap_or_default())
            .filter_map(|p| p.as_str().map(String::from))
            .collect()
    }

    pub fn unsupported(&self) -> Vec<String> {
        let mut u: Vec<String> = self.permissions().into_iter().filter(|p| UNSUPPORTED.contains(&p.as_str())).collect();
        if self.manifest["devtools_page"].is_string() {
            u.push("devtools_page".into());
        }
        if self.manifest["side_panel"].is_object() {
            u.push("side_panel".into());
        }
        u
    }

    /// A file inside the extension, refusing paths that escape its folder.
    pub fn file(&self, rel: &str) -> Option<PathBuf> {
        let rel = rel.split(['?', '#']).next().unwrap_or("").trim_start_matches('/');
        if rel.is_empty() || rel.split('/').any(|c| c == ".." || c.contains('\\') || c.contains(':')) {
            return None;
        }
        let p = self.dir.join(rel);
        p.is_file().then_some(p)
    }
}

// ---------------------------------------------------------------- Install

/// Extension ID from a Chrome Web Store link or a bare ID.
pub fn parse_store_id(input: &str) -> Option<String> {
    let t = input.trim();
    let is_id = |s: &str| s.len() == 32 && s.bytes().all(|b| (b'a'..=b'p').contains(&b));
    if is_id(t) {
        return Some(t.to_string());
    }
    t.split(['/', '?', '#', '&', '=']).find(|p| is_id(p)).map(String::from)
}

pub fn store_download_url(id: &str) -> String {
    format!("https://clients2.google.com/service/update2/crx?response=redirect&prodversion=158.0.8127.108&acceptformat=crx2,crx3&x=id%3D{id}%26uc")
}

/// The zip inside a .crx (v2 or v3), or the input itself if it is already a zip.
pub fn crx_zip(data: &[u8]) -> Result<&[u8], String> {
    let u32_at = |o: usize| data.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    if data.starts_with(b"PK\x03\x04") {
        return Ok(data);
    }
    if !data.starts_with(b"Cr24") {
        return Err("not a Chrome extension (.crx) or .zip file".into());
    }
    let start = match u32_at(4) {
        Some(3) => 12 + u32_at(8).ok_or("damaged .crx")?,
        Some(2) => 16 + u32_at(8).ok_or("damaged .crx")? + u32_at(12).ok_or("damaged .crx")?,
        _ => return Err("unknown .crx version".into()),
    };
    data.get(start..).ok_or_else(|| "damaged .crx".to_string())
}

/// Files of a zip archive (stored or deflated entries), with total-size and path checks.
pub fn unzip(zip: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let rd16 = |o: usize| zip.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize).ok_or("damaged zip");
    let rd32 = |o: usize| zip.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize).ok_or("damaged zip");
    let eocd = (0..zip.len().saturating_sub(21)).rev().take(70_000).find(|&i| zip[i..].starts_with(b"PK\x05\x06")).ok_or("damaged zip (no directory)")?;
    let count = rd16(eocd + 10)?;
    let mut p = rd32(eocd + 16)?;
    let mut out = Vec::new();
    let mut total = 0usize;
    for _ in 0..count {
        if rd32(p)? != 0x0201_4b50 {
            return Err("damaged zip directory".into());
        }
        let method = rd16(p + 10)?;
        let csize = rd32(p + 20)?;
        let usize_ = rd32(p + 24)?;
        let (nlen, xlen, clen) = (rd16(p + 28)?, rd16(p + 30)?, rd16(p + 32)?);
        let local = rd32(p + 42)?;
        let name = String::from_utf8_lossy(zip.get(p + 46..p + 46 + nlen).ok_or("damaged zip")?).replace('\\', "/");
        p += 46 + nlen + xlen + clen;
        if name.ends_with('/') {
            continue;
        }
        if name.starts_with('/') || name.split('/').any(|c| c == ".." || c.contains(':')) {
            return Err(format!("unsafe path in archive: {name}"));
        }
        total += usize_;
        if total > 256 << 20 {
            return Err("archive too large".into());
        }
        let data_at = local + 30 + rd16(local + 26)? + rd16(local + 28)?;
        let raw = zip.get(data_at..data_at + csize).ok_or("damaged zip entry")?;
        let bytes = match method {
            0 => raw.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(raw, usize_.max(1)).map_err(|_| format!("cannot unpack {name}"))?,
            m => return Err(format!("unsupported compression {m} for {name}")),
        };
        out.push((name, bytes));
    }
    Ok(out)
}

fn new_id() -> String {
    let mut b = [0u8; 16];
    let _ = getrandom::fill(&mut b);
    b.iter().flat_map(|x| [x >> 4, x & 15]).map(|n| (b'a' + n) as char).collect()
}

/// Install (or update) from .crx/.zip bytes. Returns the extension's name.
pub fn install_bytes(data: &[u8], id: Option<&str>) -> Result<String, String> {
    install_files(unzip(crx_zip(data)?)?, id, None, false)
}

/// Load an unpacked extension folder (developer mode). Loading the same folder again updates it.
pub fn load_folder(path: &Path) -> Result<String, String> {
    let files = read_folder(path)?;
    let source = path.to_string_lossy().to_string();
    let id = all().into_iter().find(|e| e.source.as_deref() == Some(source.as_str())).map(|e| e.id);
    install_files(files, id.as_deref(), Some(source), false)
}

/// Reload an unpacked extension from its folder.
pub fn reload(id: &str) -> Result<String, String> {
    let e = get(id).ok_or("extension not found")?;
    let src = e.source.ok_or("only extensions loaded from a folder can be reloaded")?;
    install_files(read_folder(Path::new(&src))?, Some(id), Some(src), false)
}

fn read_folder(root: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    if !root.join("manifest.json").is_file() {
        return Err("That folder has no manifest.json".into());
    }
    let mut out = Vec::new();
    let mut total = 0usize;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten() {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || name == "node_modules" {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
            } else {
                let bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
                total += bytes.len();
                if total > 256 << 20 {
                    return Err("folder too large".into());
                }
                let rel = p.strip_prefix(root).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
                out.push((rel, bytes));
            }
        }
    }
    Ok(out)
}

/// Create or update an extension made in Xenon's editor: content script + style for some sites.
pub fn save_custom(id: Option<&str>, name: &str, matches: &[String], js: &str, css: &str, run_at: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give your extension a name".into());
    }
    let matches: Vec<String> = matches.iter().map(|m| m.trim().to_string()).filter(|m| !m.is_empty()).collect();
    if matches.is_empty() {
        return Err("Say which sites it runs on, e.g. *://*.example.com/*".into());
    }
    for m in &matches {
        if m != "<all_urls>" && !m.contains("://") {
            return Err(format!("“{m}” is not a match pattern (try *://{m}/*)"));
        }
    }
    let run_at = if ["document_start", "document_end", "document_idle"].contains(&run_at) { run_at } else { "document_idle" };
    let version = id.and_then(get).and_then(|e| e.manifest["version"].as_str().and_then(|v| v.rsplit('.').next()?.parse::<u32>().ok())).map_or(1, |n| n + 1);
    let mut cs = json!({"matches": matches, "run_at": run_at, "js": ["script.js"]});
    if !css.trim().is_empty() {
        cs["css"] = json!(["style.css"]);
    }
    let manifest = json!({
        "manifest_version": 3, "name": name, "version": format!("1.0.{version}"), "description": "Made in Xenon",
        "permissions": ["storage"], "content_scripts": [cs],
    });
    let files = vec![
        ("manifest.json".to_string(), serde_json::to_vec_pretty(&manifest).unwrap_or_default()),
        ("script.js".to_string(), js.as_bytes().to_vec()),
        ("style.css".to_string(), css.as_bytes().to_vec()),
    ];
    install_files(files, id, None, true)
}

/// The editor's view of an extension made in Xenon.
pub fn custom_source(id: &str) -> Option<J> {
    let e = get(id).filter(|e| e.custom)?;
    let cs = &e.manifest["content_scripts"][0];
    let read = |f: &str| e.file(f).and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    Some(json!({"id": e.id, "name": e.manifest["name"], "matches": cs["matches"], "run_at": cs["run_at"], "js": read("script.js"), "css": read("style.css")}))
}

fn install_files(files: Vec<(String, Vec<u8>)>, id: Option<&str>, source: Option<String>, custom: bool) -> Result<String, String> {
    // Some archives wrap everything in one folder.
    let prefix = if files.iter().any(|(n, _)| n == "manifest.json") {
        String::new()
    } else {
        files.iter().find(|(n, _)| n.ends_with("/manifest.json") && n.matches('/').count() == 1).map(|(n, _)| n.trim_end_matches("manifest.json").to_string()).ok_or("no manifest.json in the archive")?
    };
    let manifest: J = files.iter().find(|(n, _)| *n == format!("{prefix}manifest.json")).and_then(|(_, b)| serde_json::from_slice(b.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(b)).ok()).ok_or("manifest.json is not valid JSON")?;
    if !manifest["name"].is_string() || !manifest["version"].is_string() {
        return Err("manifest.json needs a name and a version".into());
    }
    let mut list = all();
    // Same Web Store ID, or same name for a file install, updates in place (keeps its storage).
    let id = id.map(String::from).or_else(|| (!custom && source.is_none()).then(|| list.iter().find(|e| e.manifest["name"] == manifest["name"] && e.source.is_none() && !e.custom).map(|e| e.id.clone())).flatten()).unwrap_or_else(new_id);
    let dir = root().join(&id);
    let _ = std::fs::remove_dir_all(&dir);
    for (name, bytes) in &files {
        let Some(rel) = name.strip_prefix(&prefix) else { continue };
        if rel.split('/').any(|c| c == ".." || c.contains(':')) {
            continue;
        }
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    }
    let fresh = !list.iter().any(|e| e.id == id);
    let enabled = list.iter().find(|e| e.id == id).is_none_or(|e| e.enabled);
    list.retain(|e| e.id != id);
    list.push(Ext { id: id.clone(), enabled, dir, manifest: J::Null, messages: J::Null, source, custom });
    save_index(&list);
    let ext = get(&id).ok_or("installed extension could not be read")?;
    let name = ext.text("name");
    let reason = if fresh { "install" } else { "update" };
    if enabled {
        notify(move || changed(&id, Some(reason)));
    }
    Ok(name)
}

pub fn set_enabled(id: &str, on: bool) {
    let mut list = all();
    for e in list.iter_mut().filter(|e| e.id == id) {
        e.enabled = on;
    }
    save_index(&list);
    let id = id.to_string();
    notify(move || changed(&id, on.then_some("startup")));
}

pub fn remove(id: &str) {
    let mut list = all();
    list.retain(|e| e.id != id);
    save_index(&list);
    let _ = std::fs::remove_dir_all(root().join(id));
    let _ = std::fs::remove_file(root().join("storage").join(format!("{id}.json")));
    let id = id.to_string();
    notify(move || changed(&id, None));
}

/// Run on the UI thread (not in unit tests, where CEF is not running).
fn notify(f: impl FnOnce() + Send + 'static) {
    #[cfg(not(test))]
    on_ui(f);
    #[cfg(test)]
    drop(f);
}

/// After install, update, enable, disable or removal (UI thread).
fn changed(id: &str, start_reason: Option<&str>) {
    stop_background(id);
    if let (Some(reason), Some(e)) = (start_reason, get(id).filter(|e| e.enabled)) {
        start_background(&e, reason);
    }
    crate::inject::push_all();
    shell::refresh_all();
}

/// For xenon://extensions.
pub fn list_json() -> J {
    J::Array(
        all()
            .iter()
            .map(|e| {
                json!({
                    "id": e.id, "name": e.text("name"), "version": e.manifest["version"], "description": e.text("description"),
                    "enabled": e.enabled, "icon": e.icon().map(|i| format!("{}{}", e.origin(), i.trim_start_matches('/'))),
                    "options": e.options_page().map(|p| format!("{}{}", e.origin(), p.trim_start_matches('/'))),
                    "permissions": e.permissions(), "unsupported": e.unsupported(), "mv": e.manifest["manifest_version"],
                    "custom": e.custom, "unpacked": e.source.is_some(),
                })
            })
            .collect(),
    )
}

// ---------------------------------------------------------------- Match patterns

/// Chrome match pattern semantics: "<all_urls>", "*://*.example.com/path*", "file:///*".
pub fn pattern_matches(pattern: &str, url: &str) -> bool {
    if pattern == "<all_urls>" {
        return ["http://", "https://", "file://", "ftp://"].iter().any(|s| url.starts_with(s));
    }
    let (Some((ps, prest)), Some((us_, urest))) = (pattern.split_once("://"), url.split_once("://")) else { return false };
    let scheme_ok = if ps == "*" { us_ == "http" || us_ == "https" } else { ps == us_ };
    if !scheme_ok {
        return false;
    }
    let (ph, pp) = prest.split_once('/').map_or((prest, ""), |(h, p)| (h, p));
    let (uh, up) = urest.split_once('/').map_or((urest, ""), |(h, p)| (h, p));
    let uh = uh.rsplit('@').next().unwrap_or(uh);
    let uh = uh.split(':').next().unwrap_or(uh).to_ascii_lowercase();
    let ph = ph.split(':').next().unwrap_or(ph).to_ascii_lowercase();
    let host_ok = ph == "*" || ph == uh || ph.strip_prefix("*.").is_some_and(|d| uh == d || uh.ends_with(&format!(".{d}")));
    host_ok && glob(pp, up.split('#').next().unwrap_or(""))
}

/// `*` matches any run of characters.
fn glob(p: &str, s: &str) -> bool {
    let parts: Vec<&str> = p.split('*').collect();
    if parts.len() == 1 {
        return p == s;
    }
    let mut rest = s;
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            let Some(r) = rest.strip_prefix(part) else { return false };
            rest = r;
        } else if i == parts.len() - 1 {
            return rest.ends_with(part);
        } else {
            let Some(k) = rest.find(part) else { return false };
            rest = &rest[k + part.len()..];
        }
    }
    true
}

// ---------------------------------------------------------------- Content scripts (browser side)

/// The content scripts the renderer should know about for a browser of this kind.
pub fn content_scripts(kind: Kind) -> J {
    if kind != Kind::Normal {
        return json!([]); // never in private or Tor windows
    }
    let read = |e: &Ext, v: &J| -> String {
        v.as_array().into_iter().flatten().filter_map(|f| f.as_str()).filter_map(|f| e.file(f)).filter_map(|p| std::fs::read_to_string(p).ok()).collect::<Vec<_>>().join("\n;\n")
    };
    J::Array(
        all()
            .into_iter()
            .filter(|e| e.enabled && e.manifest["content_scripts"].is_array())
            .map(|e| {
                let scripts: Vec<J> = e.manifest["content_scripts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|cs| {
                        json!({
                            "m": cs["matches"], "x": cs["exclude_matches"], "run_at": cs["run_at"].as_str().unwrap_or("document_idle"),
                            "all_frames": cs["all_frames"].as_bool().unwrap_or(false), "js": read(&e, &cs["js"]), "css": read(&e, &cs["css"]),
                        })
                    })
                    .collect();
                json!({"id": e.id, "manifest": {"name": e.manifest["name"], "version": e.manifest["version"], "manifest_version": e.manifest["manifest_version"]}, "messages": e.messages, "scripts": scripts})
            })
            .collect(),
    )
}

// ---------------------------------------------------------------- Content scripts (renderer side)

thread_local! {
    /// request id -> (context, callback) awaiting a reply from the browser process.
    static PENDING: RefCell<HashMap<i32, (V8Context, V8Value)>> = RefCell::new(HashMap::new());
    /// (frame id, extension id) -> (context, event dispatcher of that extension's content scripts).
    static LISTENERS: RefCell<HashMap<(String, String), (V8Context, V8Value)>> = RefCell::new(HashMap::new());
    static NEXT_REQ: RefCell<i32> = const { RefCell::new(1) };
}

const RUNNER: &str = r#"
const __xenonRun = (when, css, fn) => {
  const style = () => { if (!css) return; const s = document.createElement('style'); s.textContent = css; (document.head || document.documentElement).appendChild(s); };
  const ready = f => { if (document.documentElement) f(); else new MutationObserver((_, o) => { if (document.documentElement) { o.disconnect(); f(); } }).observe(document, {childList: true}); };
  const run = () => { try { fn(); } catch (e) { console.error(e); } };
  ready(style);
  if (when === 'document_start') ready(run);
  else if (when === 'document_end') { if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', run, {once: true}); else run(); }
  else { if (document.readyState === 'complete') setTimeout(run, 0); else addEventListener('DOMContentLoaded', () => setTimeout(run, 0), {once: true}); }
};
"#;

/// Inject the matching content scripts of every extension into this frame's new context.
pub fn inject(ctx: &mut V8Context, frame: &mut Frame, cfg: &J, url: &str) {
    let main = frame.is_main() == 1;
    for e in cfg.as_array().into_iter().flatten() {
        let id = e["id"].as_str().unwrap_or("");
        let mut body = String::new();
        for s in e["scripts"].as_array().into_iter().flatten() {
            let hit = |k: &str| s[k].as_array().into_iter().flatten().filter_map(|p| p.as_str()).any(|p| pattern_matches(p, url));
            if !(main || s["all_frames"].as_bool() == Some(true)) || !hit("m") || hit("x") {
                continue;
            }
            body.push_str(&format!("__xenonRun({},{},function(){{\n{}\n}});\n", json!(s["run_at"]), json!(s["css"]), s["js"].as_str().unwrap_or("")));
        }
        if body.is_empty() {
            continue;
        }
        // The bridge is an argument, so only this extension's scripts can reach it.
        let code = format!(
            "(function(__bridge, __info){{\n{CHROME_JS}\n{RUNNER}\nconst __i = JSON.parse(__info); __i.where = 'content';\n\
             const __x = __xenonMakeChrome((op, p) => new Promise(r => __bridge(JSON.stringify(Object.assign({{op}}, p)), v => r(JSON.parse(v)))), __i);\n\
             __bridge('{{\"op\":\"listen\"}}', v => __x.dispatch(JSON.parse(v)));\n\
             const chrome = __x.chrome, browser = __x.chrome;\n{body}\n}})"
        );
        let mut ret = None;
        let mut exc = None;
        if ctx.eval(Some(&cs(&code)), Some(&cs(&format!("xenon://ext-{id}/content.js"))), 1, Some(&mut ret), Some(&mut exc)) != 1 {
            continue;
        }
        let Some(f) = ret.filter(|v| v.is_function() == 1) else { continue };
        let mut handler = Bridge::new(id.to_string(), frame.clone());
        let bridge = v8_value_create_function(Some(&cs("bridge")), Some(&mut handler));
        let info = v8_value_create_string(Some(&cs(&json!({"id": id, "manifest": e["manifest"], "messages": e["messages"]}).to_string())));
        ctx.enter();
        f.execute_function(None, Some(&[bridge, info]));
        ctx.exit();
    }
}

wrap_v8_handler! {
    struct Bridge {
        ext: String,
        frame: Frame,
    }

    impl V8Handler {
        fn execute(&self, _name: Option<&CefString>, _object: Option<&mut V8Value>, arguments: Option<&[Option<V8Value>]>, _retval: Option<&mut Option<V8Value>>, _exception: Option<&mut CefString>) -> ::std::os::raw::c_int {
            let args = arguments.unwrap_or(&[]);
            let text = args.first().cloned().flatten().filter(|v| v.is_string() == 1).map(|v| us(&v.string_value())).unwrap_or_default();
            let cb = args.get(1).cloned().flatten().filter(|v| v.is_function() == 1);
            let Some(ctx) = v8_context_get_current_context() else { return 1 };
            if text == r#"{"op":"listen"}"# {
                if let Some(cb) = cb {
                    LISTENERS.with(|l| l.borrow_mut().insert((us(&self.frame.identifier()), self.ext.clone()), (ctx, cb)));
                }
                return 1;
            }
            let req = NEXT_REQ.with(|n| { let r = *n.borrow(); *n.borrow_mut() += 1; r });
            if let Some(cb) = cb {
                PENDING.with(|p| p.borrow_mut().insert(req, (ctx, cb)));
            }
            if let Some(mut msg) = process_message_create(Some(&cs(MSG_FROM_CONTENT))) {
                if let Some(a) = msg.argument_list() {
                    a.set_string(0, Some(&cs(&self.ext)));
                    a.set_int(1, req);
                    a.set_string(2, Some(&cs(&text)));
                }
                self.frame.send_process_message(ProcessId::BROWSER, Some(&mut msg));
            }
            1
        }
    }
}

fn call_js(ctx: &V8Context, f: &V8Value, arg: &str) {
    ctx.enter();
    f.execute_function(None, Some(&[v8_value_create_string(Some(&cs(arg)))]));
    ctx.exit();
}

/// Replies and events for content scripts, in the renderer process.
pub fn renderer_message(_browser: &Browser, frame: Option<&mut Frame>, name: &str, m: &mut ProcessMessage) -> bool {
    let Some(a) = m.argument_list() else { return false };
    match name {
        MSG_REPLY => {
            if let Some((ctx, f)) = PENDING.with(|p| p.borrow_mut().remove(&a.int(0))) {
                call_js(&ctx, &f, &us(&a.string(1)));
            }
            true
        }
        MSG_EVENT => {
            let Some(frame) = frame else { return true };
            let key = (us(&frame.identifier()), us(&a.string(0)));
            if let Some((ctx, f)) = LISTENERS.with(|l| l.borrow().get(&key).cloned()) {
                call_js(&ctx, &f, &us(&a.string(1)));
            }
            true
        }
        _ => false,
    }
}

pub fn context_released(frame: &Frame) {
    let fid = us(&frame.identifier());
    LISTENERS.with(|l| l.borrow_mut().retain(|(f, _), _| *f != fid));
    PENDING.with(|p| p.borrow_mut().retain(|_, (ctx, _)| ctx.frame().is_some_and(|f| us(&f.identifier()) != fid)));
}

// ---------------------------------------------------------------- Messaging (browser side)

/// Where a reply to a message goes.
#[derive(Clone)]
enum ReplyTo {
    /// A content script request: (browser id, frame id, request id).
    Content(i32, String, i32),
    /// An extension page request: (browser id, request id).
    Page(i32, i64),
}

struct Pending {
    to: ReplyTo,
    /// Receivers that have not answered yet; the first real answer wins.
    waiting: usize,
}

static MESSAGES: Mutex<Option<HashMap<u64, Pending>>> = Mutex::new(None);
static NEXT_MSG: Mutex<u64> = Mutex::new(1);

fn reply(to: &ReplyTo, value: J) {
    reply_payload(to, json!({"result": value}));
}

fn reply_payload(to: &ReplyTo, payload: J) {
    let payload = payload.to_string();
    match to {
        ReplyTo::Content(bid, fid, req) => {
            let Some(b) = shell::browser_by_id(*bid) else { return };
            let (Some(f), Some(mut msg)) = (b.frame_by_identifier(Some(&cs(fid))), process_message_create(Some(&cs(MSG_REPLY)))) else { return };
            if let Some(a) = msg.argument_list() {
                a.set_int(0, *req);
                a.set_string(1, Some(&cs(&payload)));
            }
            f.send_process_message(ProcessId::RENDERER, Some(&mut msg));
        }
        ReplyTo::Page(bid, req) => {
            let b = shell::browser_by_id(*bid).or_else(|| bg_browser_by_id(*bid));
            if let Some(f) = b.and_then(|b| b.main_frame()) {
                f.execute_java_script(Some(&cs(&format!("window.__xenonExt&&__xenonExt.resolve({req},{payload})"))), None, 0);
            }
        }
    }
}

/// Deliver a message to `targets` (extension pages and/or a tab's content scripts) and wait for one answer.
fn route_message(id: &str, message: &J, sender: J, to: ReplyTo, pages: bool, tab: Option<Browser>) {
    let mid = {
        let mut n = NEXT_MSG.lock().unwrap();
        *n += 1;
        *n
    };
    let event = json!({"type": "message", "message": message, "sender": sender, "reply_id": mid});
    let mut count = 0;
    if pages {
        count += dispatch_to_pages(id, &event, Some(&to));
    }
    if let Some(t) = tab {
        send_event_to_tab(&t, id, &event);
        count += 1;
    }
    if count == 0 {
        reply(&to, J::Null);
        return;
    }
    MESSAGES.lock().unwrap().get_or_insert_with(HashMap::new).insert(mid, Pending { to, waiting: count });
}

fn answer(mid: u64, value: Option<J>) {
    let mut guard = MESSAGES.lock().unwrap();
    let map = guard.get_or_insert_with(HashMap::new);
    let Some(p) = map.get_mut(&mid) else { return };
    match value {
        Some(v) => {
            let to = map.remove(&mid).map(|p| p.to);
            drop(guard);
            if let Some(to) = to {
                reply(&to, v);
            }
        }
        None => {
            p.waiting = p.waiting.saturating_sub(1);
            if p.waiting == 0 {
                let to = map.remove(&mid).map(|p| p.to);
                drop(guard);
                if let Some(to) = to {
                    reply(&to, J::Null);
                }
            }
        }
    }
}

/// Run `event` in the extension's pages (background, popup, open option pages). Returns how many.
fn dispatch_to_pages(id: &str, event: &J, except: Option<&ReplyTo>) -> usize {
    let skip = match except {
        Some(ReplyTo::Page(bid, _)) => Some(*bid),
        _ => None,
    };
    let js = format!("window.__xenonExt&&__xenonExt.dispatch({event})");
    let mut n = 0;
    for b in ext_page_browsers(id) {
        if Some(b.identifier()) == skip {
            continue;
        }
        if let Some(f) = b.main_frame() {
            f.execute_java_script(Some(&cs(&js)), None, 0);
            n += 1;
        }
    }
    n
}

fn send_event_to_tab(b: &Browser, id: &str, event: &J) {
    let (Some(f), Some(mut msg)) = (b.main_frame(), process_message_create(Some(&cs(MSG_EVENT)))) else { return };
    if let Some(a) = msg.argument_list() {
        a.set_string(0, Some(&cs(id)));
        a.set_string(1, Some(&cs(&event.to_string())));
    }
    f.send_process_message(ProcessId::RENDERER, Some(&mut msg));
}

/// Browsers showing this extension's pages: its background, an open popup, option pages in tabs.
fn ext_page_browsers(id: &str) -> Vec<Browser> {
    let origin = format!("xenon://ext-{id}/");
    let mut v: Vec<Browser> = BG.with(|bg| bg.borrow().get(id).cloned()).into_iter().collect();
    v.extend(shell::all_browsers().into_iter().filter(|b| b.main_frame().is_some_and(|f| us(&f.url()).starts_with(&origin))));
    v
}

/// A message from a content script (browser process).
pub fn from_renderer(browser: &Browser, frame: Option<&mut Frame>, m: &mut ProcessMessage) -> bool {
    if us(&m.name()) != MSG_FROM_CONTENT {
        return false;
    }
    let (Some(a), Some(frame)) = (m.argument_list(), frame) else { return true };
    let id = us(&a.string(0));
    let req = a.int(1);
    let arg: J = serde_json::from_str(&us(&a.string(2))).unwrap_or(J::Null);
    // Only installed, enabled extensions with content scripts, and only in normal windows.
    if get(&id).is_none_or(|e| !e.enabled) || shell::kind_of_browser(browser) != Kind::Normal {
        return true;
    }
    let to = ReplyTo::Content(browser.identifier(), us(&frame.identifier()), req);
    let tab = shell::tab_of(browser).and_then(|(_, t)| shell::tab_json(t));
    let sender = json!({"id": id, "tab": tab, "frameId": if frame.is_main() == 1 { 0 } else { 1 }, "url": us(&frame.url()), "origin": settings_origin(&us(&frame.url()))});
    match arg["op"].as_str().unwrap_or("") {
        "runtime.sendMessage" => route_message(&id, &arg["message"], sender, to, true, None),
        "runtime.reply" => answer(arg["to"].as_u64().unwrap_or(0), (arg["none"] != true).then(|| arg["value"].clone())),
        op => {
            match common_op(&id, op, &arg) {
                Ok(v) => reply(&to, v),
                Err(e) => reply_payload(&to, json!({"error": e})),
            }
        }
    }
    true
}

fn settings_origin(url: &str) -> String {
    url.split('/').take(3).collect::<Vec<_>>().join("/")
}

/// Operations both content scripts and pages may use.
fn common_op(id: &str, op: &str, arg: &J) -> Result<J, String> {
    match op {
        "storage.get" => Ok(storage_get(id, area(arg), &arg["keys"])),
        "storage.set" => storage_set(id, area(arg), &arg["items"]).map(|_| J::Null),
        "storage.remove" => storage_remove(id, area(arg), &arg["keys"]).map(|_| J::Null),
        "storage.clear" => storage_remove(id, area(arg), &J::Null).map(|_| J::Null),
        "storage.bytes" => Ok(json!(storage_area(id, area(arg)).to_string().len())),
        "runtime.openOptionsPage" => {
            let e = get(id).ok_or("extension not found")?;
            let page = e.options_page().ok_or("this extension has no options page")?;
            shell::open_url(&format!("{}{}", e.origin(), page.trim_start_matches('/')));
            Ok(J::Null)
        }
        _ => Err(format!("{op} is not available in Xenon")),
    }
}

// ---------------------------------------------------------------- Storage

static STORE: Mutex<Option<HashMap<String, J>>> = Mutex::new(None);

fn area(arg: &J) -> &str {
    match arg["area"].as_str().unwrap_or("local") {
        "sync" => "sync",
        "session" => "session",
        "managed" => "managed",
        _ => "local",
    }
}

fn storage_file(id: &str) -> PathBuf {
    root().join("storage").join(format!("{id}.json"))
}

fn storage_area(id: &str, area: &str) -> J {
    let mut g = STORE.lock().unwrap();
    let all = g.get_or_insert_with(HashMap::new).entry(id.to_string()).or_insert_with(|| read_json(&storage_file(id)).unwrap_or(json!({})));
    all[area].clone().as_object().cloned().map(J::Object).unwrap_or(json!({}))
}

fn storage_get(id: &str, area: &str, keys: &J) -> J {
    let data = storage_area(id, area);
    let obj = data.as_object().cloned().unwrap_or_default();
    match keys {
        J::Null => J::Object(obj),
        J::String(k) => J::Object(obj.get(k).map(|v| Map::from_iter([(k.clone(), v.clone())])).unwrap_or_default()),
        J::Array(ks) => J::Object(ks.iter().filter_map(|k| k.as_str()).filter_map(|k| obj.get(k).map(|v| (k.to_string(), v.clone()))).collect()),
        J::Object(defaults) => J::Object(defaults.iter().map(|(k, d)| (k.clone(), obj.get(k).cloned().unwrap_or_else(|| d.clone()))).collect()),
        _ => json!({}),
    }
}

fn write_area(id: &str, area: &str, new: Map<String, J>, changes: Map<String, J>) -> Result<(), String> {
    if area == "managed" {
        return Err("managed storage is read-only".into());
    }
    let snapshot = {
        let mut g = STORE.lock().unwrap();
        let all = g.get_or_insert_with(HashMap::new).entry(id.to_string()).or_insert_with(|| json!({}));
        all[area] = J::Object(new);
        all.clone()
    };
    if area != "session" {
        let mut persist = snapshot;
        if let Some(o) = persist.as_object_mut() {
            o.remove("session");
        }
        let bytes = persist.to_string();
        if bytes.len() > 64 << 20 {
            return Err("storage quota exceeded".into());
        }
        std::fs::write(storage_file(id), bytes).map_err(|e| e.to_string())?;
    }
    if !changes.is_empty() {
        let event = json!({"type": "storage", "area": area, "changes": changes});
        let id = id.to_string();
        on_ui(move || {
            dispatch_to_pages(&id, &event, None);
            for (b, kind) in shell::page_browsers() {
                if kind == Kind::Normal {
                    send_event_to_tab(&b, &id, &event);
                }
            }
        });
    }
    Ok(())
}

fn storage_set(id: &str, area: &str, items: &J) -> Result<(), String> {
    let mut obj = storage_area(id, area).as_object().cloned().unwrap_or_default();
    let mut changes = Map::new();
    for (k, v) in items.as_object().into_iter().flatten() {
        let old = obj.insert(k.clone(), v.clone());
        if old.as_ref() != Some(v) {
            changes.insert(k.clone(), json!({"oldValue": old, "newValue": v}));
        }
    }
    write_area(id, area, obj, changes)
}

fn storage_remove(id: &str, area: &str, keys: &J) -> Result<(), String> {
    let mut obj = storage_area(id, area).as_object().cloned().unwrap_or_default();
    let names: Vec<String> = match keys {
        J::Null => obj.keys().cloned().collect(),
        J::String(s) => vec![s.clone()],
        J::Array(a) => a.iter().filter_map(|k| k.as_str().map(String::from)).collect(),
        _ => vec![],
    };
    let mut changes = Map::new();
    for k in names {
        if let Some(old) = obj.remove(&k) {
            changes.insert(k, json!({"oldValue": old}));
        }
    }
    write_area(id, area, obj, changes)
}

// ---------------------------------------------------------------- Extension pages (background, popup, options)

/// Toolbar state set through chrome.action (per extension, all tabs).
static ACTION: Mutex<Option<HashMap<String, J>>> = Mutex::new(None);

pub fn action_state(id: &str) -> J {
    ACTION.lock().unwrap().get_or_insert_with(HashMap::new).get(id).cloned().unwrap_or(json!({}))
}

/// Toolbar buttons for xenon://ui.
pub fn toolbar_json() -> J {
    J::Array(
        all()
            .into_iter()
            .filter(|e| e.enabled && e.has_action())
            .map(|e| {
                let st = action_state(&e.id);
                let icon = st["icon"].as_str().map(String::from).or_else(|| e.icon());
                json!({
                    "id": e.id,
                    "title": st["title"].as_str().map(String::from).unwrap_or_else(|| { let t = e.action()["default_title"].as_str().unwrap_or(""); if t.is_empty() { e.text("name") } else { t.to_string() } }),
                    "icon": icon.map(|i| format!("{}{}", e.origin(), i.trim_start_matches('/'))),
                    "badge": st["badge"], "badge_color": st["badge_color"],
                })
            })
            .collect(),
    )
}

/// The popup page of an extension's toolbar button, if it has one.
pub fn popup_url(id: &str) -> Option<String> {
    let e = get(id)?;
    let st = action_state(id);
    let p = st["popup"].as_str().map(String::from).or_else(|| e.action()["default_popup"].as_str().map(String::from)).filter(|p| !p.is_empty())?;
    Some(format!("{}{}", e.origin(), p.trim_start_matches('/')))
}

/// A toolbar button without a popup was clicked.
pub fn action_clicked(id: &str, tab: Option<J>) {
    dispatch_to_pages(id, &json!({"type": "action.clicked", "tab": tab}), None);
}

/// Tab events for extension pages.
pub fn tab_event(kind: &str, tab: J, change: J) {
    let event = json!({"type": format!("tabs.{kind}"), "tab": tab, "change": change});
    for e in all().into_iter().filter(|e| e.enabled) {
        dispatch_to_pages(&e.id, &event, None);
    }
}

/// The API of extension pages: `POST xenon://ext-<id>/api/ext`. Runs on the UI thread.
pub fn page_api(id: &str, browser_id: i32, arg: &J) -> J {
    let Some(e) = get(id).filter(|e| e.enabled) else { return json!({"error": "extension is disabled"}) };
    let req = arg["req"].as_i64().unwrap_or(0);
    let to = ReplyTo::Page(browser_id, req);
    let ok = |v: J| json!({"result": v});
    match arg["op"].as_str().unwrap_or("") {
        "ready" => {
            // The background page has loaded: tell it why it started.
            let reason = BG_REASON.with(|r| r.borrow_mut().remove(id));
            if let Some(reason) = reason {
                let ev = if reason == "startup" { json!({"type": "startup"}) } else { json!({"type": "installed", "reason": reason}) };
                if let Some(f) = bg_browser_by_id(browser_id).and_then(|b| b.main_frame()) {
                    f.execute_java_script(Some(&cs(&format!("window.__xenonExt&&__xenonExt.dispatch({ev})"))), None, 0);
                }
            }
            ok(J::Null)
        }
        "runtime.sendMessage" => {
            let sender = json!({"id": id, "url": e.origin(), "origin": format!("xenon://ext-{id}")});
            route_message(id, &arg["message"], sender, to, true, None);
            json!({"async": true})
        }
        "runtime.reply" => {
            answer(arg["to"].as_u64().unwrap_or(0), (arg["none"] != true).then(|| arg["value"].clone()));
            ok(J::Null)
        }
        "runtime.reload" => {
            changed(id, Some("update"));
            ok(J::Null)
        }
        "tabs.sendMessage" => {
            let Some((_, b)) = arg["tabId"].as_u64().and_then(|t| shell::tab_browser(t as u32)) else { return json!({"error": "no such tab"}) };
            let sender = json!({"id": id, "url": e.origin(), "origin": format!("xenon://ext-{id}")});
            route_message(id, &arg["message"], sender, to, false, Some(b));
            json!({"async": true})
        }
        "tabs.query" => ok(J::Array(shell::tabs_json().into_iter().filter(|t| tab_matches(t, &arg["q"])).collect())),
        "tabs.get" => arg["tabId"].as_u64().and_then(|t| shell::tab_json(t as u32)).map(ok).unwrap_or_else(|| json!({"error": "no such tab"})),
        "tabs.create" => {
            let url = resolve_url(&e, arg["p"]["url"].as_str().unwrap_or(""));
            let t = shell::ext_new_tab(&url, arg["p"]["active"].as_bool().unwrap_or(true));
            ok(t.and_then(shell::tab_json).unwrap_or(J::Null))
        }
        "tabs.update" => {
            let t = arg["tabId"].as_u64().map(|t| t as u32).or_else(shell::active_tab_id);
            let Some(t) = t else { return json!({"error": "no such tab"}) };
            if let Some(u) = arg["p"]["url"].as_str() {
                shell::navigate_tab(t, &resolve_url(&e, u));
            }
            if arg["p"]["active"] == true {
                shell::focus_tab(t);
            }
            ok(shell::tab_json(t).unwrap_or(J::Null))
        }
        "tabs.reload" => {
            let t = arg["tabId"].as_u64().map(|t| t as u32).or_else(shell::active_tab_id);
            if let Some((_, b)) = t.and_then(shell::tab_browser) {
                b.reload();
            }
            ok(J::Null)
        }
        "tabs.remove" => {
            for t in arg["tabIds"].as_array().into_iter().flatten().filter_map(|t| t.as_u64()) {
                shell::close_tab_id(t as u32);
            }
            ok(J::Null)
        }
        "windows.getCurrent" => ok(json!({"id": shell::active_window_id().unwrap_or(0), "focused": true, "type": "normal", "incognito": false, "state": "normal"})),
        "scripting.executeScript" | "scripting.insertCSS" => {
            let t = arg["tabId"].as_u64().map(|t| t as u32).or_else(shell::active_tab_id);
            let Some((_, b)) = t.and_then(shell::tab_browser) else { return json!({"error": "no such tab"}) };
            let css = arg["css"].as_str().map(String::from);
            let files: String = arg["files"].as_array().into_iter().flatten().filter_map(|f| f.as_str()).filter_map(|f| e.file(f)).filter_map(|p| std::fs::read_to_string(p).ok()).collect::<Vec<_>>().join("\n;\n");
            let code = if arg["op"] == "scripting.insertCSS" {
                let css = css.unwrap_or(files);
                format!("(function(c){{var s=document.createElement('style');s.textContent=c;(document.head||document.documentElement).appendChild(s);}})({})", json!(css))
            } else {
                arg["code"].as_str().map(String::from).unwrap_or(files)
            };
            if let Some(f) = b.main_frame() {
                f.execute_java_script(Some(&cs(&code)), Some(&cs(&format!("xenon://ext-{id}/script.js"))), 1);
            }
            // shortcut: results of injected scripts are not returned; return them via a reply message if an extension needs them.
            ok(json!([{"frameId": 0, "result": J::Null}]))
        }
        "action.set" => {
            let mut g = ACTION.lock().unwrap();
            let st = g.get_or_insert_with(HashMap::new).entry(id.to_string()).or_insert_with(|| json!({}));
            for (k, v) in arg.as_object().into_iter().flatten().filter(|(k, _)| ["badge", "badge_color", "title", "icon", "popup", "enabled"].contains(&k.as_str())) {
                st[k] = v.clone();
            }
            drop(g);
            shell::refresh_all();
            ok(J::Null)
        }
        "action.get" => ok(action_state(id)[arg["key"].as_str().unwrap_or("")].clone()),
        "action.openPopup" => {
            shell::open_ext_popup_anywhere(id);
            ok(J::Null)
        }
        "permissions.contains" => {
            let have = e.permissions();
            let want: Vec<&str> = ["permissions", "origins"].iter().flat_map(|k| arg["p"][*k].as_array().into_iter().flatten()).filter_map(|v| v.as_str()).collect();
            ok(json!(want.iter().all(|w| have.iter().any(|h| h == w) && !UNSUPPORTED.contains(w))))
        }
        "permissions.getAll" => ok(json!({"permissions": e.permissions(), "origins": e.manifest["host_permissions"]})),
        "popup.size" => {
            shell::ext_popup_size(browser_id, arg["w"].as_i64().unwrap_or(320) as i32, arg["h"].as_i64().unwrap_or(200) as i32);
            ok(J::Null)
        }
        "popup.close" => {
            shell::ext_popup_close(browser_id);
            ok(J::Null)
        }
        op => match common_op(id, op, arg) {
            Ok(v) => ok(v),
            Err(err) => json!({"error": err}),
        },
    }
}

fn resolve_url(e: &Ext, u: &str) -> String {
    if u.is_empty() {
        return shell::default_new_tab(Kind::Normal);
    }
    if u.contains("://") || u.starts_with("about:") || u.starts_with("data:") {
        u.to_string()
    } else {
        format!("{}{}", e.origin(), u.trim_start_matches('/'))
    }
}

fn tab_matches(t: &J, q: &J) -> bool {
    let eq = |k: &str| q[k].is_null() || q[k] == t[k];
    let window_ok = q["currentWindow"] != true && q["lastFocusedWindow"] != true || shell::active_window_id().is_some_and(|w| t["windowId"] == w);
    let url_ok = match &q["url"] {
        J::Null => true,
        J::String(p) => pattern_matches(p, t["url"].as_str().unwrap_or("")),
        J::Array(ps) => ps.iter().filter_map(|p| p.as_str()).any(|p| pattern_matches(p, t["url"].as_str().unwrap_or(""))),
        _ => false,
    };
    eq("active") && eq("pinned") && eq("windowId") && eq("index") && eq("status") && window_ok && url_ok && (q["title"].is_null() || q["title"] == t["title"])
}

/// Files served for `xenon://ext-<id>/<path>`: (mime, bytes). `from_own_page` = requested by one of
/// the extension's own pages; websites only get the extension's web_accessible_resources.
pub fn serve(id: &str, path: &str, from_own_page: bool) -> Option<(&'static str, Vec<u8>)> {
    let e = get(id).filter(|e| e.enabled)?;
    if path == "__xenon/api.js" {
        let info = json!({"id": e.id, "manifest": e.manifest, "messages": e.messages, "where": "page"});
        return Some(("text/javascript", format!("{CHROME_JS}\n{}", page_glue(&info)).into_bytes()));
    }
    if path == "__xenon/background.html" {
        return Some(("text/html", background_html(&e).into_bytes()));
    }
    if !from_own_page && !web_accessible(&e, path) {
        return None;
    }
    let p = e.file(path)?;
    let bytes = std::fs::read(&p).ok()?;
    let mime = mime_of(&p);
    // Extension pages get the chrome.* API before their own scripts.
    if mime == "text/html" {
        let html = String::from_utf8_lossy(&bytes);
        let tag = r#"<script src="/__xenon/api.js"></script>"#;
        let at = html.find("<head>").map(|i| i + 6).or_else(|| html.find("<html>").map(|i| i + 6)).unwrap_or(0);
        return Some((mime, format!("{}{tag}{}", &html[..at], &html[at..]).into_bytes()));
    }
    Some((mime, bytes))
}

fn web_accessible(e: &Ext, path: &str) -> bool {
    let list = &e.manifest["web_accessible_resources"];
    let patterns: Vec<&str> = list
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|v| match v {
            J::String(s) => vec![s.as_str()],
            J::Object(o) => o.get("resources").and_then(|r| r.as_array()).map(|r| r.iter().filter_map(|x| x.as_str()).collect()).unwrap_or_default(),
            _ => vec![],
        })
        .collect();
    patterns.iter().any(|p| glob(p.trim_start_matches('/'), path))
}

fn mime_of(p: &Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "html" | "htm" => "text/html",
        "js" | "mjs" => "text/javascript",
        "css" => "text/css",
        "json" => "application/json",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "wasm" => "application/wasm",
        "txt" => "text/plain",
        _ => "application/octet-stream",
    }
}

/// The page glue: the page's chrome object, fetch transport, events and async replies.
fn page_glue(info: &J) -> String {
    format!(
        r#"(function(){{
  const info = {info};
  let next = 1; const waiting = {{}};
  const call = (op, p) => {{
    const req = next++;
    return fetch('/api/ext', {{method: 'POST', body: JSON.stringify(Object.assign({{op, req}}, p))}}).then(r => r.json()).then(r => r.async ? new Promise(res => {{ waiting[req] = res; }}) : r);
  }};
  const x = __xenonMakeChrome(call, info);
  window.__xenonExt = {{ dispatch: x.dispatch, resolve: (req, v) => {{ const f = waiting[req]; delete waiting[req]; if (f) f(v); }} }};
  window.chrome = Object.assign(window.chrome || {{}}, x.chrome);
  window.browser = window.chrome;
  // Popups size to their content and close themselves the way extensions expect.
  if (location.search.includes('xenon_popup=1') || window.__xenonPopup) {{
    // The body's box: documentElement is never smaller than the viewport, so it could only grow.
    const size = () => {{ const b = document.body; if (!b) return; const r = b.getBoundingClientRect(), cs = getComputedStyle(b);
      call('popup.size', {{w: Math.ceil(r.right + parseFloat(cs.marginRight || 0)), h: Math.ceil(r.bottom + parseFloat(cs.marginBottom || 0))}}); }};
    addEventListener('load', () => {{ size(); new ResizeObserver(size).observe(document.body); }});
    window.close = () => call('popup.close', {{}});
  }}
  // Service-worker globals the background may expect.
  self.importScripts = (...urls) => {{ for (const u of urls) {{ const r = new XMLHttpRequest(); r.open('GET', new URL(u, location.href), false); r.send(); (0, eval)(r.responseText + '\n//# sourceURL=' + u); }} }};
  if (!self.registration) self.registration = {{ scope: location.origin + '/', showNotification: () => Promise.resolve() }};
  if (!self.clients) self.clients = {{ matchAll: () => Promise.resolve([]), claim: () => Promise.resolve() }};
  self.skipWaiting = () => Promise.resolve();
  // The background tells Xenon it has loaded (Xenon then fires onInstalled / onStartup).
  if (location.pathname === '/__xenon/background.html' || info.manifest.background && info.manifest.background.page && location.pathname === '/' + info.manifest.background.page.replace(/^\//, '')) addEventListener('load', () => call('ready', {{}}));
}})();"#
    )
}

fn background_html(e: &Ext) -> String {
    let b = &e.manifest["background"];
    let mut tags = String::from(r#"<!doctype html><meta charset="utf-8"><script src="/__xenon/api.js"></script>"#);
    if let Some(sw) = b["service_worker"].as_str() {
        let module = if b["type"] == "module" { r#" type="module""# } else { "" };
        tags.push_str(&format!(r#"<script src="/{}"{module}></script>"#, sw.trim_start_matches('/')));
    }
    for s in b["scripts"].as_array().into_iter().flatten().filter_map(|s| s.as_str()) {
        tags.push_str(&format!(r#"<script src="/{}"></script>"#, s.trim_start_matches('/')));
    }
    if let Some(page) = b["page"].as_str() {
        return format!(r#"<!doctype html><meta charset="utf-8"><meta http-equiv="refresh" content="0;url=/{}">"#, page.trim_start_matches('/'));
    }
    tags
}

// ---------------------------------------------------------------- Background hosts

thread_local! {
    static BG: RefCell<HashMap<String, Browser>> = RefCell::new(HashMap::new());
    static BG_REASON: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
}

fn bg_browser_by_id(bid: i32) -> Option<Browser> {
    BG.with(|bg| bg.borrow().values().find(|b| b.identifier() == bid).cloned())
}

pub fn is_background(bid: i32) -> bool {
    bg_browser_by_id(bid).is_some()
}

/// Start every enabled extension's background (UI thread, after startup).
pub fn start_all() {
    for e in all().into_iter().filter(|e| e.enabled) {
        start_background(&e, "startup");
    }
}

fn start_background(e: &Ext, reason: &str) {
    if !e.background() || BG.with(|bg| bg.borrow().contains_key(&e.id)) {
        return;
    }
    BG_REASON.with(|r| r.borrow_mut().insert(e.id.clone(), reason.to_string()));
    if let Some(b) = hidden_browser(&format!("{}__xenon/background.html", e.origin())) {
        BG.with(|bg| bg.borrow_mut().insert(e.id.clone(), b));
    }
}

/// An off-screen browser in the normal profile: no window, no painting beyond one frame a second.
pub fn hidden_browser(url: &str) -> Option<Browser> {
    hidden_browser_in(url, None)
}

/// `None` = the main account's context.
pub fn hidden_browser_in(url: &str, ctx: Option<&mut RequestContext>) -> Option<Browser> {
    let info = WindowInfo { windowless_rendering_enabled: 1, ..Default::default() };
    let settings = BrowserSettings { windowless_frame_rate: 1, ..Default::default() };
    let mut client = BgClient::new(BgRender::new(), BgLife::new());
    browser_host_create_browser_sync(Some(&info), Some(&mut client), Some(&cs(url)), Some(&settings), None, ctx)
}

fn stop_background(id: &str) {
    if let Some(b) = BG.with(|bg| bg.borrow_mut().remove(id)) {
        if let Some(h) = b.host() {
            h.close_browser(1);
        }
    }
}

pub fn stop_all() {
    let ids: Vec<String> = BG.with(|bg| bg.borrow().keys().cloned().collect());
    for id in ids {
        stop_background(&id);
    }
}

wrap_render_handler! {
    struct BgRender;

    impl RenderHandler {
        fn view_rect(&self, _browser: Option<&mut Browser>, rect: Option<&mut Rect>) {
            if let Some(r) = rect {
                *r = Rect { x: 0, y: 0, width: 400, height: 300 };
            }
        }
    }
}

wrap_life_span_handler! {
    struct BgLife;

    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: ::std::os::raw::c_int,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            _user_gesture: ::std::os::raw::c_int,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            // A background page opening a window: open it as a tab instead.
            if let Some(u) = target_url.map(|u| u.to_string()) {
                on_ui(move || { shell::ext_new_tab(&u, true); });
            }
            1
        }
    }
}

wrap_client! {
    struct BgClient {
        render: RenderHandler,
        life: LifeSpanHandler,
    }

    impl Client {
        fn render_handler(&self) -> Option<RenderHandler> { Some(self.render.clone()) }
        fn life_span_handler(&self) -> Option<LifeSpanHandler> { Some(self.life.clone()) }
        fn on_process_message_received(&self, browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _source_process: ProcessId, message: Option<&mut ProcessMessage>) -> ::std::os::raw::c_int {
            if let (Some(b), Some(m)) = (browser, message) {
                crate::translate::on_engine(b, m);
            }
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_patterns() {
        assert!(pattern_matches("<all_urls>", "https://a.example/x"));
        assert!(!pattern_matches("<all_urls>", "xenon://settings/"));
        assert!(pattern_matches("*://*.example.com/*", "https://www.example.com/a?b=1"));
        assert!(pattern_matches("*://*.example.com/*", "http://example.com/"));
        assert!(!pattern_matches("*://*.example.com/*", "https://badexample.com/"));
        assert!(pattern_matches("https://example.com/watch*", "https://example.com/watch?v=1"));
        assert!(!pattern_matches("https://example.com/watch*", "https://example.com/other"));
        assert!(!pattern_matches("https://*/*", "http://a.example/"));
        assert!(pattern_matches("*://*/*", "https://user@a.example:8443/p"));
    }

    #[test]
    fn store_ids() {
        let id = "cjpalhdlnbpafiamejdnhcphjbkeiagm";
        assert_eq!(parse_store_id(id).as_deref(), Some(id));
        assert_eq!(parse_store_id(&format!("https://chromewebstore.google.com/detail/ublock-origin/{id}?hl=en")).as_deref(), Some(id));
        assert_eq!(parse_store_id("https://example.com/"), None);
    }

    #[test]
    fn crx_and_zip() {
        // A zip with one stored file and one deflated file.
        let files: [(&str, Vec<u8>, u16); 2] = [("manifest.json", br#"{"name":"T","version":"1"}"#.to_vec(), 0), ("a/b.js", b"console.log(1);".repeat(20), 8)];
        let mut zip = Vec::new();
        let mut central = Vec::new();
        for (name, data, method) in &files {
            let body = if *method == 8 { miniz_oxide::deflate::compress_to_vec(data, 6) } else { data.clone() };
            let off = zip.len() as u32;
            zip.extend_from_slice(b"PK\x03\x04");
            zip.extend_from_slice(&[20, 0, 0, 0]);
            zip.extend_from_slice(&method.to_le_bytes());
            zip.extend_from_slice(&[0; 8]);
            zip.extend_from_slice(&(body.len() as u32).to_le_bytes());
            zip.extend_from_slice(&(data.len() as u32).to_le_bytes());
            zip.extend_from_slice(&(name.len() as u16).to_le_bytes());
            zip.extend_from_slice(&[0, 0]);
            zip.extend_from_slice(name.as_bytes());
            zip.extend_from_slice(&body);
            central.extend_from_slice(b"PK\x01\x02");
            central.extend_from_slice(&[20, 0, 20, 0, 0, 0]);
            central.extend_from_slice(&method.to_le_bytes());
            central.extend_from_slice(&[0; 8]);
            central.extend_from_slice(&(body.len() as u32).to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&[0; 12]);
            central.extend_from_slice(&off.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }
        let cd_off = zip.len() as u32;
        zip.extend_from_slice(&central);
        zip.extend_from_slice(b"PK\x05\x06");
        zip.extend_from_slice(&[0; 4]);
        zip.extend_from_slice(&2u16.to_le_bytes());
        zip.extend_from_slice(&2u16.to_le_bytes());
        zip.extend_from_slice(&(central.len() as u32).to_le_bytes());
        zip.extend_from_slice(&cd_off.to_le_bytes());
        zip.extend_from_slice(&[0, 0]);
        let out = unzip(&zip).unwrap();
        assert_eq!(out[0].0, "manifest.json");
        assert_eq!(out[1].1, b"console.log(1);".repeat(20));
        // CRX3 = "Cr24", version 3, header length, header, zip.
        let mut crx = b"Cr24".to_vec();
        crx.extend_from_slice(&3u32.to_le_bytes());
        crx.extend_from_slice(&5u32.to_le_bytes());
        crx.extend_from_slice(b"hdr!!");
        crx.extend_from_slice(&zip);
        assert_eq!(crx_zip(&crx).unwrap().len(), zip.len());
        assert!(crx_zip(b"nope").is_err());
        // Archives may not escape their folder.
        let evil = zip.clone();
        let evil = String::from_utf8_lossy(&evil).replace("a/b.js", "../b.j").into_bytes();
        assert!(unzip(&evil).is_err() || unzip(&evil).unwrap().iter().all(|(n, _)| !n.contains("..")));
    }

    #[test]
    fn globs() {
        assert!(glob("images/*", "images/a.png"));
        assert!(glob("*.png", "x/y.png"));
        assert!(!glob("*.png", "x/y.svg"));
        assert!(glob("a*b*c", "aXXbYYc"));
    }

    #[test]
    fn folders_and_custom_extensions() {
        let dir = std::env::temp_dir().join(format!("xenon-ext-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        init(&dir.join("profile"));
        let src = dir.join("myext");
        std::fs::create_dir_all(src.join("js")).unwrap();
        std::fs::write(src.join("manifest.json"), r#"{"manifest_version":3,"name":"Folder Ext","version":"0.1","content_scripts":[{"matches":["<all_urls>"],"js":["js/a.js"]}]}"#).unwrap();
        std::fs::write(src.join("js/a.js"), "1").unwrap();
        std::fs::create_dir_all(src.join(".git")).unwrap();
        std::fs::write(src.join(".git/HEAD"), "x").unwrap();
        assert_eq!(load_folder(&src).unwrap(), "Folder Ext");
        let e = all().into_iter().find(|e| e.source.is_some()).unwrap();
        assert!(e.file("js/a.js").is_some() && e.file(".git/HEAD").is_none());
        std::fs::write(src.join("js/a.js"), "2").unwrap();
        reload(&e.id).unwrap();
        assert_eq!(std::fs::read_to_string(get(&e.id).unwrap().file("js/a.js").unwrap()).unwrap(), "2");
        assert_eq!(all().len(), 1, "reloading keeps the same extension");
        assert!(load_folder(&dir).is_err(), "no manifest");
        // Made in Xenon.
        assert!(save_custom(None, "", &["*://*/*".into()], "", "", "document_idle").is_err());
        assert!(save_custom(None, "X", &["example.com".into()], "", "", "document_idle").is_err());
        save_custom(None, "Tweaks", &["*://*.example.com/*".into()], "go()", "a{}", "document_end").unwrap();
        let c = all().into_iter().find(|e| e.custom).unwrap();
        let src = custom_source(&c.id).unwrap();
        assert_eq!(src["js"], "go()");
        assert_eq!(src["run_at"], "document_end");
        save_custom(Some(&c.id), "Tweaks", &["*://*.example.com/*".into()], "go2()", "", "document_end").unwrap();
        assert_eq!(get(&c.id).unwrap().manifest["version"], "1.0.2");
        let scripts = content_scripts(Kind::Normal);
        assert!(scripts.to_string().contains("go2()"));
        assert_eq!(content_scripts(Kind::Tor), json!([]));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
