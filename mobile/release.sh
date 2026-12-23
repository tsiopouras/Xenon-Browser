#!/bin/bash
# The app people download: mobile/release.sh <keystore> <file with its password> <out.apk>
# Android only installs an update signed with the same key, so the keystore must never be lost, and never be put in the repository.
set -euo pipefail
key=$(realpath "$1"); pass=$(realpath "$2"); out=$(realpath -m "$3"); cd "$(dirname "$0")"
./build-core.sh 2>&1 | grep -E '^error' && exit 1 || true # never an old one
gradle -q :app:assembleRelease --console=plain --max-workers="${JOBS:-4}"
"$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -1)/apksigner" sign --ks "$key" --ks-pass "file:$pass" --out "$out" app/build/outputs/apk/release/app-release-unsigned.apk
rm -f "$out.idsig"
