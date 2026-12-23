//! A stand-in for Xenon on the PC in phone.mjs: pc <key>. Answers like xenon/src/phone.rs and prints every question.
use serde_json::{Value, json};
use xenon::pair;

fn main() {
    let key = pair::key_of(&std::env::args().nth(1).unwrap()).unwrap();
    let pc = std::sync::Mutex::new(vec!["https://example.com/".to_string(), "https://from-pc.test/".to_string()]);
    let _s = pair::serve(pair::PORT, key, move |q| {
        let q: Value = serde_json::from_slice(&q).unwrap();
        println!("{q}");
        let urls = |v: &Value, k: &str| v.as_array().into_iter().flatten().filter_map(|x| if k.is_empty() { x.as_str() } else { x[k].as_str() }.map(String::from)).collect::<Vec<_>>();
        let (phone, base) = (urls(&q["bookmarks"], "u"), urls(&q["base"], ""));
        let mut pc = pc.lock().unwrap();
        let (add, remove) = { let (a, r) = pair::merge(&pc, &phone, &base); (a.into_iter().cloned().collect::<Vec<_>>(), r.into_iter().cloned().collect::<Vec<_>>()) };
        pc.retain(|u| !remove.contains(u));
        pc.extend(add);
        let mut a = json!({"name": "TestPC", "bookmarks": pc.iter().map(|u| json!({"u": u, "t": format!("Mark {}", u.split('/').nth(2).unwrap_or(""))})).collect::<Value>(), "tabs": [{"u": "https://example.com/pc-tab", "t": "Open on the PC"}]});
        if q["passwords"] == true {
            a["logins"] = json!([{"o": "http://10.0.2.2:8903", "n": "ann", "p": "sesame", "c": ""}, {"o": "https://other.test", "n": "bo", "p": "x", "c": "GEZDGNBVGY3TQOJQ"}]);
        }
        a.to_string().into_bytes()
    }).unwrap();
    loop { std::thread::park(); }
}
