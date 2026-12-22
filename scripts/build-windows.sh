#!/usr/bin/env bash
# Builds every Xenon deliverable for Windows from a Linux host (Ubuntu 24.04 tested):
#   dist/Xenon/              portable distribution (Xenon.exe + runtime)
#   dist/Xenon-Windows.zip   the same folder zipped
#   dist/Xenon-Setup.exe     per-user installer
# Requirements (scripts/setup-build-host.sh installs them): Rust 1.90+, cargo-xwin, clang/lld 20,
# cmake, ninja, nsis, zip, librsvg2-bin, imagemagick, network access to cef-builds.spotifycdn.com,
# aka.ms / download.visualstudio.microsoft.com (MSVC CRT + Windows SDK via xwin) and crates.io.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CEF_VERSION="158.0.7+g8900448+chromium-158.0.8127.108"
ARTI_VERSION="2.9.0"
WORK="${XENON_WORK:-$HOME/.xenon-build}"
DIST="$ROOT/dist"
mkdir -p "$WORK" "$DIST"
export XWIN_ACCEPT_LICENSE=1
# The MSVC headers need Clang >= 19; Ubuntu 24.04's default clang is 18.
if [ -x /usr/bin/clang-cl-20 ]; then
  mkdir -p "$WORK/llvm"
  for t in clang clang++ clang-cl lld lld-link llvm-lib llvm-rc llvm-ar llvm-dlltool; do ln -sf "/usr/bin/$t-20" "$WORK/llvm/$t"; done
  export PATH="$WORK/llvm:$PATH"
fi

# 1. Chromium Embedded Framework (Windows x64, minimal distribution), flattened the way cef-dll-sys expects.
CEF_DIR="$WORK/cef-win64"
if [ ! -f "$CEF_DIR/libcef.dll" ]; then
  NAME="cef_binary_${CEF_VERSION}_windows64_minimal"
  curl -fL --retry 4 -o "$WORK/$NAME.tar.bz2" "https://cef-builds.spotifycdn.com/${NAME//+/%2B}.tar.bz2"
  tar -xjf "$WORK/$NAME.tar.bz2" -C "$WORK"
  mkdir -p "$CEF_DIR"
  cp -a "$WORK/$NAME/Release/." "$WORK/$NAME/Resources/." "$CEF_DIR/"
  for d in CMakeLists.txt cmake include libcef_dll CREDITS.html LICENSE.txt; do cp -a "$WORK/$NAME/$d" "$CEF_DIR/"; done
  printf '{"type":"minimal","name":"%s","sha1":""}' "$NAME" > "$CEF_DIR/archive.json"
fi
export CEF_PATH="$CEF_DIR"

# 2. Xenon.dll (all browser logic, Rust) with the static C runtime (.cargo/config.toml).
cd "$ROOT"
cargo xwin build --release --target x86_64-pc-windows-msvc -p xenon --lib
cargo build --release -p xenon-pack

# 3. Arti (the Tor Project's Rust Tor client), statically linked.
ARTI_SRC="$WORK/arti-$ARTI_VERSION"
if [ ! -d "$ARTI_SRC" ]; then curl -fsSL "https://static.crates.io/crates/arti/arti-$ARTI_VERSION.crate" | tar -xz -C "$WORK"; fi
(cd "$ARTI_SRC" && CARGO_TARGET_DIR="$WORK/arti-target" CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="-C target-feature=+crt-static" \
  cargo xwin build --release --locked --features static-sqlite --target x86_64-pc-windows-msvc)
ARTI_EXE="$WORK/arti-target/x86_64-pc-windows-msvc/release/arti.exe"

# 4. Filter lists bundled for offline first run (updated by Xenon every 4 days).
mkdir -p "$ROOT/lists"
if [ "${XENON_REFRESH_LISTS:-1}" = 1 ]; then
  curl -fsSL -o "$ROOT/lists/easylist.txt" https://easylist.to/easylist/easylist.txt
  curl -fsSL -o "$ROOT/lists/easyprivacy.txt" https://easylist.to/easylist/easyprivacy.txt
  curl -fsSL -o "$ROOT/lists/urlhaus-filter.txt" https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-agh-online.txt
  curl -fsSL -o "$ROOT/lists/phishing-filter.txt" https://malware-filter.gitlab.io/malware-filter/phishing-filter.txt
  for f in filters quick-fixes unbreak privacy badware annoyances-cookies; do
    curl -fsSL -o "$ROOT/lists/ubo-$f.txt" "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/$f.txt"
  done
  curl -fsSL -o "$ROOT/lists/easylist-cookies.txt" https://raw.githubusercontent.com/uBlockOrigin/uAssetsCDN/main/thirdparties/easylist-cookies.txt
  curl -fsSL -o "$ROOT/lists/resources.json" https://raw.githubusercontent.com/brave/adblock-resources/master/dist/resources.json
fi

# 5. Icons.
rsvg-convert -w 256 -h 256 xenon/pages/logo.svg -o assets/xenon-256.png
for s in 16 24 32 48 64 128; do rsvg-convert -w $s -h $s xenon/pages/logo.svg -o "$WORK/i$s.png"; done
convert "$WORK"/i{16,24,32,48,64,128}.png assets/xenon-256.png assets/xenon.ico

# 6. Distribution folder, zip, installer.
./target/release/xenon-pack "$CEF_DIR" target/x86_64-pc-windows-msvc/release/xenon.dll "$ARTI_EXE" lists assets/xenon-256.png licenses "$DIST/Xenon"
cp README.md "$DIST/Xenon/README.md"
rm -f "$DIST/Xenon-Windows.zip" && (cd "$DIST" && zip -qr -9 Xenon-Windows.zip Xenon)
makensis -V2 -DSRC="$DIST/Xenon" -DICON="$ROOT/assets/xenon.ico" -DOUT="$DIST/Xenon-Setup.exe" installer/xenon.nsi
# Xenon's updater refuses a release without this file (upload it with the other two).
(cd "$DIST" && sha256sum Xenon-Setup.exe Xenon-Windows.zip > SHA256SUMS.txt)
ls -la "$DIST"
