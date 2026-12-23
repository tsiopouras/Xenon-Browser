//! Xenon password vault: logins and secure notes encrypted at rest.
//! Key = Argon2id(master password, random salt; 64 MiB, 3 passes); data sealed with
//! XChaCha20-Poly1305 (random 24-byte nonce per save). The key lives only in memory
//! while unlocked, is zeroized on lock, and the vault auto-locks after inactivity.

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use zeroize::{Zeroize, Zeroizing};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Login {
    pub id: u64,
    pub origin: String,
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub note: String,
    /// Key of the changing codes for two-step sign-in, or its otpauth:// address.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub totp: String,
    pub created: u64,
    pub updated: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Note {
    pub id: u64,
    pub title: String,
    pub body: String,
    pub updated: u64,
}

#[derive(Serialize, Deserialize, Default, Clone)]
struct Data {
    logins: Vec<Login>,
    notes: Vec<Note>,
    never_save: Vec<String>,
    next_id: u64,
}

impl Drop for Data {
    fn drop(&mut self) {
        for l in &mut self.logins {
            l.password.zeroize();
        }
        for n in &mut self.notes {
            n.body.zeroize();
        }
    }
}

#[derive(Serialize, Deserialize)]
struct File {
    v: u32,
    m_kib: u32,
    t: u32,
    p: u32,
    salt: String,
    nonce: String,
    data: String,
}

struct Open {
    key: Zeroizing<[u8; 32]>,
    salt: [u8; 16],
    data: Data,
    last_used: std::time::Instant,
}

static PATH: OnceLock<PathBuf> = OnceLock::new();
static OPEN: Mutex<Option<Open>> = Mutex::new(None);
static TIMEOUT_SECS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(15 * 60);

pub fn init(profile_root: &Path) {
    let _ = PATH.set(profile_root.join("vault.json"));
}

fn path() -> &'static Path {
    PATH.get().map(PathBuf::as_path).unwrap_or(Path::new("vault.json"))
}

pub fn set_timeout_minutes(m: u64) {
    TIMEOUT_SECS.store(m.max(1) * 60, std::sync::atomic::Ordering::Relaxed);
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn unhex(s: &str) -> Result<Vec<u8>, String> {
    if s.len() % 2 != 0 {
        return Err("corrupt vault".into());
    }
    (0..s.len()).step_by(2).map(|i| s.get(i..i + 2).and_then(|b| u8::from_str_radix(b, 16).ok()).ok_or_else(|| "corrupt vault".to_string())).collect()
}

pub fn random<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).expect("OS random number generator unavailable");
    b
}

pub const M_KIB: u32 = 64 * 1024;
pub const T: u32 = 3;
pub const P: u32 = 1;

pub fn derive(password: &str, salt: &[u8], m: u32, t: u32, p: u32) -> Result<Zeroizing<[u8; 32]>, String> {
    let params = Params::new(m, t, p, Some(32)).map_err(|e| e.to_string())?;
    let mut key = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password.as_bytes(), salt, &mut *key)
        .map_err(|e| e.to_string())?;
    Ok(key)
}

fn seal(open: &Open) -> Result<(), String> {
    let plain = Zeroizing::new(serde_json::to_vec(&open.data).map_err(|e| e.to_string())?);
    let nonce: [u8; 24] = random();
    let cipher = XChaCha20Poly1305::new_from_slice(&*open.key).map_err(|e| e.to_string())?;
    let ct = cipher.encrypt(XNonce::from_slice(&nonce), plain.as_slice()).map_err(|_| "encryption failed")?;
    let f = File { v: 1, m_kib: M_KIB, t: T, p: P, salt: hex(&open.salt), nonce: hex(&nonce), data: hex(&ct) };
    let json = serde_json::to_vec(&f).map_err(|e| e.to_string())?;
    let tmp = path().with_extension("tmp");
    std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path()).map_err(|e| e.to_string())?;
    crate::sync::changed();
    Ok(())
}

pub fn exists() -> bool {
    path().exists()
}

/// True if unlocked (and not timed out — checking counts as no activity).
pub fn is_unlocked() -> bool {
    let mut g = OPEN.lock().unwrap();
    if g.as_ref().is_some_and(|o| o.last_used.elapsed().as_secs() > TIMEOUT_SECS.load(std::sync::atomic::Ordering::Relaxed)) {
        *g = None;
    }
    g.is_some()
}

pub fn create(master: &str) -> Result<(), String> {
    if exists() {
        return Err("A vault already exists".into());
    }
    if master.chars().count() < 8 {
        return Err("Use at least 8 characters for the master password".into());
    }
    let salt: [u8; 16] = random();
    let key = derive(master, &salt, M_KIB, T, P)?;
    let open = Open { key, salt, data: { let mut d = Data::default(); d.next_id = 1; d }, last_used: std::time::Instant::now() };
    seal(&open)?;
    *OPEN.lock().unwrap() = Some(open);
    Ok(())
}

pub fn unlock(master: &str) -> Result<(), String> {
    let f: File = serde_json::from_slice(&std::fs::read(path()).map_err(|_| "No vault yet")?).map_err(|_| "corrupt vault")?;
    let salt_v = unhex(&f.salt)?;
    let salt: [u8; 16] = salt_v.try_into().map_err(|_| "corrupt vault")?;
    let key = derive(master, &salt, f.m_kib, f.t, f.p)?;
    let cipher = XChaCha20Poly1305::new_from_slice(&*key).map_err(|e| e.to_string())?;
    let nonce = unhex(&f.nonce)?;
    if nonce.len() != 24 {
        return Err("corrupt vault".into());
    }
    let plain = Zeroizing::new(cipher.decrypt(XNonce::from_slice(&nonce), unhex(&f.data)?.as_slice()).map_err(|_| "Wrong master password")?);
    let data: Data = serde_json::from_slice(&plain).map_err(|_| "corrupt vault")?;
    *OPEN.lock().unwrap() = Some(Open { key, salt, data, last_used: std::time::Instant::now() });
    crate::sync::changed();
    Ok(())
}

pub fn lock() {
    *OPEN.lock().unwrap() = None; // Zeroizing key + Data::drop wipe secrets
}

pub fn change_master(old: &str, new: &str) -> Result<(), String> {
    unlock(old)?;
    if new.chars().count() < 8 {
        return Err("Use at least 8 characters for the master password".into());
    }
    let mut g = OPEN.lock().unwrap();
    let o = g.as_mut().ok_or("locked")?;
    o.salt = random();
    o.key = derive(new, &o.salt, M_KIB, T, P)?;
    seal(o)
}

fn with<R>(f: impl FnOnce(&mut Open) -> Result<R, String>, save: bool) -> Result<R, String> {
    if !is_unlocked() {
        return Err("Vault is locked".into());
    }
    let mut g = OPEN.lock().unwrap();
    let o = g.as_mut().ok_or("Vault is locked")?;
    o.last_used = std::time::Instant::now();
    let r = f(o)?;
    if save {
        seal(o)?;
    }
    Ok(r)
}

/// For sync: all logins, notes and the next id. None while locked; does not count as activity, so the vault
/// still locks by itself. Saves only if `f` says it changed something.
pub fn edit_all(f: impl FnOnce(&mut (Vec<Login>, Vec<Note>, u64)) -> Result<bool, String>) -> Option<Result<(), String>> {
    if !is_unlocked() {
        return None;
    }
    let mut g = OPEN.lock().unwrap();
    let o = g.as_mut()?;
    let mut new = o.data.clone();
    let mut d = (std::mem::take(&mut new.logins), std::mem::take(&mut new.notes), new.next_id);
    let r = f(&mut d);
    (new.logins, new.notes, new.next_id) = d;
    Some(match r {
        Ok(true) => {
            let old = std::mem::replace(&mut o.data, new);
            seal(o).inspect_err(|_| o.data = old)
        }
        r => r.map(drop),
    })
}

/// Origin key for matching: scheme + host (+ port), no path.
pub fn origin_of(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else { return url.to_string() };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    format!("{scheme}://{}", host.to_ascii_lowercase())
}

pub fn logins_for(url: &str) -> Vec<Login> {
    let origin = origin_of(url);
    with(|o| Ok(o.data.logins.iter().filter(|l| l.origin == origin).cloned().collect()), false).unwrap_or_default()
}

/// Returns "saved", "updated", "unchanged" or "never".
pub fn save_login(url: &str, username: &str, password: &str) -> Result<&'static str, String> {
    let origin = origin_of(url);
    let now = crate::store::now();
    with(
        |o| {
            if o.data.never_save.contains(&origin) {
                return Ok("never");
            }
            if let Some(l) = o.data.logins.iter_mut().find(|l| l.origin == origin && l.username == username) {
                if l.password == password {
                    return Ok("unchanged");
                }
                l.password = password.to_string();
                l.updated = now;
                return Ok("updated");
            }
            let id = o.data.next_id.max(1);
            o.data.next_id = id + 1;
            o.data.logins.push(Login { id, origin, username: username.into(), password: password.into(), note: String::new(), totp: String::new(), created: now, updated: now });
            Ok("saved")
        },
        true,
    )
}

/// Would saving this login change anything? (decides whether to show the save prompt)
pub fn needs_save(url: &str, username: &str, password: &str) -> bool {
    let origin = origin_of(url);
    if !is_unlocked() {
        return true;
    }
    with(
        |o| {
            Ok(!o.data.never_save.contains(&origin)
                && !o.data.logins.iter().any(|l| l.origin == origin && l.username == username && l.password == password))
        },
        false,
    )
    .unwrap_or(true)
}

pub fn never_save(url: &str) -> Result<(), String> {
    let origin = origin_of(url);
    with(
        |o| {
            if !o.data.never_save.contains(&origin) {
                o.data.never_save.push(origin);
            }
            Ok(())
        },
        true,
    )
}

pub fn update_login(id: u64, origin: &str, username: &str, password: &str, note: &str, totp: Option<&str>) -> Result<(), String> {
    if totp.is_some_and(|t| !t.is_empty() && crate::otp::code(t, 0).is_none()) {
        return Err("That is not a two-step key. Sites show it as text next to the QR code.".into());
    }
    with(
        |o| {
            let l = o.data.logins.iter_mut().find(|l| l.id == id).ok_or("not found")?;
            l.origin = origin_of(origin);
            l.username = username.into();
            l.password = password.into();
            l.note = note.into();
            if let Some(t) = totp {
                l.totp = t.trim().into();
            }
            l.updated = crate::store::now();
            Ok(())
        },
        true,
    )
}

pub fn delete_login(id: u64) -> Result<(), String> {
    with(
        |o| {
            o.data.logins.retain(|l| l.id != id);
            Ok(())
        },
        true,
    )
}

/// Logins with duplicate-password counts (passwords included: only for the unlocked vault page).
pub fn list(q: &str) -> Result<Vec<(Login, usize)>, String> {
    let q = q.to_lowercase();
    with(
        |o| {
            Ok(o.data
                .logins
                .iter()
                .filter(|l| q.is_empty() || l.origin.to_lowercase().contains(&q) || l.username.to_lowercase().contains(&q))
                .map(|l| (l.clone(), o.data.logins.iter().filter(|x| x.password == l.password).count() - 1))
                .collect())
        },
        false,
    )
}

pub fn notes() -> Result<Vec<Note>, String> {
    with(|o| Ok(o.data.notes.clone()), false)
}

pub fn save_note(id: Option<u64>, title: &str, body: &str) -> Result<u64, String> {
    with(
        |o| {
            let now = crate::store::now();
            if let Some(n) = id.and_then(|id| o.data.notes.iter_mut().find(|n| n.id == id)) {
                n.title = title.into();
                n.body = body.into();
                n.updated = now;
                return Ok(n.id);
            }
            let id = o.data.next_id.max(1);
            o.data.next_id = id + 1;
            o.data.notes.push(Note { id, title: title.into(), body: body.into(), updated: now });
            Ok(id)
        },
        true,
    )
}

pub fn delete_note(id: u64) -> Result<(), String> {
    with(
        |o| {
            o.data.notes.retain(|n| n.id != id);
            Ok(())
        },
        true,
    )
}

/// Import a password CSV exported by Chrome/Edge/Brave/Firefox (name,url,username,password[,note]).
pub fn import_csv(text: &str) -> Result<usize, String> {
    let mut rows = parse_csv(text).into_iter();
    let header: Vec<String> = rows.next().unwrap_or_default().iter().map(|h| h.to_lowercase()).collect();
    let col = |names: &[&str]| header.iter().position(|h| names.contains(&h.as_str()));
    let (u, n, p) = (col(&["url", "origin", "login_uri"]), col(&["username", "login_username"]), col(&["password", "login_password"]));
    let (Some(u), Some(n), Some(p)) = (u, n, p) else { return Err("Unrecognised CSV header".into()) };
    let mut count = 0;
    for r in rows {
        if let (Some(url), Some(user), Some(pw)) = (r.get(u), r.get(n), r.get(p)) {
            if url.starts_with("http") && !pw.is_empty() && matches!(save_login(url, user, pw)?, "saved" | "updated") {
                count += 1;
            }
        }
    }
    Ok(count)
}

fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut field, mut quoted) = (vec![], vec![], String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            ('"', q) => quoted = !q,
            (',', false) => row.push(std::mem::take(&mut field)),
            ('\n', false) => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            ('\r', false) => {}
            (c, _) => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// Copy of the encrypted vault file (still protected by the master password).
pub fn backup_to(dest: &Path) -> Result<(), String> {
    std::fs::copy(path(), dest).map(|_| ()).map_err(|e| e.to_string())
}

/// Password generator using the OS CSPRNG, guaranteeing one character from each chosen class.
pub fn generate(len: usize, upper: bool, digits: bool, symbols: bool) -> String {
    let len = len.clamp(8, 128);
    let mut classes: Vec<&[u8]> = vec![b"abcdefghijkmnopqrstuvwxyz"];
    if upper {
        classes.push(b"ABCDEFGHJKLMNPQRSTUVWXYZ");
    }
    if digits {
        classes.push(b"23456789");
    }
    if symbols {
        classes.push(b"!@#$%^&*-_=+?");
    }
    let all: Vec<u8> = classes.concat();
    let pick = |set: &[u8]| -> u8 {
        // rejection sampling: no modulo bias
        let limit = 256 - (256 % set.len());
        loop {
            let [b] = random::<1>();
            if (b as usize) < limit {
                return set[b as usize % set.len()];
            }
        }
    };
    let mut out: Vec<u8> = classes.iter().map(|c| pick(c)).collect();
    while out.len() < len {
        out.push(pick(&all));
    }
    for i in (1..out.len()).rev() {
        let j = loop {
            let [b] = random::<1>();
            if (b as usize) < 256 - (256 % (i + 1)) {
                break b as usize % (i + 1);
            }
        };
        out.swap(i, j);
    }
    String::from_utf8(out).unwrap()
}

/// Rough strength 0 (very weak) – 4 (strong) from estimated entropy.
pub fn strength(pw: &str) -> u8 {
    let mut pool = 0;
    if pw.chars().any(|c| c.is_ascii_lowercase()) {
        pool += 26;
    }
    if pw.chars().any(|c| c.is_ascii_uppercase()) {
        pool += 26;
    }
    if pw.chars().any(|c| c.is_ascii_digit()) {
        pool += 10;
    }
    if pw.chars().any(|c| !c.is_ascii_alphanumeric()) {
        pool += 32;
    }
    let distinct = pw.chars().collect::<std::collections::HashSet<_>>().len();
    let bits = (distinct.max(1) as f64).min(pw.chars().count() as f64) * (pool.max(1) as f64).log2();
    match bits as u32 {
        0..28 => 0,
        28..36 => 1,
        36..60 => 2,
        60..80 => 3,
        _ => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vault_lifecycle() {
        let d = std::env::temp_dir().join(format!("xenon-vault-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let _ = std::fs::remove_file(d.join("vault.json"));
        init(&d);
        assert!(create("short").is_err());
        create("correct horse battery").unwrap();
        assert_eq!(save_login("https://Site.test/login?x", "ann", "hunter2!").unwrap(), "saved");
        assert_eq!(save_login("https://site.test/other", "ann", "hunter2!").unwrap(), "unchanged");
        assert_eq!(save_login("https://site.test/", "ann", "n3w").unwrap(), "updated");
        save_login("https://b.test/", "bob", "n3w").unwrap();
        assert_eq!(logins_for("https://site.test/a").len(), 1);
        assert_eq!(list("").unwrap().iter().find(|l| l.0.username == "bob").unwrap().1, 1, "duplicate password counted");
        save_note(None, "wifi", "secret-note").unwrap();
        // ciphertext on disk never contains the secrets
        let raw = std::fs::read_to_string(d.join("vault.json")).unwrap();
        assert!(!raw.contains("n3w") && !raw.contains("secret-note") && !raw.contains("site.test"));
        lock();
        assert!(logins_for("https://site.test/").is_empty());
        assert_eq!(unlock("wrong password"), Err("Wrong master password".into()));
        unlock("correct horse battery").unwrap();
        assert_eq!(notes().unwrap()[0].body, "secret-note");
        change_master("correct horse battery", "another long one").unwrap();
        lock();
        assert!(unlock("correct horse battery").is_err());
        unlock("another long one").unwrap();
        let n = import_csv("name,url,username,password\nx,https://csv.test/,c,\"p,w\"\"1\"\n").unwrap();
        assert_eq!(n, 1);
        assert_eq!(logins_for("https://csv.test/")[0].password, "p,w\"1");
        lock();
    }

    #[test]
    fn generator_and_strength() {
        let p = generate(20, true, true, true);
        assert_eq!(p.len(), 20);
        assert!(p.chars().any(|c| c.is_ascii_uppercase()) && p.chars().any(|c| c.is_ascii_digit()));
        assert_ne!(generate(20, true, true, true), p);
        assert!(strength("password") <= 1);
        assert_eq!(strength(&p), 4);
    }
}
