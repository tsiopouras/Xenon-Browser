//! xenon-pack: assembles the Windows distribution of Xenon on the build host.
//!
//! Usage: xenon-pack <cef_dir> <xenon.dll> <arti.exe|-> <lists_dir> <icon.png> <licenses_dir> <out_dir>
//!
//! * CEF's sandbox bootstrap (`bootstrap.exe`, which loads `<exe name>.dll` and calls
//!   `RunWinMain`) becomes `Xenon.exe` with Xenon's icon and version information.
//! * The Rust browser (`xenon.dll`) becomes `Xenon.dll`.
//! * Chromium runtime files, filter lists, the Tor component and licenses are copied.

use editpe::{Image, ResourceDirectory, VersionInfo};
use std::fs;
use std::path::{Path, PathBuf};

const RUNTIME_EXT: &[&str] = &["dll", "pak", "bin", "dat", "json"];

fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<u64> {
    fs::create_dir_all(dst)?;
    let mut total = 0;
    for e in fs::read_dir(src)? {
        let e = e?;
        if e.file_type()?.is_file() {
            total += fs::copy(e.path(), dst.join(e.file_name()))?;
        }
    }
    Ok(total)
}

fn brand_exe(bootstrap: &Path, icon: &Path, out: &Path, version: (u16, u16, u16)) -> Result<(), String> {
    let data = fs::read(bootstrap).map_err(|e| e.to_string())?;
    let mut image = Image::parse(data).map_err(|e| format!("parse bootstrap.exe: {e:?}"))?;
    let mut res: ResourceDirectory = image.resource_directory().cloned().unwrap_or_default();
    res.set_main_icon_file(&icon.to_string_lossy()).map_err(|e| format!("icon: {e:?}"))?;
    let mut info: VersionInfo = res.get_version_info().ok().flatten().unwrap_or_default();
    let (a, b, c) = version;
    let v = editpe::types::VersionU32 { major: ((a as u32) << 16) | b as u32, minor: (c as u32) << 16 };
    info.info.file_version = v;
    info.info.product_version = v;
    let ver = format!("{a}.{b}.{c}.0");
    if info.strings.is_empty() {
        info.strings.push(editpe::VersionStringTable { key: "040904B0".into(), strings: Default::default() });
    }
    for table in &mut info.strings {
        for (k, val) in [
            ("CompanyName", "Xenon"),
            ("FileDescription", "Xenon"),
            ("ProductName", "Xenon"),
            ("InternalName", "Xenon"),
            ("OriginalFilename", "Xenon.exe"),
            ("LegalCopyright", "Xenon contributors. Chromium is Copyright The Chromium Authors."),
            ("FileVersion", ver.as_str()),
            ("ProductVersion", ver.as_str()),
        ] {
            table.strings.insert(k.to_string(), val.to_string());
        }
    }
    res.set_version_info(&info).map_err(|e| format!("version: {e:?}"))?;
    image.set_resource_directory(res).map_err(|e| format!("resources: {e:?}"))?;
    image.write_file(out).map_err(|e| format!("write: {e:?}"))?;
    Ok(())
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() != 8 {
        eprintln!("usage: xenon-pack <cef_dir> <xenon.dll> <arti.exe|-> <lists_dir> <icon.png> <licenses_dir> <out_dir>");
        std::process::exit(2);
    }
    let (cef, dll, arti, lists, icon, licenses, out) =
        (PathBuf::from(&a[1]), PathBuf::from(&a[2]), &a[3], PathBuf::from(&a[4]), PathBuf::from(&a[5]), PathBuf::from(&a[6]), PathBuf::from(&a[7]));
    let _ = fs::remove_dir_all(&out);
    fs::create_dir_all(&out).expect("create output");

    let mut copied = 0u64;
    for e in fs::read_dir(&cef).expect("read CEF dir").flatten() {
        let p = e.path();
        let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("");
        if p.is_file() && RUNTIME_EXT.contains(&ext) && !p.file_name().unwrap().to_string_lossy().eq_ignore_ascii_case("archive.json") {
            copied += fs::copy(&p, out.join(e.file_name())).expect("copy runtime file");
        }
    }
    copied += copy_dir(&cef.join("locales"), &out.join("locales")).expect("copy locales");
    let ver = env!("CARGO_PKG_VERSION").split('.').map(|x| x.parse().unwrap_or(0)).collect::<Vec<u16>>();
    brand_exe(&cef.join("bootstrap.exe"), &icon, &out.join("Xenon.exe"), (ver[0], ver[1], ver[2])).unwrap_or_else(|e| {
        eprintln!("branding Xenon.exe failed: {e}");
        std::process::exit(1);
    });
    copied += fs::copy(&dll, out.join("Xenon.dll")).expect("copy Xenon.dll");
    if arti != "-" {
        fs::create_dir_all(out.join("tor")).unwrap();
        copied += fs::copy(arti, out.join("tor").join("arti.exe")).expect("copy arti.exe");
    }
    copied += copy_dir(&lists, &out.join("lists")).expect("copy filter lists");
    copied += copy_dir(&licenses, &out).expect("copy licenses");
    fs::copy(cef.join("CREDITS.html"), out.join("THIRD-PARTY-NOTICES-CHROMIUM.html")).expect("copy Chromium credits");
    fs::copy(cef.join("LICENSE.txt"), out.join("LICENSE-CEF.txt")).expect("copy CEF license");

    // Every file the Chromium runtime needs must be present (no missing DLLs on a clean Windows).
    let required = [
        "Xenon.exe", "Xenon.dll", "libcef.dll", "chrome_elf.dll", "icudtl.dat", "resources.pak", "chrome_100_percent.pak",
        "chrome_200_percent.pak", "v8_context_snapshot.bin", "d3dcompiler_47.dll", "vk_swiftshader.dll", "vk_swiftshader_icd.json",
        "vulkan-1.dll", "locales/en-US.pak", "lists/easylist.txt",
    ];
    let missing: Vec<&str> = required.iter().copied().filter(|f| !out.join(f).exists()).collect();
    if !missing.is_empty() {
        eprintln!("missing files: {missing:?}");
        std::process::exit(1);
    }
    println!("Xenon distribution ready: {} ({:.1} MB)", out.display(), copied as f64 / 1048576.0);
}
