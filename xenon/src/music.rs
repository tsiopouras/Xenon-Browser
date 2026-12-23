//! The Music panel: free songs from Audius, and YouTube through Rustify on this computer (its "Stream to my phone" bridge,
//! src/pclink.rs in github.com/tsiopouras/rustify). Xenon itself contains nothing that fetches from YouTube.

use crate::{net, settings};
use hmac::{Hmac, Mac};
use serde_json::{json, Value as J};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

const PORT: u16 = 47815;
const HELLO: &str = "RUSTIFY1";
const MAX: usize = 300 * 1024 * 1024;

/// A typed code as Rustify means it: any case, spaces or dashes; O is 0, I and L are 1.
fn tidy(code: &str) -> String {
    code.to_uppercase().chars().filter(char::is_ascii_alphanumeric).map(|c| match c { 'O' => '0', 'I' | 'L' => '1', c => c }).collect()
}

fn mac(key: &[u8], parts: &[&[u8]]) -> Hmac<Sha256> {
    let mut m = Hmac::<Sha256>::new_from_slice(key).expect("any length is a key");
    for p in parts {
        m.update(&(p.len() as u64).to_le_bytes());
        m.update(p);
    }
    m
}

fn line(r: &mut impl BufRead) -> Result<String, String> {
    let mut s = String::new();
    r.take(256).read_line(&mut s).map_err(|_| GONE)?;
    if s.ends_with('\n') { Ok(s.trim_end().into()) } else { Err(GONE.into()) }
}

const GONE: &str = "Rustify is not running, or its “Stream to my phone” is off (Settings › Music source).";

/// One signed question to Rustify on this computer; the signature of the answer is checked too.
fn ask(port: u16, code: &str, question: &J) -> Result<Vec<u8>, String> {
    if tidy(code).len() != 12 {
        return Err("Enter the 12-character code Rustify shows.".into());
    }
    let key: [u8; 32] = Sha256::digest(format!("rustify pc stream {}", tidy(code))).into();
    let ask = question.to_string();
    let mut s = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), Duration::from_secs(2)).map_err(|_| GONE)?;
    let _ = (s.set_read_timeout(Some(Duration::from_secs(15))), s.set_write_timeout(Some(Duration::from_secs(15))));
    let mut r = BufReader::new(s.try_clone().map_err(|_| GONE)?);
    let first = line(&mut r)?;
    let n = first.strip_prefix(HELLO).ok_or(GONE)?.trim().to_string();
    let proof = crate::vault::hex(&mac(&key, &[b"ask", n.as_bytes(), ask.as_bytes()]).finalize().into_bytes());
    s.write_all(format!("{proof} {ask}\n").as_bytes()).map_err(|_| GONE)?;
    let head = loop {
        match line(&mut r)?.as_str() {
            "wait" => {}
            "code" => return Err("Rustify shows a different code. Check it and enter it again.".into()),
            l => break l.to_string(),
        }
    };
    let w: Vec<&str> = head.split(' ').collect();
    let len = w.get(1).and_then(|l| l.parse::<usize>().ok()).filter(|l| *l <= MAX).ok_or("Rustify sent something Xenon cannot use.")?;
    let mut body = vec![];
    r.take(len as u64).read_to_end(&mut body).map_err(|_| GONE)?;
    let sign = crate::vault::unhex(w.get(2).unwrap_or(&"")).unwrap_or_default();
    if body.len() != len || mac(&key, &[b"answer", n.as_bytes(), ask.as_bytes(), w[0].as_bytes(), &body]).verify_slice(&sign).is_err() {
        return Err("Something other than Rustify answered, so Xenon ignored it.".into());
    }
    if w[0] == "ok" { Ok(body) } else { Err(String::from_utf8_lossy(&body).into_owned()) }
}

fn rustify(question: J) -> Result<Vec<u8>, String> {
    ask(PORT, &settings::get().rustify_code, &question)
}

/// Is the bridge there? With a code: remember it if it works.
pub fn connect(code: Option<&str>) -> Result<J, String> {
    let code = code.map(tidy).unwrap_or_else(|| settings::get().rustify_code);
    let r: J = serde_json::from_slice(&ask(PORT, &code, &json!({"do": "hello"}))?).unwrap_or_default();
    settings::update(|s| s.rustify_code = code);
    Ok(json!({"name": r["name"], "ready": r["ready"]}))
}

fn encode(q: &str) -> String {
    crate::pages::url_encode(q)
}

/// Songs on Audius for `q`, or what is popular there.
pub fn audius(q: &str) -> Result<J, String> {
    let what = if q.is_empty() { "trending?".into() } else { format!("search?query={}&", encode(q)) };
    let r = net::json("Audius", "GET", &format!("https://api.audius.co/v1/tracks/{what}app_name=Xenon"), &[], None)?;
    Ok(r["data"].as_array().into_iter().flatten().filter(|t| t["is_streamable"] != false && t["is_delete"] != true).filter_map(|t| {
        let id = t["id"].as_str().filter(|i| i.chars().all(|c| c.is_ascii_alphanumeric()))?;
        Some(json!({"from": "audius", "id": id, "title": t["title"], "artist": t["user"]["name"], "seconds": t["duration"], "image": t["artwork"]["150x150"],
            "url": format!("https://api.audius.co/v1/tracks/{id}/stream?app_name=Xenon")}))
    }).take(40).collect())
}

pub fn youtube(q: &str) -> Result<J, String> {
    Ok(videos(&String::from_utf8_lossy(&rustify(json!({"do": "search", "n": 20, "q": q}))?)))
}

/// yt-dlp answers with one JSON object per line.
fn videos(text: &str) -> J {
    text.lines().filter_map(|l| serde_json::from_str::<J>(l).ok()).filter_map(|v| {
        let id = v["id"].as_str().filter(|i| video_id(i))?;
        Some(json!({"from": "youtube", "id": id, "title": v["title"], "artist": v["channel"].as_str().or(v["uploader"].as_str()), "seconds": v["duration"], "image": format!("https://i.ytimg.com/vi/{id}/default.jpg")}))
    }).collect()
}

fn video_id(id: &str) -> bool {
    (6..=20).contains(&id.len()) && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

/// The sound of a video and its type.
pub fn audio(id: &str) -> Result<(&'static str, Vec<u8>), String> {
    if !video_id(id) {
        return Err("not found".into());
    }
    let b = rustify(json!({"do": "audio", "id": id}))?;
    Ok((if b.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) { "audio/webm" } else if b.get(4..8) == Some(b"ftyp") { "audio/mp4" } else { "audio/mpeg" }, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rustify's side as its source has it (HMAC written out there), to keep the two in step.
    fn fake(word: &'static str, body: &'static [u8], bend: bool) -> u16 {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let key: [u8; 32] = Sha256::digest("rustify pc stream 7KQ2M9XD4RTB").into();
            s.write_all(b"RUSTIFY1 abc123\n").unwrap();
            let mut got = String::new();
            BufReader::new(s.try_clone().unwrap()).read_line(&mut got).unwrap();
            let (p, ask) = got.trim_end().split_once(' ').unwrap();
            let hex = |parts: &[&[u8]]| crate::vault::hex(&mac(&key, parts).finalize().into_bytes());
            if p != hex(&[b"ask", b"abc123", ask.as_bytes()]) {
                return s.write_all(b"code\n").unwrap();
            }
            let mut sign = hex(&[b"answer", b"abc123", ask.as_bytes(), word.as_bytes(), body]);
            if bend {
                sign = sign.replace(['0', '1'], "2");
            }
            s.write_all(format!("wait\n{word} {} {sign}\n", body.len()).as_bytes()).unwrap();
            s.write_all(body).unwrap();
        });
        port
    }

    #[test]
    fn speaks_rustifys_bridge() {
        let q = json!({"do": "hello"});
        assert_eq!(ask(fake("ok", b"hi", false), "7kq2-m9xd 4rtb", &q).unwrap(), b"hi");
        assert_eq!(ask(fake("no", b"No yt-dlp", false), "7KQ2M9XD4RTB", &q).unwrap_err(), "No yt-dlp");
        assert!(ask(fake("ok", b"hi", false), "AAAA-BBBB-CCCC", &q).unwrap_err().contains("different code"));
        assert!(ask(fake("ok", b"hi", true), "7KQ2M9XD4RTB", &q).unwrap_err().contains("other than Rustify"));
    }

    #[test]
    fn reads_search_results() {
        let v = videos("{\"id\":\"dQw4w9WgXcQ\",\"title\":\"A\",\"channel\":\"B\",\"duration\":212}\nnot json\n{\"id\":\"../../x\",\"title\":\"bad\"}");
        assert_eq!((v.as_array().unwrap().len(), v[0]["artist"].as_str()), (1, Some("B")));
    }
}
