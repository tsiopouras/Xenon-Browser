#!/bin/bash
# Xenon for Linux as a .deb for Debian, Ubuntu, Mint and the like (x86_64).
# Needs: Rust, patchelf, dpkg-deb, rsvg-convert, CEF's Linux files in CEF_PATH, and Arti for Linux in ARTI_LINUX.
# Usage: scripts/build-linux.sh <output folder>
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd); OUT=$(mkdir -p "$1" && cd "$1" && pwd); cd "$ROOT"
TARGET=${CARGO_TARGET_DIR:-$ROOT/target}
cargo build --release --locked -p xenon --bin xenon
V=$(sed -n 's/^version = "\(.*\)"/\1/p' xenon/Cargo.toml | head -1)
P=$OUT/pkg; APP=$P/opt/xenon-browser
rm -rf "$P"; mkdir -p "$APP/tor" "$APP/locales" "$P/usr/bin" "$P/usr/share/applications" "$P/DEBIAN" "$P/usr/share/doc/xenon-browser"
# Chromium. Its debug information is a gigabyte that only its developers need.
for f in libcef.so libvk_swiftshader.so libvulkan.so.1 chrome-sandbox; do strip --strip-unneeded -o "$APP/$f" "$CEF_PATH/$f"; done
cp "$CEF_PATH"/{chrome_100_percent.pak,chrome_200_percent.pak,resources.pak,icudtl.dat,v8_context_snapshot.bin,vk_swiftshader_icd.json} "$APP/"
cp "$CEF_PATH"/locales/*.pak "$APP/locales/"
# Xenon, which looks for Chromium in its own folder.
install -m755 "$TARGET/release/xenon" "$APP/xenon"; strip "$APP/xenon"; patchelf --set-rpath '$ORIGIN' "$APP/xenon"
install -m755 "$ARTI_LINUX" "$APP/tor/arti"
cp -r lists "$APP/lists"; cp -r licenses "$P/usr/share/doc/xenon-browser/licenses"; cp "$CEF_PATH/CREDITS.html" "$P/usr/share/doc/xenon-browser/chromium-credits.html"; cp licenses/LICENSE.txt "$P/usr/share/doc/xenon-browser/copyright"
# The sandbox helper has to belong to root and run as root: it is what locks web pages in where the system does not let
# programs do that by themselves.
chmod -R u=rwX,go=rX "$P"; chmod 755 "$APP/xenon" "$APP/tor/arti"; chmod 4755 "$APP/chrome-sandbox"
ln -s ../../opt/xenon-browser/xenon "$P/usr/bin/xenon-browser"
for s in 16 24 32 48 64 128 256; do d=$P/usr/share/icons/hicolor/${s}x$s/apps; mkdir -p "$d"; rsvg-convert -w $s -h $s xenon/pages/logo.svg -o "$d/xenon-browser.png"; done
d=$P/usr/share/icons/hicolor/scalable/apps; mkdir -p "$d"; cp xenon/pages/logo.svg "$d/xenon-browser.svg"
cat > "$P/usr/share/applications/xenon-browser.desktop" <<'D'
[Desktop Entry]
Type=Application
Name=Xenon
GenericName=Web Browser
Comment=A light and private web browser
Exec=/opt/xenon-browser/xenon --single-argument %u
Icon=xenon-browser
Terminal=false
StartupNotify=true
StartupWMClass=xenon
Categories=Network;WebBrowser;
MimeType=text/html;application/xhtml+xml;x-scheme-handler/http;x-scheme-handler/https;
D
# The newest C library function any of our programs asks for.
GLIBC=$(for f in "$APP"/xenon "$APP"/tor/arti "$APP"/*.so; do objdump -T "$f"; done | grep -v " w " | grep -o "GLIBC_[0-9.]*" | sort -uV | tail -1 | cut -d_ -f2)
cat > "$P/DEBIAN/control" <<D
Package: xenon-browser
Version: $V
Architecture: amd64
Maintainer: Gvnx and Claude <https://github.com/tsiopouras/Xenon-Browser>
Installed-Size: $(du -sk --exclude=DEBIAN "$P" | cut -f1)
Section: web
Priority: optional
Provides: www-browser
Depends: libc6 (>= $GLIBC), libglib2.0-0 | libglib2.0-0t64, libudev1, libexpat1, libnss3, libnspr4, libasound2 | libasound2t64, libatk1.0-0 | libatk1.0-0t64, libatk-bridge2.0-0 | libatk-bridge2.0-0t64, libatspi2.0-0 | libatspi2.0-0t64, libcups2 | libcups2t64, libdbus-1-3, libdrm2, libgbm1, libgtk-3-0 | libgtk-3-0t64, libpango-1.0-0, libcairo2, libx11-6, libxcb1, libxcomposite1, libxdamage1, libxext6, libxfixes3, libxkbcommon0, libxrandr2, xclip, xdg-utils
Recommends: speech-dispatcher, fonts-liberation
Homepage: https://xenonbrowser.pages.dev
Description: Light and private web browser
 Xenon blocks ads and trackers, opens Tor windows, keeps no telemetry and
 has its own small interface on Chromium's engine, written in Rust.
D
dpkg-deb --root-owner-group -Zxz -z6 -T0 --build "$P" "$OUT/xenon-browser_${V}_amd64.deb" 2>/dev/null || dpkg-deb --root-owner-group -Zxz -z6 --build "$P" "$OUT/xenon-browser_${V}_amd64.deb"
rm -rf "$P"
ls -la "$OUT"/*.deb
