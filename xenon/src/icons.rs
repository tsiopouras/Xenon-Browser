//! Xenon's own icon, or one of the supporter pack's (drawn by scripts/make-icons.py), on windows, taskbar and shortcuts.

use crate::settings;

const PLAIN: &[u8] = include_bytes!("../pages/icon-64.png");

macro_rules! icons {
    ($($n:literal)*) => {
        pub const NAMES: &[&str] = &[$($n),*];
        pub fn png(name: &str) -> Option<&'static [u8]> {
            match name {
                $($n => Some(include_bytes!(concat!("../pages/icons/", $n, ".png"))),)*
                _ => None,
            }
        }
    };
}
icons!("night" "paper" "ocean" "sunset" "mint" "rose" "gold" "neon" "pixel" "ring" "ribbon" "planet");

/// The icon in use.
pub fn current() -> &'static [u8] {
    png(&settings::get().app_icon).unwrap_or(PLAIN)
}

/// Windows' own file type for icons, around one picture of 256 x 256.
#[cfg_attr(not(windows), allow(dead_code))]
fn ico(png: &[u8]) -> Vec<u8> {
    let mut b = vec![0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 1, 0, 32, 0];
    b.extend((png.len() as u32).to_le_bytes());
    b.extend(22u32.to_le_bytes());
    b.extend(png);
    b
}

/// The shortcuts on the desktop, in the start menu and on the taskbar, after the choice changed.
#[cfg(windows)]
pub fn apply_to_shortcuts() {
    let name = settings::get().app_icon;
    std::thread::spawn(move || {
        // Named after the icon: Windows remembers what a file looked like.
        let file = png(&name).map(|p| {
            let f = crate::profile_root().join(format!("icon-{name}.ico"));
            let _ = std::fs::write(&f, ico(p));
            f
        });
        crate::winintegration::shortcut_icons(file.as_deref());
    });
}
#[cfg(not(windows))]
pub fn apply_to_shortcuts() {}

#[cfg(test)]
mod tests {
    #[test]
    fn icon_file() {
        for n in super::NAMES {
            let p = super::png(n).unwrap();
            assert_eq!((&p[..4], &p[16..24]), (&b"\x89PNG"[..], &[0, 0, 1, 0, 0, 0, 1, 0][..]), "{n} is 256 x 256");
            let i = super::ico(p);
            assert_eq!((i.len(), &i[22..]), (22 + p.len(), p));
        }
    }
}
