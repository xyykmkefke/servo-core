#!/bin/bash
# Reproducible Linux build of the fork-patched servoshell (v0.9.0 + gate0c/gate1/gate3 patches + fork 0004/0005/0006/0007).
# Usage: bash servo-core/fork/build-servoshell-linux.sh [servo-checkout-dir] [target-dir]
# Defaults: servo checkout = /root/g0c/servo, target = /root/g0c/target-linux, output binary copied to /root/g3/bin/servoshell.
set -e
SERVO_DIR="${1:-/root/g0c/servo}"
TARGET_DIR="${2:-/root/g0c/target-linux}"
OUT_BIN="${OUT_BIN:-/root/g3/bin/servoshell}"
REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"

export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"
export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-1.99.1-x86_64-unknown-linux-gnu}"

if [ ! -d "$SERVO_DIR/.git" ]; then
  echo "cloning servo v0.9.0 into $SERVO_DIR"
  git clone --depth 1 --branch v0.9.0 https://github.com/servo/servo.git "$SERVO_DIR"
fi

cd "$SERVO_DIR"
if ! git log --oneline -1 | grep -q "style thread stack"; then
  git config user.email ci@local
  git config user.name ci
  awk '/^diff --git/{f=1} f' "$REPO_ROOT/gate0c/c1b/c1b.patch" > /tmp/c1b.diff
  git apply --exclude=Cargo.lock /tmp/c1b.diff
  git add -A && git commit -q -m "gate0c C1b"
  git am "$REPO_ROOT/gate0c/c3/c3.patch"
  git am "$REPO_ROOT/gate0c/c4/c4.patch"
  git am "$REPO_ROOT/gate1/g3b/g3b.patch"
  git apply "$REPO_ROOT/gate3/zenith-content-worker.patch"
  git apply "$REPO_ROOT/fork/0004-gate3-shadow-root-bind-to-tree-deep-nesting.patch"
  git apply "$REPO_ROOT/fork/0005-gate3-style-thread-stack-32mb.patch"
fi
if grep -q '!= \*"blur"' components/script/dom/html/form_controls/htmlselectelement.rs; then
  git apply "$REPO_ROOT/fork/0006-gate3-select-hide-control-on-blur.patch"
fi
if ! grep -q 'PIPELINE_EXIT_GC_THRESHOLD_BYTES' components/script/event_loop/script_thread.rs; then
  git apply "$REPO_ROOT/fork/0007-gate3-script-gc-after-pipeline-exit.patch"
fi
if ! grep -q 'LAST_GC_LIVE_BYTES' components/script/event_loop/script_thread.rs; then
  git apply "$REPO_ROOT/fork/0008-gate3-script-gc-live-heap-threshold.patch"
fi
if ! grep -q 'reject_windowing_control' components/script/dom/window/window.rs; then
  git apply "$REPO_ROOT/fork/0009-gate3-window-management-reject-outside-web-app.patch"
fi
if ! grep -q 'Register the keep-alive fetch record synchronously' components/net/resource_thread.rs; then
  git apply "$REPO_ROOT/fork/0010-gate3-beacon-keepalive-record-sync.patch"
fi
if ! grep -q 'GetInstalledRelatedApps' components/script/dom/navigator/navigator.rs; then
  git apply "$REPO_ROOT/fork/0011-gate3-get-installed-related-apps.patch"
fi

echo "start $(date -u +%H:%M:%S)  servo=$(git log --oneline -1)"
CARGO_TARGET_DIR="$TARGET_DIR" CARGO_PROFILE_DEV_DEBUG="${CARGO_PROFILE_DEV_DEBUG:-0}" \
  cargo build --offline -j "${JOBS:-2}" --bin servoshell \
  --features "bundled,harfrust,js_jit,multiprocess,gamepad"
echo "end $(date -u +%H:%M:%S)"
if [ -d "$(dirname "$OUT_BIN")" ]; then
  cp "$TARGET_DIR/debug/servoshell" "$OUT_BIN"
  ls -la --time-style=full-iso "$OUT_BIN" | awk '{print $6, $7, $9}'
fi
