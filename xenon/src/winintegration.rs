//! Windows shell integration: browser registration (per user, no admin needed),
//! default-browser detection, the Windows "Default apps" page and UAC elevation.
//! Windows 10/11 forbid programs from silently making themselves the default browser,
//! so Xenon registers itself as a candidate and opens the Windows settings page.

#[cfg(windows)]
use std::path::Path;

pub const PROG_ID: &str = "XenonHTML";
pub const APP_KEY: &str = "Software\\Clients\\StartMenuInternet\\Xenon";
const FILE_TYPES: &[&str] = &[".htm", ".html", ".shtml", ".xht", ".xhtml", ".svg", ".webp", ".pdf"];

/// Registry writes as (subkey under HKCU, value name or "" for default, data).
pub fn registration_entries(exe: &str) -> Vec<(String, String, String)> {
    let open = format!("\"{exe}\" --single-argument %1");
    let icon = format!("{exe},0");
    let mut v: Vec<(String, String, String)> = vec![];
    let mut put = |k: &str, n: &str, d: &str| v.push((k.to_string(), n.to_string(), d.to_string()));
    let pc = format!("Software\\Classes\\{PROG_ID}");
    put(&pc, "", "Xenon HTML Document");
    put(&pc, "FriendlyTypeName", "Xenon HTML Document");
    put(&format!("{pc}\\Application"), "ApplicationName", "Xenon");
    put(&format!("{pc}\\Application"), "ApplicationIcon", &icon);
    put(&format!("{pc}\\Application"), "AppUserModelId", "Xenon.Browser");
    put(&format!("{pc}\\DefaultIcon"), "", &icon);
    put(&format!("{pc}\\shell\\open\\command"), "", &open);
    put(APP_KEY, "", "Xenon");
    put(&format!("{APP_KEY}\\DefaultIcon"), "", &icon);
    put(&format!("{APP_KEY}\\shell\\open\\command"), "", &format!("\"{exe}\""));
    let cap = format!("{APP_KEY}\\Capabilities");
    put(&cap, "ApplicationName", "Xenon");
    put(&cap, "ApplicationDescription", "Everything you need in a browser. Nothing you don't.");
    put(&cap, "ApplicationIcon", &icon);
    put(&format!("{cap}\\StartMenu"), "StartMenuInternet", "Xenon");
    for scheme in ["http", "https"] {
        put(&format!("{cap}\\URLAssociations"), scheme, PROG_ID);
    }
    for ext in FILE_TYPES {
        put(&format!("{cap}\\FileAssociations"), ext, PROG_ID);
        put(&format!("Software\\Classes\\{ext}\\OpenWithProgids"), PROG_ID, "");
    }
    put("Software\\RegisteredApplications", "Xenon", &cap);
    v
}

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::System::Registry::*;
    use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, ShellExecuteW};
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    pub fn set(key: &str, name: &str, data: &str) -> bool {
        let d = w(data);
        let n = w(name);
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                w(key).as_ptr(),
                if name.is_empty() { std::ptr::null() } else { n.as_ptr() },
                REG_SZ,
                d.as_ptr().cast(),
                (d.len() * 2) as u32,
            ) == 0
        }
    }

    pub fn get(key: &str, name: &str) -> Option<String> {
        let mut buf = vec![0u16; 512];
        let mut len = (buf.len() * 2) as u32;
        let n = w(name);
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w(key).as_ptr(),
                if name.is_empty() { std::ptr::null() } else { n.as_ptr() },
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut len,
            )
        };
        (r == 0).then(|| String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]))
    }

    pub fn machine_guid() -> Option<String> {
        let mut buf = [0u16; 64];
        let mut len = std::mem::size_of_val(&buf) as u32;
        // SAFETY: both strings end with 0, and `len` is the size of `buf`.
        let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, w("SOFTWARE\\Microsoft\\Cryptography").as_ptr(), w("MachineGuid").as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len) };
        (r == 0).then(|| String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]))
    }

    pub fn get_dword(key: &str, name: &str) -> Option<u32> {
        let mut v = 0u32;
        let mut len = 4u32;
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, w(key).as_ptr(), w(name).as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&mut v as *mut u32).cast(), &mut len) };
        (r == 0).then_some(v)
    }

    pub fn delete_tree(key: &str) {
        unsafe {
            RegDeleteTreeW(HKEY_CURRENT_USER, w(key).as_ptr());
        }
    }

    pub fn delete_value(key: &str, name: &str) {
        unsafe {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, w(key).as_ptr(), w(name).as_ptr());
        }
    }

    pub fn notify() {
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, std::ptr::null(), std::ptr::null()) }
    }

    pub fn shell(verb: &str, file: &str, args: &str) -> Result<(), String> {
        let r = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                w(verb).as_ptr(),
                w(file).as_ptr(),
                if args.is_empty() { std::ptr::null() } else { w(args).as_ptr() },
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if r as isize > 32 { Ok(()) } else { Err(format!("Windows refused the request (code {})", r as isize)) }
    }
}

/// Put text on the clipboard (Win32 clipboard API).
#[cfg(windows)]
pub fn set_clipboard(text: &str) {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;
    let w: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return;
        }
        EmptyClipboard();
        let h = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2);
        if !h.is_null() {
            let p = GlobalLock(h) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
                GlobalUnlock(h);
                SetClipboardData(CF_UNICODETEXT, h as _); // ownership passes to the system
            }
        }
        CloseClipboard();
    }
}

/// Encrypt for the signed-in Windows user (DPAPI): only this account on this PC can undo it.
#[cfg(windows)]
pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
    dpapi(data, true)
}

#[cfg(windows)]
pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
    dpapi(data, false)
}

#[cfg(windows)]
fn dpapi(data: &[u8], protect: bool) -> Option<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    let none = std::ptr::null();
    // SAFETY: `input` outlives the call and is only read; on success Windows hands us `out` to copy and free.
    unsafe {
        let ok = if protect {
            CryptProtectData(&input, none, std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        } else {
            CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        };
        if ok == 0 {
            return None;
        }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        std::ptr::write_bytes(out.pbData, 0, out.cbData as usize);
        LocalFree(out.pbData as _);
        Some(v)
    }
}

#[cfg(windows)]
pub fn register() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy();
    for (k, n, d) in registration_entries(&exe) {
        if !imp::set(&k, &n, &d) {
            return Err(format!("Could not write HKCU\\{k}"));
        }
    }
    imp::notify();
    Ok(())
}

#[cfg(windows)]
pub fn unregister() {
    imp::delete_tree(&format!("Software\\Classes\\{PROG_ID}"));
    imp::delete_tree(APP_KEY);
    imp::delete_value("Software\\RegisteredApplications", "Xenon");
    for ext in FILE_TYPES {
        imp::delete_value(&format!("Software\\Classes\\{ext}\\OpenWithProgids"), PROG_ID);
    }
    imp::notify();
}

#[cfg(windows)]
pub fn is_default() -> bool {
    ["http", "https"].iter().all(|s| {
        imp::get(&format!("Software\\Microsoft\\Windows\\Shell\\Associations\\UrlAssociations\\{s}\\UserChoice"), "ProgId")
            .is_some_and(|p| p == PROG_ID)
    })
}

#[cfg(windows)]
pub fn is_registered() -> bool {
    imp::get("Software\\RegisteredApplications", "Xenon").is_some()
}

/// This copy is the one Xenon-Setup.exe installed (see installer/xenon.nsi), not a portable folder.
#[cfg(windows)]
pub fn is_installed_copy() -> bool {
    let real = |p: std::path::PathBuf| std::fs::canonicalize(p).ok();
    let reg = imp::get("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Xenon", "InstallLocation");
    reg.and_then(|d| real(d.into())).is_some_and(|d| Some(d) == real(crate::install_dir()))
}

/// Opens Windows Settings > Default apps on Xenon's page, where the user confirms.
#[cfg(windows)]
pub fn open_default_apps() -> Result<(), String> {
    let _ = register();
    imp::shell("open", "ms-settings:defaultapps?registeredAppUser=Xenon", "")
}

#[cfg(windows)]
pub fn run_elevated(exe: &Path, args: &str) -> Result<(), String> {
    imp::shell("runas", &exe.to_string_lossy(), args)
}

#[cfg(windows)]
pub fn open_path(p: &Path) -> Result<(), String> {
    imp::shell("open", &p.to_string_lossy(), "")
}

/// Open Explorer with the file selected.
#[cfg(windows)]
pub fn show_in_folder(p: &Path) -> Result<(), String> {
    imp::shell("open", "explorer.exe", &format!("/select,\"{}\"", p.display()))
}

/// The number the system gave this PC when it was set up. Never sent as it is.
pub fn machine_id() -> Option<String> {
    #[cfg(windows)]
    return imp::machine_guid();
    #[cfg(not(windows))]
    std::fs::read_to_string("/etc/machine-id").ok()
}

/// Minutes since midnight, here.
pub fn minute_of_day() -> u32 {
    #[cfg(windows)]
    {
        // SAFETY: fills a plain struct.
        let t = unsafe {
            let mut t = std::mem::zeroed();
            windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
            t
        };
        u32::from(t.wHour) * 60 + u32::from(t.wMinute)
    }
    #[cfg(not(windows))]
    {
        // SAFETY: both fill or read plain values that outlive the calls.
        let t = unsafe {
            let (now, mut t) = (libc::time(std::ptr::null_mut()), std::mem::zeroed());
            libc::localtime_r(&now, &mut t);
            t
        };
        (t.tm_hour * 60 + t.tm_min) as u32
    }
}

/// Give Xenon's own shortcuts this icon, or the program's with None. Only shortcuts that are there and start this program.
#[cfg(windows)]
pub fn shortcut_icons(icon: Option<&Path>) {
    use std::ffi::c_void;
    use windows_sys::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize};
    use windows_sys::Win32::UI::Shell::{FOLDERID_Desktop, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify, SHGetKnownFolderPath};
    use windows_sys::core::{GUID, HRESULT};
    const SHELL_LINK: GUID = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);
    const I_SHELL_LINK_W: GUID = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
    const I_PERSIST_FILE: GUID = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);
    type Object = *mut c_void;
    // windows-sys has no COM interfaces: the methods used here, by their place in the documented tables.
    unsafe fn method(o: Object, i: usize) -> *const c_void {
        unsafe { *(*(o as *const *const *const c_void)).add(i) }
    }
    let wide = |p: &Path| p.as_os_str().to_string_lossy().encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let Ok(exe) = std::env::current_exe() else { return };
    let mut files = vec![];
    if let Some(roaming) = std::env::var_os("APPDATA").map(std::path::PathBuf::from) {
        files.push(roaming.join("Microsoft\\Windows\\Start Menu\\Programs\\Xenon.lnk"));
        files.push(roaming.join("Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar\\Xenon.lnk"));
    }
    // SAFETY: COM calls as documented, on objects released right after; every string ends with 0 and outlives its call.
    unsafe {
        // OneDrive can have moved the desktop.
        let mut desktop = std::ptr::null_mut();
        if SHGetKnownFolderPath(&FOLDERID_Desktop, 0, std::ptr::null_mut(), &mut desktop) >= 0 {
            let n = (0..).take_while(|&i| *desktop.add(i) != 0).count();
            files.push(Path::new(&String::from_utf16_lossy(std::slice::from_raw_parts(desktop, n))).join("Xenon.lnk"));
        }
        CoTaskMemFree(desktop as _);
        let com = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) >= 0;
        for f in files.iter().filter(|f| f.exists()) {
            let (mut link, mut file): (Object, Object) = (std::ptr::null_mut(), std::ptr::null_mut());
            if CoCreateInstance(&SHELL_LINK, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &I_SHELL_LINK_W, &mut link) < 0 {
                continue;
            }
            let release = |o: Object| std::mem::transmute::<_, unsafe extern "system" fn(Object) -> u32>(method(o, 2))(o);
            let query: unsafe extern "system" fn(Object, *const GUID, *mut Object) -> HRESULT = std::mem::transmute(method(link, 0));
            if query(link, &I_PERSIST_FILE, &mut file) >= 0 {
                let load: unsafe extern "system" fn(Object, *const u16, u32) -> HRESULT = std::mem::transmute(method(file, 5));
                let save: unsafe extern "system" fn(Object, *const u16, i32) -> HRESULT = std::mem::transmute(method(file, 6));
                let path: unsafe extern "system" fn(Object, *mut u16, i32, *mut c_void, u32) -> HRESULT = std::mem::transmute(method(link, 3));
                let set_icon: unsafe extern "system" fn(Object, *const u16, i32) -> HRESULT = std::mem::transmute(method(link, 17));
                let mut target = [0u16; 1024];
                if load(file, wide(f).as_ptr(), 2 /* STGM_READWRITE */) >= 0 && path(link, target.as_mut_ptr(), target.len() as i32, std::ptr::null_mut(), 0) >= 0 {
                    let target = String::from_utf16_lossy(target.split(|c| *c == 0).next().unwrap_or(&[]));
                    if target.eq_ignore_ascii_case(&exe.to_string_lossy()) {
                        set_icon(link, wide(icon.unwrap_or(&exe)).as_ptr(), 0);
                        save(file, std::ptr::null(), 1);
                    }
                }
                release(file);
            }
            release(link);
        }
        if com {
            CoUninitialize();
        }
        SHChangeNotify(SHCNE_ASSOCCHANGED as _, SHCNF_IDLIST, std::ptr::null(), std::ptr::null());
    }
}

/// Windows' "app mode" is dark (Settings › Personalization › Colors).
pub fn system_dark() -> bool {
    #[cfg(windows)]
    return imp::get_dword("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize", "AppsUseLightTheme") == Some(0);
    #[cfg(not(windows))]
    false
}

/// The language Windows itself is shown in, such as "el-GR".
pub fn ui_language() -> String {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
        let mut name = [0u16; 85]; // LOCALE_NAME_MAX_LENGTH
        // SAFETY: the buffer is as long as the length passed.
        let n = unsafe { LCIDToLocaleName(GetUserDefaultUILanguage() as u32, name.as_mut_ptr(), name.len() as i32, 0) };
        String::from_utf16_lossy(&name[..(n - 1).max(0) as usize])
    }
    #[cfg(not(windows))]
    std::env::var("LANG").unwrap_or_default().split('.').next().unwrap_or_default().to_string()
}

#[cfg(not(windows))]
pub fn show_in_folder(p: &std::path::Path) -> Result<(), String> {
    open_path(p.parent().unwrap_or(p))
}

#[cfg(not(windows))]
mod stub {
    use std::path::Path;
    /// The entry in the application menu that the package installs (scripts/build-linux.sh).
    const ENTRY: &str = "xenon-browser.desktop";
    // No key storage yet: sync asks for its passphrase at each start, and what is kept in the profile is protected by
    // the folder's permissions alone.
    pub fn protect(_: &[u8]) -> Option<Vec<u8>> {
        None
    }
    pub fn unprotect(_: &[u8]) -> Option<Vec<u8>> {
        None
    }
    pub fn register() -> Result<(), String> {
        let ok = std::process::Command::new("xdg-settings").args(["set", "default-web-browser", ENTRY]).status().is_ok_and(|s| s.success());
        ok.then_some(()).ok_or_else(|| "Your desktop did not accept Xenon as the default browser. Choose it in the system settings".into())
    }
    pub fn unregister() {}
    pub fn is_default() -> bool {
        let base = std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".config")));
        let list = base.and_then(|b| std::fs::read_to_string(b.join("mimeapps.list")).ok()).unwrap_or_default();
        list.lines().find_map(|l| l.strip_prefix("x-scheme-handler/https=")).is_some_and(|v| v.split(';').next() == Some(ENTRY))
    }
    /// Installed as a package, so there is an entry to make the default.
    pub fn is_registered() -> bool {
        Path::new("/usr/share/applications").join(ENTRY).exists()
    }
    pub fn is_installed_copy() -> bool {
        false
    }
    pub fn open_default_apps() -> Result<(), String> {
        register()
    }
    pub fn run_elevated(_: &Path, _: &str) -> Result<(), String> {
        Err("Windows only".into())
    }
    pub fn set_clipboard(text: &str) {
        // The package depends on xclip.
        if let Ok(mut c) = std::process::Command::new("xclip").args(["-selection", "clipboard"]).stdin(std::process::Stdio::piped()).spawn() {
            use std::io::Write;
            if let Some(i) = c.stdin.as_mut() {
                let _ = i.write_all(text.as_bytes());
            }
            let _ = c.wait();
        }
    }
    pub fn open_path(p: &Path) -> Result<(), String> {
        std::process::Command::new("xdg-open").arg(p).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}
#[cfg(not(windows))]
pub use stub::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registration_covers_http_https_and_quotes_path() {
        let e = registration_entries("C:\\Users\\A B\\Xenon\\Xenon.exe");
        let find = |k: &str, n: &str| e.iter().find(|x| x.0.ends_with(k) && x.1 == n).map(|x| x.2.clone());
        assert_eq!(find("URLAssociations", "http").as_deref(), Some(PROG_ID));
        assert_eq!(find("URLAssociations", "https").as_deref(), Some(PROG_ID));
        assert_eq!(
            find("XenonHTML\\shell\\open\\command", "").as_deref(),
            Some("\"C:\\Users\\A B\\Xenon\\Xenon.exe\" --single-argument %1")
        );
        assert!(find("RegisteredApplications", "Xenon").unwrap().ends_with("Capabilities"));
    }
}

/// Windows ends this helper when Xenon ends, also after a crash or from Task Manager.
#[cfg(windows)]
pub fn end_with_xenon(child: &std::process::Child) {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::JobObjects::*;
    // Never closed by us: Windows closes it with the process, which is what ends the helpers.
    static JOB: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    // SAFETY: plain calls with valid pointers; `info` is a C struct of numbers.
    unsafe {
        let job = *JOB.get_or_init(|| {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const info).cast(), size_of_val(&info) as u32);
            job as usize
        });
        AssignProcessToJobObject(job as _, child.as_raw_handle() as _);
    }
}
