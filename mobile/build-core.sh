#!/bin/bash
# The Rust core for phones (arm64) and the emulator (x86_64), into app/src/main/jniLibs. Needs ANDROID_HOME with ndk/27.
set -euo pipefail
cd "$(dirname "$0")/core"
B=$(ls -d "$ANDROID_HOME"/ndk/27.*/toolchains/llvm/prebuilt/linux-x86_64/bin | tail -1)
for t in aarch64-linux-android:arm64-v8a x86_64-linux-android:x86_64; do
  triple=${t%%:*}; abi=${t##*:}; v=${triple^^}; v=${v//-/_}
  # 16 KB pages: required by newer phones.
  env "CARGO_TARGET_${v}_LINKER=$B/${triple}26-clang" "CC_${triple//-/_}=$B/${triple}26-clang" "AR_${triple//-/_}=$B/llvm-ar" \
    "CARGO_TARGET_${v}_RUSTFLAGS=-C link-arg=-Wl,-z,max-page-size=16384" cargo build --release --target "$triple"
  mkdir -p "../app/src/main/jniLibs/$abi"
  cp "${CARGO_TARGET_DIR:-target}/$triple/release/libxenon.so" "../app/src/main/jniLibs/$abi/"
done
