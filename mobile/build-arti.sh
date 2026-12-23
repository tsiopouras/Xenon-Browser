#!/bin/bash
# Arti, the Tor Project's client, for phones: mobile/build-arti.sh <unpacked arti source from crates.io>. Needs ANDROID_HOME with ndk/27.
set -euo pipefail
out=$(realpath "$(dirname "$0")")/app/src/main/jniLibs; cd "$1"
B=$(ls -d "$ANDROID_HOME"/ndk/27.*/toolchains/llvm/prebuilt/linux-x86_64/bin | tail -1)
export CARGO_PROFILE_RELEASE_{STRIP=true,LTO=fat,CODEGEN_UNITS=1,OPT_LEVEL=s,PANIC=abort}
for t in aarch64-linux-android:arm64-v8a x86_64-linux-android:x86_64; do
  triple=${t%%:*}; abi=${t##*:}; v=${triple^^}; v=${v//-/_}
  env "CARGO_TARGET_${v}_LINKER=$B/${triple}26-clang" "CC_${triple//-/_}=$B/${triple}26-clang" "AR_${triple//-/_}=$B/llvm-ar" \
    "CARGO_TARGET_${v}_RUSTFLAGS=-C link-arg=-Wl,-z,max-page-size=16384" cargo build --release --target "$triple" --no-default-features \
    --features tokio,rustls-ring,static-sqlite,compression,onion-service-client,vanguards
  mkdir -p "$out/$abi"; cp "${CARGO_TARGET_DIR:-target}/$triple/release/arti" "$out/$abi/libarti.so"
done
