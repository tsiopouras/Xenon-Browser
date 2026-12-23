//! The supporter pack: looks, for people who paid for Xenon's development. Never anything about privacy or safety.
//!
//! A key works on one PC at a time. When it is entered, Xenon asks the key server once (website/functions/api/key.js),
//! which answers with a pass: the supporter's number, signed for this PC. From then on the pass is checked here, offline.
//! Xenon is open source, so whoever wants to can build it without this check, and that is fine.

use crate::settings::Settings;
use crate::vault::{hex, unhex};
use ed25519_dalek::{Signature, VerifyingKey};
use serde_json::json;

/// The key server's public key; for builds that nobody gets, the one of the tests, whose private half is in them.
const PUBLIC: &str = if cfg!(any(test, debug_assertions, feature = "test-key")) {
    "3e9aa552ee225b166cb1a8e9971314ffd4a23bc6c60967b14530640e5e97d71b"
} else {
    "bdc04227e341487cd0c70d25fbf36ae25800ca20644554397b7228cd34f92ebd"
};

const SERVER: &str = if cfg!(feature = "test-key") { "http://127.0.0.1:8211/api/key" } else { "https://xenonbrowser.pages.dev/api/key" };
/// What is in the pack, and where to get it.
pub const SHOP: &str = "https://xenonbrowser.pages.dev/supporter";

pub const SCENES: [&str; 6] = ["aurora", "waves", "stars", "dawn", "embers", "snow"];
pub const CLOCKS: [&str; 5] = ["thin", "outline", "serif", "stacked", "words"];
pub const LAYOUTS: [&str; 3] = ["corner", "left", "giant"];

/// This PC, for the key server: a fingerprint that says nothing about it and stays the same after a new installation.
fn device() -> Option<[u8; 16]> {
    use sha2::{Digest, Sha256};
    let id = crate::winintegration::machine_id().filter(|i| !i.trim().is_empty())?;
    Sha256::digest(format!("xenon supporter {}", id.trim()))[..16].try_into().ok()
}

/// The supporter's number, or None without a pass for this PC.
pub fn number(pass: &str) -> Option<u32> {
    if pass.is_empty() { None } else { number_for(pass, &device()?) }
}

fn number_for(pass: &str, device: &[u8; 16]) -> Option<u32> {
    let b = unhex(pass).ok()?;
    let (n, signature) = b.split_first_chunk::<4>()?;
    let public: [u8; 32] = unhex(PUBLIC).ok()?.try_into().ok()?;
    let text = [b"xenon pass ", &n[..], device].concat();
    VerifyingKey::from_bytes(&public).ok()?.verify_strict(&text, &Signature::from_slice(signature).ok()?).ok()?;
    Some(u32::from_be_bytes(*n))
}

fn ask(what: &str, key: &str) -> Result<serde_json::Value, String> {
    let device = device().ok_or("Xenon could not tell this PC from others.")?;
    let q = json!({"do": what, "key": key, "device": hex(&device)}).to_string();
    let a = crate::net::json("The key server", "POST", SERVER, &[("Content-Type", "application/json")], Some(&q)).map_err(|e| e.replace("reach The", "reach the"))?;
    a["error"].as_str().map_or(Ok(a.clone()), |e| Err(e.to_string()))
}

/// Use a key on this PC: the pass. Waits for the network.
pub fn redeem(key: &str) -> Result<String, String> {
    let a = ask("use", key)?;
    let pass = a["pass"].as_str().unwrap_or_default();
    number(pass).map(|_| pass.to_string()).ok_or_else(|| "The key server's answer was not genuine.".into())
}

/// Let the key be used on another PC. Waits for the network.
pub fn free(key: &str) -> Result<(), String> {
    ask("free", key).map(|_| ())
}

/// Settings may hold the pack's looks only with a key, and only ones that exist. True if something had to go.
pub fn check(s: &mut Settings) -> bool {
    let paid = number(&s.supporter_pass).is_some();
    if !paid {
        s.supporter_pass.clear();
    }
    let known = |list: &[&str], v: &str| paid && list.contains(&v);
    let mut gone = false;
    let mut keep = |v: &mut String, ok: bool| {
        if !v.is_empty() && !ok {
            v.clear();
            gone = true;
        }
    };
    let ok = known(&["day", "music"], &s.living);
    keep(&mut s.living, ok);
    let ok = known(&SCENES, &s.start_scene);
    keep(&mut s.start_scene, ok);
    let ok = known(&CLOCKS, &s.clock_style);
    keep(&mut s.clock_style, ok);
    let ok = known(&LAYOUTS, &s.start_layout);
    keep(&mut s.start_layout, ok);
    let ok = paid && crate::icons::png(&s.app_icon).is_some();
    keep(&mut s.app_icon, ok);
    gone
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASS: &str = "0000002a611fc796d3aa07ac13b794e4ae13d3ce4d3504a08d438fde31127c2374a4f8c83b0af999c3ba1ef40d1fe91a59e879775976c74d2e736e59e308b6d00d021805";

    #[test]
    fn passes() {
        let here = [0x11; 16];
        assert_eq!(number_for(PASS, &here), Some(42));
        assert_eq!(number_for(PASS, &[0x12; 16]), None, "copied to another PC");
        assert_eq!(number(PASS), None);
        for i in 0..PASS.len() {
            let mut p = PASS.as_bytes().to_vec();
            p[i] = if p[i] == b'0' { b'1' } else { b'0' };
            assert_eq!(number_for(std::str::from_utf8(&p).unwrap(), &here), None, "changed at {i}");
        }
        for p in ["", "00", "0000002a", "x", "\u{e9}\u{e9}", "a\u{e9}b", &PASS[..60]] {
            assert_eq!(number_for(p, &here), None);
        }
    }

    #[test]
    fn looks_need_a_pass() {
        let mut s = Settings { supporter_pass: PASS.into(), living: "day".into(), start_scene: "stars".into(), clock_style: "thin".into(), app_icon: "night".into(), ..Default::default() };
        assert!(check(&mut s) && s.living.is_empty() && s.start_scene.is_empty() && s.clock_style.is_empty() && s.app_icon.is_empty() && s.supporter_pass.is_empty());
    }
}
