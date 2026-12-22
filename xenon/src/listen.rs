//! "Listen to this page": pages/listen.js finds the article (or takes the selected text) and reads it aloud with the
//! voices of the computer; nothing is sent anywhere. Here: the command, the speed and voice that were chosen, and what
//! to say when there is no voice.

use crate::app::us;
use crate::settings::{self, Settings};
use crate::shell::{self, Kind};
use crate::reader;
use cef::*;
use serde_json::{Value as J, json};

pub const MSG: &str = "xenon_listen";
const LISTEN_JS: &str = include_str!("../pages/listen.js");

fn prefs_json(s: &Settings, lang: &str) -> String {
    json!({"rate": s.listen_rate.clamp(0.5, 3.0), "voice": s.listen_voice, "lang": lang, "dark": shell::dark_theme(), "accent": if s.accent.is_empty() { "#5b6cff" } else { &s.accent }, "still": s.reduced_motion}).to_string()
}

/// Speed and voice from the page, checked.
fn read_prefs(text: &str) -> Option<(f64, String)> {
    let v: J = serde_json::from_str(text).ok()?;
    let voice = v["voice"].as_str().filter(|n| n.len() <= 300)?.to_string();
    Some((v["rate"].as_f64().filter(|r| (0.5..=3.0).contains(r))?, voice))
}

/// Start reading the page, or stop.
pub fn toggle(b: &Browser) {
    let text = prefs_json(&settings::get(), &shell::page_lang(b));
    if let (Some(f), Some(mut msg)) = (b.main_frame(), reader::message(MSG, &text)) {
        f.send_process_message(ProcessId::RENDERER, Some(&mut msg));
    }
}

/// Browser process: what listen.js says.
pub fn on_page(b: &Browser, m: &ProcessMessage) {
    let Some((win_id, _)) = shell::tab_of(b) else { return };
    let text = m.argument_list().map(|a| us(&a.string(0))).unwrap_or_default();
    let toast = |t: &str| shell::set_toast(win_id, json!({"text": t, "ok": false}));
    match text.split_once(':') {
        _ if text == "none" => toast("Nothing to read on this page. Select some text and try again"),
        _ if text == "failed" => toast("The voice of this computer did not answer"),
        Some(("novoice", _)) if cfg!(windows) => toast("No voice for this language. Add one in Windows: Settings, Time & language, Speech"),
        Some(("novoice", _)) => toast("No voice for this language on this computer"),
        _ if shell::kind_of_browser(b) == Kind::Normal => {
            if let Some(p) = read_prefs(&text) {
                settings::update(|s| (s.listen_rate, s.listen_voice) = p);
            }
        }
        _ => {}
    }
}

/// Renderer process: run the script; it ends the reading if there is one.
pub fn on_browser(f: &Frame, m: &ProcessMessage) {
    let Some(ctx) = f.v8_context() else { return };
    if f.is_main() != 1 || !reader::is_web(&us(&f.url())) || ctx.enter() != 1 {
        return;
    }
    let text = m.argument_list().map(|a| us(&a.string(0))).unwrap_or_default();
    reader::call(&ctx, f, MSG, &format!("(()=>{{let module;{}\nreturn ({LISTEN_JS})}})()", reader::READABILITY_JS), &text);
    ctx.exit();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_cannot_store_odd_preferences() {
        assert_eq!(read_prefs(r#"{"rate":1.5,"voice":"Zira"}"#), Some((1.5, "Zira".into())));
        for bad in ["", "{}", r#"{"rate":99,"voice":""}"#, r#"{"rate":1,"voice":7}"#, r#"{"rate":"1","voice":""}"#] {
            assert_eq!(read_prefs(bad), None, "{bad}");
        }
        assert!(!LISTEN_JS.contains("innerHTML"));
    }
}
