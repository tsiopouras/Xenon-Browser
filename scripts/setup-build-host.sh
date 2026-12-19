#!/usr/bin/env bash
# Installs the tools needed by scripts/build-windows.sh on Ubuntu 24.04 (run as root or with sudo).
set -euo pipefail
apt-get update
apt-get install -y curl ca-certificates build-essential cmake ninja-build clang-20 lld-20 llvm-20 nsis zip unzip librsvg2-bin imagemagick
if ! command -v cargo >/dev/null; then curl -fsSL https://sh.rustup.rs | sh -s -- -y; . "$HOME/.cargo/env"; fi
rustup target add x86_64-pc-windows-msvc
cargo install cargo-xwin --locked
echo "Build host ready. Run scripts/build-windows.sh"
