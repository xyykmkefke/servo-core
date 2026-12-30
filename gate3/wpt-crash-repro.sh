#!/bin/bash
# 复现 WPT 日志中的非媒体 CRASH 用例（独立运行 servoshell，不经过 WPT harness）。
# 用法：bash wpt-crash-repro.sh [用例路径 ...]
# 默认跑 wpt-crash-triage.md 中列出的全部非媒体用例；结果打印到 stdout。
set -u
SERVO=/root/g0c/servo
BIN=/root/g0c/target-linux/debug/servoshell
PORT=8899
PREFS=$SERVO/resources/wpt-prefs.json
TIMEOUT=${TIMEOUT:-40}

TESTS=(
  html/browsers/browsing-the-web/navigating-across-documents/initial-empty-document/window-open-aboutblank.html
  html/browsers/browsing-the-web/navigating-across-documents/initial-empty-document/window-open-nourl.html
  html/browsers/the-window-object/accessing-other-browsing-contexts/indexed-browsing-contexts-02.html
  html/user-activation/navigate-sameorigin-chain.html
  html/webappapis/dynamic-markup-insertion/document-write/contentType.window.html
  html/semantics/embedded-content/the-iframe-element/sandbox-inherit-to-blank-document-unsandboxed.html
  html/semantics/embedded-content/the-iframe-element/sandbox_002.htm
  html/semantics/forms/the-select-element/customizable-select/select-appearance-button-after-option.html
  html/semantics/interestfor/interestfor-plain-inline-element.tentative.html
  html/semantics/interactive-elements/the-summary-element/interactive-content.html
  css/css-sizing/aspect-ratio/replaced-element-003.html
  css/css-contain/contain-size-replaced-003a.html
  css/css-contain/contain-size-replaced-003b.html
  css/css-contain/contain-size-replaced-003c.html
  shadow-dom/build-deep-detached-shadow-then-append-text.html
  webvtt/api/VTTRegion/non-visible-cue-with-region.html
  webvtt/parsing/file-parsing/tests/header-regions.html
  fetch/range/non-matching-range-response.html
)

if [ "$#" -gt 0 ]; then
  TESTS=("$@")
fi

cd "$SERVO/tests/wpt/tests" || exit 1
nohup python3 -m http.server "$PORT" --bind 127.0.0.1 >/tmp/wpt-crash-repro-http.log 2>&1 &
SRV=$!
trap 'kill $SRV 2>/dev/null' EXIT
sleep 1

for t in "${TESTS[@]}"; do
  echo "=== $t"
  timeout "$TIMEOUT" env RUST_BACKTRACE=1 "$BIN" --hard-fail --ignore-certificate-errors \
    --enable-experimental-web-platform-features --window-size 800x600 --headless \
    --prefs-file "$PREFS" --exit "http://127.0.0.1:$PORT/$t" > /tmp/wpt-crash-repro-one.log 2>&1
  rc=$?
  echo "EXIT=$rc"
  grep -v -E "libEGL|MESA|^$" /tmp/wpt-crash-repro-one.log | tail -8
done
