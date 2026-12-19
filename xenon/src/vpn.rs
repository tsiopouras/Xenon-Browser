//! VPN integration via the official WireGuard for Windows tunnel service.
//! Xenon never fakes a tunnel: it imports the user's/provider's WireGuard config,
//! asks Windows (UAC) to install it as a WireGuard tunnel service, and reports the
//! state that the Windows service manager returns. The tunnel is system-wide.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn init(dir: PathBuf) {
    let _ = std::fs::create_dir_all(&dir);
    let _ = DIR.set(dir);
}

fn dir() -> &'static Path {
    DIR.get().map(PathBuf::as_path).unwrap_or(Path::new("."))
}

#[derive(Debug, PartialEq, Clone)]
pub struct ConfigInfo {
    pub name: String,
    pub endpoint: String,
    pub full_tunnel: bool,
    pub dns: bool,
}

/// Validate a WireGuard config and summarize it. Rejects anything that is not one.
pub fn parse_config(text: &str) -> Result<(String, bool, bool), String> {
    let mut section = "";
    let (mut has_key, mut has_peer, mut endpoint, mut full, mut dns) = (false, false, String::new(), false, false);
    for line in text.lines().map(|l| l.split('#').next().unwrap_or("").trim()) {
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            section = if line.eq_ignore_ascii_case("[interface]") {
                "i"
            } else if line.eq_ignore_ascii_case("[peer]") {
                has_peer = true;
                "p"
            } else {
                return Err(format!("unknown section {line}"));
            };
            continue;
        }
        let (k, v) = line.split_once('=').ok_or("malformed line")?;
        let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
        match (section, k.as_str()) {
            ("i", "privatekey") => has_key = v.len() == 44,
            ("i", "dns") => dns = true,
            ("p", "endpoint") => endpoint = v.to_string(),
            ("p", "allowedips") => full |= v.split(',').any(|ip| matches!(ip.trim(), "0.0.0.0/0" | "::/0")),
            _ => {}
        }
    }
    if !has_key || !has_peer || endpoint.is_empty() {
        return Err("Not a complete WireGuard configuration (needs PrivateKey, [Peer] and Endpoint)".into());
    }
    Ok((endpoint, full, dns))
}

/// Tunnel names become Windows service names: keep them to safe characters.
pub fn sanitize_name(name: &str) -> String {
    let n: String = name
        .trim_end_matches(".conf")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '=' | '+' | '.'))
        .take(32)
        .collect();
    if n.is_empty() { "xenon".into() } else { n }
}

pub fn import(name: &str, text: &str) -> Result<String, String> {
    parse_config(text)?;
    let name = sanitize_name(name);
    std::fs::write(dir().join(format!("{name}.conf")), text).map_err(|e| e.to_string())?;
    Ok(name)
}

pub fn remove(name: &str) -> Result<(), String> {
    std::fs::remove_file(dir().join(format!("{}.conf", sanitize_name(name)))).map_err(|e| e.to_string())
}

pub fn list() -> Vec<ConfigInfo> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(dir()) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "conf") {
                if let Ok((endpoint, full_tunnel, dns)) = std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| parse_config(&t)) {
                    let name = p.file_stem().unwrap().to_string_lossy().into_owned();
                    out.push(ConfigInfo { name, endpoint, full_tunnel, dns });
                }
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

#[cfg(windows)]
fn wireguard_exe() -> Option<PathBuf> {
    let pf = std::env::var_os("ProgramFiles").map(PathBuf::from).unwrap_or("C:\\Program Files".into());
    let p = pf.join("WireGuard").join("wireguard.exe");
    p.exists().then_some(p)
}

#[cfg(not(windows))]
fn wireguard_exe() -> Option<PathBuf> {
    None
}

pub fn wireguard_installed() -> bool {
    wireguard_exe().is_some()
}

/// Real tunnel state from the Windows service manager: "running", "starting", "stopped"...
pub fn state(name: &str) -> String {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("sc.exe")
            .args(["query", &format!("WireGuardTunnel${}", sanitize_name(name))])
            .creation_flags(0x0800_0000)
            .output();
        if let Ok(o) = out {
            let s = String::from_utf8_lossy(&o.stdout);
            for (needle, st) in [("RUNNING", "running"), ("START_PENDING", "starting"), ("STOP_PENDING", "stopping"), ("STOPPED", "stopped")] {
                if s.contains(needle) {
                    return st.into();
                }
            }
        }
        "disconnected".into()
    }
    #[cfg(not(windows))]
    {
        let _ = name;
        "unsupported".into()
    }
}

/// Connect/disconnect need administrator rights: Windows shows its UAC prompt.
pub fn connect(name: &str) -> Result<(), String> {
    let exe = wireguard_exe().ok_or("WireGuard for Windows is not installed")?;
    let conf = dir().join(format!("{}.conf", sanitize_name(name)));
    if !conf.exists() {
        return Err("Configuration not found".into());
    }
    crate::winintegration::run_elevated(&exe, &format!("/installtunnelservice \"{}\"", conf.display()))
}

pub fn disconnect(name: &str) -> Result<(), String> {
    let exe = wireguard_exe().ok_or("WireGuard for Windows is not installed")?;
    crate::winintegration::run_elevated(&exe, &format!("/uninstalltunnelservice {}", sanitize_name(name)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONF: &str = "[Interface]\nPrivateKey = yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=\nAddress = 10.0.0.2/32\nDNS = 10.0.0.1\n\n[Peer]\nPublicKey = xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=\nAllowedIPs = 0.0.0.0/0, ::/0\nEndpoint = vpn.example.com:51820\n";

    #[test]
    fn parses_valid_and_rejects_junk() {
        assert_eq!(parse_config(CONF), Ok(("vpn.example.com:51820".into(), true, true)));
        assert!(parse_config("hello").is_err());
        assert!(parse_config("[Interface]\nPrivateKey = short\n[Peer]\nEndpoint = a:1\n").is_err());
    }

    #[test]
    fn names_are_service_safe() {
        assert_eq!(sanitize_name("se-sto wg 001.conf"), "se-stowg001");
        assert_eq!(sanitize_name("../../evil"), "....evil");
        assert_eq!(sanitize_name("&&"), "xenon");
    }

    #[test]
    fn import_and_list() {
        init(std::env::temp_dir().join(format!("xenon-vpn-{}", std::process::id())));
        assert_eq!(import("Sweden 1.conf", CONF).unwrap(), "Sweden1");
        assert!(import("bad", "nope").is_err());
        let l = list();
        assert_eq!(l.len(), 1);
        assert!(l[0].full_tunnel && l[0].dns);
        remove("Sweden1").unwrap();
        assert!(list().is_empty());
    }
}
