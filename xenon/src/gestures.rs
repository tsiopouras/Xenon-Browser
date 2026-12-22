//! Mouse gestures: hold the right button on a page, drag, release. Off by default; no script runs anywhere until
//! they are switched on. pages/gestures.js recognises the drag and reports only its directions ("DR"); what
//! that does is looked up here, so a page can at most ask for one of the six things the user chose.

use crate::app::{cs, on_ui, us};
use crate::settings::{self, Settings};
use crate::{shell, shortcuts};
use cef::*;
use serde_json::{Value as J, json};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const MSG: &str = "xenon_gesture";
const JS: &str = include_str!("../pages/gestures.js");

/// (directions, how Settings says it, default action)
const GESTURES: [(&str, &str, &str); 6] = [
    ("L", "Left", "back"),
    ("R", "Right", "forward"),
    ("U", "Up", "new_tab"),
    ("DR", "Down, then right", "close_tab"),
    ("DL", "Down, then left", "reload"),
    ("UR", "Up, then right", "restore_tab"),
];

fn action<'a>(s: &'a Settings, dirs: &str) -> Option<&'a str> {
    let default = GESTURES.iter().find(|g| g.0 == dirs)?.2;
    let a = s.gestures.get(dirs).map_or(default, String::as_str);
    shortcuts::ACTIONS.iter().any(|x| x.0 == a).then_some(a) // "none" is not in the list
}

/// The rows in Settings.
pub fn rows(s: &Settings) -> J {
    GESTURES.iter().map(|(id, label, _)| json!({"id": id, "label": label, "action": action(s, id).unwrap_or("none")})).collect()
}

/// What pages need to know, or null while gestures are off.
pub fn config(s: &Settings) -> J {
    if !s.mouse_gestures {
        return J::Null;
    }
    let names: serde_json::Map<String, J> = GESTURES.iter().filter_map(|g| Some((g.0.to_string(), json!(shortcuts::label(action(s, g.0)?))))).collect();
    json!({"names": names, "accent": if s.accent.is_empty() { "#5b6cff" } else { &s.accent }, "still": s.reduced_motion, "off": s.gesture_exceptions})
}

/// After a settings change: tell the open pages, all frames of them, so nothing needs a reload.
pub fn changed(old: &Settings, new: &Settings) {
    let cfg = config(new);
    if cfg == config(old) {
        return;
    }
    on_ui(move || {
        CHANGED.set(true);
        crate::inject::push_all();
        for (b, _) in shell::page_browsers() {
            shown(&b);
        }
    });
}

/// A page is on screen again: going back can bring back one that was asleep when the settings changed.
pub fn shown(b: &Browser) {
    if !CHANGED.get() {
        return;
    }
    let cfg = config(&settings::get()).to_string();
    let mut ids = CefStringList::new();
    b.frame_identifiers(Some(&mut ids));
    for f in ids.into_iter().filter_map(|id| b.frame_by_identifier(Some(&cs(&id)))) {
        send(&f, ProcessId::RENDERER, &cfg);
    }
}

fn send(f: &Frame, to: ProcessId, text: &str) {
    if let Some(mut msg) = process_message_create(Some(&cs(MSG))) {
        if let Some(a) = msg.argument_list() {
            a.set_string(0, Some(&cs(text)));
        }
        f.send_process_message(to, Some(&mut msg));
    }
}

thread_local! {
    /// Browser process: when the last gesture was made.
    static MADE: Cell<Option<Instant>> = const { Cell::new(None) };
    /// Browser process: the settings changed since Xenon started, so open pages may not have them.
    static CHANGED: Cell<bool> = const { Cell::new(false) };
    /// Renderer: frame id -> the script's "settings changed" function.
    static RUNNING: RefCell<HashMap<String, (V8Context, V8Value)>> = RefCell::new(HashMap::new());
}

/// The menu for the click that ended a gesture. The script stops it itself unless the button came up over another frame.
pub fn drop_menu() -> bool {
    MADE.take().is_some_and(|t| t.elapsed() < Duration::from_millis(400))
}

/// Browser process: a page saw a gesture, or a right-click without one whose menu it had held back.
pub fn on_page(b: &Browser, m: &ProcessMessage) {
    let text = m.argument_list().map(|a| us(&a.string(0))).unwrap_or_default();
    let s = settings::get();
    let Some((win, tab)) = shell::tab_of(b).filter(|_| s.mouse_gestures) else { return };
    let panel = shell::find_browser(b.identifier()).is_some_and(|x| matches!(x.1, shell::Role::Panel(_)));
    if !panel && shell::win(win, |w| w.page().map(|t| t.id)).flatten() != Some(tab) {
        return; // only the page the user is looking at
    }
    if let Some((x, y)) = text.strip_prefix("menu:").and_then(|p| p.split_once(',')).and_then(|(x, y)| Some((x.parse::<f64>().ok()?, y.parse::<f64>().ok()?))) {
        let area = shell::win(win, |w| w.tab_mut(tab).and_then(|t| t.view.clone())).flatten().map(|v| View::from(&v).bounds_in_screen());
        if let (Some(a), Some(h)) = (area, b.host()) {
            let e = MouseEvent { x: x as i32 - a.x, y: y as i32 - a.y, modifiers: 0 };
            h.send_mouse_click_event(Some(&e), MouseButtonType::RIGHT, 0, 1);
            h.send_mouse_click_event(Some(&e), MouseButtonType::RIGHT, 1, 1);
        }
    } else if let Some(a) = action(&s, &text).map(String::from) {
        MADE.set(Some(Instant::now()));
        on_ui(move || {
            if panel {
                shell::sidepanel::run_action(win, &a);
            } else {
                shell::run_action(win, &a);
            }
        });
    }
}

// ---------------------------------------------------------------- Renderer process

wrap_v8_handler! {
    struct Tell {
        frame: Frame,
    }

    impl V8Handler {
        fn execute(&self, _name: Option<&CefString>, _object: Option<&mut V8Value>, arguments: Option<&[Option<V8Value>]>, _retval: Option<&mut Option<V8Value>>, _exception: Option<&mut CefString>) -> ::std::os::raw::c_int {
            if let Some(v) = arguments.and_then(|a| a.first()?.as_ref()).filter(|v| v.is_string() == 1) {
                send(&self.frame, ProcessId::BROWSER, &us(&v.string_value()));
            }
            1
        }
    }
}

/// The address of the page a frame is in, however deep.
const TOP_JS: &str = "(a=>a.length?a[a.length-1]:location.href)(location.ancestorOrigins)";

/// The settings, unless the user left this page's site out.
fn for_site(cfg: &J, page: &str) -> J {
    let host = settings::host_of(page).unwrap_or_default();
    let off = cfg["off"].as_array().into_iter().flatten().filter_map(|h| h.as_str()).any(|h| host == h || host.ends_with(&format!(".{h}")));
    if off { J::Null } else { cfg.clone() }
}

/// Start in a frame, or tell the script already there about new settings.
pub fn update(f: &Frame, ctx: &V8Context, cfg: &J) {
    let id = us(&f.identifier());
    let (mut top, mut exc) = (None, None);
    ctx.eval(Some(&cs(TOP_JS)), Some(&cs("xenon://gestures")), 1, Some(&mut top), Some(&mut exc));
    let cfg = for_site(cfg, &top.map(|v| us(&v.string_value())).unwrap_or_default());
    let text = v8_value_create_string(Some(&cs(&cfg.to_string())));
    let running = RUNNING.with(|r| r.borrow().get(&id).cloned()).filter(|(c, _)| c.is_same(Some(&mut ctx.clone())) == 1);
    if ctx.enter() != 1 {
        return;
    }
    if let Some((_, set)) = running {
        set.execute_function(None, Some(&[text]));
    } else if !cfg.is_null() {
        let (mut run, mut exc) = (None, None);
        ctx.eval(Some(&cs(JS)), Some(&cs("xenon://gestures")), 1, Some(&mut run), Some(&mut exc));
        let tell = v8_value_create_function(Some(&cs("tell")), Some(&mut Tell::new(f.clone())));
        if let Some(set) = run.and_then(|r| r.execute_function(None, Some(&[tell, text]))) {
            RUNNING.with(|r| r.borrow_mut().insert(id, (ctx.clone(), set)));
        }
    }
    ctx.exit();
}

/// Renderer: the settings changed while the page was open.
pub fn on_browser(f: &Frame, m: &ProcessMessage) {
    let cfg = m.argument_list().and_then(|a| serde_json::from_str(&us(&a.string(0))).ok()).unwrap_or(J::Null);
    if let Some(ctx) = f.v8_context() {
        update(f, &ctx, &cfg);
    }
}

/// The old page of a frame can go after the new one has come, under the same frame id.
pub fn released(ctx: &mut V8Context) {
    RUNNING.with(|r| r.borrow_mut().retain(|_, (c, _)| c.is_same(Some(&mut *ctx)) == 0));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_gestures_do_only_known_things() {
        let mut s = Settings::default();
        assert!(config(&s).is_null(), "off by default");
        assert!(GESTURES.iter().all(|g| action(&s, g.0) == Some(g.2)));
        for (g, a) in [("L", "reload"), ("R", "none"), ("U", "rm -rf"), ("LLL", "exit")] {
            s.gestures.insert(g.into(), a.into());
        }
        assert_eq!((action(&s, "L"), action(&s, "R"), action(&s, "U"), action(&s, "LLL"), action(&s, "")), (Some("reload"), None, None, None, None));
        s.mouse_gestures = true;
        let names = config(&s)["names"].clone();
        assert_eq!((&names["L"], &names["R"]), (&json!("Reload"), &J::Null));
    }

    #[test]
    fn sites_can_be_left_out() {
        let cfg = json!({"off": ["maps.example"]});
        assert!(for_site(&cfg, "https://www.maps.example/x").is_null());
        assert!(for_site(&cfg, "https://a.maps.example").is_null());
        assert!(!for_site(&cfg, "https://notmaps.example/").is_null());
    }
}
