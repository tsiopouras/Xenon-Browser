#!/bin/bash
# Run Xenon against the real pages of privacytests.org, on GitHub's machines: scripts/test-privacy.sh <xenon-browser.deb>
# Replaces the branch "privacy-test"; results arrive on the branches "privacy-test-default" and "privacy-test-strict".
set -euo pipefail
deb=$(realpath "$1"); here=$(cd "$(dirname "$0")/.." && pwd); remote=$(git -C "$here" remote get-url origin)
d=$(mktemp -d); trap 'rm -rf "$d"' EXIT; cd "$d"
mkdir -p package tests .github/workflows
cp "$here/.github/workflows/privacy-test.yml" .github/workflows/; cp -r "$here/tests/privacy" tests/
split -b 24M -d "$deb" package/xenon.deb.
printf '%s  xenon.deb\n' "$(sha256sum < "$deb" | cut -d' ' -f1)" > package/SHA256SUMS.txt
git init -q -b privacy-test; git -c core.bigFileThreshold=1m add -A
git -c user.name="$(git -C "$here" config user.name || echo Xenon)" -c user.email="$(git -C "$here" config user.email || echo noreply@xenonbrowser.pages.dev)" commit -q -m "Privacy test${TRAILERS:+

$TRAILERS}"
git push -q --force "$remote" privacy-test
git rev-parse --short HEAD
