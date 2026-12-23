#!/bin/bash
# The app against privacytests.org, on GitHub's machines: mobile/test/privacy.sh <app.apk>
set -euo pipefail
here=$(cd "$(dirname "$0")/../.." && pwd); apk=$(realpath "${1:-$here/mobile/app/build/outputs/apk/debug/app-debug.apk}"); remote=$(git -C "$here" remote get-url origin)
d=$(mktemp -d); trap 'rm -rf "$d"' EXIT; cd "$d"
mkdir -p .github/workflows; cp "$here/.github/workflows/android-privacy.yml" .github/workflows/; cp "$here/tests/privacy/run.mjs" .; cp "$apk" app.apk
git init -q -b android-privacy; git add -A
git -c user.name="$(git -C "$here" config user.name || echo Xenon)" -c user.email="$(git -C "$here" config user.email || echo noreply@xenonbrowser.pages.dev)" commit -q -m "Try the app on Android${TRAILERS:+

$TRAILERS}"
git push -q --force "$remote" android-privacy; git rev-parse --short HEAD
