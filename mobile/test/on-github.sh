#!/bin/bash
# Try the app on an emulator on GitHub's machines: mobile/test/on-github.sh [app-debug.apk]
set -euo pipefail
here=$(cd "$(dirname "$0")/../.." && pwd); apk=$(realpath "${1:-$here/mobile/app/build/outputs/apk/debug/app-debug.apk}"); remote=$(git -C "$here" remote get-url origin)
d=$(mktemp -d); trap 'rm -rf "$d"' EXIT; cd "$d"
mkdir -p .github/workflows; cp "$here/.github/workflows/android-test.yml" .github/workflows/; cp "$here/mobile/test/phone.mjs" .; cp "$apk" app.apk; (cd "$here/mobile/core" && cargo build -q --release --example pc) && cp "${CARGO_TARGET_DIR:-$here/mobile/core/target}/release/examples/pc" pc
git init -q -b android-test; git add -A
git -c user.name="$(git -C "$here" config user.name || echo Xenon)" -c user.email="$(git -C "$here" config user.email || echo noreply@xenonbrowser.pages.dev)" commit -q -m "Try the app on Android${TRAILERS:+

$TRAILERS}"
git push -q --force "$remote" android-test; git rev-parse --short HEAD
