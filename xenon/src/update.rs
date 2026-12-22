//! Updates. Opt-in: once a day (or on "Check now") Xenon asks the download site for the newest version, downloads its
//! installer into a private folder of the profile, compares it with the site's SHA256SUMS.txt and offers
//! "Restart to update". Nothing is installed without that click, and nothing unverified is ever run.
//! Portable copies (not the folder the installer registered) get a download link instead.

use crate::app::{on_file_thread, on_ui, on_ui_delayed, us};
use crate::{settings, shell};
use cef::*;
use serde_json::{Value as J, json};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Filled by scripts/publish-downloads.sh.
const DOWNLOADS: &str = "https://xenon-download.pages.dev";
const WEBSITE: &str = "https://xenonbrowser.pages.dev/#download";
const INSTALLER: &str = "Xenon-Setup.exe";
const SUMS: &str = "SHA256SUMS.txt";
/// The 1.4.0 installer is 150 MB; anything above this is not a Xenon installer.
const MAX_INSTALLER: u64 = 600 << 20;
const MAX_TEXT: u64 = 2 << 20;

#[derive(Clone, PartialEq, Debug)]
enum Status {
    Idle,
    Checking,
    UpToDate,
    /// A newer release exists, but this copy was not installed by the installer.
    Available { version: String, page: String },
    Downloading { version: String, percent: u64 },
    Ready { version: String, sha: String },
    Failed(String),
}

static STATUS: Mutex<Status> = Mutex::new(Status::Idle);
/// When the user clicked "Restart to update".
static RESTART: Mutex<Option<Instant>> = Mutex::new(None);

fn set(s: Status) {
    *STATUS.lock().unwrap() = s;
}

fn status() -> Status {
    STATUS.lock().unwrap().clone()
}

pub fn status_json() -> J {
    match status() {
        Status::Idle => json!({ "state": "idle" }),
        Status::Checking => json!({ "state": "checking" }),
        Status::UpToDate => json!({ "state": "current" }),
        Status::Available { version, .. } => json!({ "state": "available", "version": version }),
        Status::Downloading { version, percent } => json!({ "state": "downloading", "version": version, "percent": percent }),
        Status::Ready { version, .. } => json!({ "state": "ready", "version": version }),
        Status::Failed(message) => json!({ "state": "failed", "message": message }),
    }
}

/// Debug builds only: XENON_UPDATE_TEST=http://127.0.0.1:8100 replaces the download site with a local mock.
fn test_base() -> Option<String> {
    if cfg!(debug_assertions) { std::env::var("XENON_UPDATE_TEST").ok() } else { None }
}

fn base() -> String {
    test_base().unwrap_or(DOWNLOADS.into())
}

/// The installer can only update the copy it installed; it records that folder in the registry.
fn installed() -> bool {
    test_base().is_some() && std::env::var_os("XENON_UPDATE_PORTABLE").is_none() || crate::winintegration::is_installed_copy()
}

fn dir() -> PathBuf {
    crate::profile_root().join("updates")
}

fn cleanup() {
    let _ = std::fs::remove_dir_all(dir());
}

/// "v1.10.0" is newer than "1.9.2"; anything but digits and dots is not newer.
fn newer_version(tag: &str, current: &str) -> bool {
    let parse = |s: &str| {
        s.strip_prefix('v').unwrap_or(s).split('.').map(|p| p.bytes().all(|b| b.is_ascii_digit()).then(|| p.parse::<u64>().ok()).flatten()).collect::<Option<Vec<u64>>>()
    };
    match (parse(tag), parse(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// The hash of `name` in the output of `sha256sum`.
fn sum_for(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let (hash, file) = l.trim().split_once(char::is_whitespace)?;
        let ok = file.trim_start().trim_start_matches('*') == name && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit());
        ok.then(|| hash.to_ascii_lowercase())
    })
}

fn trusted(url: &str) -> bool {
    url.strip_prefix(DOWNLOADS).is_some_and(|rest| rest.starts_with('/')) || test_base().is_some_and(|b| url.starts_with(&b))
}

pub fn sha256(f: &mut File) -> std::io::Result<String> {
    let mut h = Sha256::new();
    std::io::copy(f, &mut h)?;
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn matches(path: &Path, sha: &str) -> bool {
    File::open(path).and_then(|mut f| sha256(&mut f)).is_ok_and(|s| s == sha)
}

// ---------------------------------------------------------------- Checking and downloading

/// A new user is asked on the welcome screens, so nothing happens before those are done.
pub fn wanted(s: &settings::Settings) -> bool {
    s.check_updates && s.first_run_done
}

/// At startup, daily from then on, and when it becomes wanted. Does nothing while it is not.
pub fn auto() {
    static TIMER: AtomicBool = AtomicBool::new(false);
    if !wanted(&settings::get()) {
        if status() == Status::Idle {
            cleanup();
        }
        return;
    }
    check();
    if !TIMER.swap(true, Ordering::Relaxed) {
        on_ui_delayed(24 * 3600 * 1000, || {
            TIMER.store(false, Ordering::Relaxed);
            auto();
        });
    }
}

pub fn check() {
    {
        let mut s = STATUS.lock().unwrap();
        match *s {
            Status::Checking | Status::Downloading { .. } => return,
            Status::Ready { .. } => return on_ui(show_bar),
            _ => *s = Status::Checking,
        }
    }
    on_file_thread(|| {
        if let Err(e) = std::fs::create_dir_all(dir()) {
            return finish(Err(disk_error(&e)));
        }
        fetch(&format!("{}/files.json", base()), &dir().join("files.json"), MAX_TEXT, trusted, |_| true, |r| finish(r.and_then(|()| got_release())));
    });
}

fn finish(r: Result<(), String>) {
    if let Err(e) = r {
        cleanup();
        set(Status::Failed(e));
    }
}

fn got_release() -> Result<(), String> {
    let v: J = std::fs::read(dir().join("files.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let version = v[INSTALLER]["dir"].as_str().ok_or("The download site sent an answer Xenon does not understand.")?.to_string();
    if !newer_version(&version, env!("CARGO_PKG_VERSION")) {
        cleanup();
        set(Status::UpToDate);
        return Ok(());
    }
    if !installed() {
        cleanup();
        set(Status::Available { version, page: WEBSITE.into() });
        on_ui(show_bar);
        return Ok(());
    }
    let size = v[INSTALLER]["size"].as_u64().ok_or(format!("Xenon {version} has no installer yet."))?;
    if size > MAX_INSTALLER {
        return Err("The installer is larger than it should be, so Xenon did not download it.".into());
    }
    fetch(&format!("{}/{SUMS}", base()), &dir().join(SUMS), MAX_TEXT, trusted, |_| true, move |r| {
        finish(r.map_err(|e| format!("Could not get the checksum of the update. {e}")).and_then(|()| got_sums(version, size)))
    });
    Ok(())
}

fn got_sums(version: String, size: u64) -> Result<(), String> {
    let sums = std::fs::read_to_string(dir().join(SUMS)).unwrap_or_default();
    let sha = sum_for(&sums, INSTALLER).ok_or("The release has no checksum for its installer, so Xenon did not use it.")?;
    let exe = dir().join(INSTALLER);
    if matches(&exe, &sha) {
        ready(version, sha); // downloaded before a restart
        return Ok(());
    }
    let _ = std::fs::remove_file(&exe);
    set(Status::Downloading { version: version.clone(), percent: 0 });
    let v = version.clone();
    let progress = move |got| {
        set(Status::Downloading { version: v.clone(), percent: got * 100 / size.max(1) });
        true
    };
    fetch(&format!("{}/{INSTALLER}", base()), &dir().join("Xenon-Setup.part"), size, trusted, progress, move |r| {
        finish(r.and_then(|()| {
            let part = dir().join("Xenon-Setup.part");
            if !matches(&part, &sha) {
                return Err("The download was damaged, so Xenon deleted it.".into());
            }
            std::fs::rename(&part, &exe).map_err(|e| disk_error(&e))?;
            ready(version, sha);
            Ok(())
        }))
    });
    Ok(())
}

fn ready(version: String, sha: String) {
    set(Status::Ready { version, sha });
    on_ui(show_bar);
}

pub fn disk_error(e: &std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::StorageFull { "There is not enough free disk space.".into() } else { format!("Could not write to the disk: {e}") }
}

type Done = Box<dyn FnOnce(Result<(), String>) + Send>;
type Progress = Box<dyn Fn(u64) -> bool + Send>;

struct Download {
    file: File,
    size: u64,
    /// The largest size accepted; for the installer, its exact size.
    max: u64,
    error: Option<String>,
    /// Told the bytes received so far; false cancels the download.
    progress: Progress,
    trusted: fn(&str) -> bool,
    done: Option<Done>,
}

/// Stream `url` into the file `to`, without cookies or cache. `trusted` judges the address that answered in the end.
/// Call on the file thread; `done` runs there.
pub fn fetch(url: &str, to: &Path, max: u64, trusted: fn(&str) -> bool, progress: impl Fn(u64) -> bool + Send + 'static, done: impl FnOnce(Result<(), String>) + Send + 'static) {
    let file = match File::create(to) {
        Ok(f) => f,
        Err(e) => return done(Err(disk_error(&e))),
    };
    let Some(mut req) = request_create() else { return done(Err("Could not start the download.".into())) };
    req.set_url(Some(&CefString::from(url)));
    req.set_method(Some(&CefString::from("GET")));
    req.set_flags(sys::cef_urlrequest_flags_t::UR_FLAG_DISABLE_CACHE.0 as _);
    let mut client = Fetch::new(Arc::new(Mutex::new(Download { file, size: 0, max, error: None, progress: Box::new(progress), trusted, done: Some(Box::new(done)) })));
    let _ = urlrequest_create(Some(&mut req), Some(&mut client), None);
}

wrap_urlrequest_client! {
    struct Fetch {
        dl: Arc<Mutex<Download>>,
    }

    impl UrlrequestClient {
        fn on_download_data(&self, request: Option<&mut Urlrequest>, data: *const u8, data_length: usize) {
            // SAFETY: CEF passes a valid buffer of data_length bytes.
            let chunk = unsafe { std::slice::from_raw_parts(data, data_length) };
            let mut d = self.dl.lock().unwrap();
            if d.error.is_some() {
                return;
            }
            d.size += data_length as u64;
            if d.size > d.max {
                d.error = Some("The download was larger than announced, so Xenon stopped it.".into());
            } else if let Err(e) = d.file.write_all(chunk) {
                d.error = Some(disk_error(&e));
            } else if !(d.progress)(d.size) {
                d.error = Some("Cancelled.".into());
            }
            let stop = d.error.is_some();
            drop(d); // cancel() may complete the request right here
            if let (true, Some(r)) = (stop, request) {
                r.cancel();
            }
        }

        fn on_request_complete(&self, request: Option<&mut Urlrequest>) {
            let (code, url) = request
                .filter(|r| r.request_status() == UrlrequestStatus::SUCCESS)
                .and_then(|r| r.response())
                .map(|r| (r.status(), us(&r.url())))
                .unwrap_or_default();
            let mut d = self.dl.lock().unwrap();
            let Some(done) = d.done.take() else { return };
            let result = match d.error.take() {
                Some(e) => Err(e),
                None if code == 0 => Err("Could not reach the download site, or the connection broke off.".into()),
                None if code != 200 => Err(format!("The download site answered with error {code}.")),
                None if !(d.trusted)(&url) => Err("The download came from an unexpected address, so Xenon did not use it.".into()),
                None => d.file.sync_all().map_err(|e| disk_error(&e)),
            };
            drop(d);
            done(result);
        }
    }
}

// ---------------------------------------------------------------- Offering and installing

/// One bar in the newest normal window; never in private or Tor windows.
fn show_bar() {
    let (text, label) = match status() {
        Status::Available { version, .. } => (format!("Xenon {version} is available."), "Download"),
        Status::Ready { version, .. } => (format!("Xenon {version} is ready."), "Restart to update"),
        _ => return,
    };
    shell::update_bar(None, text, Some(label), false);
}

/// The bar's or the settings page's button. `sure`: the user was already told what closes for good.
pub fn act(win_id: u32, sure: bool) {
    match status() {
        Status::Available { page, .. } => {
            shell::new_tab(win_id, &page, true);
        }
        Status::Ready { .. } if !sure && shell::restart_loses_something() => {
            shell::update_bar(Some(win_id), "Private windows and running downloads will close for good.".into(), Some("Restart anyway"), true);
        }
        Status::Ready { .. } => {
            *RESTART.lock().unwrap() = Some(Instant::now());
            shell::run_action(win_id, "exit");
        }
        _ => {}
    }
}

/// Very last thing before the process ends: start the installer if the user asked for it.
/// It waits for this process, replaces the program files and starts Xenon again.
pub fn launch_if_asked() {
    // A page can refuse to close ("Leave site?"); a much later exit is then an ordinary one.
    let asked = RESTART.lock().unwrap().take().is_some_and(|t| t.elapsed() < Duration::from_secs(120));
    let (true, Status::Ready { sha, .. }) = (asked, status()) else { return };
    let profile = crate::profile_name();
    if run_verified(&dir().join(INSTALLER), &sha, &profile).is_err() {
        cleanup();
        if let Ok(me) = std::env::current_exe() {
            let _ = Command::new(me).args([&format!("--xenon-profile={profile}"), "--restore-session", "--update-failed"]).spawn();
        }
    }
}

fn run_verified(exe: &Path, sha: &str, profile: &str) -> std::io::Result<()> {
    let mut open = std::fs::OpenOptions::new();
    open.read(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut open, 1); // FILE_SHARE_READ: nobody can swap the file between check and start
    let mut held = open.open(exe)?;
    if sha256(&mut held)? != sha {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    #[cfg(windows)]
    let mut cmd = Command::new(exe);
    #[cfg(not(windows))] // development harness: the mock's "installer" is a shell script
    let mut cmd = {
        let mut c = Command::new("sh");
        c.arg(exe);
        c
    };
    cmd.args(["/S", "/UPDATE"]).env("XENON_UPDATE_PROFILE", profile).spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_newer_plain_versions() {
        assert!(newer_version("v1.10.0", "1.9.2"));
        assert!(newer_version("1.4.1", "1.4.0"));
        for t in ["v1.2.0", "v1.1.9", "nightly", "v9.0.0-beta", "v9.0/../../evil", "+9.0", "", "v"] {
            assert!(!newer_version(t, "1.2.0"), "{t}");
        }
    }

    #[test]
    fn checksum_lines() {
        let h = "A".repeat(64);
        let sums = format!("{}  Xenon-Windows.zip\r\n{h} *Xenon-Setup.exe\r\n", "b".repeat(64));
        assert_eq!(sum_for(&sums, INSTALLER), Some("a".repeat(64)));
        assert_eq!(sum_for(&format!("{h}  other/Xenon-Setup.exe"), INSTALLER), None);
        assert_eq!(sum_for("abc  Xenon-Setup.exe", INSTALLER), None);
        assert_eq!(sum_for("", INSTALLER), None);
    }

    #[test]
    fn download_site_only() {
        assert!(trusted("https://xenon-download.pages.dev/Xenon-Setup.exe"));
        for u in ["http://xenon-download.pages.dev/x", "https://xenon-download.pages.dev.evil.test/x", "https://xenon-download.pages.dev@evil.test/x", "https://evil.pages.dev/x", ""] {
            assert!(!trusted(u), "{u}");
        }
    }

    #[test]
    fn never_runs_a_changed_installer() {
        let d = std::env::temp_dir().join(format!("xenon-update-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (exe, ran) = (d.join("setup"), d.join("ran"));
        std::fs::write(&exe, format!("touch '{}'", ran.display())).unwrap();
        assert!(run_verified(&exe, &"0".repeat(64), "Default").is_err());
        assert!(!ran.exists());
        let sha = sha256(&mut File::open(&exe).unwrap()).unwrap();
        assert!(matches(&exe, &sha));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
