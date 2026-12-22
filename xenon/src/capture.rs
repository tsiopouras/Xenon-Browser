//! Screenshots: Chromium draws the whole page, also what is not on screen, through the same channel its developer tools
//! use. The picture stays in memory and opens in Xenon's editor (pages/screenshot.html); it reaches the disk only when
//! saved there.

use crate::app::{cs, unique_path, us};
use crate::{settings, shell};
use cef::*;
use serde_json::{Value as J, json};
use std::cell::{Cell, RefCell};
use std::sync::Mutex;

/// The last screenshot: the picture and what the editor needs to know about it.
static LAST: Mutex<Option<(Vec<u8>, J)>> = Mutex::new(None);

/// Ids for our commands, far away from the ones the developer tools count up.
const MEASURE: i32 = 1_900_000_000;
const DRAW: i32 = 1_900_000_001;

/// The picture's largest height in pixels: more does not fit into a canvas.
const TALLEST: f64 = 16_000.0;

/// Goes through the page once, so that pictures that load when they come into view are there, and measures it.
/// shortcut: a site that scrolls a box inside the page gives only what is visible; capture the box if people miss it.
const MEASURE_JS: &str = "(async()=>{const d=document.scrollingElement||document.documentElement,x=scrollX,y=scrollY,w=ms=>new Promise(r=>setTimeout(r,ms));\
for(const i of document.querySelectorAll('img[loading=lazy]'))i.loading='eager';\
if(d.scrollHeight>innerHeight*1.2){for(let t=0,n=0;t<d.scrollHeight&&n<40;t+=innerHeight,n++){scrollTo({top:t,behavior:'instant'});await w(40)}\
scrollTo({left:x,top:y,behavior:'instant'});}\
const t=Date.now();while(Date.now()-t<2500&&[...document.images].some(i=>!i.complete))await w(80);await w(60);\
return JSON.stringify({w:Math.max(d.scrollWidth,1),h:Math.max(d.scrollHeight,innerHeight),x:scrollX,y:scrollY,vw:d.clientWidth,vh:innerHeight,dpr:devicePixelRatio})})()";

thread_local! {
    /// One at a time: (browser, window), and the listener.
    static JOB: RefCell<Option<(i32, u32, J, Registration)>> = const { RefCell::new(None) };
    static TICKET: Cell<u32> = const { Cell::new(0) };
}

fn command(b: &Browser, id: i32, method: &str, params: &J) -> bool {
    let Some(h) = b.host() else { return false };
    let text = json!({"id": id, "method": method, "params": params}).to_string();
    h.send_dev_tools_message(Some(text.as_bytes())) == 1
}

wrap_dev_tools_message_observer! {
    struct Answers {}

    impl DevToolsMessageObserver {
        fn on_dev_tools_method_result(&self, browser: Option<&mut Browser>, message_id: ::std::os::raw::c_int, success: ::std::os::raw::c_int, result: Option<&[u8]>) {
            let Some(b) = browser else { return };
            if message_id != MEASURE && message_id != DRAW {
                return;
            }
            let answer = serde_json::from_slice::<J>(result.unwrap_or_default()).ok().filter(|_| success == 1);
            let b = b.clone();
            // The job ends in there, which drops this listener.
            crate::app::on_ui_delayed(0, {
                let b = Handle(b);
                move || answered(&{ b }.0, message_id, answer)
            });
        }
    }
}

/// For handing a browser to the next turn of the same (UI) thread.
struct Handle(Browser);
// SAFETY: made and used on the UI thread only; `on_ui_delayed` asks for Send because tasks can be posted from anywhere.
unsafe impl Send for Handle {}

fn failed(win_id: u32) {
    shell::set_toast(win_id, json!({"text": "This page could not be captured", "ok": false}));
}

fn answered(b: &Browser, id: i32, answer: Option<J>) {
    let Some((win_id, measured)) = JOB.with_borrow(|j| j.as_ref().filter(|j| j.0 == b.identifier()).map(|j| (j.1, j.2.clone()))) else { return };
    let next = if id == MEASURE {
        answer.and_then(|a| serde_json::from_str::<J>(a["result"]["value"].as_str()?).ok()).and_then(|m| {
            let (w, h, dpr) = (m["w"].as_f64()?, m["h"].as_f64()?, m["dpr"].as_f64()?.max(0.1));
            let height = h.min(TALLEST / dpr).floor();
            let mut m = m.clone();
            m["cut"] = json!(height < h);
            JOB.with_borrow_mut(|j| j.as_mut().map(|j| j.2 = m));
            command(b, DRAW, "Page.captureScreenshot", &json!({"format": "png", "captureBeyondViewport": true, "clip": {"x": 0, "y": 0, "width": w, "height": height, "scale": 1}})).then_some(())
        })
    } else {
        answer.and_then(|a| decode(a["data"].as_str()?)).map(|png| {
            JOB.take();
            let title = shell::title_of(b);
            let url = b.main_frame().map(|f| us(&f.url())).unwrap_or_default();
            let mut about = measured;
            about["title"] = json!(if title.is_empty() { settings::host_of(&url).unwrap_or_default() } else { title });
            *LAST.lock().unwrap() = Some((png, about));
            shell::open_in_new_tab_of(b, "xenon://screenshot", true);
        })
    };
    if next.is_none() {
        JOB.take();
        failed(win_id);
    }
}

fn decode(text: &str) -> Option<Vec<u8>> {
    let b = base64_decode(Some(&cs(text)))?;
    let mut v = vec![0; b.size()];
    let n = b.data(Some(&mut v), 0);
    v.truncate(n);
    v.starts_with(b"\x89PNG").then_some(v)
}

/// Capture the whole page and open the editor.
pub fn page(win_id: u32, b: &Browser) {
    if JOB.with_borrow(|j| j.is_some()) {
        return;
    }
    let Some(listener) = b.host().and_then(|h| h.add_dev_tools_message_observer(Some(&mut Answers::new()))) else { return failed(win_id) };
    JOB.set(Some((b.identifier(), win_id, J::Null, listener)));
    let ticket = TICKET.get().wrapping_add(1);
    TICKET.set(ticket);
    if !command(b, MEASURE, "Runtime.evaluate", &json!({"expression": MEASURE_JS, "awaitPromise": true, "returnByValue": true})) {
        JOB.take();
        return failed(win_id);
    }
    // The page went away or hangs: do not wait for it forever.
    crate::app::on_ui_delayed(20_000, move || {
        if TICKET.get() == ticket && JOB.take().is_some() {
            failed(win_id);
        }
    });
}

pub fn image() -> Option<Vec<u8>> {
    LAST.lock().unwrap().as_ref().map(|x| x.0.clone())
}

pub fn about() -> J {
    LAST.lock().unwrap().as_ref().map_or(J::Null, |x| x.1.clone())
}

/// A file name every system accepts.
fn file_name(title: &str) -> String {
    let clean: String = title.chars().map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { ' ' } else { c }).take(80).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = clean.trim_matches(['.', ' ']);
    format!("{}.png", if clean.is_empty() { "Screenshot" } else { clean })
}

/// The edited picture, into the downloads folder.
pub fn save(png: &[u8]) -> Result<String, String> {
    if !png.starts_with(b"\x89PNG") {
        return Err("Not a picture".into());
    }
    let s = settings::get();
    let dir = if s.download_dir.is_empty() { crate::default_downloads() } else { s.download_dir.into() };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = unique_path(&dir, &file_name(about()["title"].as_str().unwrap_or("")));
    std::fs::write(&path, png).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(file_name("AC/DC: \"live\" | 2026?"), "AC DC live 2026.png");
        assert_eq!(file_name("  ..  "), "Screenshot.png");
        assert_eq!(file_name(&"ü".repeat(200)).chars().count(), 84);
    }
}
