//! Email aliases: a new address for every site, which forwards to your real one. The sign-in to the service is kept in the
//! password vault as a note, so it is encrypted and can be seen and deleted there.

use crate::{net, vault};
use serde_json::{json, Value as J};

const NOTE: &str = "Email aliases (used by Xenon)";
const DUCK: &str = "https://quack.duckduckgo.com/api";

fn saved() -> Result<Option<(String, String)>, String> {
    Ok(vault::notes()?.into_iter().find(|n| n.title == NOTE).and_then(|n| n.body.split_once(' ').map(|(a, b)| (a.to_string(), b.trim().to_string()))))
}

/// Which service is set up; an error while the vault is locked.
pub fn service() -> Result<String, String> {
    Ok(saved()?.map(|s| s.0).unwrap_or_default())
}

/// Step 1 for DuckDuckGo: it sends a one-time phrase to the real address behind `user`@duck.com.
pub fn duck_ask(user: &str) -> Result<(), String> {
    let user = user.trim().trim_end_matches("@duck.com");
    if user.is_empty() || !user.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("Enter your Duck Address, for example anna@duck.com.".into());
    }
    net::json("DuckDuckGo", "GET", &format!("{DUCK}/auth/loginlink?user={user}"), &[], None).map(drop)
}

/// Step 2: the phrase becomes the key that makes addresses.
pub fn duck_enter(user: &str, phrase: &str) -> Result<(), String> {
    let (user, phrase) = (user.trim().trim_end_matches("@duck.com"), phrase.split_whitespace().collect::<Vec<_>>().join("+"));
    let r = net::json("DuckDuckGo", "GET", &format!("{DUCK}/auth/login?otp={}&user={user}", phrase.chars().filter(|c| c.is_ascii_alphanumeric() || "+-".contains(*c)).collect::<String>()), &[], None)?;
    let auth = format!("Bearer {}", r["token"].as_str().ok_or("DuckDuckGo did not accept that phrase.")?);
    let r = net::json("DuckDuckGo", "GET", &format!("{DUCK}/email/dashboard"), &[("Authorization", &auth)], None)?;
    set("duck", r["user"]["access_token"].as_str().ok_or("DuckDuckGo gave no key.")?)
}

/// Remember a service and its key; an empty key removes it.
pub fn set(service: &str, key: &str) -> Result<(), String> {
    let old = vault::notes()?.into_iter().find(|n| n.title == NOTE).map(|n| n.id);
    if key.trim().is_empty() {
        return old.map_or(Ok(()), vault::delete_note);
    }
    if !matches!(service, "duck" | "simplelogin" | "addy") || key.contains(char::is_whitespace) {
        return Err("That does not look like a key.".into());
    }
    vault::save_note(old, NOTE, &format!("{service} {key}")).map(drop)
}

/// A new address.
pub fn new(site: &str) -> Result<String, String> {
    let (service, key) = saved()?.ok_or("Set up email aliases first, under Passwords.")?;
    let bearer = format!("Bearer {key}");
    let (r, address) = match service.as_str() {
        "simplelogin" => {
            let r = net::json("SimpleLogin", "POST", "https://app.simplelogin.io/api/alias/random/new", &[("Authentication", &key), ("Content-Type", "application/json")], Some(&json!({"note": site}).to_string()))?;
            (r.clone(), r["alias"].as_str().or(r["email"].as_str()).map(String::from))
        }
        "addy" => {
            let r = net::json("addy.io", "POST", "https://app.addy.io/api/v1/aliases", &[("Authorization", &bearer), ("Content-Type", "application/json"), ("X-Requested-With", "XMLHttpRequest")], Some(&json!({"domain": "anonaddy.me", "description": site}).to_string()))?;
            (r.clone(), r["data"]["email"].as_str().map(String::from))
        }
        _ => {
            let r = net::json("DuckDuckGo", "POST", &format!("{DUCK}/email/addresses"), &[("Authorization", &bearer)], None)?;
            (r.clone(), r["address"].as_str().map(|a| format!("{a}@duck.com")))
        }
    };
    let _: J = r;
    address.filter(|a| a.contains('@') && a.len() < 200).ok_or_else(|| "The service gave no address.".into())
}
