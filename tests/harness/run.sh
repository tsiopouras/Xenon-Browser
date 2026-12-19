#!/bin/bash
# Launch the Linux development build of Xenon under Xvfb with DevTools on :9222.
# Usage: tests/harness/run.sh [debug|release]   (needs Xvfb; set XENON_HOME for a throwaway profile)
B="$(cd "$(dirname "$0")/../.." && pwd)/target/${1:-debug}"
pgrep Xvfb >/dev/null || (Xvfb :99 -screen 0 1400x900x24 >/dev/null 2>&1 &); sleep 1
export DISPLAY=:99 HOME="${XENON_HOME:-/tmp/xenon-harness}" XENON_NO_SANDBOX=1 LD_PRELOAD="$B/libcef.so" LD_LIBRARY_PATH="$B"
mkdir -p "$HOME"
cd "$B" && exec ./xenon --remote-debugging-port=9222 --remote-allow-origins='*'
