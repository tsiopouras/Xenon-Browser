//! Scripts Xenon runs in web pages before the page's own scripts: fingerprinting protection, Global
//! Privacy Control and extension content scripts.
//!
//! The browser process decides what each browser gets: a config (JSON) handed to the renderer in the
//! browser's `extra_info` when it is created and refreshed later by a process message. The renderer
//! process evaluates the scripts when each frame's JavaScript context is created, which is before any
//! script of the page runs.

use crate::app::{cs, us};
use crate::settings;
use crate::shell::Kind;
use cef::*;
use serde_json::{Value as J, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

/// Bumped on every change: a renderer keeps the newest config it has seen (see on_context_created).
static VERSION: AtomicU64 = AtomicU64::new(1);

/// A tab keeps its name from site to site, so one could leave a number in it for the next. Runs before the referrer is hidden.
const NAME_JS: &str = "if(name&&!opener&&performance.getEntriesByType('navigation')[0]?.type==='navigate'){let h='';try{h=new URL(document.referrer).hostname}catch(e){}const s=h=>h.split('.').slice(-2).join('.');if(s(h)!==s(location.hostname))name=''}";
/// Maximum privacy: where a visitor came from is only told within the same site.
const REFERRER_JS: &str = "const d=Object.getOwnPropertyDescriptor(Document.prototype,'referrer'),s=h=>h.split('.').slice(-2).join('.');\
Object.defineProperty(Document.prototype,'referrer',{configurable:true,enumerable:true,get(){const r=d.get.call(this);try{return s(new URL(r).hostname)===s(location.hostname)?r:''}catch(e){return ''}}});";
const FP_JS: &str = include_str!("../pages/inject-fp.js");
pub const CONFIG_KEY: &str = "xenon";
pub const MSG_CONFIG: &str = "xenon_cfg";
const MSG_IDLE: &str = "xenon_idle";
const MSG_VIDEO: &str = "xenon_video";

/// Tells Xenon whether the page has a playing video, for the pop-out button.
const VIDEO_JS: &str = "(tell=>{let on=false;const look=()=>{const now=[...document.querySelectorAll('video')].some(v=>!v.paused&&!v.ended&&v.videoWidth>0)||!!document.pictureInPictureElement;\
if(now!==on)tell(on=now)};for(const e of ['playing','pause','ended','emptied','enterpictureinpicture','leavepictureinpicture'])document.addEventListener(e,x=>{if(x.target instanceof HTMLVideoElement)look()},true)})";

/// Pops the most prominent video out of the page, or puts it back.
pub const POPOUT_JS: &str = "(async()=>{if(document.pictureInPictureElement)return document.exitPictureInPicture();\
const area=v=>v.clientWidth*v.clientHeight*(v.paused?1:1e6),v=[...document.querySelectorAll('video')].filter(v=>v.readyState>0).sort((a,b)=>area(b)-area(a))[0];\
if(v){v.disablePictureInPicture=false;await v.requestPictureInPicture()}})()";

/// A page without a background of its own shows the view's, which is dark while Xenon is (so that nothing flashes
/// white): its black text could not be read. Such a page gets the white every browser gives it, for as long as it
/// sets nothing else and its text is dark.
const PAPER_JS: &str = "(()=>{const s=new CSSStyleSheet();s.replaceSync('html{background-color:#fff}');let t=0;\
const put=v=>{if(v===document.adoptedStyleSheets.includes(s))return;document.adoptedStyleSheets=v?[...document.adoptedStyleSheets,s]:document.adoptedStyleSheets.filter(x=>x!==s)};\
const bare=e=>{const c=getComputedStyle(e);return c.backgroundImage==='none'&&/^rgba\\(0, 0, 0, 0\\)$|^transparent$/.test(c.backgroundColor)};\
const look=()=>{t=0;const h=document.documentElement,b=document.body;if(!h||!b)return;s.disabled=true;const dark=(getComputedStyle(b).color.match(/[\\d.]+/g)||[]).slice(0,3).reduce((a,v)=>a+ +v,0)<330;const need=dark&&bare(h)&&bare(b);s.disabled=false;put(need)};\
const soon=()=>{t||=requestAnimationFrame(look)};\
const start=()=>{look();new MutationObserver(soon).observe(document.documentElement,{attributes:true,attributeFilter:['class','style','data-theme']});if(document.body)new MutationObserver(soon).observe(document.body,{attributes:true,attributeFilter:['class','style']});new MutationObserver(soon).observe(document.head||document.documentElement,{childList:true})};\
if(document.body)start();else addEventListener('DOMContentLoaded',start,{once:true});addEventListener('load',soon,true)})()";

/// True when unloading the page would interrupt or lose something.
/// shortcut: main frame only, and frameworks that mirror typing into the value attribute look unchanged;
/// track input events per frame if that loses someone's text.
const BUSY_JS: &str = "!!document.pictureInPictureElement||!!window.speechSynthesis?.speaking||navigator.mediaSession?.playbackState==='playing'\
||[...document.querySelectorAll('video,audio')].some(m=>!m.paused&&!m.muted)\
||[...document.querySelectorAll('input,textarea')].some(i=>!['hidden','checkbox','radio','submit','button'].includes(i.type)&&i.value!==i.defaultValue)\
||[...document.querySelectorAll('[contenteditable]')].some(e=>e.isContentEditable&&e.innerText.trim())";

// ---------------------------------------------------------------- Browser process

/// A random key for this browser session: fingerprint noise differs per site and per session.
fn session_key() -> u32 {
    static KEY: OnceLock<u32> = OnceLock::new();
    *KEY.get_or_init(|| {
        let mut b = [0u8; 4];
        let _ = getrandom::fill(&mut b);
        u32::from_le_bytes(b)
    })
}

/// What a browser of this kind should inject.
pub fn config(kind: Kind) -> J {
    let s = settings::get();
    json!({
        "v": VERSION.load(Ordering::Relaxed),
        "kind": kind.name(),
        "fp": if s.fingerprint_noise { json!(session_key()) } else { J::Null },
        "gpc": s.global_privacy_control,
        "max": s.max_privacy,
        "gestures": crate::gestures::config(&s),
        "restyle": crate::restyle::config(&s, kind),
        "ext": crate::ext::content_scripts(kind),
    })
}

/// `extra_info` for a new page browser.
pub fn extra_info(kind: Kind) -> Option<DictionaryValue> {
    let d = dictionary_value_create()?;
    d.set_string(Some(&cs(CONFIG_KEY)), Some(&cs(&config(kind).to_string())));
    Some(d)
}

/// A page browser was created with the config of the current version.
pub fn created(b: &Browser) {
    SENT.with(|s| s.borrow_mut().insert(b.identifier(), VERSION.load(Ordering::Relaxed)));
}

/// Send the current config to every open page (after a settings or extension change).
pub fn push_all() {
    VERSION.fetch_add(1, Ordering::Relaxed);
    for (b, kind) in crate::shell::page_browsers() {
        send(&b, &config(kind));
    }
}

/// Send the current config to one page (its renderer may be new).
pub fn refresh(b: &Browser) {
    if crate::shell::tab_of(b).is_some() {
        send(b, &config(crate::shell::kind_of_browser(b)));
    }
}

/// At each navigation: re-send only if this page has not had the current version yet.
/// shortcut: a page moved into a brand-new renderer process by a navigation can still start with its
/// creation-time config for that one document; the next navigation is current. Fix with a sync IPC if needed.
pub fn refresh_if_stale(b: &Browser) {
    let v = VERSION.load(Ordering::Relaxed);
    let sent = SENT.with(|s| s.borrow().get(&b.identifier()).copied());
    if sent.is_some_and(|s| s < v) {
        refresh(b);
    }
}

/// Ask a background page whether it can be unloaded; the answer comes back in `from_renderer`.
pub fn ask_idle(b: &Browser) {
    if let (Some(f), Some(mut msg)) = (b.main_frame(), process_message_create(Some(&cs(MSG_IDLE)))) {
        f.send_process_message(ProcessId::RENDERER, Some(&mut msg));
    }
}

/// Browser process: a page answered `ask_idle` (busy pages do not answer) or a video started or stopped.
pub fn from_renderer(b: &Browser, m: &ProcessMessage) -> bool {
    match us(&m.name()).as_str() {
        MSG_IDLE => crate::shell::unload_if_idle(b),
        crate::reader::MSG => crate::reader::on_page(b, m),
        crate::translate::MSG => crate::translate::on_page(b, m),
        crate::gestures::MSG => crate::gestures::on_page(b, m),
        crate::restyle::MSG => crate::restyle::on_page(b, m),
        crate::restore::MSG => crate::restore::on_page(b, m),
        crate::listen::MSG => crate::listen::on_page(b, m),
        crate::marks::MSG => crate::marks::on_page(b, m),
        MSG_VIDEO => crate::shell::on_video(b, m.argument_list().is_some_and(|a| a.bool(0) == 1)),
        _ => return false,
    }
    true
}

thread_local! {
    /// Browser process: config version last sent to each page.
    static SENT: RefCell<HashMap<i32, u64>> = RefCell::new(HashMap::new());
}

fn send(b: &Browser, cfg: &J) {
    SENT.with(|s| s.borrow_mut().insert(b.identifier(), cfg["v"].as_u64().unwrap_or(0)));
    let (Some(f), Some(mut msg)) = (b.main_frame(), process_message_create(Some(&cs(MSG_CONFIG)))) else { return };
    if let Some(args) = msg.argument_list() {
        args.set_string(0, Some(&cs(&cfg.to_string())));
    }
    f.send_process_message(ProcessId::RENDERER, Some(&mut msg));
}

// ---------------------------------------------------------------- Renderer process

thread_local! {
    /// browser id -> config, in the renderer process.
    static CONFIGS: RefCell<HashMap<i32, J>> = RefCell::new(HashMap::new());
    /// Newest config this process has seen per window kind. A page can move into a process (one
    /// renderer per site) carrying its stale creation config; any newer one seen here wins.
    static LATEST: RefCell<HashMap<String, J>> = RefCell::new(HashMap::new());
}

fn remember(browser: i32, cfg: J) {
    let kind = cfg["kind"].as_str().unwrap_or("").to_string();
    LATEST.with(|l| {
        let mut l = l.borrow_mut();
        if l.get(&kind).is_none_or(|old| old["v"].as_u64() <= cfg["v"].as_u64()) {
            l.insert(kind, cfg.clone());
        }
    });
    CONFIGS.with(|c| c.borrow_mut().insert(browser, cfg));
}

fn current(browser: i32) -> Option<J> {
    let mine = CONFIGS.with(|c| c.borrow().get(&browser).cloned())?;
    let newer = LATEST.with(|l| l.borrow().get(mine["kind"].as_str().unwrap_or("")).filter(|n| n["v"].as_u64() > mine["v"].as_u64()).cloned());
    Some(newer.unwrap_or(mine))
}

/// The script for a frame at `url`, or None when there is nothing to inject.
pub fn script_for(cfg: &J, url: &str, main_frame: bool) -> Option<String> {
    let web = url.starts_with("http://") || url.starts_with("https://") || url.starts_with("file:");
    let blank = url.is_empty() || url.starts_with("about:blank") || url.starts_with("about:srcdoc");
    if !(web || blank) {
        return None;
    }
    let mut js = String::new();
    // Blank frames get the protections too (they are a common way around them).
    if let Some(key) = cfg["fp"].as_u64() {
        js.push_str(&format!("try{{({FP_JS})({key});}}catch(e){{}}\n"));
    }
    if cfg["gpc"].as_bool() == Some(true) {
        js.push_str("try{Object.defineProperty(Navigator.prototype,'globalPrivacyControl',{get:()=>true,configurable:true});}catch(e){}\n");
    }
    if main_frame && web {
        if cfg["fp"].is_u64() {
            js.push_str(&format!("try{{{NAME_JS}}}catch(e){{}}\n"));
        }
        js.push_str(&format!("try{{{PAPER_JS}}}catch(e){{}}\n"));
    }
    if cfg["max"].as_bool() == Some(true) {
        js.push_str(&format!("try{{{REFERRER_JS}}}catch(e){{}}\n"));
    }
    (!js.is_empty()).then_some(js)
}

wrap_v8_handler! {
    struct TellVideo {
        frame: Frame,
    }

    impl V8Handler {
        fn execute(&self, _name: Option<&CefString>, _object: Option<&mut V8Value>, arguments: Option<&[Option<V8Value>]>, _retval: Option<&mut Option<V8Value>>, _exception: Option<&mut CefString>) -> ::std::os::raw::c_int {
            let on = arguments.and_then(|a| a.first()?.as_ref()).is_some_and(|v| v.is_bool() == 1 && v.bool_value() == 1);
            if let Some(mut msg) = process_message_create(Some(&cs(MSG_VIDEO))) {
                if let Some(a) = msg.argument_list() {
                    a.set_bool(0, on as i32);
                }
                self.frame.send_process_message(ProcessId::BROWSER, Some(&mut msg));
            }
            1
        }
    }
}

wrap_render_process_handler! {
    pub struct XenonRender;

    impl RenderProcessHandler {
        fn on_browser_created(&self, browser: Option<&mut Browser>, extra_info: Option<&mut DictionaryValue>) {
            let (Some(b), Some(d)) = (browser, extra_info) else { return };
            if d.has_key(Some(&cs(CONFIG_KEY))) == 1 {
                if let Ok(cfg) = serde_json::from_str::<J>(&us(&d.string(Some(&cs(CONFIG_KEY))))) {
                    remember(b.identifier(), cfg);
                }
            }
        }

        fn on_browser_destroyed(&self, browser: Option<&mut Browser>) {
            if let Some(b) = browser {
                CONFIGS.with(|c| c.borrow_mut().remove(&b.identifier()));
            }
        }

        fn on_context_created(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, context: Option<&mut V8Context>) {
            let (Some(b), Some(f), Some(ctx)) = (browser, frame, context) else { return };
            if f.is_main() == 1 && us(&f.url()) == "xenon://translate/" {
                return crate::translate::start_engine(ctx, f);
            }
            let Some(cfg) = current(b.identifier()) else { return };
            let url = us(&f.url());
            if let Some(js) = script_for(&cfg, &url, f.is_main() == 1) {
                let mut ret = None;
                let mut exc = None;
                ctx.eval(Some(&cs(&js)), Some(&cs("xenon://inject")), 1, Some(&mut ret), Some(&mut exc));
            }
            if f.is_main() == 1 {
                crate::restyle::start(ctx, f, &cfg["restyle"], &url);
            }
            if !cfg["gestures"].is_null() {
                crate::gestures::update(f, ctx, &cfg["gestures"]);
            }
            if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("file:") {
                // shortcut: only videos of the page itself, not of embedded players (popping those out needs a user gesture inside their frame).
                if f.is_main() == 1 {
                    let (mut watch, mut exc) = (None, None);
                    ctx.eval(Some(&cs(VIDEO_JS)), Some(&cs("xenon://inject")), 1, Some(&mut watch), Some(&mut exc));
                    if let (Some(watch), Some(tell)) = (watch, v8_value_create_function(Some(&cs("tell")), Some(&mut TellVideo::new(f.clone())))) {
                        watch.execute_function(None, Some(&[Some(tell)]));
                    }
                    crate::reader::watch(ctx, f);
                    crate::translate::watch(ctx, f);
                }
                crate::ext::inject(ctx, f, &cfg["ext"], &url);
            }
        }

        fn on_context_released(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, context: Option<&mut V8Context>) {
            if let Some(f) = frame {
                crate::ext::context_released(f);
                crate::translate::context_released(f);
            }
            if let Some(ctx) = context {
                crate::gestures::released(ctx);
                crate::restyle::released(ctx);
            }
        }

        fn on_process_message_received(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, _source_process: ProcessId, message: Option<&mut ProcessMessage>) -> ::std::os::raw::c_int {
            let (Some(b), Some(m)) = (browser, message) else { return 0 };
            let name = us(&m.name());
            if name == MSG_CONFIG {
                let text = m.argument_list().map(|a| us(&a.string(0))).unwrap_or_default();
                if let Ok(cfg) = serde_json::from_str::<J>(&text) {
                    remember(b.identifier(), cfg);
                }
                return 1;
            }
            if name == crate::reader::MSG {
                if let Some(f) = frame {
                    crate::reader::on_browser(f, m);
                }
                return 1;
            }
            if name == crate::translate::MSG {
                if let Some(f) = frame {
                    crate::translate::on_browser(f, m);
                }
                return 1;
            }
            if name == crate::restyle::MSG {
                if let Some(f) = frame {
                    crate::restyle::on_browser(f, m);
                }
                return 1;
            }
            if name == crate::marks::MSG {
                if let Some(f) = frame {
                    crate::marks::on_browser(f, m);
                }
                return 1;
            }
            if name == crate::listen::MSG {
                if let Some(f) = frame {
                    crate::listen::on_browser(f, m);
                }
                return 1;
            }
            if name == crate::restore::MSG {
                if let Some(f) = frame {
                    crate::restore::on_browser(f, m);
                }
                return 1;
            }
            if name == crate::gestures::MSG {
                if let Some(f) = frame {
                    crate::gestures::on_browser(f, m);
                }
                return 1;
            }
            if name == MSG_IDLE {
                let Some(f) = frame else { return 1 };
                let Some(ctx) = f.v8_context() else { return 1 };
                let (mut ret, mut exc) = (None, None);
                let ran = ctx.eval(Some(&cs(BUSY_JS)), Some(&cs("xenon://idle")), 1, Some(&mut ret), Some(&mut exc)) == 1;
                if ran && ret.is_some_and(|v: V8Value| v.is_bool() == 1 && v.bool_value() == 0) {
                    if let Some(mut msg) = process_message_create(Some(&cs(MSG_IDLE))) {
                        f.send_process_message(ProcessId::BROWSER, Some(&mut msg));
                    }
                }
                return 1;
            }
            crate::ext::renderer_message(b, frame, &name, m) as i32
        }
    }
}

pub fn render_handler() -> RenderProcessHandler {
    XenonRender::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_only_for_web_frames() {
        let cfg = json!({"v": 1, "kind": "normal", "fp": 7, "gpc": true, "ext": []});
        let js = script_for(&cfg, "https://a.example/", true).unwrap();
        assert!(js.contains("hardwareConcurrency") && js.contains("globalPrivacyControl"));
        assert!(script_for(&cfg, "about:blank", false).is_some());
        assert!(script_for(&cfg, "xenon://settings/", true).is_none());
        assert!(script_for(&cfg, "devtools://devtools/", true).is_none());
        assert!(script_for(&json!({"fp": null, "gpc": false, "ext": []}), "https://a.example/", false).is_none());
    }
}
