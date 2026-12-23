//! PC and phone, directly over the home network. This very file is compiled into both (mobile/core uses it by path).
//!
//! Pairing shows a QR code on the PC with a random key; the key never travels any other way. Then the phone asks and the PC
//! answers, one exchange per connection:
//!   PC:    "XENON1" and 16 random bytes
//!   phone: length, nonce, sealed question     (XChaCha20-Poly1305; the random bytes are part of the seal, so that
//!   PC:    length, nonce, sealed answer        nothing recorded earlier can be played again)
//! When the PC's address has changed, the phone calls out to the network and only a PC with the key can reply.

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub const PORT: u16 = 47911;
const HELLO: &[u8; 6] = b"XENON1";
const MAX: usize = 16 << 20;
/// What the QR code opens. The part after # never leaves the phone; without Xenon, the page there explains itself.
pub const LINK: &str = "https://xenonbrowser.pages.dev/pair#";

fn random<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    getrandom::fill(&mut b).expect("the system's random numbers");
    b
}

pub fn new_key() -> [u8; 32] {
    random()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn key_of(s: &str) -> Option<[u8; 32]> {
    let b: Option<Vec<u8>> = (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect();
    b?.try_into().ok()
}

pub fn link(ip: Ipv4Addr, port: u16, key: &[u8; 32]) -> String {
    format!("{LINK}{ip}:{port}:{}", hex(key))
}

/// Address and key from what the QR code opened.
pub fn read_link(link: &str) -> Option<(SocketAddr, [u8; 32])> {
    let (at, key) = link.strip_prefix(LINK)?.rsplit_once(':')?;
    Some((at.parse().ok()?, key_of(key)?))
}

/// This computer's address on the home network (nothing is sent to find out).
pub fn own_address() -> Option<Ipv4Addr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    match s.local_addr().ok()? {
        SocketAddr::V4(a) if !a.ip().is_unspecified() => Some(*a.ip()),
        _ => None,
    }
}

fn seal(key: &[u8; 32], about: &[u8], text: &[u8]) -> Vec<u8> {
    let nonce: [u8; 24] = random();
    let mut out = nonce.to_vec();
    out.extend(XChaCha20Poly1305::new(Key::from_slice(key)).encrypt(XNonce::from_slice(&nonce), Payload { msg: text, aad: about }).expect("sealing cannot fail"));
    out
}

fn open(key: &[u8; 32], about: &[u8], b: &[u8]) -> Option<Vec<u8>> {
    let (nonce, rest) = b.split_at_checked(24)?;
    XChaCha20Poly1305::new(Key::from_slice(key)).decrypt(XNonce::from_slice(nonce), Payload { msg: rest, aad: about }).ok()
}

fn send(s: &mut TcpStream, b: &[u8]) -> std::io::Result<()> {
    s.write_all(&(b.len() as u32).to_be_bytes())?;
    s.write_all(b)
}

fn receive(s: &mut TcpStream) -> std::io::Result<Vec<u8>> {
    let mut n = [0; 4];
    s.read_exact(&mut n)?;
    let n = u32::from_be_bytes(n) as usize;
    if n > MAX {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut b = vec![];
    s.take(n as u64).read_to_end(&mut b)?;
    if b.len() == n { Ok(b) } else { Err(std::io::ErrorKind::UnexpectedEof.into()) }
}

fn patient(s: &TcpStream) {
    let _ = (s.set_read_timeout(Some(Duration::from_secs(20))), s.set_write_timeout(Some(Duration::from_secs(20))));
}

/// The direction is part of the seal: a question sent back is not an answer.
fn about(way: &[u8], fresh: &[u8]) -> Vec<u8> {
    [&HELLO[..], way, fresh].concat()
}

pub struct Server {
    stop: Arc<AtomicBool>,
    pub port: u16,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)), Duration::from_secs(1)); // wakes accept()
    }
}

/// The PC's side. `job` gets the phone's question and gives the answer.
pub fn serve(port: u16, key: [u8; 32], job: impl Fn(Vec<u8>) -> Vec<u8> + Send + Sync + 'static) -> Result<Server, String> {
    let l = TcpListener::bind(("0.0.0.0", port)).map_err(|e| format!("Another program uses the port for phones ({e})."))?;
    let port = l.local_addr().map_err(|e| e.to_string())?.port();
    let stop = Arc::new(AtomicBool::new(false));
    if let Ok(u) = UdpSocket::bind(("0.0.0.0", port)) {
        let stop = stop.clone();
        let _ = u.set_read_timeout(Some(Duration::from_secs(2)));
        std::thread::spawn(move || {
            let mut b = [0; 256];
            while !stop.load(Ordering::Relaxed) {
                let Ok((n, from)) = u.recv_from(&mut b) else { continue };
                if let Some(call) = open(&key, &about(b"call", &[]), &b[..n]).filter(|c| c.len() == 16) {
                    let _ = u.send_to(&seal(&key, &about(b"here", &call), b""), from);
                }
            }
        });
    }
    let (quit, busy) = (stop.clone(), Arc::new(std::sync::Mutex::new(())));
    let job = Arc::new(job);
    std::thread::spawn(move || {
        for s in l.incoming() {
            if quit.load(Ordering::Relaxed) {
                return;
            }
            let (Ok(mut s), job, busy) = (s, job.clone(), busy.clone()) else { continue };
            std::thread::spawn(move || {
                patient(&s);
                let fresh: [u8; 16] = random();
                s.write_all(&[&HELLO[..], &fresh].concat()).ok()?;
                let q = open(&key, &about(b"ask", &fresh), &receive(&mut s).ok()?)?;
                let _one = busy.lock().ok()?; // two phones at once would merge over each other
                send(&mut s, &seal(&key, &about(b"answer", &fresh), &job(q))).ok()
            });
        }
    });
    Ok(Server { stop, port })
}

/// The phone's side: one question. Returns the answer and where the PC was.
pub fn ask(at: SocketAddr, key: &[u8; 32], question: &[u8]) -> Result<(Vec<u8>, SocketAddr), String> {
    match talk(at, key, question) {
        Err(None) => {
            let at = find(at.port(), key, Ipv4Addr::BROADCAST).ok_or("Your PC was not found. Is Xenon open there, and are both on the same Wi-Fi?")?;
            talk(at, key, question).map(|a| (a, at))
        }
        r => r.map(|a| (a, at)),
    }
    .map_err(|e: Option<String>| e.unwrap_or_else(|| "Your PC did not answer.".into()))
}

/// Err(None): nobody there.
fn talk(at: SocketAddr, key: &[u8; 32], question: &[u8]) -> Result<Vec<u8>, Option<String>> {
    let mut s = TcpStream::connect_timeout(&at, Duration::from_secs(3)).map_err(|_| None)?;
    patient(&s);
    let mut hello = [0; 22];
    s.read_exact(&mut hello).map_err(|_| None)?;
    let fresh = hello.strip_prefix(HELLO).ok_or(None)?;
    send(&mut s, &seal(key, &about(b"ask", fresh), question)).map_err(|_| None)?;
    // A PC that was paired anew cannot read the question and hangs up.
    let a = receive(&mut s).map_err(|_| Some("Your PC no longer knows this phone. Pair them again.".to_string()))?;
    open(key, &about(b"answer", fresh), &a).ok_or(Some("Something other than your PC answered, so Xenon ignored it.".into()))
}

fn find(port: u16, key: &[u8; 32], to: Ipv4Addr) -> Option<SocketAddr> {
    let u = UdpSocket::bind("0.0.0.0:0").ok()?;
    let _ = (u.set_broadcast(true), u.set_read_timeout(Some(Duration::from_millis(700))));
    for _ in 0..3 {
        let call: [u8; 16] = random();
        u.send_to(&seal(key, &about(b"call", &[]), &call), (to, port)).ok()?;
        let mut b = [0; 256];
        while let Ok((n, from)) = u.recv_from(&mut b) {
            if open(key, &about(b"here", &call), &b[..n]).is_some() {
                return Some(from);
            }
        }
    }
    None
}

/// Which addresses to add and remove on the PC. `base` is what both had after the last time: something missing on the
/// phone was deleted there only if it had been there.
pub fn merge<'a>(pc: &[String], phone: &'a [String], base: &'a [String]) -> (Vec<&'a String>, Vec<&'a String>) {
    let add = phone.iter().filter(|u| !base.contains(u) && !pc.contains(u)).collect();
    let remove = base.iter().filter(|u| !phone.contains(u) && pc.contains(u)).collect();
    (add, remove)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_and_pc_talk() {
        let key = new_key();
        let s = serve(0, key, |q| [b"got ", &q[..]].concat()).unwrap();
        let at = SocketAddr::from((Ipv4Addr::LOCALHOST, s.port));
        assert_eq!(ask(at, &key, b"hi").unwrap().0, b"got hi");
        assert!(ask(at, &new_key(), b"hi").unwrap_err().contains("Pair them again"));
        assert_eq!(find(s.port, &key, Ipv4Addr::LOCALHOST), Some(at));
        assert_eq!(find(s.port, &new_key(), Ipv4Addr::LOCALHOST), None);
        // Recorded and sent again: the PC's random bytes are different by then.
        let mut c = TcpStream::connect(at).unwrap();
        patient(&c);
        let mut hello = [0; 22];
        c.read_exact(&mut hello).unwrap();
        send(&mut c, &seal(&key, &about(b"ask", &[7; 16]), b"old")).unwrap();
        assert!(receive(&mut c).is_err());
    }

    #[test]
    fn links_and_merging() {
        let key = new_key();
        assert_eq!(read_link(&link(Ipv4Addr::new(192, 168, 1, 5), PORT, &key)), Some(("192.168.1.5:47911".parse().unwrap(), key)));
        assert_eq!(read_link("https://xenonbrowser.pages.dev/pair#1.2.3.4:5:zz"), None);
        let v = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
        let (pc, phone, base) = (v("a b d"), v("a c d"), v("a b"));
        let (add, remove) = merge(&pc, &phone, &base);
        assert_eq!((add, remove), (vec![&"c".to_string()], vec![&"b".to_string()]));
        assert!(merge(&v("a"), &[], &[]).1.is_empty(), "a new phone deletes nothing");
    }
}
