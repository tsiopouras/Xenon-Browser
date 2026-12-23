//! Small requests of Xenon's own to web APIs, through Chromium's network stack and without cookies.

use crate::app::cs;
use cef::*;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};

const MAX: usize = 1 << 20;

type Answer<T> = Result<(i32, T), String>;

struct State {
    body: Vec<u8>,
    tx: Option<Sender<Answer<Vec<u8>>>>,
}

wrap_urlrequest_client! {
    struct Client {
        state: Arc<Mutex<State>>,
    }

    impl UrlrequestClient {
        fn on_download_data(&self, _request: Option<&mut Urlrequest>, data: *const u8, data_length: usize) {
            let mut s = self.state.lock().unwrap();
            if s.body.len() + data_length <= MAX {
                // SAFETY: CEF passes a valid buffer of data_length bytes.
                s.body.extend_from_slice(unsafe { std::slice::from_raw_parts(data, data_length) });
            }
        }

        fn on_request_complete(&self, request: Option<&mut Urlrequest>) {
            let code = request.and_then(|r| r.response()).map_or(0, |r| r.status());
            let mut s = self.state.lock().unwrap();
            let body = std::mem::take(&mut s.body);
            if let Some(tx) = s.tx.take() {
                let _ = tx.send(if code == 0 { Err("Could not reach the service.".into()) } else { Ok((code, body)) });
            }
        }
    }
}

/// Status and text of the answer. Waits, so never call it on the UI thread.
pub fn request(method: &str, url: &str, headers: &[(&str, &str)], body: Option<&str>) -> Answer<String> {
    bytes(method, url, headers, body).map(|(code, b)| (code, String::from_utf8_lossy(&b).into_owned()))
}

/// The same for pictures.
pub fn bytes(method: &str, url: &str, headers: &[(&str, &str)], body: Option<&str>) -> Answer<Vec<u8>> {
    // Tests answer in place of the real services.
    let url = match std::env::var("XENON_API_TEST") {
        Ok(base) if cfg!(debug_assertions) => format!("{base}/{}", url.trim_start_matches("https://")),
        _ => url.to_string(),
    };
    let (tx, rx) = channel();
    let (method, headers, body) = (method.to_string(), headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>(), body.map(String::from));
    crate::app::on_ui(move || {
        let Some(mut r) = request_create() else { return };
        r.set_url(Some(&cs(&url)));
        r.set_method(Some(&cs(&method)));
        for (k, v) in &headers {
            r.set_header_by_name(Some(&cs(k)), Some(&cs(v)), 1);
        }
        if let Some(b) = &body {
            if let (Some(mut data), Some(mut part)) = (post_data_create(), post_data_element_create()) {
                part.set_to_bytes(b.len(), b.as_ptr());
                data.add_element(Some(&mut part));
                r.set_post_data(Some(&mut data));
            }
        }
        r.set_flags(sys::cef_urlrequest_flags_t::UR_FLAG_DISABLE_CACHE.0 as _);
        let mut client = Client::new(Arc::new(Mutex::new(State { body: vec![], tx: Some(tx) })));
        let _ = urlrequest_create(Some(&mut r), Some(&mut client), None);
    });
    rx.recv_timeout(std::time::Duration::from_secs(25)).unwrap_or_else(|_| Err("The service did not answer.".into()))
}

/// The same for services that answer in JSON. `what` names the service in messages.
pub fn json(what: &str, method: &str, url: &str, headers: &[(&str, &str)], body: Option<&str>) -> Result<serde_json::Value, String> {
    let (code, text) = request(method, url, headers, body).map_err(|e| e.replace("the service", what).replace("The service", what))?;
    match code {
        200..=299 => Ok(serde_json::from_str(&text).unwrap_or_default()),
        401 | 403 => Err(format!("{what} did not accept the sign-in. Set it up again.")),
        429 => Err(format!("{what} wants you to wait a little.")),
        _ => Err(format!("{what} answered with error {code}.")),
    }
}

/// How often each password was in a known data leak (Have I Been Pwned). Only the first 5 of 40 characters of its
/// fingerprint are sent; the service answers with every leaked one that starts like that, and the comparison is made here.
pub fn leaks(passwords: &[String]) -> Result<Vec<u64>, String> {
    use sha1::{Digest, Sha1};
    let mut known: std::collections::HashMap<String, String> = Default::default();
    passwords
        .iter()
        .map(|p| {
            let hash = crate::vault::hex(&Sha1::digest(p.as_bytes())).to_uppercase();
            let (start, rest) = hash.split_at(5);
            if !known.contains_key(start) {
                let (code, text) = request("GET", &format!("https://api.pwnedpasswords.com/range/{start}"), &[("Add-Padding", "true")], None)?;
                if code != 200 {
                    return Err(format!("Have I Been Pwned answered with error {code}."));
                }
                known.insert(start.into(), text);
            }
            Ok(leaked(&known[start], rest))
        })
        .collect()
}

fn leaked(list: &str, rest: &str) -> u64 {
    list.lines().filter_map(|l| l.trim().split_once(':')).find(|(h, _)| h.eq_ignore_ascii_case(rest)).and_then(|(_, n)| n.parse().ok()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_a_leaked_password() {
        let list = "1D2DA4053E34E76F6576ED1DA63134B5E2A:2\r\n1E4C9B93F3F0682250B6CF8331B7EE68FD8:10434004\r\n00000000000000000000000000000000000:0";
        assert_eq!(super::leaked(list, "1e4c9b93f3f0682250b6cf8331b7ee68fd8"), 10434004);
        assert_eq!(super::leaked(list, "FFFC9B93F3F0682250B6CF8331B7EE68FD8"), 0);
    }
}
