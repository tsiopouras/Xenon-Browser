//! The supporter pack: looks, for people who paid for Xenon's development. Never anything about privacy or safety.
//!
//! A key is a number and its signature (scripts/supporter-keys.py). It is checked here, offline: nobody is told that it is
//! used. Xenon is open source, so whoever wants to can build it without this check, and that is fine.

use crate::settings::Settings;
use ed25519_dalek::{Signature, VerifyingKey};

#[cfg(not(any(test, feature = "test-key")))]
#[rustfmt::skip]
const PUBLIC: [u8; 32] = [
    0x67, 0xda, 0x67, 0xc9, 0xef, 0x98, 0x8d, 0xc6, 0x8b, 0x31, 0x05, 0x51, 0xa6, 0x29, 0x23, 0x27,
    0x0c, 0xee, 0xb9, 0x7a, 0x90, 0x42, 0x0f, 0x35, 0x47, 0xba, 0x52, 0x34, 0x2b, 0x3d, 0xb4, 0x80,
];

/// Of a key pair made for the tests alone: the key in them opens nothing.
#[cfg(any(test, feature = "test-key"))]
#[rustfmt::skip]
const PUBLIC: [u8; 32] = [
    0x10, 0xc2, 0x04, 0x71, 0xcb, 0x83, 0xf2, 0xfb, 0x72, 0xaa, 0xa6, 0x85, 0x1b, 0x39, 0xee, 0x52,
    0x2d, 0xcc, 0x1f, 0x71, 0x1c, 0x4a, 0x58, 0x2c, 0x27, 0x23, 0x7c, 0x1e, 0x80, 0x03, 0xc0, 0xc9,
];

/// Where to buy a key. Empty until there is a shop: then the settings page says so instead of showing a button.
pub const SHOP: &str = "";

pub const SCENES: [&str; 6] = ["aurora", "waves", "stars", "dawn", "embers", "snow"];
pub const CLOCKS: [&str; 5] = ["thin", "outline", "serif", "stacked", "words"];
pub const LAYOUTS: [&str; 3] = ["corner", "left", "giant"];

/// The supporter's number, or None if the key is not one.
pub fn number(key: &str) -> Option<u32> {
    let text: String = key.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_uppercase();
    let b = from_base32(text.strip_prefix("XENON-")?)?;
    let (n, signature) = b.split_first_chunk::<4>()?;
    let signature = Signature::from_slice(signature).ok()?;
    VerifyingKey::from_bytes(&PUBLIC).ok()?.verify_strict(&[b"xenon supporter ", &n[..]].concat(), &signature).ok()?;
    Some(u32::from_be_bytes(*n))
}

fn from_base32(s: &str) -> Option<Vec<u8>> {
    let (mut out, mut bits, mut n) = (vec![], 0u32, 0);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'2'..=b'7' => c - b'2' + 26,
            _ => return None,
        };
        (bits, n) = (bits << 5 | u32::from(v), n + 5);
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
            bits &= (1 << n) - 1;
        }
    }
    Some(out)
}

/// Settings may hold the pack's looks only with a key, and only ones that exist. True if something had to go.
pub fn check(s: &mut Settings) -> bool {
    let paid = number(&s.supporter_key).is_some();
    if !paid {
        s.supporter_key.clear();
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

    const KEY: &str = "XENON-AAAAAKQ7TZVAKI3LYKR6QQEGJRWCXBOT4SL5B2EK4DZBGJ4ADXCPKCGBUXEPSQKEUS4UTEYTR25GTW5HYM6ADBDO5BWLVLTZNBAKTZP6AZDQ4";

    #[test]
    fn keys() {
        assert_eq!(number(KEY), Some(42));
        assert_eq!(number(&format!(" {}\n", KEY.to_lowercase())), Some(42), "pasted from an email");
        for i in 6..KEY.len() - 1 {
            let mut k = KEY.as_bytes().to_vec();
            k[i] = if k[i] == b'A' { b'B' } else { b'A' };
            assert_eq!(number(std::str::from_utf8(&k).unwrap()), None, "changed at {i}");
        }
        for k in ["", "XENON-", "XENON-AAAA", "XENON-\u{e9}", &KEY[..60]] {
            assert_eq!(number(k), None);
        }
    }

    #[test]
    fn looks_need_a_key() {
        let looks = Settings { living: "day".into(), start_scene: "stars".into(), clock_style: "thin".into(), app_icon: "night".into(), ..Default::default() };
        let mut s = looks.clone();
        assert!(check(&mut s) && s.living.is_empty() && s.start_scene.is_empty() && s.clock_style.is_empty() && s.app_icon.is_empty());
        let mut s = Settings { supporter_key: KEY.into(), ..looks };
        assert!(!check(&mut s) && s.start_scene == "stars" && s.app_icon == "night");
        s.start_scene = "x\" onload=".into();
        assert!(check(&mut s) && s.start_scene.is_empty());
    }
}
