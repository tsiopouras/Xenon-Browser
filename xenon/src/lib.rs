//! Xenon — Everything you need in a browser. Nothing you don't.
//!
//! On Windows this crate builds `Xenon.dll`, loaded by CEF's sandbox bootstrap
//! (shipped as `Xenon.exe`) through `RunWinMain`. Every process (browser,
//! renderer, GPU, utility) enters here.

pub mod app;
pub mod cmdbar;
pub mod ext;
pub mod forget;
pub mod https_only;
pub mod gestures;
pub mod inject;
pub mod pages;
pub mod peek;
pub mod reader;
pub mod capture;
pub mod cdp;
pub mod focus;
pub mod listen;
pub mod marks;
pub mod music;
pub mod net;
pub mod otp;
pub mod pair;
pub mod phone;
pub mod supporter;
pub mod icons;
pub mod alias;
pub mod offline;
pub mod restore;
pub mod restyle;
pub mod translate;
pub mod settings;
pub mod shell;
pub mod shields;
pub mod shortcuts;
pub mod accounts;
pub mod store;
pub mod themes;
pub mod tidy;
pub mod sync;
pub mod vault;
pub mod tor;
pub mod update;
pub mod vpn;
pub mod winintegration;

use cef::*;
use std::path::PathBuf;
use std::sync::OnceLock;

static PROFILE: OnceLock<(PathBuf, String)> = OnceLock::new();

pub fn install_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from)).unwrap_or_default()
}

/// %LOCALAPPDATA%\Xenon on Windows, ~/.config/Xenon on Linux.
pub fn data_root() -> PathBuf {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    base.unwrap_or_else(std::env::temp_dir).join("Xenon")
}

pub fn profile_root() -> PathBuf {
    PROFILE.get().map(|p| p.0.clone()).unwrap_or_else(|| data_root().join("Profiles").join("Default"))
}

pub fn profile_name() -> String {
    PROFILE.get().map(|p| p.1.clone()).unwrap_or_else(|| "Default".into())
}

/// Chromium's profile (bookmarks, history, passwords, cookies...) inside the Xenon profile.
pub fn chromium_profile_dir() -> PathBuf {
    profile_root().join("Chromium").join("Default")
}

pub fn default_downloads() -> PathBuf {
    #[cfg(windows)]
    let home = std::env::var_os("USERPROFILE");
    #[cfg(not(windows))]
    let home = std::env::var_os("HOME");
    home.map(PathBuf::from).unwrap_or_default().join("Downloads")
}

/// The URL/file Xenon was asked to open. `--single-argument` (used by the registered
/// shell command) means everything after it is one URL, so a crafted link can never
/// inject extra switches.
pub fn url_from_args(args: &[String]) -> Option<String> {
    if let Some(i) = args.iter().position(|a| a == "--single-argument") {
        let rest = args[i + 1..].join(" ");
        return (!rest.trim().is_empty()).then(|| normalize_target(rest.trim()));
    }
    args.iter()
        .skip(1)
        .rev()
        .find(|a| !a.starts_with('-') && !a.is_empty())
        .map(|a| normalize_target(a))
}

fn normalize_target(t: &str) -> String {
    let p = std::path::Path::new(t);
    if !t.contains("://") && p.exists() {
        if let Ok(abs) = std::fs::canonicalize(p) {
            let s = abs.to_string_lossy().replace('\\', "/");
            let s = s.trim_start_matches("//?/");
            return format!("file:///{}", s.trim_start_matches('/'));
        }
    }
    t.to_string()
}

#[cfg(windows)]
#[unsafe(no_mangle)]
pub extern "system" fn RunWinMain(
    _instance: *mut std::ffi::c_void,
    _cmdline: *const u16,
    _show: i32,
    sandbox_info: *mut u8,
    _version: *mut std::ffi::c_void,
) -> i32 {
    run(sandbox_info)
}

pub fn run(sandbox_info: *mut u8) -> i32 {
    let argv: Vec<String> = std::env::args().collect();
    let is_child = argv.iter().any(|a| a.starts_with("--type="));

    if !is_child {
        // Installer / shell integration commands.
        if argv.iter().any(|a| a == "--register-browser") {
            return winintegration::register().map(|_| 0).unwrap_or(1);
        }
        if argv.iter().any(|a| a == "--unregister-browser") {
            winintegration::unregister();
            return 0;
        }
    }

    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    let args = args::Args::new();
    let initial_url = if is_child { None } else { url_from_args(&argv) };
    let mut app = app::new_app(initial_url);
    let code = execute_process(Some(args.as_main_args()), Some(&mut app), sandbox_info);
    if code >= 0 {
        return code; // a Chromium child process finished
    }

    // Browser process.
    let name = argv
        .iter()
        .find_map(|a| a.strip_prefix("--xenon-profile="))
        .map(|n| n.chars().filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-').collect::<String>())
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "Default".into());
    let root = data_root().join("Profiles").join(&name);
    let _ = std::fs::create_dir_all(&root);
    // Only this user may look into it, as in other browsers.
    #[cfg(unix)]
    let _ = std::fs::set_permissions(data_root(), std::os::unix::fs::PermissionsExt::from_mode(0o700));
    let _ = PROFILE.set((root.clone(), name));
    settings::init(&root);
    if std::env::var_os("XENON_SKIP_STORE").is_none() { store::init(&root, settings::get().history_days); }
    vault::init(&root);
    sync::init(&root);
    shields::init(&install_dir().join("lists"), &root.join("lists"));
    #[cfg(windows)]
    tor::init(install_dir().join("tor").join("arti.exe"), root.join("tor"));
    #[cfg(not(windows))]
    tor::init(install_dir().join("tor").join("arti"), root.join("tor"));
    vpn::init(root.join("vpn"));
    ext::init(&root);

    let chromium_root = root.join("Chromium");
    accounts::init(chromium_root.clone());
    clear_left_behind(&chromium_root); // a crash skips the one at the end
    let settings = Settings {
        no_sandbox: 0,
        root_cache_path: CefString::from(chromium_root.to_string_lossy().as_ref()),
        cache_path: CefString::from(chromium_root.join("Default").to_string_lossy().as_ref()),
        persist_session_cookies: 1,
        log_severity: LogSeverity::ERROR,
        // Extension backgrounds run in off-screen browsers.
        windowless_rendering_enabled: 1,
        ..Default::default()
    };
    // Still there: the last run did not get to its end.
    let running = root.join("running");
    let _ = restore::CRASHED.set(running.exists());
    if initialize(Some(args.as_main_args()), Some(&settings), Some(&mut app), sandbox_info) != 1 {
        // Usually: Xenon already runs with this profile; the running instance opened our URL.
        return 0;
    }
    let _ = std::fs::write(&running, "");
    run_message_loop();
    let _ = std::fs::remove_file(&running);
    shields::persist_totals();
    settings::flush();
    tor::stop();
    shutdown();
    clear_left_behind(&chromium_root);
    update::launch_if_asked();
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_argument_cannot_inject_switches() {
        let a: Vec<String> = ["xenon", "--single-argument", "https://x.test/?a=1", "--evil"].iter().map(|s| s.to_string()).collect();
        assert_eq!(url_from_args(&a).as_deref(), Some("https://x.test/?a=1 --evil"));
        let b: Vec<String> = ["xenon", "--flag", "https://y.test/"].iter().map(|s| s.to_string()).collect();
        assert_eq!(url_from_args(&b).as_deref(), Some("https://y.test/"));
        let c: Vec<String> = ["xenon", "--xenon-profile=Work"].iter().map(|s| s.to_string()).collect();
        assert_eq!(url_from_args(&c), None);
    }
}

/// What websites left on the disk, as far as the settings say it goes. Chromium holds these open while it runs.
fn clear_left_behind(root: &std::path::Path) {
    let s = settings::get();
    for d in accounts::dirs().into_iter().chain([root.join("Default")]) {
        if s.signs_out() {
            clear_site_data(&d);
        }
        if s.signs_out() || s.clear_cache_on_exit {
            // "Network Persistent State" remembers other addresses of servers (Alt-Svc), which can hold a number for you.
            for c in ["Cache", "Code Cache", "Shared Dictionary"] {
                let _ = std::fs::remove_dir_all(d.join(c));
                // On Linux, Chromium moves the cache of a profile in ~/.config to the same place in ~/.cache.
                #[cfg(not(windows))]
                if let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) {
                    let dir = |var, usual| std::env::var_os(var).map_or_else(|| home.join(usual), std::path::PathBuf::from);
                    let (config, cache) = (dir("XDG_CONFIG_HOME", ".config"), dir("XDG_CACHE_HOME", ".cache"));
                    if let Ok(rest) = d.strip_prefix(config) {
                        let _ = std::fs::remove_dir_all(cache.join(rest).join(c));
                    }
                }
            }
            for f in ["Network Persistent State", "Network/Network Persistent State"] {
                let _ = std::fs::remove_file(d.join(f));
            }
        }
    }
}

fn clear_site_data(dir: &std::path::Path) {
    for d in ["GPUCache", "Local Storage", "Session Storage", "IndexedDB", "Service Worker", "File System", "blob_storage", "WebStorage", "Shared Storage"] {
        let _ = std::fs::remove_dir_all(dir.join(d));
    }
    for f in ["Network/Cookies", "Network/Cookies-journal", "Cookies", "Cookies-journal"] {
        let _ = std::fs::remove_file(dir.join(f));
    }
}
