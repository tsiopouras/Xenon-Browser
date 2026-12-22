//! Themes: one colour for Xenon's window and pages, the accent colour, and a picture for the start page. The shades are
//! worked out here from the colour's hue alone, so that text stays readable whatever is chosen. A theme travels as one
//! small file.

use crate::app::{on_ui_sync, unique_path};
use crate::settings::{self, Settings};
use crate::{shell, store};
use serde::{Deserialize, Serialize};
use serde_json::{Value as J, json};

const PICTURE: &str = "start-picture";
/// What a picture may weigh; the settings page makes it fit.
const HEAVIEST: usize = 3_000_000;

pub fn is_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// Style rules that go after every Xenon page's own.
pub fn css(s: &Settings) -> String {
    if !is_color(&s.tint) {
        return String::new();
    }
    // Private and Tor windows keep their own look: it says what they are.
    let root = ":root:root:not([data-kind=incognito]):not([data-kind=tor])";
    // Only the hue of the colour, at a fixed lightness, mixed into the usual shades.
    let mix = |light: f32, part: u32, with: &str| format!("color-mix(in srgb,oklch(from {} {light} c h) {part}%,{with})", s.tint);
    // The usual grey would be too faint on a coloured window.
    let day = format!(
        "--muted:#50535f;--bar:{};--pill:{};--cap:{};--bg:{};--card:{};--hover:{};--line:{}",
        mix(0.78, 26, "#f3f3f6"), mix(0.9, 14, "#fff"), mix(0.9, 14, "#fff"), mix(0.85, 9, "#fbfbfc"), mix(0.9, 8, "#fff"), mix(0.75, 16, "#eeeff3"), mix(0.7, 20, "#e2e3e8")
    );
    let night = format!(
        "--muted:#a5a8b5;--bar:{};--pill:{};--cap:{};--bg:{};--card:{};--hover:{};--line:{}",
        mix(0.38, 26, "#17181c"), mix(0.5, 22, "#26282e"), mix(0.42, 22, "#212329"), mix(0.32, 14, "#141518"), mix(0.38, 16, "#1b1c20"), mix(0.48, 20, "#23252a"), mix(0.5, 20, "#2a2c32")
    );
    format!("{root}{{{day}}}\n@media (prefers-color-scheme:dark){{{root}:not([data-theme=light]){{{night}}}}}\n{root}[data-theme=dark]{{{night}}}\n")
}

fn picture_type(b: &[u8]) -> Option<&'static str> {
    match b {
        _ if b.len() > HEAVIEST => None,
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ if b.starts_with(b"\x89PNG\r\n") => Some("image/png"),
        _ => None,
    }
}

/// The start page's picture.
pub fn picture() -> Option<(&'static str, Vec<u8>)> {
    let b = store::read(PICTURE)?;
    Some((picture_type(&b)?, b))
}

/// Set the picture, or take it away with an empty one.
pub fn set_picture(bytes: &[u8]) -> Result<(), String> {
    if !bytes.is_empty() && picture_type(bytes).is_none() {
        return Err("Choose a picture (JPEG, PNG or WebP)".into());
    }
    store::write_atomic(PICTURE, bytes);
    // A new number each time, so that pages do not show the old one.
    settings::update(|s| s.start_picture = if bytes.is_empty() { 0 } else { s.start_picture.max(store::now()) + 1 });
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct File {
    xenon_theme: u32,
    #[serde(default)]
    tint: String,
    #[serde(default)]
    accent: String,
    #[serde(default)]
    picture: String,
}

/// The current look as a file in the downloads folder.
pub fn export() -> Result<String, String> {
    let s = settings::get();
    let picture = if s.start_picture == 0 { None } else { picture() };
    let picture = picture.map(|(_, b)| to_base64(&b)).unwrap_or_default();
    let file = serde_json::to_vec(&File { xenon_theme: 1, tint: s.tint, accent: s.accent, picture }).map_err(|e| e.to_string())?;
    let dir = if s.download_dir.is_empty() { crate::default_downloads() } else { s.download_dir.into() };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = unique_path(&dir, "My theme.xenon-theme");
    std::fs::write(&path, file).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().into_owned())
}

/// A theme someone sent. Everything in it is checked: colours are only colours, the picture is only a picture.
fn parse(bytes: &[u8]) -> Result<(String, String, Vec<u8>), String> {
    let bad = || "This is not a Xenon theme".to_string();
    let f: File = serde_json::from_slice(bytes).map_err(|_| bad())?;
    let color = |c: &str| c.is_empty() || is_color(c);
    if f.xenon_theme != 1 || !color(&f.tint) || !color(&f.accent) {
        return Err(bad());
    }
    let picture = if f.picture.is_empty() { vec![] } else { from_base64(&f.picture).filter(|b| picture_type(b).is_some()).ok_or_else(bad)? };
    Ok((f.tint, f.accent, picture))
}

pub fn import(bytes: &[u8]) -> Result<J, String> {
    let (tint, accent, picture) = parse(bytes)?;
    set_picture(&picture)?;
    settings::update(|s| (s.tint, s.accent) = (tint, accent));
    let _ = on_ui_sync(shell::theme_changed);
    Ok(json!({"ok": true}))
}

fn to_base64(b: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(b.len() * 4 / 3 + 4);
    for c in b.chunks(3) {
        let n = u32::from(c[0]) << 16 | u32::from(*c.get(1).unwrap_or(&0)) << 8 | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            out.push(if i <= c.len() { ABC[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

fn from_base64(s: &str) -> Option<Vec<u8>> {
    if s.len() > HEAVIEST * 4 / 3 + 8 || !s.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    for c in s.trim_end_matches('=').as_bytes().chunks(4) {
        let mut n = 0u32;
        for b in c {
            n = n << 6 | match b { b'A'..=b'Z' => b - b'A', b'a'..=b'z' => b - b'a' + 26, b'0'..=b'9' => b - b'0' + 52, b'+' => 62, b'/' => 63, _ => return None } as u32;
        }
        n <<= 6 * (4 - c.len());
        out.extend(&n.to_be_bytes()[1..c.len()]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_there_and_back() {
        for t in ["", "f", "fo", "foo", "foob", "fooba", "foobar"] {
            assert_eq!(from_base64(&to_base64(t.as_bytes())).as_deref(), Some(t.as_bytes()));
        }
        assert_eq!((to_base64(b"fooba").as_str(), to_base64(&[255, 254, 0])), ("Zm9vYmE=", "//4A".to_string()));
        assert!(from_base64("ab$=").is_none() && from_base64("abc").is_none());
    }

    #[test]
    fn a_theme_file_can_only_hold_a_theme() {
        let png = to_base64(b"\x89PNG\r\n\x1a\nrest");
        let ok = format!(r##"{{"xenon_theme":1,"tint":"#2b7fb8","accent":"","picture":"{png}"}}"##);
        assert_eq!(parse(ok.as_bytes()).map(|t| (t.0, t.2.len())), Ok(("#2b7fb8".to_string(), 12)));
        for bad in ["", "{}", "[]", r##"{"xenon_theme":2,"tint":""}"##, r##"{"xenon_theme":1,"tint":"red;}*{display:none"}"##, r##"{"xenon_theme":1,"accent":"url(x)"}"##, r##"{"xenon_theme":1,"picture":"PHN2Zz4="}"##] {
            assert!(parse(bad.as_bytes()).is_err(), "{bad}");
        }
    }

    #[test]
    fn only_a_colour_becomes_css() {
        let with = |t: &str| css(&Settings { tint: t.into(), ..Default::default() });
        assert!(with("").is_empty() && with("red").is_empty() && with("#12345;").is_empty());
        assert!(with("#2b7fb8").contains("--bar:color-mix(in srgb,oklch(from #2b7fb8 0.78 c h) 26%,#f3f3f6)"));
    }
}
