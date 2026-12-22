//! Reader mode: the article of a page without the rest, laid over the page itself so that its state, address
//! and history stay as they are. The page's renderer finds and draws the article (pages/reader.js); the browser
//! process only knows whether a tab can show one, and remembers the reading preferences.

use crate::app::{cs, us};
use crate::settings::{self, Settings};
use crate::shell::{self, Kind};
use cef::*;
use serde_json::{Value as J, json};

/// Browser to page: preferences (open, or restyle an open reader), or empty to leave. Page to browser: what `on_page` reads.
pub const MSG: &str = "xenon_reader";

/// Mozilla's article finder, only parsed when the user opens reader mode.
pub const READABILITY_JS: &str = include_str!("../pages/Readability.js");
const READER_JS: &str = include_str!("../pages/reader.js");

/// Runs once after a page has loaded (and after in-page navigation): is there one block with a few real paragraphs?
/// Like Readability's isProbablyReaderable, but paragraphs only add up within the same parent, so lists of search results do not count.
const CHECK_JS: &str = "(tell=>{const look=()=>{const by=new Map();tell([...document.querySelectorAll('p,pre,div>br')].some(e=>{\
const p=e.localName==='br'?e.parentNode:e,key=e.localName==='br'?p:p.parentNode;if(e.localName==='br'&&by.has(p)||p.closest('li,footer,aside,nav,dialog'))return false;\
if(/comment|disqus|sidebar|footer|related|cookie|consent|gdpr/i.test(p.className+' '+p.id+' '+key.className+' '+key.id))return false;\
const n=p.textContent.trim().length;if(n<140||!p.checkVisibility())return false;\
const s=(by.get(key)||0)+Math.sqrt(n-140);by.set(key,s);return s>20})?'1':'0')};\
const soon=ms=>setTimeout(()=>requestIdleCallback(look,{timeout:2000}),ms);addEventListener('pageshow',()=>soon(0));\
const at=()=>location.href.split('#')[0];let was=at();window.navigation?.addEventListener('currententrychange',()=>{if(at()!==was){was=at();tell('0');soon(1000)}})})";

const THEMES: [&str; 4] = ["auto", "light", "sepia", "dark"];

/// Preferences from the page, checked: a web page must not be able to store anything else.
fn read_prefs(text: &str) -> Option<(String, u32, u32, bool)> {
    let v: J = serde_json::from_str(text).ok()?;
    let theme = v["theme"].as_str().filter(|t| THEMES.contains(t))?.to_string();
    let size = v["size"].as_u64().filter(|n| (14..=32).contains(n))? as u32;
    let width = v["width"].as_u64().filter(|n| *n <= 2)? as u32;
    Some((theme, size, width, v["sans"].as_bool()?))
}

fn prefs_json(s: &Settings) -> String {
    let theme = if THEMES.contains(&s.reader_theme.as_str()) { s.reader_theme.as_str() } else { "auto" };
    json!({
        "theme": theme, "size": s.reader_size.clamp(14, 32), "width": s.reader_width.min(2), "sans": s.reader_sans,
        "dark": shell::dark_theme(), "accent": if s.accent.is_empty() { "#5b6cff" } else { &s.accent }, "still": s.reduced_motion,
    })
    .to_string()
}

pub fn message(name: &str, text: &str) -> Option<ProcessMessage> {
    let msg = process_message_create(Some(&cs(name)))?;
    msg.argument_list()?.set_string(0, Some(&cs(text)));
    Some(msg)
}

fn send(b: &Browser, text: &str) {
    if let (Some(f), Some(mut msg)) = (b.main_frame(), message(MSG, text)) {
        f.send_process_message(ProcessId::RENDERER, Some(&mut msg));
    }
}

pub fn is_open(b: &Browser) -> bool {
    shell::reader_state(b) == 2
}

/// Leave reader mode. Returns whether it was open.
pub fn close(b: &Browser) -> bool {
    let open = is_open(b);
    if open {
        shell::set_reader_state(b, 1); // first, so that a darkened page is dark again when it shows
        send(b, "");
    }
    open
}

pub fn toggle(win_id: u32, b: &Browser) {
    if !close(b) {
        let url = b.main_frame().map(|f| us(&f.url())).unwrap_or_default();
        if !is_web(&url) {
            return no_article(win_id);
        }
        send(b, &prefs_json(&settings::get()));
    }
    shell::focus_page(win_id);
}

/// The theme changed: an open reader follows.
pub fn restyle(b: &Browser) {
    if is_open(b) {
        send(b, &prefs_json(&settings::get()));
    }
}

fn no_article(win_id: u32) {
    shell::set_toast(win_id, json!({"text": "No article found on this page", "ok": false}));
}

/// Browser process: "0" nothing to read, "1" readable, "2" reader open, "none" no article found, else changed preferences.
pub fn on_page(b: &Browser, m: &ProcessMessage) {
    let Some((win_id, _)) = shell::tab_of(b) else { return };
    let text = m.argument_list().map(|a| us(&a.string(0))).unwrap_or_default();
    match text.as_str() {
        "0" | "1" | "2" => shell::set_reader_state(b, text.as_bytes()[0] - b'0'),
        "none" => no_article(win_id),
        // Private windows leave nothing behind: there a change lasts as long as the open article.
        _ if is_open(b) && shell::kind_of_browser(b) == Kind::Normal => {
            if let Some(p) = read_prefs(&text) {
                settings::update(|s| (s.reader_theme, s.reader_size, s.reader_width, s.reader_sans) = p);
            }
        }
        _ => {}
    }
}

pub fn is_web(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://") || url.starts_with("file:")
}

// ---------------------------------------------------------------- Renderer process

wrap_v8_handler! {
    struct Tell {
        frame: Frame,
        name: &'static str,
    }

    impl V8Handler {
        fn execute(&self, _name: Option<&CefString>, _object: Option<&mut V8Value>, arguments: Option<&[Option<V8Value>]>, _retval: Option<&mut Option<V8Value>>, _exception: Option<&mut CefString>) -> ::std::os::raw::c_int {
            let text = arguments.and_then(|a| a.first()?.as_ref()).filter(|v| v.is_string() == 1).map(|v| us(&v.string_value()));
            if let Some(mut msg) = text.and_then(|t| message(self.name, &t)) {
                self.frame.send_process_message(ProcessId::BROWSER, Some(&mut msg));
            }
            1
        }
    }
}

/// Evaluate `js` (a function) and call it with the way back to the browser process (messages called `name`) and `text`.
pub fn call(ctx: &V8Context, f: &Frame, name: &'static str, js: &str, text: &str) -> Option<V8Value> {
    let (mut run, mut exc) = (None, None);
    ctx.eval(Some(&cs(js)), Some(&cs("xenon://reader")), 1, Some(&mut run), Some(&mut exc));
    let tell = v8_value_create_function(Some(&cs("tell")), Some(&mut Tell::new(f.clone(), name)));
    run?.execute_function(None, Some(&[Some(tell?), v8_value_create_string(Some(&cs(text)))]))
}

/// A web page starts: have it say once whether it is readable.
pub fn watch(ctx: &V8Context, f: &Frame) {
    call(ctx, f, MSG, CHECK_JS, "");
}

/// The browser process asks to open, restyle or leave the reader.
pub fn on_browser(f: &Frame, m: &ProcessMessage) {
    let Some(ctx) = f.v8_context() else { return };
    if f.is_main() != 1 || !is_web(&us(&f.url())) || ctx.enter() != 1 {
        return;
    }
    let text = m.argument_list().map(|a| us(&a.string(0))).unwrap_or_default();
    let tell_open = format!("(()=>{{const h=document.querySelector('html>xenon-reader');h?.dispatchEvent(new CustomEvent('xenon',{{detail:{}}}));return !!h}})()", J::from(text.as_str()));
    let (mut open, mut exc) = (None, None);
    ctx.eval(Some(&cs(&tell_open)), Some(&cs("xenon://reader")), 1, Some(&mut open), Some(&mut exc));
    if !text.is_empty() && open.is_none_or(|v: V8Value| v.bool_value() == 0) {
        // `module` hides a global of the page that Readability would otherwise export itself into.
        call(&ctx, f, MSG, &format!("(()=>{{let module;{READABILITY_JS}\nreturn ({READER_JS})}})()"), &text);
    }
    ctx.exit();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_cannot_store_odd_preferences() {
        let ok = r#"{"theme":"sepia","size":22,"width":2,"sans":true}"#;
        assert_eq!(read_prefs(ok), Some(("sepia".into(), 22, 2, true)));
        for bad in ["", "{}", "[]", &ok.replace("sepia", "x"), &ok.replace("22", "9000"), &ok.replace("22", "-1"), &ok.replace(":2,", ":7,"), &ok.replace("true", "\"yes\"")] {
            assert_eq!(read_prefs(bad), None, "{bad}");
        }
    }

    #[test]
    fn readability_never_parses_html() {
        // Setting innerHTML throws on sites that require Trusted Types.
        assert!(!READABILITY_JS.lines().any(|l| l.contains(".innerHTML = ") && !l.contains("// Xenon:")));
        assert!(!READER_JS.contains("innerHTML"));
    }
}
