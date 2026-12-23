//! Sync between PCs without a server: one encrypted file in a folder the user picks.
//!
//! Every bookmark, setting, filter rule and login is a record with a version stamp. Merging takes the newest
//! version per record, so the result is the same in whatever order PCs (or a cloud service's "conflicted
//! copies") are merged. A deletion keeps the stamp of the version it deleted: an edit made elsewhere without
//! knowing about the deletion is newer and survives. Each PC keeps its own copy of the records as last applied
//! (`sync.bin`, encrypted with the same key); comparing it with the real stores shows what changed here.
//!
//! File: magic, version, 16-byte salt (all authenticated), 24-byte nonce, XChaCha20-Poly1305 ciphertext.

use crate::settings::Settings;
use crate::store::{self, Bookmark, Bookmarks};
use crate::vault::{self, Login, Note};
use crate::{app, pages, settings, shell, winintegration};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value as J, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;
use zeroize::Zeroizing;

// ---------------------------------------------------------------- Records and merging

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Rec {
    /// Version stamp: milliseconds, but always above every stamp seen before, so a wrong clock can't lose a change.
    t: u64,
    /// None = deleted.
    /// shortcut: deleted records are kept forever (about 100 bytes each), prune them if files ever get big.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    v: Option<J>,
}

type State = BTreeMap<String, Rec>;
type Local = BTreeMap<String, J>;

fn newer(a: &Rec, b: &Rec) -> bool {
    let rank = |r: &Rec| (r.t, r.v.is_none(), r.v.as_ref().map(J::to_string));
    a.t > b.t || (a.t == b.t && rank(a) > rank(b))
}

fn union(a: &State, b: &State) -> State {
    let mut out = a.clone();
    for (k, r) in b {
        if out.get(k).is_none_or(|o| newer(r, o)) {
            out.insert(k.clone(), r.clone());
        }
    }
    out
}

fn part(s: &State, known: fn(&str) -> bool) -> State {
    s.iter().filter(|(k, _)| known(k)).map(|(k, r)| (k.clone(), r.clone())).collect()
}

fn live<'a>(s: &'a State, k: &str) -> Option<&'a J> {
    s.get(k)?.v.as_ref()
}

/// `base` = as last applied here, `seen` = the shared file, `local` = what the store holds now.
fn merge_local(base: &State, seen: &State, local: &Local, now: u64) -> State {
    let top = base.values().chain(seen.values()).map(|r| r.t).max().unwrap_or(0);
    let t = now.max(top.saturating_add(1));
    let mut mine = base.clone();
    for (k, v) in local {
        match (base.get(k), live(seen, k)) {
            (Some(b), _) if b.v.as_ref() == Some(v) => {}
            // Made on both PCs independently (first sync): the file's version stays, unless this login is newer.
            (None, Some(s)) if v["updated"].as_u64() <= s["updated"].as_u64() => {}
            _ => {
                mine.insert(k.clone(), Rec { t, v: Some(v.clone()) });
            }
        }
    }
    for (k, r) in mine.iter_mut() {
        if !local.contains_key(k) {
            r.v = None;
        }
    }
    union(&mine, seen)
}

/// Would applying `m` change or remove something the user has here (and not only add)?
fn replaces(local: &Local, m: &State) -> bool {
    local.iter().any(|(k, v)| !k[2..].starts_with("/o/") && live(m, k) != Some(v))
}

/// One round for one store: read it, merge, write back. Returns whether the store changed.
fn step<S>(
    state: &mut State,
    remote: &State,
    known: fn(&str) -> bool,
    store: &mut S,
    now: u64,
    snap: impl Fn(&S, &State) -> Local,
    apply: impl FnOnce(&mut S, &State) -> bool,
    backup: impl FnOnce(&S) -> Result<(), String>,
) -> Result<bool, String> {
    let (base, seen) = (part(state, known), part(remote, known));
    let local = snap(store, &union(&base, &seen));
    let merged = merge_local(&base, &seen, &local, now);
    if replaces(&local, &merged) {
        backup(store)?;
    }
    let changed = apply(store, &merged);
    // Applying may have had to settle something (an item whose folder is gone, order after two additions): record it.
    let settled = merge_local(&merged, &State::new(), &snap(store, &merged), now);
    state.retain(|k, _| !known(k));
    state.extend(settled);
    Ok(changed)
}

/// Gives store items (local number ids) their name in the shared file, matching up items that mean the same.
struct Names<'a> {
    ids: &'a mut BTreeMap<u64, String>,
    known: &'a State,
    claimed: HashSet<String>,
    index: HashMap<String, Vec<String>>,
}

impl<'a> Names<'a> {
    fn new(ids: &'a mut BTreeMap<u64, String>, known: &'a State, exists: &HashSet<u64>, ident: fn(&J) -> String) -> Self {
        ids.retain(|id, _| exists.contains(id));
        let claimed: HashSet<String> = ids.values().cloned().collect();
        let mut index: HashMap<String, Vec<String>> = HashMap::new();
        for (k, r) in known.iter().filter(|(k, _)| !claimed.contains(*k)) {
            if let Some(v) = &r.v {
                index.entry(ident(v)).or_default().push(k.clone());
            }
        }
        Names { ids, known, claimed, index }
    }

    fn get(&mut self, id: u64, ident: &str, base: String) -> String {
        if let Some(k) = self.ids.get(&id) {
            return k.clone();
        }
        let same = self.index.get_mut(ident).and_then(|v| (!v.is_empty()).then(|| v.remove(0)));
        let k = same.unwrap_or_else(|| {
            let mut k = base;
            while self.claimed.contains(&k) || live(self.known, &k).is_some() {
                k.push('+');
            }
            k
        });
        self.claimed.insert(k.clone());
        self.ids.insert(id, k.clone());
        k
    }
}

/// `items` in the saved order; new ones the order doesn't know yet go last, the same way on every PC.
fn sort_by_order<T: Ord>(items: &mut [T], order: Option<&J>, key: impl Fn(&T) -> &str) {
    let pos: HashMap<&str, usize> = order.and_then(J::as_array).into_iter().flatten().enumerate().filter_map(|(i, k)| Some((k.as_str()?, i))).collect();
    items.sort_by(|a, b| (pos.get(key(a)).unwrap_or(&usize::MAX), a).cmp(&(pos.get(key(b)).unwrap_or(&usize::MAX), b)));
}

// ---------------------------------------------------------------- Bookmarks: bm/n/<name> = node, bm/o/<folder> = order

fn is_bm(k: &str) -> bool {
    k.starts_with("bm/n/") || k.starts_with("bm/o/")
}

fn bm_ident(v: &J) -> String {
    match v["u"].as_str() {
        Some(u) => format!("u{u}"),
        None => format!("f{}\n{}", v["p"].as_str().unwrap_or(""), v["t"].as_str().unwrap_or("")),
    }
}

fn bm_local(b: &Bookmarks, ids: &mut BTreeMap<u64, String>, known: &State) -> Local {
    fn all(n: &Bookmark, out: &mut HashSet<u64>) {
        n.children.iter().for_each(|c| {
            out.insert(c.id);
            all(c, out)
        });
    }
    fn walk(folder: &Bookmark, name: &str, names: &mut Names, out: &mut Local) {
        let mut order = vec![];
        for c in &folder.children {
            let mut v = json!({ "p": name, "t": c.title, "a": c.added });
            if let Some(u) = &c.url {
                v["u"] = json!(u);
            }
            let ident = bm_ident(&v);
            let k = names.get(c.id, &ident, format!("bm/n/{ident}"));
            out.insert(k.clone(), v);
            walk(c, &k, names, out);
            order.push(k);
        }
        if !order.is_empty() {
            out.insert(format!("bm/o/{name}"), json!(order));
        }
    }
    let mut exists = HashSet::new();
    b.roots.iter().for_each(|r| all(r, &mut exists));
    let mut names = Names::new(ids, known, &exists, bm_ident);
    let mut out = Local::new();
    b.roots.iter().for_each(|r| walk(r, &r.id.to_string(), &mut names, &mut out));
    out
}

fn bm_apply(b: &mut Bookmarks, ids: &mut BTreeMap<u64, String>, m: &State) -> bool {
    const TOP: [&str; 2] = ["1", "2"];
    let nodes: BTreeMap<&str, &J> = m.iter().filter(|(k, _)| k.starts_with("bm/n/")).filter_map(|(k, r)| Some((k.as_str(), r.v.as_ref()?))).collect();
    let folder = |k: &str| TOP.contains(&k) || nodes.get(k).is_some_and(|v| v["u"].is_null());
    // An item whose folder was deleted on another PC moves to Other bookmarks.
    let mut parent: BTreeMap<&str, &str> = nodes.iter().map(|(k, v)| (*k, v["p"].as_str().filter(|p| folder(p)).unwrap_or("2"))).collect();
    // Two PCs each moved one folder into the other: break the loop, or both would vanish.
    for start in nodes.keys() {
        let (mut path, mut at) = (vec![], *start);
        while !TOP.contains(&at) {
            if let Some(i) = path.iter().position(|p| *p == at) {
                let first = *path[i..].iter().min().unwrap();
                parent.insert(first, "2");
                break;
            }
            path.push(at);
            at = parent[at];
        }
    }
    let mut kids: BTreeMap<&str, Vec<(u64, &str)>> = BTreeMap::new();
    for (k, p) in &parent {
        kids.entry(p).or_default().push((nodes[k]["a"].as_u64().unwrap_or(0), k));
    }
    for (p, list) in kids.iter_mut() {
        sort_by_order(list, live(m, &format!("bm/o/{p}")), |x| x.1);
    }
    let old: HashMap<String, u64> = ids.iter().map(|(id, k)| (k.clone(), *id)).collect();
    ids.clear();
    let mut build = Build { nodes: &nodes, kids: &kids, old: &old, ids, next: b.next_id };
    let new: Vec<Vec<Bookmark>> = TOP.iter().map(|r| build.children(r)).collect();
    b.next_id = build.next;
    let mut changed = false;
    for (root, children) in b.roots.iter_mut().zip(new) {
        changed |= root.children != children;
        root.children = children;
    }
    changed
}

struct Build<'a> {
    nodes: &'a BTreeMap<&'a str, &'a J>,
    kids: &'a BTreeMap<&'a str, Vec<(u64, &'a str)>>,
    old: &'a HashMap<String, u64>,
    ids: &'a mut BTreeMap<u64, String>,
    next: u64,
}

impl Build<'_> {
    fn children(&mut self, name: &str) -> Vec<Bookmark> {
        let list = self.kids.get(name).cloned().unwrap_or_default();
        list.into_iter()
            .map(|(added, k)| {
                let id = self.old.get(k).copied().unwrap_or_else(|| {
                    self.next += 1;
                    self.next - 1
                });
                self.ids.insert(id, k.to_string());
                let v = self.nodes[k];
                Bookmark { id, title: v["t"].as_str().unwrap_or("").into(), url: v["u"].as_str().map(String::from), children: self.children(k), added }
            })
            .collect()
    }
}

// ---------------------------------------------------------------- Settings: st/v/<name>, st/m/<keys>, st/l/<list>/<item>, st/o/<list>

/// Left out on purpose: folders, VPN, site permissions, updates, anything that depends on the PC, and settings that
/// would delete data or loosen the vault on another PC (history_days, clear_on_exit, tidy_days, vault_lock_minutes).
const VALUES: &[&str] = &[
    "search_suggestions", "startup", "startup_urls", "restore_text", "homepage", "show_home_button", "new_tab", "start_clock", "tint", "start_top_sites",
    "start_bookmarks", "theme", "accent", "show_bookmarks_bar", "shields", "list_ads", "list_trackers", "list_malware", "list_cookies", "https_only",
    "block_third_party_cookies", "webrtc_protect", "compact", "autohide_tabs", "fingerprint_noise", "global_privacy_control",
    "ctrl_tab_recent", "vertical_tabs", "tabs_right", "tabs_icons", "liquid_tab", "reduced_motion", "reader_theme", "reader_size",
    "reader_width", "reader_sans", "do_not_track", "force_dark_pages", "strip_tracking_params", "mouse_gestures", "gestures", "translate_to",
];
/// Merged item by item, so additions on two PCs both stay. custom_rules is one rule per line.
const LISTS: &[&str] = &["custom_rules", "allowlist", "focus_sites", "dark_exceptions", "gesture_exceptions", "translate_always"];

fn is_st(k: &str) -> bool {
    match k.get(..5) {
        Some("st/v/") => VALUES.contains(&&k[5..]),
        Some("st/m/") => true,
        Some("st/o/") => LISTS.contains(&&k[5..]),
        Some("st/l/") => k[5..].split_once('/').is_some_and(|(l, _)| LISTS.contains(&l)),
        _ => false,
    }
}

fn items(s: &J, list: &str) -> Vec<String> {
    let all: Vec<&str> = match &s[list] {
        J::String(t) => t.lines().collect(),
        a => a.as_array().into_iter().flatten().filter_map(J::as_str).collect(),
    };
    let mut seen = HashSet::new();
    all.into_iter().map(str::trim).filter(|l| !l.is_empty() && seen.insert(*l)).map(String::from).collect()
}

fn st_local(s: &J) -> Local {
    let mut out: Local = VALUES.iter().map(|k| (format!("st/v/{k}"), s[*k].clone())).collect();
    for l in LISTS {
        let i = items(s, l);
        out.extend(i.iter().map(|x| (format!("st/l/{l}/{x}"), J::Bool(true))));
        if !i.is_empty() {
            out.insert(format!("st/o/{l}"), json!(i));
        }
    }
    out.extend(s["shortcuts"].as_object().into_iter().flatten().map(|(k, v)| (format!("st/m/{k}"), v.clone())));
    out
}

fn st_apply(s: &mut J, m: &State) -> bool {
    let before = s.clone();
    for k in VALUES {
        if let Some(v) = live(m, &format!("st/v/{k}")).filter(|v| std::mem::discriminant(*v) == std::mem::discriminant(&s[*k])) {
            s[*k] = v.clone();
        }
    }
    let with = |prefix: &str| -> Vec<(String, J)> { m.iter().filter_map(|(k, r)| Some((k.strip_prefix(prefix)?.to_string(), r.v.clone()?))).collect() };
    for l in LISTS {
        let mut new: Vec<String> = with(&format!("st/l/{l}/")).into_iter().map(|x| x.0).collect();
        sort_by_order(&mut new, live(m, &format!("st/o/{l}")), |x| x);
        if new != items(s, l) {
            s[*l] = if s[*l].is_string() { json!(new.join("\n")) } else { json!(new) };
        }
    }
    s["shortcuts"] = J::Object(with("st/m/").into_iter().filter(|(_, v)| v.is_string()).collect());
    *s != before
}

// ---------------------------------------------------------------- Passwords: pw/l/<site, user>, pw/n/<random> (secure notes)

fn is_pw(k: &str) -> bool {
    k.starts_with("pw/l/") || k.starts_with("pw/n/")
}

fn pw_ident(v: &J) -> String {
    let f = |k: &str| v[k].as_str().unwrap_or("").to_string();
    if v["origin"].is_string() { format!("l{}\n{}", f("origin"), f("username")) } else { format!("n{}\n{}", f("title"), f("body")) }
}

type Vault = (Vec<Login>, Vec<Note>, u64);

fn pw_local(d: &Vault, ids: &mut BTreeMap<u64, String>, known: &State) -> Local {
    fn strip<T: Serialize>(x: &T) -> J {
        let mut v = serde_json::to_value(x).unwrap_or_default();
        v.as_object_mut().map(|o| o.remove("id"));
        v
    }
    let exists = d.0.iter().map(|l| l.id).chain(d.1.iter().map(|n| n.id)).collect();
    let mut names = Names::new(ids, known, &exists, pw_ident);
    let mut out = Local::new();
    for (id, v) in d.0.iter().map(|l| (l.id, strip(l))).chain(d.1.iter().map(|n| (n.id, strip(n)))) {
        let ident = pw_ident(&v);
        // A deleted note must not live on in its own name.
        let base = if v["origin"].is_string() { format!("pw/l/{}", &ident[1..]) } else { format!("pw/n/{}", vault::hex(&vault::random::<8>())) };
        out.insert(names.get(id, &ident, base), v);
    }
    out
}

fn pw_apply(d: &mut Vault, ids: &mut BTreeMap<u64, String>, m: &State) -> bool {
    let old: HashMap<String, u64> = ids.iter().map(|(id, k)| (k.clone(), *id)).collect();
    ids.clear();
    let (mut logins, mut notes) = (vec![], vec![]);
    for (k, r) in m {
        let Some(mut v) = r.v.clone() else { continue };
        let id = old.get(k).copied().unwrap_or(d.2.max(1));
        v["id"] = json!(id);
        let ok = if k.starts_with("pw/l/") { serde_json::from_value(v).map(|l| logins.push(l)) } else { serde_json::from_value(v).map(|n| notes.push(n)) };
        if ok.is_ok() {
            ids.insert(id, k.clone());
            d.2 = d.2.max(id + 1);
        }
    }
    logins.sort_by_key(|l: &Login| l.id);
    notes.sort_by_key(|n: &Note| n.id);
    let mut before = (d.0.clone(), d.1.clone());
    before.0.sort_by_key(|l| l.id);
    before.1.sort_by_key(|n| n.id);
    let changed = before != (logins.clone(), notes.clone());
    (d.0, d.1) = (logins, notes);
    changed
}

// ---------------------------------------------------------------- This PC's copy

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
struct Replica {
    state: State,
    /// Store id -> record name, and the store's next id: a lower one means the store was reset, not emptied by the user.
    marks: BTreeMap<u64, String>,
    marks_next: u64,
    vault: BTreeMap<u64, String>,
    vault_next: u64,
}

impl Replica {
    fn bookmarks(&mut self, remote: &State, b: &mut Bookmarks, now: u64, backup: impl FnOnce(&Bookmarks) -> Result<(), String>) -> Result<bool, String> {
        if b.next_id < self.marks_next {
            self.state.retain(|k, _| !is_bm(k));
            self.marks.clear();
        }
        let ids = RefCell::new(std::mem::take(&mut self.marks));
        let r = step(&mut self.state, remote, is_bm, b, now, |b, k| bm_local(b, &mut ids.borrow_mut(), k), |b, m| bm_apply(b, &mut ids.borrow_mut(), m), backup);
        self.marks = ids.into_inner();
        self.marks_next = b.next_id;
        r
    }

    fn settings(&mut self, remote: &State, s: &mut J, now: u64, backup: impl FnOnce(&J) -> Result<(), String>) -> Result<bool, String> {
        if s["first_run_done"] == false {
            self.state.retain(|k, _| !is_st(k)); // new or reset settings are not the user's choice
        }
        step(&mut self.state, remote, is_st, s, now, |s, _| st_local(s), st_apply, backup)
    }

    fn passwords(&mut self, remote: &State, d: &mut Vault, now: u64, backup: impl FnOnce(&Vault) -> Result<(), String>) -> Result<bool, String> {
        if d.2 < self.vault_next {
            self.state.retain(|k, _| !is_pw(k));
            self.vault.clear();
        }
        let ids = RefCell::new(std::mem::take(&mut self.vault));
        let r = step(&mut self.state, remote, is_pw, d, now, |d, k| pw_local(d, &mut ids.borrow_mut(), k), |d, m| pw_apply(d, &mut ids.borrow_mut(), m), backup);
        self.vault = ids.into_inner();
        self.vault_next = d.2;
        r
    }
}

// ---------------------------------------------------------------- The encrypted file

const MAGIC: &[u8] = b"XENONSYNC";
const VERSION: u8 = 1;
const HEAD: usize = 9 + 1 + 16;
const MAIN: &str = "Xenon sync.xsync";
const BAD: &str = "The sync file is damaged or still being copied. Nothing was changed here; Xenon tries again when the file changes.";

type Key = (Zeroizing<[u8; 32]>, [u8; 16]);

fn derive(pass: &str, salt: [u8; 16]) -> Result<Key, String> {
    Ok((vault::derive(pass, &salt, vault::M_KIB, vault::T, vault::P)?, salt))
}

fn seal<T: Serialize>(key: &Key, data: &T) -> Result<Vec<u8>, String> {
    let plain = Zeroizing::new(serde_json::to_vec(data).map_err(|e| e.to_string())?);
    let nonce: [u8; 24] = vault::random();
    let mut out = [MAGIC, &[VERSION], &key.1].concat();
    let cipher = XChaCha20Poly1305::new_from_slice(&*key.0).map_err(|e| e.to_string())?;
    let ct = cipher.encrypt(XNonce::from_slice(&nonce), Payload { msg: &plain, aad: &out }).map_err(|_| "encryption failed")?;
    out.extend(nonce);
    out.extend(ct);
    Ok(out)
}

/// The salt in the file's header; an error for anything that is not a sync file this version can read.
fn salt_of(file: &[u8]) -> Result<[u8; 16], String> {
    if file.len() < HEAD + 24 || !file.starts_with(MAGIC) {
        return Err(BAD.into());
    }
    if file[9] != VERSION {
        return Err("The sync file was written by a newer Xenon. Update Xenon on this PC to go on; nothing was changed.".into());
    }
    Ok(file[10..HEAD].try_into().unwrap())
}

fn open<T: DeserializeOwned>(key: &Key, file: &[u8]) -> Result<T, String> {
    salt_of(file)?;
    let cipher = XChaCha20Poly1305::new_from_slice(&*key.0).map_err(|e| e.to_string())?;
    let plain = cipher.decrypt(XNonce::from_slice(&file[HEAD..HEAD + 24]), Payload { msg: &file[HEAD + 24..], aad: &file[..HEAD] }).map_err(|_| BAD)?;
    serde_json::from_slice(&Zeroizing::new(plain)).map_err(|_| BAD.into())
}

/// None = no such file.
fn read(p: &Path) -> Result<Option<Vec<u8>>, String> {
    match std::fs::read(p) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("The sync file can’t be read: {e}")),
    }
}

/// Temporary file, flushed, then renamed: the cloud service and other PCs never see half a file.
fn write_shared(folder: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let tmp = folder.join(format!("Xenon sync {}.tmp", vault::hex(&vault::random::<4>())));
    let write = || {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        // A cloud client may hold the old file open for a moment.
        for _ in 0..5 {
            if std::fs::rename(&tmp, folder.join(MAIN)).is_ok() {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        std::fs::rename(&tmp, folder.join(MAIN))
    };
    write().map_err(|e: std::io::Error| {
        let _ = std::fs::remove_file(&tmp);
        format!("The sync file can’t be written: {e}")
    })
}

type Sig = Vec<(String, SystemTime, u64)>;

/// The sync file and any conflicted copies of it, with date and size. None = folder not reachable.
fn signature(folder: &Path) -> Option<Sig> {
    let mut v: Sig = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let m = e.metadata().ok()?;
            (n.starts_with("Xenon sync") && n.ends_with(".xsync") && m.is_file()).then(|| (n, m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()))
        })
        .collect();
    v.sort();
    Some(v)
}

// ---------------------------------------------------------------- Running it

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
struct Config {
    folder: String,
    bookmarks: bool,
    settings: bool,
    passwords: bool,
    /// The derived key and its salt, encrypted by Windows for this user account. Empty: ask at each start.
    key: String,
    last: u64,
}

static ROOT: OnceLock<PathBuf> = OnceLock::new();
static ON: AtomicBool = AtomicBool::new(false);
static CONFIG: Mutex<Option<Config>> = Mutex::new(None);
static KEY: Mutex<Option<Key>> = Mutex::new(None);
static RUNNING: Mutex<()> = Mutex::new(());
static ERROR: Mutex<String> = Mutex::new(String::new());
static SEEN: Mutex<Option<Sig>> = Mutex::new(None);
static GENERATION: AtomicU64 = AtomicU64::new(0);

fn local(name: &str) -> PathBuf {
    ROOT.get().map(PathBuf::as_path).unwrap_or(Path::new(".")).join(name)
}

fn save(cfg: &Config) -> Result<(), String> {
    write_local("sync.json", &serde_json::to_vec_pretty(cfg).map_err(|e| e.to_string())?)?;
    *CONFIG.lock().unwrap() = Some(cfg.clone());
    Ok(())
}

fn write_local(name: &str, bytes: &[u8]) -> Result<(), String> {
    let tmp = local(&format!("{name}.tmp"));
    std::fs::write(&tmp, bytes).and_then(|_| std::fs::rename(&tmp, local(name))).map_err(|e| format!("Xenon’s own folder can’t be written: {e}"))
}

pub fn init(root: &Path) {
    let _ = ROOT.set(root.to_path_buf());
    let Some(cfg) = std::fs::read(local("sync.json")).ok().and_then(|b| serde_json::from_slice::<Config>(&b).ok()).filter(|c| !c.folder.is_empty()) else { return };
    let raw = vault::unhex(&cfg.key).ok().filter(|k| !k.is_empty()).and_then(|k| winintegration::unprotect(&k)).map(Zeroizing::new);
    if let Some(raw) = raw.filter(|r| r.len() == 48) {
        *KEY.lock().unwrap() = Some((Zeroizing::new(raw[..32].try_into().unwrap()), raw[32..].try_into().unwrap()));
    }
    *CONFIG.lock().unwrap() = Some(cfg);
    ON.store(true, SeqCst);
}

fn set_key(cfg: &mut Config, key: Key) {
    let raw = Zeroizing::new([&key.0[..], &key.1].concat());
    cfg.key = winintegration::protect(&raw).map(|b| vault::hex(&b)).unwrap_or_default();
    *KEY.lock().unwrap() = Some(key);
}

pub fn on() -> bool {
    ON.load(SeqCst)
}

fn need_pass() -> bool {
    on() && KEY.lock().unwrap().is_none()
}

/// At browser start.
pub fn start() {
    if need_pass() {
        if let Some(w) = shell::focused_window() {
            shell::add_infobar(w, 0, "Sync needs your passphrase.".into(), vec![("open", "Enter it".into())], shell::InfobarData::Open("xenon://settings/#sync".into(), shell::Kind::Normal));
        }
    } else if on() {
        spawn();
    }
}

fn spawn() {
    std::thread::spawn(|| {
        let _ = run(false);
    });
}

/// Something that may be synced changed here: sync once things are quiet for a moment.
pub fn changed() {
    if !on() || need_pass() {
        return;
    }
    let g = GENERATION.fetch_add(1, SeqCst) + 1;
    app::on_ui_delayed(3000, move || {
        if GENERATION.load(SeqCst) == g {
            spawn();
        }
    });
}

pub fn settings_changed(old: &Settings, new: &Settings) {
    let local = |s: &Settings| st_local(&serde_json::to_value(s).unwrap_or_default());
    if local(old) != local(new) {
        changed();
    }
}

/// A Xenon window got the focus: sync only if the file's date or size is not the one last seen.
pub fn check_file() {
    if !on() || need_pass() {
        return;
    }
    std::thread::spawn(|| {
        let Some(folder) = CONFIG.lock().unwrap().as_ref().map(|c| c.folder.clone()) else { return };
        let now = signature(Path::new(&folder));
        // While a sync is running it takes care of the file itself.
        let idle = RUNNING.try_lock().is_ok();
        if idle && now.is_some() && now != *SEEN.lock().unwrap() {
            let _ = run(false);
        }
    });
}

/// One sync. `create`: also when the file has disappeared (asked for by the user).
pub fn run(create: bool) -> Result<(), String> {
    let _one = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    if !on() {
        return Err("Sync is off".into());
    }
    let r = run_inner(create);
    *ERROR.lock().unwrap() = r.clone().err().unwrap_or_default();
    r
}

fn run_inner(create: bool) -> Result<(), String> {
    let mut cfg = CONFIG.lock().unwrap().clone().ok_or("Sync is off")?;
    let folder = PathBuf::from(&cfg.folder);
    let key = KEY.lock().unwrap().clone().ok_or("Enter the passphrase to go on syncing.")?;
    for _ in 0..4 {
        let sig = signature(&folder);
        *SEEN.lock().unwrap() = sig.clone();
        let sig = sig.ok_or("The folder can’t be reached right now. Xenon syncs again when it is back.")?;
        let main: Option<State> = match read(&folder.join(MAIN))? {
            Some(b) if salt_of(&b)? != key.1 => {
                *KEY.lock().unwrap() = None;
                return Err("The sync file was made anew with another passphrase. Enter it to go on.".into());
            }
            Some(b) => Some(open(&key, &b)?),
            None if create || cfg.last == 0 => None,
            None => return Err("The sync file is gone from the folder. “Sync now” makes it again from this PC.".into()),
        };
        // Copies made with another passphrase, or not complete yet, are left alone.
        let copies: Vec<(PathBuf, State)> = sig.iter().filter(|f| f.0 != MAIN).map(|f| folder.join(&f.0)).filter_map(|p| Some((p.clone(), open(&key, &read(&p).ok()??).ok()?))).collect();
        let remote = copies.iter().fold(main.clone().unwrap_or_default(), |a, (_, s)| union(&a, s));

        let mut mine: Replica = std::fs::read(local("sync.bin")).ok().and_then(|b| open(&key, &b).ok()).unwrap_or_default();
        apply_to_stores(&cfg, &mut mine, &remote)?;
        write_local("sync.bin", &seal(&key, &mine)?)?;

        let out = union(&remote, &mine.state);
        if main.as_ref() != Some(&out) || !copies.is_empty() {
            let bytes = seal(&key, &out)?;
            if signature(&folder).as_ref() != Some(&sig) {
                continue; // another PC wrote meanwhile: merge that too
            }
            write_shared(&folder, &bytes)?;
            for (p, _) in &copies {
                let _ = std::fs::remove_file(p);
            }
            *SEEN.lock().unwrap() = signature(&folder);
        }
        cfg.last = store::now();
        return save(&cfg);
    }
    Err("The sync file keeps changing. Xenon tries again soon.".into())
}

fn apply_to_stores(cfg: &Config, mine: &mut Replica, remote: &State) -> Result<(), String> {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let dir = local("sync-backups").join(now.to_string());
    let backup = |name: &str, bytes: &[u8]| -> Result<(), String> {
        std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(dir.join(name), bytes)).map_err(|e| format!("No backup could be made, so nothing was changed: {e}"))
    };
    if cfg.bookmarks {
        let r = store::bookmarks_if(|b| mine.bookmarks(remote, b, now, |b| backup("bookmarks.html", b.export_html().as_bytes())))?;
        if r {
            app::on_ui(shell::refresh_all);
        }
    } else {
        mine.state.retain(|k, _| !is_bm(k));
        mine.marks.clear();
    }
    if cfg.settings {
        let old = settings::get();
        let mut r = Ok(false);
        let new = settings::update(|s| {
            let mut v = serde_json::to_value(&*s).unwrap_or_default();
            r = mine.settings(remote, &mut v, now, |v| backup("settings.json", v.to_string().as_bytes()));
            if let (Ok(true), Ok(n)) = (&r, serde_json::from_value(v)) {
                *s = n;
            }
        });
        let changed = r?;
        // If the disk is full the change would be gone at the next start and look like a deletion made here.
        let disk: J = std::fs::read(local("xenon.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        if st_local(&disk) != st_local(&serde_json::to_value(&new).unwrap_or_default()) {
            return Err("Xenon’s own folder can’t be written.".into());
        }
        if changed {
            pages::after_settings_change(&old, &new);
        }
    } else {
        mine.state.retain(|k, _| !is_st(k));
    }
    if cfg.passwords {
        // Locked: this PC's copy stays as it is and the file's logins pass through untouched.
        if let Some(r) = vault::edit_all(|d| mine.passwords(remote, d, now, |_| {
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            vault::backup_to(&dir.join("vault.json"))
        })) {
            r?;
        }
    } else {
        mine.state.retain(|k, _| !is_pw(k));
        mine.vault.clear();
    }
    let mut old: Vec<PathBuf> = std::fs::read_dir(local("sync-backups")).into_iter().flatten().flatten().map(|e| e.path()).collect();
    old.sort();
    for d in old.iter().rev().skip(10) {
        let _ = std::fs::remove_dir_all(d);
    }
    Ok(())
}

// ---------------------------------------------------------------- What the settings page calls

pub fn status() -> J {
    let Some(c) = CONFIG.lock().unwrap().clone().filter(|_| on()) else { return json!({ "on": false }) };
    json!({
        "on": true, "folder": c.folder, "bookmarks": c.bookmarks, "settings": c.settings, "passwords": c.passwords, "last": c.last,
        "need_pass": need_pass(), "error": *ERROR.lock().unwrap(), "remembers": !c.key.is_empty(),
        "backups": local("sync-backups").is_dir(),
    })
}

pub fn has_file(folder: &str) -> bool {
    Path::new(folder).join(MAIN).is_file()
}

pub fn set_up(folder: &str, pass: &str, include: &J) -> Result<(), String> {
    if on() {
        return Err("Sync is already on".into());
    }
    let dir = Path::new(folder);
    if !dir.is_absolute() || !dir.is_dir() {
        return Err("Choose a folder first".into());
    }
    let key = match read(&dir.join(MAIN))? {
        Some(b) => {
            let key = derive(pass, salt_of(&b)?)?;
            open::<State>(&key, &b).map_err(|_| "Wrong passphrase, or the sync file is damaged. Nothing was changed.")?;
            key
        }
        None if pass.chars().count() < 10 || vault::strength(pass) < 2 => return Err("Too easy to guess. Use at least 10 characters, for example four random words.".into()),
        None => derive(pass, vault::random())?,
    };
    let _ = std::fs::remove_file(local("sync.bin"));
    let mut cfg = Config { folder: folder.into(), ..Default::default() };
    choose(&mut cfg, include)?;
    set_key(&mut cfg, key);
    save(&cfg)?;
    ON.store(true, SeqCst);
    run(true).inspect_err(|_| turn_off(false))
}

fn choose(cfg: &mut Config, include: &J) -> Result<(), String> {
    let is = |k: &str| include[k] == true;
    (cfg.bookmarks, cfg.settings, cfg.passwords) = (is("bookmarks"), is("settings"), is("passwords"));
    if !(cfg.bookmarks || cfg.settings || cfg.passwords) {
        return Err("Choose at least one thing to sync".into());
    }
    Ok(())
}

pub fn set_include(include: &J) -> Result<(), String> {
    {
        let _one = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
        let mut cfg = CONFIG.lock().unwrap().clone().ok_or("Sync is off")?;
        choose(&mut cfg, include)?;
        save(&cfg)?;
    }
    run(false)
}

/// The passphrase again: after a start without Windows' key storage, or because the file was made anew.
pub fn enter_pass(pass: &str) -> Result<(), String> {
    {
        let _one = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
        let mut cfg = CONFIG.lock().unwrap().clone().ok_or("Sync is off")?;
        if !Path::new(&cfg.folder).is_dir() {
            return Err("The folder can’t be reached right now.".into());
        }
        let copy = std::fs::read(local("sync.bin")).ok();
        let main = read(&Path::new(&cfg.folder).join(MAIN))?;
        let file = main.as_ref().or(copy.as_ref()).ok_or("The sync file is gone. Turn sync off and on again.")?;
        let key = derive(pass, salt_of(file)?)?;
        let wrong = "Wrong passphrase, or the sync file is damaged. Nothing was changed.";
        if main.is_some() { open::<State>(&key, file).map(drop) } else { open::<Replica>(&key, file).map(drop) }.map_err(|_| wrong)?;
        // This PC's copy may still be under the earlier salt; without it the next sync is like a first one (nothing is deleted).
        if let Some(old) = copy.filter(|c| salt_of(c).is_ok_and(|s| s != key.1)) {
            if let Ok(r) = open::<Replica>(&derive(pass, salt_of(&old)?)?, &old) {
                write_local("sync.bin", &seal(&key, &r)?)?;
            }
        }
        set_key(&mut cfg, key);
        save(&cfg)?;
    }
    run(false)
}

pub fn turn_off(delete_file: bool) {
    let _one = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    ON.store(false, SeqCst);
    if let Some(c) = CONFIG.lock().unwrap().take().filter(|_| delete_file) {
        let _ = std::fs::remove_file(Path::new(&c.folder).join(MAIN));
    }
    *KEY.lock().unwrap() = None;
    *SEEN.lock().unwrap() = None;
    ERROR.lock().unwrap().clear();
    let _ = std::fs::remove_file(local("sync.json"));
    let _ = std::fs::remove_file(local("sync.bin"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{BAR, OTHER};

    struct Pc {
        r: Replica,
        b: Bookmarks,
        s: J,
        v: Vault,
        /// This PC's clock is off by this much.
        skew: u64,
        saved: usize,
    }

    impl Pc {
        fn new(skew: u64) -> Pc {
            let s = serde_json::to_value(Settings { first_run_done: true, ..Default::default() }).unwrap();
            Pc { r: Replica::default(), b: Bookmarks::new(), s, v: (vec![], vec![], 1), skew, saved: 0 }
        }
        /// Merge with `file` and return what this PC would write.
        fn sync(&mut self, file: &State, now: u64) -> State {
            let (now, mut n) = (now + self.skew, 0);
            self.r.bookmarks(file, &mut self.b, now, |_| Ok(n += 1)).unwrap();
            self.r.settings(file, &mut self.s, now, |_| Ok(n += 1)).unwrap();
            self.r.passwords(file, &mut self.v, now, |_| Ok(n += 1)).unwrap();
            self.saved += n;
            union(file, &self.r.state)
        }
        fn add(&mut self, parent: u64, url: &str) -> u64 {
            self.b.add(parent, url, Some(url)).unwrap()
        }
        fn del(&mut self, url: &str) {
            let id = self.b.find_url(url).unwrap();
            self.b.delete(id);
        }
        fn urls(&self) -> Vec<String> {
            self.b.flat().into_iter().filter_map(|b| b.url).collect()
        }
        fn login(&mut self, user: &str, pw: &str, updated: u64) {
            let id = self.v.2;
            self.v.2 += 1;
            self.v.0.push(Login { id, origin: "https://a.test".into(), username: user.into(), password: pw.into(), totp: String::new(), note: String::new(), created: 1, updated });
        }
        /// Everything the user sees, without local ids.
        fn view(&self) -> String {
            fn w(b: &Bookmark, d: usize, o: &mut String) {
                o.push_str(&format!("{}{} {:?} {}\n", " ".repeat(d), b.title, b.url, b.added));
                b.children.iter().for_each(|c| w(c, d + 1, o));
            }
            let mut o = String::new();
            self.b.roots.iter().for_each(|r| r.children.iter().for_each(|c| w(c, r.id as usize, &mut o)));
            let mut l: Vec<_> = self.v.0.iter().map(|l| format!("{} {} {}", l.origin, l.username, l.password)).collect();
            l.sort();
            let mut n: Vec<_> = self.v.1.iter().map(|n| format!("{} {}", n.title, n.body)).collect();
            n.sort();
            format!("{o}{l:?}{n:?}{:?}", st_local(&self.s))
        }
    }

    /// Everyone syncs until nothing changes any more.
    fn settle(pcs: &mut [Pc], mut file: State, now: u64) -> State {
        for _ in 0..6 {
            let before = file.clone();
            for p in pcs.iter_mut() {
                file = p.sync(&file, now);
            }
            if file == before {
                for p in pcs.iter() {
                    assert_eq!(p.view(), pcs[0].view());
                }
                return file;
            }
        }
        panic!("does not come to rest");
    }

    #[test]
    fn first_sync_joins_without_duplicates_or_loss() {
        let mut p = [Pc::new(0), Pc::new(0)];
        for (i, own) in ["https://a.test/", "https://b.test/"].iter().enumerate() {
            let f = p[i].b.add(BAR, "Work", None).unwrap();
            p[i].add(f, "https://both.test/");
            p[i].add(f, own);
            p[i].add(OTHER, &format!("https://o{i}.test/"));
            p[i].s["custom_rules"] = json!(format!("||both^\n||own{i}^"));
            p[i].login("ann", ["old", "new"][i], [5, 9][i]);
            p[i].login(["bob", "cy"][i], "x", 1);
            p[i].v.1.push(Note { id: 50, title: "wifi".into(), body: ["one", "two"][i].into(), updated: 1 });
            p[i].v.2 = 51;
        }
        p[0].s["theme"] = json!("light");
        settle(&mut p, State::new(), 100);
        let bar = &p[1].b.roots[0].children;
        assert_eq!((bar.len(), bar[0].children.len()), (1, 3), "one Work folder with all three");
        assert_eq!(p[1].urls().len(), 5);
        assert_eq!(p[0].s["custom_rules"], "||both^\n||own0^\n||own1^");
        assert_eq!(p[1].s["theme"], "light", "the file's settings win on joining");
        assert_eq!(p[0].v.0.iter().find(|l| l.username == "ann").unwrap().password, "new", "the newer password wins");
        assert_eq!((p[0].v.0.len(), p[0].v.1.len()), (3, 2), "both notes named wifi stay");
        assert!(p.iter().all(|p| p.saved > 0), "what was replaced is backed up");
    }

    #[test]
    fn deletions_edits_folders_and_clocks() {
        // The second PC's clock runs a year ahead.
        let mut p = [Pc::new(0), Pc::new(31_000_000_000)];
        let work = p[0].b.add(BAR, "Work", None).unwrap();
        for u in ["https://1.test/", "https://2.test/", "https://3.test/"] {
            p[0].add(work, u);
        }
        let file = settle(&mut p, State::new(), 1000);
        // Renaming and moving a folder here does not bring back what was deleted inside it there.
        p[0].b.update(work, Some("Job"), None).unwrap();
        p[0].b.move_to(work, OTHER, 0).unwrap();
        p[1].del("https://1.test/");
        // Deleted there, edited here: the edit stays, whatever the clocks say.
        p[1].del("https://2.test/");
        let id = p[0].b.find_url("https://2.test/").unwrap();
        p[0].b.update(id, Some("Edited"), None).unwrap();
        let file = settle(&mut p, file, 2000);
        assert_eq!(p[1].b.roots[1].children[0].title, "Job");
        assert_eq!(p[1].urls(), ["https://3.test/", "https://2.test/"], "a rescued item goes last");
        // A folder deleted there while something was added to it here: only the addition survives, in Other bookmarks.
        let w1 = p[1].b.roots[1].children[0].id;
        p[1].b.delete(w1);
        p[0].add(work, "https://new.test/");
        let file = settle(&mut p, file, 3000);
        assert_eq!(p[1].urls(), ["https://new.test/"]);
        // Added again after a deletion, by the PC with the slow clock.
        p[1].del("https://new.test/");
        let file = settle(&mut p, file, 4000);
        p[0].add(BAR, "https://new.test/");
        let file = settle(&mut p, file, 4001);
        assert_eq!(p[1].urls(), ["https://new.test/"]);
        // Each PC moves one folder into the other: neither vanishes.
        let (x, y) = (p[0].b.add(BAR, "X", None).unwrap(), p[0].b.add(BAR, "Y", None).unwrap());
        p[0].add(x, "https://x.test/");
        p[0].add(y, "https://y.test/");
        let file = settle(&mut p, file, 5000);
        p[0].b.move_to(x, y, 0).unwrap();
        let (x1, y1) = (p[1].b.roots[0].children[1].id, p[1].b.roots[0].children[2].id);
        p[1].b.move_to(y1, x1, 0).unwrap();
        let file = settle(&mut p, file, 6000);
        assert_eq!(p[0].urls().len(), 3);
        // A bookmarks file that was lost or reset is refilled, not taken for "delete everything".
        p[1].b = Bookmarks::new();
        settle(&mut p, file, 7000);
        assert_eq!(p[0].urls().len(), 3);
    }

    #[test]
    fn locked_vault_and_newer_records_pass_through() {
        let (mut a, mut b) = (Pc::new(0), Pc::new(0));
        a.login("ann", "pw", 1);
        let mut file = a.sync(&State::new(), 1);
        file.insert("st/v/from_the_future".into(), Rec { t: 9, v: Some(json!([1])) });
        // Vault locked on b: only bookmarks and settings run.
        b.r.bookmarks(&file, &mut b.b, 2, |_| Ok(())).unwrap();
        b.r.settings(&file, &mut b.s, 2, |_| Ok(())).unwrap();
        let file = union(&file, &b.r.state);
        assert!(live(&file, "pw/l/https://a.test\nann").is_some() && live(&file, "st/v/from_the_future").is_some());
        let file = b.sync(&file, 3);
        assert_eq!(b.v.0[0].password, "pw");
        b.v.0.clear();
        let file = b.sync(&file, 4);
        a.sync(&file, 5);
        assert!(a.v.0.is_empty() && live(&file, "st/v/from_the_future").is_some());
    }

    #[test]
    fn random_histories_converge_and_lose_nothing() {
        for seed in 1..=150u64 {
            let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let mut rnd = |n: usize| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                (x >> 20) as usize % n
            };
            let mut p = [Pc::new(0), Pc::new(5_000_000), Pc::new(77)];
            // Two files: a cloud service with a stale or conflicted copy of the other.
            let mut files = [State::new(), State::new()];
            let (mut made, mut deleted, mut rules): (Vec<String>, HashSet<String>, Vec<String>) = Default::default();
            for i in 0..120 {
                let q = &mut p[rnd(3)];
                let mut folders = vec![BAR, OTHER];
                fn find(b: &Bookmark, f: &mut Vec<u64>) {
                    b.children.iter().filter(|c| c.url.is_none()).for_each(|c| {
                        f.push(c.id);
                        find(c, f)
                    });
                }
                q.b.roots.iter().for_each(|r| find(r, &mut folders));
                let folder = folders[rnd(folders.len())];
                let marks = q.b.flat();
                let mark = (!marks.is_empty()).then(|| marks[rnd(marks.len())].clone());
                match (rnd(11), mark) {
                    (0 | 1, _) => {
                        made.push(format!("https://{i}.test/"));
                        q.add(folder, made.last().unwrap());
                    }
                    (2, _) => drop(q.b.add(folder, ["A", "B", "C"][rnd(3)], None)),
                    (3, Some(m)) => {
                        deleted.insert(m.url.clone().unwrap());
                        q.b.delete(m.id);
                    }
                    (4, Some(m)) => drop(q.b.move_to(m.id, folder, rnd(4))),
                    (5, Some(m)) => q.b.update(m.id, Some(&format!("t{i}")), None).unwrap(),
                    (6, _) if folder > OTHER => drop(q.b.move_to(folder, folders[rnd(folders.len())], rnd(4))),
                    (7, _) if folder > OTHER => {
                        // Deleting a folder deletes what is in it.
                        let before: HashSet<String> = q.urls().into_iter().collect();
                        q.b.delete(folder);
                        let after: HashSet<String> = q.urls().into_iter().collect();
                        deleted.extend(before.difference(&after).cloned());
                    }
                    (8, _) => {
                        rules.push(format!("||r{i}^"));
                        q.s["custom_rules"] = json!(format!("{}\n||r{i}^", q.s["custom_rules"].as_str().unwrap()));
                        q.s["theme"] = json!(["dark", "light"][rnd(2)]);
                        q.login(&format!("u{i}"), "p", i);
                    }
                    _ => {
                        let f = rnd(2);
                        files[f] = q.sync(&files[f], 1000 + i);
                    }
                }
            }
            let file = settle(&mut p, union(&files[0], &files[1]), 2000);
            let have = p[0].urls();
            assert_eq!(have.iter().collect::<HashSet<_>>().len(), have.len(), "duplicate, seed {seed}");
            for u in &made {
                assert!(have.contains(u) || deleted.contains(u), "lost {u}, seed {seed}");
            }
            let mut r = items(&p[0].s, "custom_rules");
            r.sort();
            rules.sort();
            assert_eq!((r, p[0].v.0.len()), (rules.clone(), rules.len()), "seed {seed}");
            // Deletions on one PC, renames and moves of folders on another: nothing deleted comes back.
            let gone: Vec<String> = have.iter().step_by(2).cloned().collect();
            gone.iter().for_each(|u| p[1].del(u));
            for f in p[0].b.roots[1].children.iter().filter(|c| c.url.is_none()).map(|c| c.id).collect::<Vec<_>>() {
                p[0].b.update(f, Some("renamed"), None).unwrap();
                p[0].b.move_to(f, BAR, 0).unwrap();
            }
            settle(&mut p, file, 3000);
            let now = p[2].urls();
            assert!(gone.iter().all(|u| !now.contains(u)) && now.len() == have.len() - gone.len(), "seed {seed}");
        }
    }

    #[test]
    fn file_refuses_wrong_key_tampering_truncation_and_newer_versions() {
        let key = derive("four random words here", [7; 16]).unwrap();
        let data = State::from([("bm/n/uhttps://secret.test/".into(), Rec { t: 1, v: Some(json!("hush")) })]);
        let f = seal(&key, &data).unwrap();
        assert_eq!(open::<State>(&key, &f).unwrap(), data);
        assert_ne!(f, seal(&key, &data).unwrap(), "fresh nonce");
        assert!(!String::from_utf8_lossy(&f).contains("secret") && !String::from_utf8_lossy(&f).contains("hush"));
        assert!(open::<State>(&derive("four random words herE", [7; 16]).unwrap(), &f).is_err());
        for i in 0..f.len() {
            let mut bad = f.clone();
            bad[i] ^= 1;
            assert!(open::<State>(&key, &bad).is_err(), "byte {i}");
            assert!(open::<State>(&key, &f[..i]).is_err(), "cut at {i}");
        }
        let mut new = f.clone();
        new[9] = 2;
        assert!(open::<State>(&key, &new).unwrap_err().contains("newer Xenon"));
    }
}
