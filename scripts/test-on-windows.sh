#!/bin/bash
# Try a finished installer on a real Windows, on GitHub's machines: scripts/test-on-windows.sh <Xenon-Setup.exe>
# Replaces the branch "windows-test"; results (text and pictures) arrive on the branch "windows-test-results".
set -euo pipefail
setup=$(realpath "$1"); here=$(cd "$(dirname "$0")/.." && pwd); remote=$(git -C "$here" remote get-url origin)
d=$(mktemp -d); trap 'rm -rf "$d"' EXIT; cd "$d"
mkdir -p setup tests .github/workflows
cp "$here/.github/workflows/windows-test.yml" .github/workflows/; cp -r "$here/tests/windows" tests/
split -b 24M -d "$setup" setup/Xenon-Setup.exe.
printf '%s  Xenon-Setup.exe\n' "$(sha256sum < "$setup" | cut -d' ' -f1)" > setup/SHA256SUMS.txt
git init -q -b windows-test; git -c core.bigFileThreshold=1m add -A
git -c user.name="$(git -C "$here" config user.name || echo Xenon)" -c user.email="$(git -C "$here" config user.email || echo noreply@xenonbrowser.pages.dev)" commit -q -m "Try an installer on Windows${TRAILERS:+

$TRAILERS}"
git push -q --force "$remote" windows-test
git rev-parse --short HEAD
