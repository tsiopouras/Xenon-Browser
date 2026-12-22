//! Keyboard shortcuts. Xenon implements every browser shortcut itself (its windows have
//! no Chromium UI), and users can remap or disable any of them in Settings.

use std::collections::BTreeMap;

/// (action id, label)
pub const ACTIONS: &[(&str, &str)] = &[
    ("new_tab", "New tab"),
    ("new_window", "New window"),
    ("new_incognito_window", "New incognito window"),
    ("tor_window", "New Tor window"),
    ("close_tab", "Close tab"),
    ("close_window", "Close window"),
    ("peek_tab", "Open preview as tab"),
    ("peek_split", "Open preview in split view"),
    ("toggle_panel", "Side panel"),
    ("open_in_panel", "Open in side panel"),
    ("restore_tab", "Reopen closed tab"),
    ("next_tab", "Next tab"),
    ("previous_tab", "Previous tab"),
    ("tab_1", "Tab 1"),
    ("tab_2", "Tab 2"),
    ("tab_3", "Tab 3"),
    ("tab_4", "Tab 4"),
    ("tab_5", "Tab 5"),
    ("tab_6", "Tab 6"),
    ("tab_7", "Tab 7"),
    ("tab_8", "Tab 8"),
    ("last_tab", "Last tab"),
    ("duplicate_tab", "Duplicate tab"),
    ("pin_tab", "Pin / unpin tab"),
    ("mute_tab", "Mute / unmute tab"),
    ("popout_video", "Pop out video"),
    ("next_workspace", "Next workspace"),
    ("previous_workspace", "Previous workspace"),
    ("new_workspace", "New workspace"),
    ("reader_mode", "Reader mode"),
    ("restyle", "Restyle this site"),
    ("send_to_phone", "Send to phone"),
    ("focus_mode", "Focus mode"),
    ("listen", "Listen to this page"),
    ("screenshot", "Screenshot"),
    ("save_offline", "Save for offline"),
    ("offline", "Offline pages"),
    ("highlight", "Highlight selected text"),
    ("highlights", "Highlights and notes"),
    ("translate_page", "Translate page / show original"),
    ("focus_address_bar", "Focus address bar"),
    ("command_bar", "Command bar"),
    ("bookmark_page", "Bookmark page"),
    ("toggle_bookmarks_bar", "Show / hide bookmarks bar"),
    ("bookmarks", "Bookmark manager"),
    ("history", "History"),
    ("downloads", "Downloads"),
    ("tab_usage", "Tab usage"),
    ("passwords", "Passwords"),
    ("reload", "Reload"),
    ("reload_hard", "Reload without cache"),
    ("back", "Back"),
    ("forward", "Forward"),
    ("home", "Home page"),
    ("clear_browsing_data", "Clear browsing data"),
    ("fullscreen", "Full screen"),
    ("find", "Find in page"),
    ("print", "Print"),
    ("save_page", "Save page"),
    ("view_source", "View source"),
    ("dev_tools", "Developer tools"),
    ("zoom_in", "Zoom in"),
    ("zoom_out", "Zoom out"),
    ("zoom_reset", "Actual size"),
    ("toggle_shields", "Toggle Shields for this site"),
    ("forget_site", "Forget this site when I close it"),
    ("toggle_dark_pages", "Dark pages on / off"),
    ("toggle_tab_layout", "Tabs on top / on the side"),
    ("xenon_settings", "Settings"),
    ("privacy_dashboard", "Privacy dashboard"),
];

pub const DEFAULTS: &[(&str, &str)] = &[
    ("Ctrl+T", "new_tab"),
    ("Ctrl+N", "new_window"),
    ("Ctrl+Shift+N", "new_incognito_window"),
    ("Alt+Shift+N", "tor_window"),
    ("Ctrl+W", "close_tab"),
    ("Ctrl+F4", "close_tab"),
    ("Ctrl+Shift+W", "close_window"),
    ("Ctrl+Shift+T", "restore_tab"),
    ("Ctrl+Tab", "next_tab"),
    ("Ctrl+PageDown", "next_tab"),
    ("Ctrl+Shift+Tab", "previous_tab"),
    ("Ctrl+PageUp", "previous_tab"),
    ("Ctrl+1", "tab_1"),
    ("Ctrl+2", "tab_2"),
    ("Ctrl+3", "tab_3"),
    ("Ctrl+4", "tab_4"),
    ("Ctrl+5", "tab_5"),
    ("Ctrl+6", "tab_6"),
    ("Ctrl+7", "tab_7"),
    ("Ctrl+8", "tab_8"),
    ("Ctrl+9", "last_tab"),
    ("Alt+Shift+O", "popout_video"),
    ("F9", "reader_mode"),
    ("Alt+Shift+L", "translate_page"),
    ("Alt+Shift+T", "peek_tab"),
    ("Alt+Shift+H", "highlight"),
    ("Ctrl+Shift+S", "screenshot"),
    ("Alt+Shift+B", "toggle_panel"),
    ("Alt+Shift+Right", "next_workspace"),
    ("Alt+Shift+Left", "previous_workspace"),
    ("Alt+Shift+W", "new_workspace"),
    ("Ctrl+L", "focus_address_bar"),
    ("Alt+D", "focus_address_bar"),
    ("F6", "focus_address_bar"),
    // Not Ctrl+K: GitHub, Slack, Notion, Discord, Google Docs and Gmail use it themselves.
    ("Ctrl+Shift+P", "command_bar"),
    ("Ctrl+D", "bookmark_page"),
    ("Ctrl+Shift+B", "toggle_bookmarks_bar"),
    ("Ctrl+Shift+O", "bookmarks"),
    ("Ctrl+H", "history"),
    ("Ctrl+J", "downloads"),
    ("Shift+Esc", "tab_usage"),
    ("Ctrl+R", "reload"),
    ("F5", "reload"),
    ("Ctrl+Shift+R", "reload_hard"),
    ("Ctrl+F5", "reload_hard"),
    ("Alt+Left", "back"),
    ("Alt+Right", "forward"),
    ("Alt+Home", "home"),
    ("Ctrl+Shift+Delete", "clear_browsing_data"),
    ("F11", "fullscreen"),
    ("Ctrl+F", "find"),
    ("F3", "find"),
    ("Ctrl+P", "print"),
    ("Ctrl+S", "save_page"),
    ("Ctrl+U", "view_source"),
    ("F12", "dev_tools"),
    ("Ctrl+Shift+I", "dev_tools"),
    ("Ctrl+=", "zoom_in"),
    ("Ctrl+Shift+=", "zoom_in"),
    ("Ctrl+-", "zoom_out"),
    ("Ctrl+0", "zoom_reset"),
    ("Alt+Shift+S", "toggle_shields"),
    ("Alt+Shift+D", "toggle_dark_pages"),
    ("Alt+Shift+V", "toggle_tab_layout"),
    ("Ctrl+,", "xenon_settings"),
    ("Alt+Shift+P", "privacy_dashboard"),
];

pub fn defaults() -> BTreeMap<String, String> {
    DEFAULTS.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

pub const SHIFT: u32 = 1 << 1;
pub const CTRL: u32 = 1 << 2;
pub const ALT: u32 = 1 << 3;

fn key_name(vk: i32) -> Option<String> {
    Some(match vk {
        0x30..=0x39 | 0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x60..=0x69 => ((b'0' + (vk - 0x60) as u8) as char).to_string(), // numpad digits
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0x09 => "Tab".into(),
        0x1B => "Esc".into(),
        0x2E => "Delete".into(),
        0x20 => "Space".into(),
        0x21 => "PageUp".into(),
        0x22 => "PageDown".into(),
        0x24 => "Home".into(),
        0x25 => "Left".into(),
        0x27 => "Right".into(),
        0xBC => ",".into(),
        0xBE => ".".into(),
        0xBB | 0x6B => "=".into(),
        0xBD | 0x6D => "-".into(),
        _ => return None,
    })
}

/// Canonical accelerator text from CEF modifiers + Windows virtual-key code.
pub fn accelerator(modifiers: u32, vk: i32) -> Option<String> {
    let key = key_name(vk)?;
    let mut s = String::new();
    if modifiers & CTRL != 0 {
        s.push_str("Ctrl+");
    }
    if modifiers & ALT != 0 {
        s.push_str("Alt+");
    }
    if modifiers & SHIFT != 0 {
        s.push_str("Shift+");
    }
    s.push_str(&key);
    Some(s)
}

/// Normalize user-typed accelerators ("shift+ctrl+x" -> "Ctrl+Shift+X").
pub fn normalize(text: &str) -> Option<String> {
    let mut mods = 0;
    let mut key = None;
    let parts: Vec<&str> = if text.ends_with("++") { text.trim_end_matches('+').split('+').chain(["="]).collect() } else { text.split('+').collect() };
    for part in parts.into_iter().map(str::trim).filter(|p| !p.is_empty()) {
        let lower = part.to_ascii_lowercase();
        let vk = match lower.as_str() {
            "ctrl" | "control" => {
                mods |= CTRL;
                continue;
            }
            "alt" => {
                mods |= ALT;
                continue;
            }
            "shift" => {
                mods |= SHIFT;
                continue;
            }
            "tab" => 0x09,
            // Never Esc alone: it closes menus and leaves full screen.
            "esc" | "escape" if mods != 0 => 0x1B,
            "delete" | "del" => 0x2E,
            "space" => 0x20,
            "pageup" => 0x21,
            "pagedown" => 0x22,
            "home" => 0x24,
            "left" => 0x25,
            "right" => 0x27,
            "," => 0xBC,
            "." => 0xBE,
            "=" | "plus" => 0xBB,
            "-" | "minus" => 0xBD,
            k if k.len() == 1 && k.as_bytes()[0].is_ascii_alphanumeric() => k.to_ascii_uppercase().as_bytes()[0] as i32,
            k if k.starts_with('f') && k[1..].parse::<i32>().is_ok_and(|n| (1..=24).contains(&n)) => 0x6F + k[1..].parse::<i32>().unwrap(),
            _ => return None,
        };
        key = Some(vk);
    }
    accelerator(mods, key?)
}

/// Effective map: defaults overlaid with user overrides ("none" disables a key).
pub fn effective(user: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut map = defaults();
    for (k, v) in user {
        if let Some(k) = normalize(k) {
            map.insert(k, v.clone());
        }
    }
    map.retain(|_, v| v != "none");
    map
}

pub fn label(action: &str) -> &str {
    ACTIONS.iter().find(|a| a.0 == action).map(|a| a.1).unwrap_or(action)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accelerators_round_trip() {
        assert_eq!(accelerator(CTRL | SHIFT, 0x4E).as_deref(), Some("Ctrl+Shift+N"));
        assert_eq!(accelerator(CTRL, 0x22).as_deref(), Some("Ctrl+PageDown"));
        assert_eq!(accelerator(ALT, 0x25).as_deref(), Some("Alt+Left"));
        assert_eq!(normalize("shift+ctrl+n").as_deref(), Some("Ctrl+Shift+N"));
        assert_eq!(normalize("F11").as_deref(), Some("F11"));
        assert_eq!(normalize("Ctrl+Plus").as_deref(), Some("Ctrl+="));
        assert_eq!(normalize("Ctrl+Hyper"), None);
        assert_eq!(normalize("Ctrl"), None);
        assert_eq!(accelerator(SHIFT, 0x1B), normalize("shift+escape"));
        assert_eq!(normalize("Esc"), None);
    }

    #[test]
    fn required_defaults_present_and_overridable() {
        let m = effective(&BTreeMap::new());
        for (k, a) in [("Ctrl+Shift+N", "new_incognito_window"), ("Ctrl+N", "new_window"), ("Ctrl+T", "new_tab"), ("Ctrl+W", "close_tab"), ("Ctrl+Shift+T", "restore_tab"), ("Ctrl+L", "focus_address_bar"), ("Ctrl+D", "bookmark_page"), ("Ctrl+H", "history"), ("Ctrl+J", "downloads"), ("Ctrl+R", "reload"), ("Ctrl+Tab", "next_tab"), ("Ctrl+Shift+Tab", "previous_tab"), ("Ctrl+1", "tab_1"), ("Ctrl+8", "tab_8"), ("Ctrl+9", "last_tab"), ("Ctrl+Shift+Delete", "clear_browsing_data"), ("F11", "fullscreen")] {
            assert_eq!(m.get(k).map(String::as_str), Some(a), "{k}");
        }
        let mut user = BTreeMap::new();
        user.insert("ctrl+t".to_string(), "none".to_string());
        user.insert("ctrl+shift+y".to_string(), "history".to_string());
        let m = effective(&user);
        assert!(!m.contains_key("Ctrl+T"));
        assert_eq!(m["Ctrl+Shift+Y"], "history");
        assert!(ACTIONS.iter().all(|(a, _)| !label(a).is_empty()));
    }
}
