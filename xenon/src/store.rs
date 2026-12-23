//! Xenon's own browser data, stored per profile: bookmarks, history and download records.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

static DIR: OnceLock<PathBuf> = OnceLock::new();

fn dir() -> &'static Path {
    DIR.get().map(PathBuf::as_path).unwrap_or(Path::new("."))
}

pub fn read(name: &str) -> Option<Vec<u8>> {
    std::fs::read(dir().join(name)).ok()
}

pub fn write_atomic(name: &str, bytes: &[u8]) {
    let p = dir().join(name);
    let tmp = p.with_extension("tmp");
    if std::fs::write(&tmp, bytes).is_ok() {
        let _ = std::fs::rename(&tmp, &p);
    }
}

pub fn init(profile_root: &Path, history_days: u64) {
    let _ = DIR.set(profile_root.to_path_buf());
    let bm = std::fs::read(dir().join("bookmarks.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(Bookmarks::new);
    *BOOKMARKS.lock().unwrap() = Some(bm);
    let cutoff = now().saturating_sub(history_days * 86400);
    let visits: Vec<Visit> = std::fs::read_to_string(dir().join("history.jsonl"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<Visit>(l).ok())
        .filter(|v| v.ts >= cutoff)
        .collect();
    let mut h = HISTORY.lock().unwrap();
    *h = visits;
    rewrite_history(&h);
    drop(h);
    let dl: Vec<Download> = std::fs::read(dir().join("downloads.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    *DOWNLOADS.lock().unwrap() = dl;
}

// ---------------------------------------------------------------- Bookmarks

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Bookmark {
    pub id: u64,
    pub title: String,
    /// None = folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Bookmark>,
    #[serde(default)]
    pub added: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Bookmarks {
    /// roots[0] = bookmarks bar (id 1), roots[1] = other bookmarks (id 2)
    pub roots: Vec<Bookmark>,
    pub next_id: u64,
}

pub const BAR: u64 = 1;
pub const OTHER: u64 = 2;

impl Bookmarks {
    pub fn new() -> Self {
        let folder = |id, t: &str| Bookmark { id, title: t.into(), url: None, children: vec![], added: now() };
        Bookmarks { roots: vec![folder(BAR, "Bookmarks bar"), folder(OTHER, "Other bookmarks")], next_id: 3 }
    }

    fn find_mut(&mut self, id: u64) -> Option<&mut Bookmark> {
        fn walk(n: &mut Bookmark, id: u64) -> Option<&mut Bookmark> {
            if n.id == id {
                return Some(n);
            }
            n.children.iter_mut().find_map(|c| walk(c, id))
        }
        self.roots.iter_mut().find_map(|r| walk(r, id))
    }

    fn take(&mut self, id: u64) -> Option<Bookmark> {
        fn walk(n: &mut Bookmark, id: u64) -> Option<Bookmark> {
            if let Some(i) = n.children.iter().position(|c| c.id == id) {
                return Some(n.children.remove(i));
            }
            n.children.iter_mut().find_map(|c| walk(c, id))
        }
        if id == BAR || id == OTHER {
            return None;
        }
        self.roots.iter_mut().find_map(|r| walk(r, id))
    }

    pub fn flat(&self) -> Vec<Bookmark> {
        fn walk(n: &Bookmark, out: &mut Vec<Bookmark>) {
            if n.url.is_some() {
                out.push(Bookmark { children: vec![], ..n.clone() });
            }
            n.children.iter().for_each(|c| walk(c, out));
        }
        let mut out = vec![];
        self.roots.iter().for_each(|r| walk(r, &mut out));
        out
    }

    pub fn find_url(&self, url: &str) -> Option<u64> {
        self.flat().into_iter().find(|b| b.url.as_deref() == Some(url)).map(|b| b.id)
    }

    /// Adds a bookmark; a URL that is already bookmarked returns the existing id (duplicate detection).
    pub fn add(&mut self, parent: u64, title: &str, url: Option<&str>) -> Result<u64, String> {
        if let Some(u) = url {
            if let Some(id) = self.find_url(u) {
                return Ok(id);
            }
        }
        let id = self.next_id;
        let node = Bookmark { id, title: title.trim().to_string(), url: url.map(String::from), children: vec![], added: now() };
        let p = self.find_mut(parent).filter(|p| p.url.is_none()).ok_or("folder not found")?;
        p.children.push(node);
        self.next_id += 1;
        Ok(id)
    }

    pub fn update(&mut self, id: u64, title: Option<&str>, url: Option<&str>) -> Result<(), String> {
        let n = self.find_mut(id).ok_or("not found")?;
        if let Some(t) = title {
            n.title = t.trim().to_string();
        }
        if let (Some(u), true) = (url, n.url.is_some()) {
            n.url = Some(u.trim().to_string());
        }
        Ok(())
    }

    pub fn delete(&mut self, id: u64) -> bool {
        self.take(id).is_some()
    }

    /// Move `id` into folder `parent` at `index` (clamped). Moving a folder into itself is refused.
    pub fn move_to(&mut self, id: u64, parent: u64, index: usize) -> Result<(), String> {
        let contains = |b: &Bookmark, target: u64| -> bool {
            fn walk(n: &Bookmark, t: u64) -> bool {
                n.id == t || n.children.iter().any(|c| walk(c, t))
            }
            walk(b, target)
        };
        let node = self.take(id).ok_or("not found")?;
        if contains(&node, parent) {
            // put it back where it is safest (other bookmarks) instead of losing it
            self.roots[1].children.push(node);
            return Err("cannot move a folder into itself".into());
        }
        match self.find_mut(parent).filter(|p| p.url.is_none()) {
            Some(p) => {
                let i = index.min(p.children.len());
                p.children.insert(i, node);
                Ok(())
            }
            None => {
                self.roots[1].children.push(node);
                Err("folder not found".into())
            }
        }
    }

    pub fn search(&self, q: &str) -> Vec<Bookmark> {
        let q = q.to_lowercase();
        self.flat()
            .into_iter()
            .filter(|b| b.title.to_lowercase().contains(&q) || b.url.as_deref().unwrap_or("").to_lowercase().contains(&q))
            .collect()
    }

    /// Netscape bookmark file (the format every browser exports).
    pub fn export_html(&self) -> String {
        fn esc(s: &str) -> String {
            s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
        }
        fn walk(n: &Bookmark, depth: usize, out: &mut String) {
            let pad = "    ".repeat(depth);
            match &n.url {
                Some(u) => out.push_str(&format!("{pad}<DT><A HREF=\"{}\" ADD_DATE=\"{}\">{}</A>\n", esc(u), n.added, esc(&n.title))),
                None => {
                    let bar = if n.id == BAR { " PERSONAL_TOOLBAR_FOLDER=\"true\"" } else { "" };
                    out.push_str(&format!("{pad}<DT><H3 ADD_DATE=\"{}\"{bar}>{}</H3>\n{pad}<DL><p>\n", n.added, esc(&n.title)));
                    n.children.iter().for_each(|c| walk(c, depth + 1, out));
                    out.push_str(&format!("{pad}</DL><p>\n"));
                }
            }
        }
        let mut out = String::from("<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n");
        self.roots.iter().for_each(|r| walk(r, 1, &mut out));
        out.push_str("</DL><p>\n");
        out
    }

    /// Import a Netscape bookmark file into a new folder under "Other bookmarks". Returns count.
    /// Folders that nothing was put into (all of it was known already) are not worth keeping.
    fn drop_empty(&mut self, root: u64, count: usize) -> usize {
        fn clean(list: &mut Vec<Bookmark>) {
            list.retain_mut(|n| {
                clean(&mut n.children);
                n.url.is_some() || !n.children.is_empty()
            });
        }
        fn find(list: &mut Vec<Bookmark>, id: u64) -> bool {
            if let Some(i) = list.iter().position(|n| n.id == id) {
                clean(&mut list[i].children);
                if list[i].children.is_empty() {
                    list.remove(i);
                }
                return true;
            }
            list.iter_mut().any(|n| find(&mut n.children, id))
        }
        for r in &mut self.roots {
            find(&mut r.children, root);
        }
        count
    }

    pub fn import_html(&mut self, html: &str, folder_title: &str) -> usize {
        let Ok(root) = self.add(OTHER, folder_title, None) else { return 0 };
        let mut stack = vec![root];
        let mut pending_folder: Option<String> = None;
        let mut count = 0;
        let lower = html.to_string();
        let mut rest = lower.as_str();
        while let Some(start) = rest.find('<') {
            rest = &rest[start..];
            let end = rest.find('>').unwrap_or(rest.len() - 1);
            let tag = rest[1..end].to_string();
            let tag_up = tag.to_ascii_uppercase();
            rest = &rest[end + 1..];
            if tag_up.starts_with("H3") {
                let close = rest.to_ascii_uppercase().find("</H3>").unwrap_or(0);
                pending_folder = Some(unescape(&rest[..close]));
            } else if tag_up.starts_with("DL") {
                if let Some(t) = pending_folder.take() {
                    let parent = *stack.last().unwrap();
                    if let Ok(id) = self.add(parent, &t, None) {
                        stack.push(id);
                    }
                } else {
                    stack.push(*stack.last().unwrap());
                }
            } else if tag_up.starts_with("/DL") {
                if stack.len() > 1 {
                    stack.pop();
                }
            } else if tag_up.starts_with("A ") {
                let href = attr(&tag, "HREF");
                let close = rest.to_ascii_uppercase().find("</A>").unwrap_or(0);
                let title = unescape(&rest[..close]);
                if let Some(u) = href.filter(|u| u.starts_with("http") || u.starts_with("file") || u.starts_with("ftp")) {
                    let parent = *stack.last().unwrap();
                    if self.find_url(&u).is_none() && self.add(parent, if title.is_empty() { &u } else { &title }, Some(&u)).is_ok() {
                        count += 1;
                    }
                }
            }
        }
        self.drop_empty(root, count)
    }

    /// Import a Chromium-family `Bookmarks` JSON file (Chrome, Edge, Brave, Opera, Vivaldi).
    pub fn import_chromium(&mut self, json: &str, folder_title: &str) -> usize {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return 0 };
        let Ok(root) = self.add(OTHER, folder_title, None) else { return 0 };
        fn walk(b: &mut Bookmarks, node: &serde_json::Value, parent: u64, count: &mut usize) {
            for c in node["children"].as_array().into_iter().flatten() {
                let name = c["name"].as_str().unwrap_or("");
                if c["type"] == "url" {
                    let url = c["url"].as_str().unwrap_or("");
                    if !url.is_empty() && b.find_url(url).is_none() && b.add(parent, name, Some(url)).is_ok() {
                        *count += 1;
                    }
                } else if c["type"] == "folder" {
                    if let Ok(id) = b.add(parent, name, None) {
                        walk(b, c, id, count);
                    }
                }
            }
        }
        let mut count = 0;
        for key in ["bookmark_bar", "other", "synced"] {
            walk(self, &v["roots"][key], root, &mut count);
        }
        self.drop_empty(root, count)
    }
    /// Import a Firefox-family bookmark backup (the JSON inside a .jsonlz4 file).
    pub fn import_firefox(&mut self, json: &str, folder_title: &str) -> usize {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return 0 };
        let Ok(root) = self.add(OTHER, folder_title, None) else { return 0 };
        fn walk(b: &mut Bookmarks, node: &serde_json::Value, parent: u64, count: &mut usize) {
            for c in node["children"].as_array().into_iter().flatten() {
                let title = c["title"].as_str().unwrap_or("");
                match c["type"].as_str() {
                    Some("text/x-moz-place") => {
                        let url = c["uri"].as_str().unwrap_or("");
                        let ok = url.starts_with("http") || url.starts_with("file") || url.starts_with("ftp");
                        if ok && b.find_url(url).is_none() && b.add(parent, if title.is_empty() { url } else { title }, Some(url)).is_ok() {
                            *count += 1;
                        }
                    }
                    Some("text/x-moz-place-container") => {
                        if let Ok(id) = b.add(parent, title, None) {
                            walk(b, c, id, count);
                        }
                    }
                    _ => {}
                }
            }
        }
        let mut count = 0;
        // Like the Chromium import: the menu, toolbar, other and mobile roots go straight into one folder.
        for top in v["children"].as_array().into_iter().flatten() {
            walk(self, top, root, &mut count);
        }
        self.drop_empty(root, count)
    }
}

/// Decode Mozilla's .jsonlz4 format: "mozLz40\0", a 4-byte decompressed size, then one LZ4 block.
pub fn mozlz4(data: &[u8]) -> Option<Vec<u8>> {
    let body = data.strip_prefix(b"mozLz40\0")?;
    let size = u32::from_le_bytes(body.get(..4)?.try_into().ok()?) as usize;
    lz4_block(body.get(4..)?, size)
}

fn lz4_block(src: &[u8], size: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(size.min(64 << 20));
    let mut i = 0;
    let len = |i: &mut usize, mut n: usize| -> Option<usize> {
        if n == 15 {
            loop {
                let b = *src.get(*i)?;
                *i += 1;
                n += b as usize;
                if b != 255 {
                    break;
                }
            }
        }
        Some(n)
    };
    while i < src.len() {
        let token = src[i];
        i += 1;
        let lit = len(&mut i, (token >> 4) as usize)?;
        out.extend_from_slice(src.get(i..i + lit)?);
        i += lit;
        if i >= src.len() {
            break; // the last sequence is literals only
        }
        let offset = u16::from_le_bytes([src[i], *src.get(i + 1)?]) as usize;
        i += 2;
        let m = len(&mut i, (token & 15) as usize)? + 4;
        if offset == 0 || offset > out.len() || out.len() + m > size {
            return None;
        }
        let start = out.len() - offset;
        for k in 0..m {
            out.push(out[start + k]); // byte by byte: matches may overlap their own output
        }
    }
    (out.len() == size).then_some(out)
}

impl Default for Bookmarks {
    fn default() -> Self {
        Self::new()
    }
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let up = tag.to_ascii_uppercase();
    let i = up.find(&format!("{name}=\""))? + name.len() + 2;
    let j = tag[i..].find('"')? + i;
    Some(unescape(&tag[i..j]))
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&").trim().to_string()
}

static BOOKMARKS: Mutex<Option<Bookmarks>> = Mutex::new(None);

pub fn bookmarks<R>(f: impl FnOnce(&mut Bookmarks) -> R) -> R {
    let mut g = BOOKMARKS.lock().unwrap();
    let b = g.get_or_insert_with(Bookmarks::new);
    let r = f(b);
    if let Ok(json) = serde_json::to_vec(&*b) {
        write_atomic("bookmarks.json", &json);
    }
    crate::sync::changed();
    r
}

/// For sync: writes only if `f` says it changed something.
pub fn bookmarks_if(f: impl FnOnce(&mut Bookmarks) -> Result<bool, String>) -> Result<bool, String> {
    let mut g = BOOKMARKS.lock().unwrap();
    let b = g.get_or_insert_with(Bookmarks::new);
    let changed = f(b)?;
    if let (true, Ok(json)) = (changed, serde_json::to_vec(&*b)) {
        write_atomic("bookmarks.json", &json);
    }
    Ok(changed)
}

pub fn bookmarks_read<R>(f: impl FnOnce(&Bookmarks) -> R) -> R {
    let mut g = BOOKMARKS.lock().unwrap();
    f(g.get_or_insert_with(Bookmarks::new))
}

// ---------------------------------------------------------------- History

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Visit {
    pub url: String,
    pub title: String,
    pub ts: u64,
}

static HISTORY: Mutex<Vec<Visit>> = Mutex::new(Vec::new());

fn rewrite_history(h: &[Visit]) {
    let mut out = Vec::with_capacity(h.len() * 80);
    for v in h {
        if let Ok(l) = serde_json::to_string(v) {
            out.extend_from_slice(l.as_bytes());
            out.push(b'\n');
        }
    }
    write_atomic("history.jsonl", &out);
}

pub fn history_add(url: &str, title: &str) {
    if !(url.starts_with("http://") || url.starts_with("https://") || url.starts_with("file://")) || crate::offline::at(url).is_some() {
        return;
    }
    let v = Visit { url: url.to_string(), title: title.to_string(), ts: now() };
    let mut h = HISTORY.lock().unwrap();
    // A reload of the same page within a minute is not a new visit.
    if h.last().is_some_and(|l| l.url == v.url && v.ts - l.ts < 60) {
        return;
    }
    if let Ok(line) = serde_json::to_string(&v) {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir().join("history.jsonl")) {
            let _ = writeln!(f, "{line}");
        }
    }
    h.push(v);
}

/// Update the title of the latest visit of `url` (titles arrive after the load starts).
pub fn history_title(url: &str, title: &str) {
    let mut h = HISTORY.lock().unwrap();
    if let Some(v) = h.iter_mut().rev().take(50).find(|v| v.url == url) {
        if v.title != title {
            v.title = title.to_string();
        }
    }
}

/// Newest first; `q` matches title or URL.
pub fn history_search(q: &str, limit: usize) -> Vec<Visit> {
    let q = q.to_lowercase();
    HISTORY
        .lock()
        .unwrap()
        .iter()
        .rev()
        .filter(|v| q.is_empty() || v.title.to_lowercase().contains(&q) || v.url.to_lowercase().contains(&q))
        .take(limit)
        .cloned()
        .collect()
}

pub fn history_delete(items: &[(String, u64)]) {
    let mut h = HISTORY.lock().unwrap();
    h.retain(|v| !items.iter().any(|(u, t)| *u == v.url && *t == v.ts));
    rewrite_history(&h);
}

// ---- tidied tabs: read and written on the rare occasions they change, never kept in memory

pub fn tidied() -> Vec<Visit> {
    std::fs::read(dir().join("tidied.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_tidied(list: &[Visit]) {
    if let Ok(b) = serde_json::to_vec(list) {
        write_atomic("tidied.json", &b);
    }
}

/// Newest first; the oldest fall off after a thousand.
pub fn tidied_add(mut tabs: Vec<Visit>) {
    tabs.extend(tidied());
    tabs.truncate(1000);
    save_tidied(&tabs);
}

/// Take one entry off the list, or all of them.
pub fn tidied_remove(one: Option<(&str, u64)>) {
    let mut list = tidied();
    match one {
        Some((url, ts)) => {
            if let Some(i) = list.iter().position(|v| v.url == url && v.ts == ts) {
                list.remove(i);
            }
        }
        None => list.clear(),
    }
    save_tidied(&list);
}

/// Remove visits newer than `since` (0 = everything), and tabs tidied away since then.
pub fn history_clear_since(since: u64) {
    let mut kept = tidied();
    if !kept.is_empty() {
        kept.retain(|v| v.ts < since);
        save_tidied(&kept);
    }
    let mut h = HISTORY.lock().unwrap();
    h.retain(|v| v.ts < since);
    rewrite_history(&h);
}

/// Frecency-ranked unique URLs matching `q` (address-bar suggestions).
pub fn history_suggest(q: &str, limit: usize) -> Vec<(String, String)> {
    let q = q.to_lowercase();
    let t = now();
    let mut scored: std::collections::HashMap<String, (f64, String)> = Default::default();
    for v in HISTORY.lock().unwrap().iter() {
        let bare = v.url.split_once("://").map_or(v.url.as_str(), |x| x.1).trim_start_matches("www.").to_lowercase();
        let hit = bare.starts_with(&q) || v.title.to_lowercase().contains(&q) || bare.contains(&q);
        if !hit {
            continue;
        }
        let age_days = (t.saturating_sub(v.ts)) as f64 / 86400.0;
        let w = 1.0 / (1.0 + age_days / 7.0) * if bare.starts_with(&q) { 3.0 } else { 1.0 };
        let e = scored.entry(v.url.clone()).or_insert((0.0, String::new()));
        e.0 += w;
        if !v.title.is_empty() {
            e.1 = v.title.clone();
        }
    }
    let mut v: Vec<(String, (f64, String))> = scored.into_iter().collect();
    v.sort_by(|a, b| b.1.0.partial_cmp(&a.1.0).unwrap_or(std::cmp::Ordering::Equal).then(a.0.len().cmp(&b.0.len())));
    v.into_iter().take(limit).map(|(u, (_, t))| (u, t)).collect()
}

// ---------------------------------------------------------------- Downloads

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Download {
    pub id: u32,
    pub url: String,
    pub name: String,
    pub path: String,
    pub total: i64,
    pub received: i64,
    pub speed: i64,
    /// "in_progress" | "paused" | "complete" | "canceled" | "interrupted"
    pub state: String,
    pub started: u64,
}

static DOWNLOADS: Mutex<Vec<Download>> = Mutex::new(Vec::new());

fn save_downloads(d: &[Download]) {
    if let Ok(json) = serde_json::to_vec(d) {
        write_atomic("downloads.json", &json);
    }
}

/// Insert or update a record. Persisted when the state changes (not on every progress tick).
pub fn download_update(d: Download) {
    let mut all = DOWNLOADS.lock().unwrap();
    let changed = match all.iter_mut().find(|x| x.id == d.id && x.started == d.started) {
        Some(x) => {
            let state_changed = x.state != d.state;
            *x = d;
            state_changed
        }
        None => {
            all.push(d);
            true
        }
    };
    if changed {
        save_downloads(&all);
    }
}

pub fn downloads() -> Vec<Download> {
    let mut v = DOWNLOADS.lock().unwrap().clone();
    v.reverse();
    v
}

pub fn download_remove(id: u32, started: u64) {
    let mut all = DOWNLOADS.lock().unwrap();
    all.retain(|d| !(d.id == id && d.started == started));
    save_downloads(&all);
}

pub fn downloads_clear_since(since: u64) {
    let mut all = DOWNLOADS.lock().unwrap();
    all.retain(|d| d.started < since || d.state == "in_progress");
    save_downloads(&all);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bookmark_tree_operations() {
        let mut b = Bookmarks::new();
        let f = b.add(BAR, "News", None).unwrap();
        let a = b.add(f, "A", Some("https://a.test/")).unwrap();
        assert_eq!(b.add(BAR, "dup", Some("https://a.test/")).unwrap(), a, "duplicate detected");
        let c = b.add(BAR, "C", Some("https://c.test/")).unwrap();
        b.update(c, Some("See"), Some("https://see.test/")).unwrap();
        assert_eq!(b.search("see").len(), 1);
        b.move_to(c, f, 0).unwrap();
        assert_eq!(b.roots[0].children[0].children[0].id, c);
        assert!(b.move_to(f, a, 0).is_err() || b.find_url("https://a.test/").is_some());
        assert!(b.move_to(f, f, 0).is_err(), "folder into itself");
        assert!(b.find_mut(f).is_some(), "folder not lost");
        assert!(b.delete(a));
        assert!(!b.delete(BAR), "roots cannot be deleted");
    }

    #[test]
    fn bookmark_html_round_trip() {
        let mut b = Bookmarks::new();
        let f = b.add(BAR, "Dev & Tools", None).unwrap();
        b.add(f, "Rust <lang>", Some("https://rust-lang.org/")).unwrap();
        b.add(OTHER, "Q", Some("https://q.test/?a=1&b=2")).unwrap();
        let html = b.export_html();
        let mut c = Bookmarks::new();
        assert_eq!(c.import_html(&html, "Imported"), 2);
        let folders = |b: &Bookmarks| b.roots.iter().map(|r| r.children.len()).sum::<usize>();
        let before = folders(&c);
        assert_eq!((c.import_html(&html, "Imported"), folders(&c)), (0, before), "nothing new, no empty folder");
        let titles: Vec<String> = c.flat().into_iter().map(|x| x.title).collect();
        assert!(titles.contains(&"Rust <lang>".to_string()));
        assert!(c.find_url("https://q.test/?a=1&b=2").is_some());
    }

    #[test]
    fn chromium_import() {
        let json = r#"{"roots":{"bookmark_bar":{"children":[{"type":"url","name":"X","url":"https://x.test/"},{"type":"folder","name":"F","children":[{"type":"url","name":"Y","url":"https://y.test/"}]}]},"other":{"children":[]}}}"#;
        let mut b = Bookmarks::new();
        assert_eq!(b.import_chromium(json, "From Chrome"), 2);
    }

    #[test]
    fn history_and_suggestions() {
        let d = std::env::temp_dir().join(format!("xenon-store-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        init(&d, 90);
        history_add("https://www.example.com/docs", "Example docs");
        history_add("https://www.example.com/docs", "Example docs"); // reload, ignored
        history_add("https://other.test/", "Other");
        history_add("xenon://settings", "ignored");
        assert_eq!(history_search("", 10).len(), 2);
        let s = history_suggest("exa", 5);
        assert_eq!(s[0].0, "https://www.example.com/docs");
        history_title("https://other.test/", "Other site");
        assert_eq!(history_search("other site", 5).len(), 1);
        let v = history_search("other", 1)[0].clone();
        history_delete(&[(v.url, v.ts)]);
        assert_eq!(history_search("", 10).len(), 1);
        init(&d, 90); // reload from disk
        assert_eq!(history_search("", 10).len(), 1);
        history_clear_since(0);
        assert!(history_search("", 10).is_empty());
    }

    #[test]
    fn mozlz4_decodes_literals_and_overlapping_matches() {
        // "abc", then a 6-byte match at offset 3 (overlaps its own output), then literal "!".
        let block = [0x32, b'a', b'b', b'c', 3, 0, 0x10, b'!'];
        let mut file = b"mozLz40\0".to_vec();
        file.extend_from_slice(&10u32.to_le_bytes());
        file.extend_from_slice(&block);
        assert_eq!(mozlz4(&file).as_deref(), Some(&b"abcabcabc!"[..]));
        assert_eq!(mozlz4(b"not lz4"), None);
        file[8] = 11; // wrong declared size
        assert_eq!(mozlz4(&file), None);
    }

    #[test]
    fn firefox_backup_import() {
        let json = r#"{"title":"","type":"text/x-moz-place-container","children":[
            {"title":"menu","type":"text/x-moz-place-container","children":[
                {"title":"Rust","type":"text/x-moz-place","uri":"https://www.rust-lang.org/"},
                {"type":"text/x-moz-place-separator"},
                {"title":"Recent","type":"text/x-moz-place","uri":"place:sort=8"}]},
            {"title":"toolbar","type":"text/x-moz-place-container","children":[
                {"title":"Docs","type":"text/x-moz-place-container","children":[
                    {"title":"","type":"text/x-moz-place","uri":"https://doc.rust-lang.org/"}]}]}]}"#;
        let mut b = Bookmarks::new();
        assert_eq!(b.import_firefox(json, "From Firefox"), 2);
        assert!(b.find_url("https://doc.rust-lang.org/").is_some());
        assert!(b.find_url("place:sort=8").is_none());
    }
}
