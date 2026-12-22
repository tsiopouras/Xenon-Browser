//! Screenshots: Chromium draws the whole page, also what is not on screen, through the same channel its developer tools
//! use. The picture stays in memory and opens in Xenon's editor (pages/screenshot.html); it reaches the disk only when
//! saved there.

use crate::app::{cs, unique_path, us};
use crate::{cdp, settings, shell};
use cef::*;
use serde_json::{Value as J, json};
use std::sync::Mutex;

/// The last screenshot: the picture and what the editor needs to know about it.
static LAST: Mutex<Option<(Vec<u8>, J)>> = Mutex::new(None);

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

fn failed(win_id: u32) {
    shell::set_toast(win_id, json!({"text": "This page could not be captured", "ok": false}));
}

/// Capture the whole page and open the editor.
pub fn page(win_id: u32, b: &Browser) {
    let b = b.clone();
    let measure = json!({"expression": MEASURE_JS, "awaitPromise": true, "returnByValue": true});
    cdp::ask(&b.clone(), "Runtime.evaluate", measure, 15_000, move |answer| {
        let about = answer.and_then(|a| serde_json::from_str::<J>(a["result"]["value"].as_str()?).ok());
        let Some((mut about, w, h, dpr)) = about.and_then(|m| Some((m.clone(), m["w"].as_f64()?, m["h"].as_f64()?, m["dpr"].as_f64()?.max(0.1)))) else { return failed(win_id) };
        let height = h.min(TALLEST / dpr).floor();
        about["cut"] = json!(height < h);
        let draw = json!({"format": "png", "captureBeyondViewport": true, "clip": {"x": 0, "y": 0, "width": w, "height": height, "scale": 1}});
        cdp::ask(&b.clone(), "Page.captureScreenshot", draw, 20_000, move |answer| {
            let Some(png) = answer.and_then(|a| decode(a["data"].as_str()?)) else { return failed(win_id) };
            let title = shell::title_of(&b);
            let url = b.main_frame().map(|f| us(&f.url())).unwrap_or_default();
            about["title"] = json!(if title.is_empty() { settings::host_of(&url).unwrap_or_default() } else { title });
            *LAST.lock().unwrap() = Some((png, about));
            shell::open_in_new_tab_of(&b, "xenon://screenshot", true);
        });
    });
}

fn decode(text: &str) -> Option<Vec<u8>> {
    let b = base64_decode(Some(&cs(text)))?;
    let mut v = vec![0; b.size()];
    let n = b.data(Some(&mut v), 0);
    v.truncate(n);
    v.starts_with(b"\x89PNG").then_some(v)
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
