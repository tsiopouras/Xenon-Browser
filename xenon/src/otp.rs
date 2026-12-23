//! The changing six-digit codes of two-step sign-in (TOTP, RFC 6238), from the key or otpauth:// address a site shows.

use hmac::{Hmac, Mac};

#[derive(Debug, PartialEq)]
struct Key {
    secret: Vec<u8>,
    digits: u32,
    period: u64,
    hash: String,
}

fn base32(s: &str) -> Option<Vec<u8>> {
    let (mut out, mut buf, mut bits) = (vec![], 0u32, 0);
    for c in s.chars().filter(|c| !matches!(c, ' ' | '-' | '=')) {
        let v = match c.to_ascii_uppercase() {
            c @ 'A'..='Z' => c as u32 - 'A' as u32,
            c @ '2'..='7' => c as u32 - '2' as u32 + 26,
            _ => return None,
        };
        buf = (buf << 5 | v) & 0xFFFF;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    (!out.is_empty()).then_some(out)
}

fn parse(text: &str) -> Option<Key> {
    let text = text.trim();
    let mut k = Key { secret: vec![], digits: 6, period: 30, hash: "SHA1".into() };
    let Some(rest) = text.strip_prefix("otpauth://") else {
        k.secret = base32(text)?;
        return Some(k);
    };
    if !rest.starts_with("totp/") {
        return None;
    }
    for (name, v) in rest.split_once('?')?.1.split('&').filter_map(|p| p.split_once('=')) {
        match name {
            "secret" => k.secret = base32(&v.replace("%3D", "="))?,
            "digits" => k.digits = v.parse().ok().filter(|d| (6..=8).contains(d))?,
            "period" => k.period = v.parse().ok().filter(|p| (10..=300).contains(p))?,
            "algorithm" => k.hash = v.to_uppercase(),
            _ => {}
        }
    }
    (!k.secret.is_empty() && matches!(k.hash.as_str(), "SHA1" | "SHA256" | "SHA512")).then_some(k)
}

/// The code for the time `now` and how many seconds it is still good for.
pub fn code(key: &str, now: u64) -> Option<(String, u64)> {
    let k = parse(key)?;
    let msg = (now / k.period).to_be_bytes();
    macro_rules! mac {
        ($h:ty) => {{
            let mut m = Hmac::<$h>::new_from_slice(&k.secret).ok()?;
            m.update(&msg);
            m.finalize().into_bytes().to_vec()
        }};
    }
    let h = match k.hash.as_str() {
        "SHA256" => mac!(sha2::Sha256),
        "SHA512" => mac!(sha2::Sha512),
        _ => mac!(sha1::Sha1),
    };
    let o = (h[h.len() - 1] & 15) as usize;
    let n = u32::from_be_bytes([h[o] & 0x7f, h[o + 1], h[o + 2], h[o + 3]]) as u64 % 10u64.pow(k.digits);
    Some((format!("{n:0w$}", w = k.digits as usize), k.period - now % k.period))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_of_the_standard() {
        // RFC 6238, appendix B.
        let s1 = "otpauth://totp/a:b?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&digits=8&issuer=x";
        assert_eq!(code(s1, 59), Some(("94287082".into(), 1)));
        assert_eq!(code(s1, 1111111109).unwrap().0, "07081804");
        assert_eq!(code(s1, 20000000000).unwrap().0, "65353130");
        let s256 = "otpauth://totp/x?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZA&algorithm=SHA256&digits=8";
        assert_eq!(code(s256, 59).unwrap().0, "46119246");
        assert_eq!(code("gezd gnbv gy3t qojq gezd gnbv gy3t qojq", 59).unwrap().0, "287082");
        assert_eq!(code("not a key!", 59), None);
        assert_eq!(code("otpauth://hotp/x?secret=GEZDGNBV", 59), None);
    }
}
