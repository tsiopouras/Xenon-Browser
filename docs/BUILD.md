# Building Xenon

All deliverables are built on Linux (Ubuntu 24.04) and cross-compiled for Windows x64.

```bash
sudo scripts/setup-build-host.sh
scripts/build-windows.sh
```

Outputs, in `dist/`:

* `Xenon/`: the portable distribution
* `Xenon-Windows.zip`
* `Xenon-Setup.exe`

What the script does:

1. Downloads CEF `158.0.7+g8900448+chromium-158.0.8127.108` (Windows x64, minimal) from cef-builds.spotifycdn.com.
2. Runs `cargo xwin build --release --target x86_64-pc-windows-msvc -p xenon --lib`. cargo-xwin downloads the
   MSVC CRT and Windows SDK (accepting Microsoft's license through `XWIN_ACCEPT_LICENSE=1`). The C runtime
   is linked statically (`.cargo/config.toml`). Clang 20 is required by the MSVC headers.
3. Builds Arti 2.9.0 from its crates.io source with `static-sqlite` and the static CRT.
4. Downloads the filter lists into `lists/`.
5. Makes the icons from `xenon/pages/logo.svg`.
6. Runs `tools/xenon-pack`, which copies the runtime, turns CEF's `bootstrap.exe` into `Xenon.exe`
   (icon and version info via the `editpe` crate) and checks that no required file is missing. Then it zips
   the folder and builds the installer with `makensis`.

## Linux development build (test harness only)

```bash
export CEF_PATH=$HOME/.xenon-build/cef-linux64   # flattened CEF linux64 minimal distribution
cargo build --bin xenon
cd target/debug && XENON_NO_SANDBOX=1 LD_PRELOAD=$PWD/libcef.so LD_LIBRARY_PATH=$PWD ./xenon
```

* `LD_PRELOAD` is needed because Chromium looks up `close()` with `dlsym(RTLD_NEXT)` from libcef, so libcef must load before libc.
* `XENON_NO_SANDBOX` is only for running as root in containers.

The Linux build is not shipped.
