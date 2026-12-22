//! Private translation: pages are translated on this PC by Mozilla's Bergamot engine, the way Firefox does it.
//!
//! The page's renderer (pages/translate.js) finds the text and puts the translation in place. The engine runs in its own
//! hidden page, xenon://translate/, in its own process, without access to the network or Xenon's API. The browser
//! process carries text between the two and never keeps, logs or sends any of it. Language packs come from Mozilla's
//! bucket, only after the user agreed, and only if they are the exact files listed in translate-packs.txt.

use crate::app::{on_file_thread, on_ui, on_ui_delayed, us};
use crate::settings::{self, Settings};
use crate::shell::{self, InfobarData, Kind};
use crate::{reader, update};
use cef::*;
use serde_json::{Value as J, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Both ways between the browser process and a page or the engine: one JSON object with an "op".
pub const MSG: &str = "xenon_translate";

const LANG_JS: &str = include_str!("../pages/translate-lang.js");
const PAGE_JS: &str = include_str!("../pages/translate.js");
const ENGINE_JS: &str = include_str!("../pages/translate-engine.js");
/// Mozilla's engine, built by them, and the script Firefox runs it with; see licenses/THIRD-PARTY-NOTICES.md.
const GLUE_JS: &str = include_str!("../pages/bergamot-translator.js");
pub static ENGINE_WASM: &[u8] = include_bytes!("../pages/bergamot-translator.wasm");

const BUCKET: &str = "https://storage.googleapis.com/moz-fx-translations-data--303e-prod-translations-data/";
/// Made by scripts/update-translate-packs.py: "de-en folder kind,file,size,sha256 …" per line.
const PACKS: &str = include_str!("translate-packs.txt");
/// The most text a page may send at once; translate.js sends far less.
const MAX_BATCH: usize = 400_000;

#[rustfmt::skip]
const NAMES: [(&str, &str); 55] = [
    ("af", "Afrikaans"), ("ar", "Arabic"), ("az", "Azerbaijani"), ("be", "Belarusian"), ("bg", "Bulgarian"), ("bn", "Bengali"), ("bs", "Bosnian"),
    ("ca", "Catalan"), ("cs", "Czech"), ("da", "Danish"), ("de", "German"), ("el", "Greek"), ("en", "English"), ("es", "Spanish"), ("et", "Estonian"),
    ("eu", "Basque"), ("fa", "Persian"), ("fi", "Finnish"), ("fr", "French"), ("gl", "Galician"), ("gu", "Gujarati"), ("he", "Hebrew"), ("hi", "Hindi"),
    ("hr", "Croatian"), ("hu", "Hungarian"), ("id", "Indonesian"), ("is", "Icelandic"), ("it", "Italian"), ("ja", "Japanese"), ("kn", "Kannada"),
    ("ko", "Korean"), ("lt", "Lithuanian"), ("lv", "Latvian"), ("ml", "Malayalam"), ("mr", "Marathi"), ("ms", "Malay"), ("nb", "Norwegian"),
    ("nl", "Dutch"), ("pl", "Polish"), ("pt", "Portuguese"), ("ro", "Romanian"), ("ru", "Russian"), ("sk", "Slovak"), ("sl", "Slovenian"),
    ("sq", "Albanian"), ("sr", "Serbian"), ("sv", "Swedish"), ("ta", "Tamil"), ("te", "Telugu"), ("th", "Thai"), ("tl", "Filipino"),
    ("tr", "Turkish"), ("uk", "Ukrainian"), ("vi", "Vietnamese"), ("zh", "Chinese"),
];
#[rustfmt::skip]
const MORE_NAMES: [(&str, &str); 4] = [("hbs", "Serbo-Croatian"), ("ug", "Uyghur"), ("ur", "Urdu"), ("zh_hant", "Chinese (traditional)")];

#[derive(Debug)]
pub struct File {
    kind: &'static str,
    name: &'static str,
    size: u64,
    sha: &'static str,
}

#[derive(Debug)]
pub struct Pack {
    pair: &'static str,
    folder: &'static str,
    files: Vec<File>,
}

fn packs() -> &'static [Pack] {
    static P: OnceLock<Vec<Pack>> = OnceLock::new();
    P.get_or_init(|| {
        let file = |f: &'static str| {
            let mut c = f.split(',');
            Some(File { kind: c.next()?, name: c.next()?, size: c.next()?.parse().ok()?, sha: c.next()? })
        };
        let pack = |l: &'static str| {
            let mut c = l.split(' ');
            Some(Pack { pair: c.next()?, folder: c.next()?, files: c.map(file).collect::<Option<_>>()? })
        };
        PACKS.lines().filter_map(pack).collect()
    })
}

fn pack(pair: &str) -> Option<&'static Pack> {
    packs().iter().find(|p| p.pair == pair)
}

impl Pack {
    fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    fn installed(&self) -> bool {
        self.files.iter().all(|f| std::fs::metadata(dir().join(self.pair).join(f.name)).is_ok_and(|m| m.len() == f.size))
    }

    fn title(&self) -> String {
        let (from, to) = self.pair.split_once('-').unwrap_or_default();
        format!("{} to {}", name(from), name(to))
    }
}

fn dir() -> PathBuf {
    crate::profile_root().join("translate")
}

/// Debug builds only: XENON_TRANSLATE_TEST=http://127.0.0.1:11100/ replaces Mozilla's bucket with a local copy.
fn source() -> String {
    if cfg!(debug_assertions) { std::env::var("XENON_TRANSLATE_TEST").unwrap_or(BUCKET.into()) } else { BUCKET.into() }
}

fn name(lang: &str) -> &'static str {
    NAMES.iter().chain(&MORE_NAMES).find(|(c, _)| *c == lang).map_or("this language", |x| x.1)
}

/// "de-AT" as the packs call it, "de"; empty for a language Xenon does not know.
fn normal(tag: &str) -> &'static str {
    let tag = tag.to_ascii_lowercase().replace('_', "-");
    let base = match tag.split('-').next().unwrap_or("") {
        "zh" if ["hant", "tw", "hk", "mo"].iter().any(|r| tag.split('-').any(|p| p == *r)) => "zh_hant",
        "no" | "nn" => "nb",
        "iw" => "he",
        "in" => "id",
        "fil" => "tl",
        "sh" => "hbs",
        b => b,
    };
    NAMES.iter().chain(&MORE_NAMES).find(|(c, _)| *c == base).map_or("", |x| x.0)
}

/// The language the user reads: the setting, or the one Windows is in.
fn target(s: &Settings) -> &'static str {
    match normal(&s.translate_to) {
        "" => system(),
        t => t,
    }
}

fn system() -> &'static str {
    match normal(&crate::winintegration::ui_language()) {
        "" => "en",
        t => t,
    }
}

/// The packs that take `from` to `to`: one, or two through English. None: the same language, or no such packs.
fn route(from: &str, to: &str) -> Option<Vec<&'static Pack>> {
    let family = |l| if ["hr", "sr", "bs"].contains(&l) { "hbs" } else { l };
    if family(from) == family(to) {
        return None;
    }
    let from = family(from);
    if from == "en" || to == "en" {
        return Some(vec![pack(&format!("{from}-{to}"))?]);
    }
    Some(vec![pack(&format!("{from}-en"))?, pack(&format!("en-{to}"))?])
}

/// Whether a page in `lang` is worth the address-bar button.
pub fn offers(s: &Settings, lang: &str) -> bool {
    !lang.is_empty() && route(normal(lang), target(s)).is_some()
}

fn megabytes(bytes: u64) -> u64 {
    bytes.div_ceil(1_000_000)
}

// ---------------------------------------------------------------- Browser process: pages

struct Job {
    run: u64,
    packs: Vec<&'static Pack>,
}

struct Engine {
    browser: Browser,
    ready: bool,
    queue: Vec<String>,
    /// Request number: the page's browser, its run, how many texts.
    waiting: HashMap<u64, (i32, u64, usize)>,
    last: Instant,
}

thread_local! {
    static JOBS: RefCell<HashMap<i32, Job>> = RefCell::default();
    static ENGINE: RefCell<Option<Engine>> = const { RefCell::new(None) };
    static NEXT: RefCell<u64> = const { RefCell::new(0) };
}

static DOWNLOADING: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);

fn next() -> u64 {
    NEXT.with_borrow_mut(|n| {
        *n += 1;
        *n
    })
}

fn send(b: &Browser, text: &str) {
    if let (Some(f), Some(mut msg)) = (b.main_frame(), reader::message(MSG, text)) {
        f.send_process_message(ProcessId::RENDERER, Some(&mut msg));
    }
}

fn say(b: &Browser, text: String) {
    if let Some((w, t)) = shell::tab_of(b) {
        shell::add_infobar(w, t, text, vec![("close", "✕".into())], InfobarData::Translate(vec![]));
    }
}

fn browser(id: i32) -> Option<Browser> {
    browser_host_get_browser_by_identifier(id)
}

fn url(b: &Browser) -> String {
    b.main_frame().map(|f| us(&f.url())).unwrap_or_default()
}

/// The user asked: translate the page, or show the original again.
pub fn toggle(b: &Browser) {
    if !stop(b) {
        start(b, true);
    }
}

fn stop(b: &Browser) -> bool {
    let was = forget(b.identifier());
    if was {
        send(b, r#"{"op":"stop"}"#);
        shell::set_translate_state(b, 0);
    }
    was
}

/// The page is gone.
pub fn forget(browser_id: i32) -> bool {
    JOBS.with_borrow_mut(|j| j.remove(&browser_id)).is_some()
}

fn start(b: &Browser, asked: bool) {
    let Some((win_id, tab)) = shell::tab_of(b) else { return };
    let s = settings::get();
    let (from, to) = (shell::page_lang(b), target(&s));
    let Some(packs) = route(normal(&from), to) else {
        if asked {
            let text = match normal(&from) {
                "" => "Xenon cannot tell which language this page is in".into(),
                l if l == to => format!("This page is already in {}", name(to)),
                l => format!("Xenon cannot translate {} to {}", name(l), name(to)),
            };
            shell::set_toast(win_id, json!({ "text": text, "ok": false }));
        }
        return;
    };
    let missing: Vec<_> = packs.iter().copied().filter(|p| !p.installed()).collect();
    if missing.is_empty() {
        let run = next();
        let rtl = |l: &str| ["ar", "fa", "he", "ug", "ur"].contains(&l);
        let from = normal(&from);
        let script = match from {
            "el" => "Greek",
            "ru" | "uk" | "be" | "bg" => "Cyrillic",
            "ar" | "fa" | "ur" | "ug" => "Arabic",
            "he" => "Hebrew",
            "ko" => "Hangul",
            "th" => "Thai",
            _ => "",
        };
        let dir = if rtl(from) == rtl(to) { "" } else if rtl(to) { "rtl" } else { "ltr" };
        JOBS.with_borrow_mut(|j| j.insert(b.identifier(), Job { run, packs }));
        shell::set_translate_state(b, 3);
        send(b, &json!({ "op": "start", "run": run, "pair": format!("{from}-{to}"), "to": to.replace("zh_hant", "zh-Hant"), "script": script, "dir": dir }).to_string());
        return;
    }
    if !asked {
        return;
    }
    let names = missing.iter().map(|p| p.title()).collect::<Vec<_>>().join(" and ");
    if shell::kind_of_browser(b) == Kind::Tor {
        // Xenon's own downloads do not go through Tor.
        return say(b, format!("This needs a language pack ({names}). Xenon does not download it outside Tor: translate a page in a normal window once, then it works here too."));
    }
    let mb = megabytes(missing.iter().map(|p| p.size()).sum());
    let text = match missing.len() {
        1 => format!("To translate this page on your PC, Xenon needs a language pack from Mozilla: {names}, {mb} MB, once. The page itself is never sent anywhere."),
        _ => format!("To translate this page on your PC, Xenon goes through English and needs two language packs from Mozilla: {names}, {mb} MB together, once. The page itself is never sent anywhere."),
    };
    shell::add_infobar(win_id, tab, text, vec![("download", format!("Download {mb} MB")), ("close", "✕".into())], InfobarData::Translate(missing));
}

/// The button of an information bar.
pub fn bar_action(win_id: u32, action: &str, packs: &[&'static Pack]) {
    match action {
        "cancel" => CANCEL.store(true, Ordering::Relaxed),
        "download" => {
            if let Some(b) = shell::page_browser(win_id) {
                download(&b, packs.to_vec());
            }
        }
        _ => {}
    }
}

/// Address-bar button: (what a click does, the page's language when it may be translated always).
pub fn menu(b: &Browser) -> (String, Option<(&'static str, String)>) {
    let s = settings::get();
    let from = normal(&shell::page_lang(b));
    let first = if shell::translate_state(b) >= 2 { "Show original".into() } else { format!("Translate to {}", name(target(&s))) };
    (first, (shell::kind_of_browser(b) == Kind::Normal).then(|| (from, format!("Always translate {}", name(from)))))
}

pub fn toggle_always(b: &Browser, lang: &'static str) {
    let on = settings::update(|s| match s.translate_always.iter().position(|l| l == lang) {
        Some(i) => drop(s.translate_always.remove(i)),
        None => s.translate_always.push(lang.into()),
    });
    if on.translate_always.iter().any(|l| l == lang) && shell::translate_state(b) < 2 {
        start(b, true);
    }
}

/// Browser process: a page says something. It may be lying, so it can only ever get its own text translated.
pub fn on_page(b: &Browser, m: &ProcessMessage) {
    let text = m.argument_list().map(|a| us(&a.string(0))).unwrap_or_default();
    let Ok(v) = serde_json::from_str::<J>(&text) else { return };
    if v["op"] == "lang" {
        let lang = v["lang"].as_str().map_or("", normal);
        shell::set_page_lang(b, lang);
        if !lang.is_empty() && settings::get().translate_always.iter().any(|l| l == lang) && JOBS.with_borrow(|j| !j.contains_key(&b.identifier())) {
            start(b, false);
        }
        return;
    }
    let id = b.identifier();
    let Some((run, packs)) = JOBS.with_borrow(|j| j.get(&id).filter(|j| v["run"] == j.run).map(|j| (j.run, j.packs.clone()))) else { return };
    if v["op"] == "idle" {
        return shell::set_translate_state(b, 2);
    }
    let Some(texts) = v["texts"].as_array().filter(|t| v["op"] == "text" && !t.is_empty() && t.iter().all(|x| x.as_str().is_some_and(|s| !s.is_empty()))) else { return };
    if text.len() > MAX_BATCH {
        return;
    }
    shell::set_translate_state(b, 3);
    let key = next();
    let packs: Vec<J> = packs.iter().map(|p| json!({ "pair": p.pair, "files": p.files.iter().map(|f| [f.kind, f.name]).collect::<Vec<_>>() })).collect();
    ask_engine(key, (id, run, texts.len()), json!({ "key": key, "packs": packs, "texts": texts }).to_string());
}

// ---------------------------------------------------------------- Browser process: the engine

fn ask_engine(key: u64, from: (i32, u64, usize), text: String) {
    if ENGINE.with_borrow(|e| e.is_none()) {
        let Some(browser) = crate::ext::hidden_browser("xenon://translate/") else { return };
        ENGINE.with_borrow_mut(|e| *e = Some(Engine { browser, ready: false, queue: vec![], waiting: HashMap::new(), last: Instant::now() }));
    }
    let to = ENGINE.with_borrow_mut(|e| {
        let e = e.as_mut()?;
        if e.waiting.is_empty() {
            e.last = Instant::now();
        }
        e.waiting.insert(key, from);
        if e.ready {
            return Some((e.browser.clone(), text));
        }
        e.queue.push(text);
        None
    });
    if let Some((b, text)) = to {
        send(&b, &text);
    }
    // A translator that crashed or ran out of memory never answers.
    on_ui_delayed(61_000, move || {
        if ENGINE.with_borrow(|e| e.as_ref().is_some_and(|e| e.waiting.contains_key(&key) && e.last.elapsed() > Duration::from_secs(60))) {
            fail("The translator stopped working. Translate again to restart it.");
        }
    });
}

/// Unload the engine and its language packs.
pub fn close_engine() {
    if let Some(h) = ENGINE.with_borrow_mut(|e| e.take()).and_then(|e| e.browser.host()) {
        h.close_browser(1);
    }
}

fn fail(why: &str) {
    let pages: Vec<i32> = ENGINE.with_borrow(|e| e.iter().flat_map(|e| e.waiting.values().map(|w| w.0)).collect());
    close_engine();
    for b in pages.into_iter().filter_map(browser) {
        if stop(&b) {
            say(&b, why.to_string());
        }
    }
}

/// Browser process: a message from a hidden page.
pub fn on_engine(b: &Browser, m: &ProcessMessage) {
    if us(&m.name()) != MSG || ENGINE.with_borrow(|e| e.as_ref().is_none_or(|e| e.browser.identifier() != b.identifier())) {
        return;
    }
    let text = m.argument_list().map(|a| us(&a.string(0))).unwrap_or_default();
    let Ok(v) = serde_json::from_str::<J>(&text) else { return };
    if v["op"] == "ready" {
        let queue = ENGINE.with_borrow_mut(|e| e.as_mut().map(|e| (e.ready, e.last) = (true, Instant::now())).and_then(|()| e.as_mut().map(|e| std::mem::take(&mut e.queue)))).unwrap_or_default();
        return queue.iter().for_each(|t| send(b, t));
    }
    if let Some(e) = v["error"].as_str() {
        return fail(e);
    }
    let from = ENGINE.with_borrow_mut(|e| {
        let e = e.as_mut()?;
        e.last = Instant::now();
        e.waiting.remove(&v["key"].as_u64()?)
    });
    let Some((id, run, n)) = from else { return };
    if v["texts"].as_array().is_some_and(|t| t.len() == n) && JOBS.with_borrow(|j| j.get(&id).is_some_and(|j| j.run == run)) {
        if let Some(b) = browser(id) {
            send(&b, &json!({ "op": "done", "run": run, "texts": v["texts"] }).to_string());
        }
    }
    // Text that appears later starts it again, in about half a second.
    on_ui_delayed(30_000, || {
        if ENGINE.with_borrow(|e| e.as_ref().is_some_and(|e| e.waiting.is_empty() && e.last.elapsed() >= Duration::from_secs(29))) {
            close_engine();
        }
    });
}

/// Off the IO thread: a language pack's file for the engine, checked again each time it is loaded.
pub fn read(path: &str) -> Result<Vec<u8>, String> {
    use sha2::{Digest, Sha256};
    let (p, f) = path.split_once('/').and_then(|(pair, file)| pack(pair).and_then(|p| Some((p, p.files.iter().find(|f| f.name == file)?)))).ok_or("No such language pack.")?;
    let data = std::fs::read(dir().join(p.pair).join(f.name)).unwrap_or_default();
    if Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect::<String>() != f.sha {
        remove(p.pair);
        return Err(format!("The language pack {} was damaged, so Xenon deleted it. Translate again to download it.", p.title()));
    }
    Ok(data)
}

// ---------------------------------------------------------------- Language packs

/// For the settings page.
pub fn settings_json() -> J {
    let mut langs: Vec<_> = NAMES.iter().chain(&MORE_NAMES).filter(|(c, _)| *c == "en" || pack(&format!("en-{c}")).is_some()).collect();
    langs.sort_by_key(|l| l.1);
    let installed: Vec<J> = packs().iter().filter(|p| p.installed()).map(|p| json!({ "pair": p.pair, "title": p.title(), "mb": megabytes(p.size()) })).collect();
    let always: Vec<J> = settings::get().translate_always.iter().map(|l| json!([l, name(l)])).collect();
    json!({ "langs": langs, "system": name(system()), "packs": installed, "always": always })
}

pub fn remove(pair: &str) {
    if let Some(p) = pack(pair) {
        let _ = std::fs::remove_dir_all(dir().join(p.pair));
    }
}

fn download(b: &Browser, packs: Vec<&'static Pack>) {
    let Some((win_id, tab)) = shell::tab_of(b) else { return };
    if DOWNLOADING.swap(true, Ordering::Relaxed) {
        return shell::set_toast(win_id, json!({ "text": "Another language pack is still downloading", "ok": false }));
    }
    CANCEL.store(false, Ordering::Relaxed);
    let names = packs.iter().map(|p| p.title()).collect::<Vec<_>>().join(" and ");
    let bar = shell::add_infobar(win_id, tab, format!("Downloading {names}…"), vec![("cancel", "Cancel".into())], InfobarData::Translate(vec![]));
    let (id, page, total) = (b.identifier(), url(b), packs.iter().map(|p| p.size()).sum::<u64>());
    let files: Vec<_> = packs.iter().flat_map(|p| p.files.iter().map(move |f| (*p, f))).collect();
    let (names, percent) = (names.clone(), std::sync::atomic::AtomicU64::new(0));
    let progress = std::sync::Arc::new(move |got: u64| {
        let now = got * 100 / total.max(1);
        if percent.swap(now, Ordering::Relaxed) != now {
            let text = format!("Downloading {names}: {now}%");
            on_ui(move || shell::set_infobar_text(win_id, bar, text));
        }
        !CANCEL.load(Ordering::Relaxed)
    });
    let done = move |r: Result<(), String>| {
        DOWNLOADING.store(false, Ordering::Relaxed);
        for p in &packs {
            let _ = std::fs::remove_dir_all(part(p));
        }
        on_ui(move || {
            shell::remove_infobar(win_id, bar);
            // Only the page the user asked about; on another page by now, the pack is simply there.
            let Some(b) = browser(id).filter(|b| url(b) == page) else { return };
            match r {
                Ok(()) => start(&b, true),
                Err(_) if CANCEL.load(Ordering::Relaxed) => {}
                Err(e) => say(&b, format!("The language pack was not installed. {e}")),
            }
        });
    };
    on_file_thread(move || fetch_next(files, 0, progress, Box::new(done)));
}

fn part(p: &Pack) -> PathBuf {
    dir().join(format!("{}.part", p.pair))
}

type Progress = std::sync::Arc<dyn Fn(u64) -> bool + Send + Sync>;

/// One file after the other; a pack is moved into place once all its files are there and checked.
fn fetch_next(mut files: Vec<(&'static Pack, &'static File)>, got: u64, progress: Progress, done: Box<dyn FnOnce(Result<(), String>) + Send>) {
    if files.is_empty() {
        return done(Ok(()));
    }
    let (p, f) = files.remove(0);
    if let Err(e) = std::fs::create_dir_all(part(p)) {
        return done(Err(update::disk_error(&e)));
    }
    let to = part(p).join(f.name);
    let tell = progress.clone();
    update::fetch(&format!("{}{}/{}", source(), p.folder, f.name), &to.clone(), f.size, |url| url.starts_with(&source()), move |n| tell(got + n), move |r| {
        let checked = r.and_then(|()| {
            let sha = std::fs::File::open(&to).and_then(|mut f| update::sha256(&mut f)).map_err(|e| update::disk_error(&e))?;
            if sha != f.sha {
                return Err("The download was damaged, so Xenon deleted it.".into());
            }
            if files.first().is_none_or(|(next, _)| next.pair != p.pair) {
                let _ = std::fs::remove_dir_all(dir().join(p.pair));
                std::fs::rename(part(p), dir().join(p.pair)).map_err(|e| update::disk_error(&e))?;
            }
            Ok(())
        });
        match checked {
            Ok(()) => fetch_next(files, got + f.size, progress, done),
            Err(e) => done(Err(e)),
        }
    });
}

// ---------------------------------------------------------------- Renderer process

thread_local! {
    /// The translating script of a page, or the engine, once it runs: by frame.
    static RUNNING: RefCell<HashMap<String, V8Value>> = RefCell::default();
}

fn frame_id(f: &Frame) -> String {
    us(&f.identifier())
}

/// A web page starts: have it say once which language it is in.
pub fn watch(ctx: &V8Context, f: &Frame) {
    reader::call(ctx, f, MSG, LANG_JS, "");
}

pub fn start_engine(ctx: &V8Context, f: &Frame) {
    if let Some(run) = reader::call(ctx, f, MSG, &format!("(()=>{{{GLUE_JS}\nreturn ({ENGINE_JS})}})()"), "") {
        RUNNING.with_borrow_mut(|r| r.insert(frame_id(f), run));
    }
}

pub fn context_released(f: &Frame) {
    RUNNING.with_borrow_mut(|r| r.remove(&frame_id(f)));
}

/// A message from the browser process for the page's script, which starts with the first one, or for the engine.
pub fn on_browser(f: &Frame, m: &ProcessMessage) {
    let Some(ctx) = f.v8_context() else { return };
    let page = us(&f.url());
    if f.is_main() != 1 || !(reader::is_web(&page) || page == "xenon://translate/") || ctx.enter() != 1 {
        return;
    }
    let text = m.argument_list().map(|a| us(&a.string(0))).unwrap_or_default();
    let run = RUNNING.with_borrow(|r| r.get(&frame_id(f)).cloned()).or_else(|| {
        let run = reader::call(&ctx, f, MSG, PAGE_JS, "").filter(|_| reader::is_web(&page))?;
        RUNNING.with_borrow_mut(|r| r.insert(frame_id(f), run.clone()));
        Some(run)
    });
    if let Some(run) = run {
        run.execute_function(None, Some(&[v8_value_create_string(Some(&crate::app::cs(&text)))]));
    }
    ctx.exit();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes() {
        let pairs = |from: &str, to: &str| route(normal(from), normal(to)).map(|r| r.iter().map(|p| p.pair).collect::<Vec<_>>());
        assert_eq!(pairs("de-AT", "en"), Some(vec!["de-en"]));
        assert_eq!(pairs("en", "el"), Some(vec!["en-el"]));
        assert_eq!(pairs("de", "es"), Some(vec!["de-en", "en-es"]));
        assert_eq!(pairs("sr-Latn", "en"), Some(vec!["hbs-en"]));
        assert_eq!(pairs("zh-Hant-TW", "de"), Some(vec!["zh_hant-en", "en-de"]));
        for (from, to) in [("en-GB", "en-US"), ("hr", "sr"), ("", "en"), ("xx", "en"), ("<b>", "en")] {
            assert_eq!(pairs(from, to), None, "{from} {to}");
        }
    }

    #[test]
    fn every_pack_is_complete_and_named() {
        assert_eq!(packs().len(), PACKS.lines().count());
        for p in packs() {
            let kinds: Vec<_> = p.files.iter().map(|f| f.kind).collect();
            assert!(kinds.contains(&"model") && (kinds.contains(&"vocab") || kinds.contains(&"srcVocab") && kinds.contains(&"trgVocab")), "{}", p.pair);
            assert!(p.files.iter().all(|f| f.sha.len() == 64 && f.size > 0 && !f.name.contains(['/', '\\'])), "{}", p.pair);
            assert!(!p.title().contains("this language"), "{}", p.pair);
        }
        assert!(read("../secret").is_err() && read("de-en/../../xenon.json").is_err());
    }

    #[test]
    fn pages_never_get_html() {
        assert!(!["innerHTML", "insertAdjacentHTML", "outerHTML"].iter().any(|s| PAGE_JS.contains(s)));
    }
}
