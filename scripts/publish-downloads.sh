#!/bin/bash
# Put a build on https://xenon-download.pages.dev, where the website's Download button points.
# Xenon's updater reads files.json ("dir" is the version), SHA256SUMS.txt and Xenon-Setup.exe from there.
# Usage: scripts/publish-downloads.sh <folder with Xenon-Setup.exe, Xenon-Windows.zip, Xenon-Linux.deb, Xenon-Android.apk, SHA256SUMS.txt> <version>
# Replaces the "downloads" branch (one commit, no history, so old installers don't pile up in the
# repository); Cloudflare Pages deploys that branch.
set -euo pipefail
from=$(cd "$1" && pwd); version=$2; here=$(cd "$(dirname "$0")" && pwd)
remote=$(git -C "$here" remote get-url origin)
(cd "$from" && grep -E ' (Xenon-Setup.exe|Xenon-Windows.zip|Xenon-Linux.deb|Xenon-Android.apk)$' SHA256SUMS.txt | sha256sum -c --quiet)
d=$(mktemp -d); trap 'rm -rf "$d"' EXIT; cd "$d"
mkdir -p functions "$version"
cp "$here/download-function.js" 'functions/[file].js'
grep -E ' (Xenon-Setup.exe|Xenon-Windows.zip|Xenon-Linux.deb|Xenon-Android.apk)$' "$from/SHA256SUMS.txt" > SHA256SUMS.txt
sep='{'
for f in Xenon-Setup.exe Xenon-Windows.zip Xenon-Linux.deb Xenon-Android.apk; do
  split -b 24M -d "$from/$f" "$version/$f."
  printf '%s"%s":{"size":%s,"parts":%s,"dir":"%s"}' "$sep" "$f" "$(stat -c %s "$from/$f")" "$(ls "$version/$f".* | wc -l)" "$version" >> files.json
  sep=','
done
echo '}' >> files.json
echo '<!doctype html><meta http-equiv="refresh" content="0;url=https://xenonbrowser.pages.dev">' > index.html
git init -q -b downloads
git -c core.bigFileThreshold=1m add -A
git -c user.name="$(git -C "$here" config user.name || echo Xenon)" -c user.email="$(git -C "$here" config user.email || echo noreply@xenonbrowser.pages.dev)" commit -q -F - <<MSG
Xenon $version downloads${TRAILERS:+

$TRAILERS}
MSG
git push -q --force "$remote" downloads
echo "pushed Xenon $version"
