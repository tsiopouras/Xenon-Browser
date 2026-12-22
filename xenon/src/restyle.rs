//! "Restyle this site": a page colour, link colour, font, text size and hidden parts for one site, saved in the settings
//! by host and in place before the site's first paint. pages/restyle.js shows the panel in the page and sends the choices;
//! they are checked here, and the CSS is only ever built from checked values. Normal windows only: private and Tor
//! windows neither use nor save styles.

use crate::app::{cs, us};
use crate::settings::{self, Settings};
use crate::shell::{self, Kind};
use crate::{inject, reader};
use cef::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value as J, json};
use std::cell::RefCell;
use std::collections::HashMap;

pub const MSG: &str = "xenon_restyle";
const JS: &str = include_str!("../pages/restyle.js");

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub on: bool,
    /// Page and link colours, "#rrggbb" or empty.
    pub tint: String,
    pub links: String,
    /// The page was dark when the tint was chosen: it is lightened, not darkened.
    pub dark: bool,
    pub font: String,
    /// Percent.
    pub size: u32,
    /// Selectors.
    pub hide: Vec<String>,
}

impl Default for Style {
    fn default() -> Self {
        Style { on: true, tint: String::new(), links: String::new(), dark: false, font: String::new(), size: 100, hide: vec![] }
    }
}

const FONTS: [(&str, &str); 5] = [
    ("sans", "'Segoe UI Variable Text','Segoe UI',system-ui,sans-serif"),
    ("serif", "Georgia,'Times New Roman',serif"),
    ("easy", "Verdana,'DejaVu Sans',sans-serif"),
    ("mono", "'Cascadia Mono',Consolas,'DejaVu Sans Mono',monospace"),
    ("comic", "'Comic Sans MS','Comic Neue',cursive"),
];

fn is_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// Nothing that could end the rule it is put in, reach outside it or load something.
fn is_selector(s: &str) -> bool {
    let plain = |c: char| c.is_alphanumeric() || " #.>:()-_\\".contains(c);
    let depth = s.chars().try_fold(0i32, |d, c| match c {
        '(' => Some(d + 1),
        ')' if d == 0 => None,
        ')' => Some(d - 1),
        _ => Some(d),
    });
    !s.is_empty() && s.len() <= 600 && s.chars().all(plain) && depth == Some(0) && !s.ends_with('\\') && !["html", "body", "*", ":root"].contains(&s.trim())
}

impl Style {
    /// What the page's panel sent, or what is on disk; None if anything about it is odd.
    fn checked(self) -> Option<Style> {
        let color = |c: &str| c.is_empty() || is_color(c);
        let ok = color(&self.tint) && color(&self.links) && (self.font.is_empty() || FONTS.iter().any(|f| f.0 == self.font)) && (80..=200).contains(&self.size) && self.hide.len() <= 200 && self.hide.iter().all(|s| is_selector(s));
        ok.then_some(self)
    }

    fn is_plain(&self) -> bool {
        *self == Style { on: self.on, dark: self.dark, ..Style::default() }
    }

    fn css(&self, forced_dark: bool) -> String {
        if !self.on {
            return String::new();
        }
        let mut css = String::new();
        if !self.tint.is_empty() {
            let (color, blend) = if self.dark || forced_dark { (format!("color-mix(in srgb,{} 12%,#000)", self.tint), "screen") } else { (self.tint.clone(), "multiply") };
            css += &format!("html::after{{content:''!important;display:block!important;position:fixed!important;inset:0!important;width:auto!important;height:auto!important;margin:0!important;pointer-events:none!important;z-index:2147483647!important;background:{color}!important;mix-blend-mode:{blend}!important;opacity:1!important;color-scheme:only light!important}}\n");
        }
        if !self.links.is_empty() {
            css += &format!("html{{accent-color:{0}!important}}a:any-link:not([role=button]){{color:{0}!important}}button[type=submit],input[type=submit],[role=button][class*=primary i],button[class*=primary i]{{background:{0}!important;border-color:{0}!important;color:#fff!important}}\n", self.links);
        }
        if let Some((_, f)) = FONTS.iter().find(|f| f.0 == self.font) {
            // Icon fonts draw letters as pictures: leave what looks like one, and code, alone.
            css += &format!("body,body :not(i,svg,svg *,pre,code,kbd,samp,pre *,code *,[aria-hidden=true],[class*=icon i],[class^=fa-],[class*=' fa-'],[class*=symbol i]){{font-family:{f}!important}}\n");
        }
        if self.size != 100 {
            let z = f64::from(self.size) / 100.0;
            css += &format!("body{{zoom:{z}!important}}body :is(img,video,canvas,iframe,embed,object,picture>*){{zoom:{:.4}!important}}\n", 1.0 / z);
        }
        // One rule each: a selector the page's engine rejects takes only itself along.
        for s in &self.hide {
            css += &format!("{s}{{display:none!important}}\n");
        }
        css
    }
}

/// "www.example.com" and "example.com" are one site.
fn site(url: &str) -> Option<String> {
    let host = Some(url).filter(|u| u.starts_with("http"))?.split("://").nth(1)?.split(['/', '?', '#']).next()?.rsplit('@').next()?.to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host).to_string();
    (!host.is_empty()).then_some(host)
}

fn css_for(s: &Settings, host: &str) -> String {
    let forced = s.force_dark_pages && !s.dark_exceptions.iter().any(|e| host == e || host.ends_with(&format!(".{e}")));
    s.restyle.get(host).cloned().and_then(Style::checked).map(|x| x.css(forced)).unwrap_or_default()
}

/// For the pages of a window kind: site -> CSS.
pub fn config(s: &Settings, kind: Kind) -> J {
    if kind != Kind::Normal {
        return J::Null;
    }
    s.restyle.keys().map(|h| (h.clone(), J::from(css_for(s, h)))).filter(|x| x.1 != "").collect::<serde_json::Map<_, _>>().into()
}

fn send(b: &Browser, v: &J) {
    if let (Some(f), Some(mut msg)) = (b.main_frame(), reader::message(MSG, &v.to_string())) {
        f.send_process_message(ProcessId::RENDERER, Some(&mut msg));
    }
}

fn site_of(b: &Browser) -> Option<String> {
    site(&b.main_frame().map(|f| us(&f.url())).unwrap_or_default())
}

/// Menu or shortcut: open the panel in the page, or close it.
pub fn toggle(win_id: u32, b: &Browser) {
    let toast = |t: &str| shell::set_toast(win_id, json!({"text": t, "ok": false}));
    if shell::kind_of_browser(b) != Kind::Normal {
        return toast("Restyling works in normal windows only");
    }
    let Some(host) = site_of(b) else { return toast("Open a website first") };
    reader::close(b);
    let s = settings::get();
    send(b, &json!({
        "op": "open", "host": host, "style": s.restyle.get(&host).cloned().and_then(Style::checked).unwrap_or_default(), "css": css_for(&s, &host),
        "dark": shell::dark_theme(), "accent": if s.accent.is_empty() { "#5b6cff" } else { &s.accent }, "still": s.reduced_motion,
    }));
    shell::set_restyling(b, true);
    shell::focus_page(win_id);
}

/// Escape. Returns whether the panel was open.
pub fn escape(b: &Browser) -> bool {
    let open = shell::is_restyling(b);
    if open {
        send(b, &json!({"op": "escape"}));
    }
    open
}

/// Browser process: the panel was closed, or a choice was made.
pub fn on_page(b: &Browser, m: &ProcessMessage) {
    let text = m.argument_list().map(|a| us(&a.string(0))).unwrap_or_default();
    if text == "closed" {
        return shell::set_restyling(b, false);
    }
    if shell::kind_of_browser(b) != Kind::Normal || !shell::is_restyling(b) {
        return;
    }
    if let (Some(host), Some(style)) = (site_of(b), serde_json::from_str::<Style>(&text).ok().and_then(Style::checked)) {
        save(&host, style);
    }
}

fn save(host: &str, style: Style) {
    settings::update(|s| {
        if style.is_plain() {
            s.restyle.remove(host);
        } else {
            s.restyle.insert(host.into(), style);
        }
    });
    changed(host);
}

/// From Settings.
pub fn set_on(host: &str, on: bool) {
    settings::update(|s| s.restyle.get_mut(host).into_iter().for_each(|x| x.on = on));
    changed(host);
}

pub fn remove(host: &str) {
    settings::update(|s| drop(s.restyle.remove(host)));
    changed(host);
}

/// Open pages of the site follow at once; pages opened later get it from `config`.
fn changed(host: &str) {
    inject::push_all();
    let css = css_for(&settings::get(), host);
    for (b, _) in shell::page_browsers().into_iter().filter(|(b, k)| *k == Kind::Normal && site_of(b).as_deref() == Some(host)) {
        send(&b, &json!({"css": css}));
    }
}

// ---------------------------------------------------------------- Renderer process

thread_local! {
    /// (message name, frame id) -> the script of the page in it.
    static RUNNING: RefCell<HashMap<(&'static str, String), (V8Context, V8Value)>> = RefCell::new(HashMap::new());
}

/// A page starts: its site's style comes before anything is painted.
pub fn start(ctx: &V8Context, f: &Frame, styles: &J, url: &str) {
    if let Some(css) = site(url).and_then(|h| styles[&h].as_str().map(String::from)) {
        tell(ctx, f, &json!({"css": css}).to_string());
    }
}

fn tell(ctx: &V8Context, f: &Frame, text: &str) {
    keep_running(ctx, f, MSG, JS, text);
}

/// Hand `text` to a script that lives as long as the page: `js` is started the first time, and what it returns is called.
pub fn keep_running(ctx: &V8Context, f: &Frame, name: &'static str, js: &str, text: &str) {
    let id = (name, us(&f.identifier()));
    let running = RUNNING.with_borrow(|r| r.get(&id).cloned()).filter(|(c, _)| c.is_same(Some(&mut ctx.clone())) == 1).map(|x| x.1);
    if ctx.enter() != 1 {
        return;
    }
    let run = running.or_else(|| {
        let run = reader::call(ctx, f, name, js, "")?;
        RUNNING.with_borrow_mut(|r| r.insert(id, (ctx.clone(), run.clone())));
        Some(run)
    });
    if let Some(run) = run {
        run.execute_function(None, Some(&[v8_value_create_string(Some(&cs(text)))]));
    }
    ctx.exit();
}

pub fn on_browser(f: &Frame, m: &ProcessMessage) {
    let text = m.argument_list().map(|a| us(&a.string(0))).unwrap_or_default();
    if let Some(ctx) = f.v8_context().filter(|_| f.is_main() == 1 && site(&us(&f.url())).is_some()) {
        tell(&ctx, f, &text);
    }
}

pub fn released(ctx: &mut V8Context) {
    RUNNING.with_borrow_mut(|r| r.retain(|_, (c, _)| c.is_same(Some(&mut *ctx)) == 0));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_checked_values_become_css() {
        let base = Style { tint: "#fff0d2".into(), links: "#0a7cff".into(), font: "serif".into(), size: 120, hide: vec!["#ad-box".into(), "body>div:nth-of-type(2)>aside.side".into(), r"#a\:b".into()], ..Style::default() };
        let css = base.clone().checked().unwrap().css(false);
        assert!(css.contains("#ad-box{display:none!important}") && css.contains("multiply") && css.contains("zoom:1.2!"));
        assert!(base.clone().css(true).contains("screen"));
        assert_eq!(Style { on: false, ..base.clone() }.css(false), "");
        for bad in ["", "html", "body", "*", "a{", "a}", "a;b", "a/*", "a,b", "a[href='x']", "a)", "(a", "x\\", "a\"", "a\n@import"] {
            assert!(Style { hide: vec![bad.into()], ..base.clone() }.checked().is_none(), "{bad}");
        }
        for bad in [Style { tint: "red;}".into(), ..base.clone() }, Style { links: "#12".into(), ..base.clone() }, Style { font: "x".into(), ..base.clone() }, Style { size: 900, ..base.clone() }] {
            assert!(bad.checked().is_none());
        }
        assert!(Style::default().is_plain() && !base.is_plain());
    }

    #[test]
    fn sites() {
        assert_eq!(site("https://www.Example.com/a?b").as_deref(), Some("example.com"));
        assert_eq!(site("http://a.example.com:8080/").as_deref(), Some("a.example.com:8080"));
        assert!(site("xenon://settings/").is_none() && site("file:///x").is_none());
    }
}
