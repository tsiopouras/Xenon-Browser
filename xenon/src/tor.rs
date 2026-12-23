//! Tor integration. Xenon runs Arti (the Tor Project's Rust Tor implementation)
//! as a separate on-demand process (`tor/arti.exe`) exposing a local SOCKS5 port.
//! Tor windows use their own off-the-record request context whose proxy is fixed
//! to that port: if Tor is down, requests fail; they never fall back to direct.

use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Off,
    Starting(String),
    Ready,
    Failed(String),
}

struct Tor {
    child: Option<Child>,
    port: u16,
    status: Status,
}

static TOR: Mutex<Tor> = Mutex::new(Tor { child: None, port: 0, status: Status::Off });
static PATHS: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();

/// `exe` = path of arti executable, `data` = per-profile Tor state/cache dir.
pub fn init(exe: PathBuf, data: PathBuf) {
    let _ = PATHS.set((exe, data));
}

pub fn available() -> bool {
    PATHS.get().is_some_and(|(exe, _)| exe.exists())
}

pub fn status() -> Status {
    let mut t = TOR.lock().unwrap();
    // Detect a crashed helper so the UI never claims Tor is up when it isn't.
    if let Some(c) = t.child.as_mut() {
        if let Ok(Some(code)) = c.try_wait() {
            t.child = None;
            t.status = Status::Failed(format!("Tor process exited ({code})"));
        }
    }
    t.status.clone()
}

pub fn port() -> u16 {
    TOR.lock().unwrap().port
}

fn free_port() -> std::io::Result<u16> {
    Ok(TcpListener::bind("127.0.0.1:0")?.local_addr()?.port())
}

/// Start Arti if needed and return the SOCKS port. The port is reserved even while
/// bootstrapping so the Tor context can be configured immediately.
/// Start the helper so that it ends when Xenon ends, also after a crash.
#[cfg(windows)]
fn spawn(mut cmd: Command) -> std::io::Result<Child> {
    let child = cmd.spawn()?;
    crate::winintegration::end_with_xenon(&child);
    Ok(child)
}

#[cfg(unix)]
fn spawn(mut cmd: Command) -> std::io::Result<Child> {
    use std::os::unix::process::CommandExt;
    // SAFETY: prctl is async-signal-safe and only sets a flag of the new process.
    unsafe {
        cmd.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
            Ok(())
        });
    }
    // The flag watches the thread that started the helper, so that thread stays for as long as Xenon runs.
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(cmd.spawn());
        loop {
            std::thread::park();
        }
    });
    rx.recv().unwrap_or_else(|e| Err(std::io::Error::other(e)))
}

pub fn start() -> Result<u16, String> {
    let (exe, data) = PATHS.get().ok_or("Tor not initialised")?;
    let mut t = TOR.lock().unwrap();
    if t.child.is_some() {
        return Ok(t.port);
    }
    if !exe.exists() {
        return Err(format!("Tor component missing: {}", exe.display()));
    }
    let port = if t.port != 0 { t.port } else { free_port().map_err(|e| e.to_string())? };
    std::fs::create_dir_all(data).map_err(|e| e.to_string())?;
    let toml_path = |p: PathBuf| p.to_string_lossy().replace('\\', "/");
    let config = format!(
        "[proxy]\nsocks_listen = {port}\ndns_listen = 0\n\n[address_filter]\nallow_onion_addrs = true\n\n[storage]\ncache_dir = \"{}\"\nstate_dir = \"{}\"\n\n[logging]\nconsole = \"info\"\n",
        toml_path(data.join("cache")),
        toml_path(data.join("state")),
    );
    // Containers, where everything runs as root.
    // SAFETY: geteuid has no arguments and cannot fail.
    #[cfg(unix)]
    let config = if unsafe { libc::geteuid() } == 0 { config + "\n[application]\nallow_running_as_root = true\n" } else { config };
    // An app's folder belongs to it alone, but not in the way Arti expects from its parents.
    #[cfg(target_os = "android")]
    let config = config + "\n[storage.permissions]\ndangerously_trust_everyone = true\n";
    let cfg = data.join("arti.toml");
    std::fs::write(&cfg, config).map_err(|e| e.to_string())?;
    let mut cmd = Command::new(exe);
    #[cfg(target_os = "android")]
    cmd.env("HOME", data);
    cmd.arg("proxy").arg("-c").arg(&cfg).stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console flash
    }
    let mut child = spawn(cmd).map_err(|e| format!("Could not start Tor: {e}"))?;
    for pipe in [child.stdout.take().map(|p| Box::new(p) as Box<dyn std::io::Read + Send>), child.stderr.take().map(|p| Box::new(p) as _)]
        .into_iter()
        .flatten()
    {
        std::thread::spawn(move || {
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                on_log_line(&line);
            }
        });
    }
    t.child = Some(child);
    t.port = port;
    t.status = Status::Starting("Connecting to the Tor network…".into());
    Ok(port)
}

fn on_log_line(line: &str) {
    let mut t = TOR.lock().unwrap();
    if let Some(s) = parse_progress(line) {
        if t.status != Status::Ready {
            t.status = s;
        }
    }
}

/// Map Arti log lines to status updates.
pub fn parse_progress(line: &str) -> Option<Status> {
    if line.contains("Sufficiently bootstrapped") {
        return Some(Status::Ready);
    }
    if line.contains("ERROR") || line.contains("Address already in use") {
        let msg = line.split("ERROR").last().unwrap_or(line).trim().trim_start_matches(':').trim();
        return Some(Status::Failed(msg.chars().take(200).collect()));
    }
    if line.contains("bootstrap") || line.contains("directory") || line.contains("Bootstrap") {
        // Arti's own words ("Looking for a consensus. attempt=1") are for its developers.
        let pct = line.split_whitespace().find(|w| w.trim_end_matches([':', ';', ',']).ends_with('%')).map(|w| format!(" {}", w.trim_end_matches([':', ';', ','])));
        return Some(Status::Starting(format!("Connecting to the Tor network…{}", pct.unwrap_or_default())));
    }
    None
}

pub fn stop() {
    let mut t = TOR.lock().unwrap();
    if let Some(mut c) = t.child.take() {
        let _ = c.kill();
        let _ = c.wait();
    }
    t.status = Status::Off;
}

/// New identity: restart Arti so no existing circuit is reused.
pub fn restart() -> Result<u16, String> {
    stop();
    start()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_lines() {
        assert_eq!(
            parse_progress("2026-12-19T10:00:00Z  INFO arti_client::status: Sufficiently bootstrapped; system SOCKS now functional."),
            Some(Status::Ready)
        );
        assert!(matches!(parse_progress("x ERROR arti: Could not bind"), Some(Status::Failed(_))));
        assert!(matches!(parse_progress("INFO tor_dirmgr: Marked consensus usable."), None | Some(Status::Starting(_))));
    }

    #[test]
    fn missing_exe_reports_error_not_success() {
        init(PathBuf::from("/nonexistent/arti"), std::env::temp_dir().join("xenon-tor-test"));
        assert!(!available());
        assert!(start().is_err());
        assert_eq!(status(), Status::Off);
    }
}
