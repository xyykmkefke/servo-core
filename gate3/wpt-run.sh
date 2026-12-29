#!/usr/bin/env bash
# Gate 3 · WPT 复现脚本（真实 Servo servoshell）
#
# 用法：
#   wpt-run.sh <日志名> <目录或测试路径...>
# 例：
#   ./wpt-run.sh dom-full dom/
#   ./wpt-run.sh html-semantics html/semantics/
#   ./wpt-run.sh css-color css/css-color/
#
# 环境变量：
#   SERVO_DIR           fork 路径（默认 /root/g0c/servo）
#   SERVOSHELL_BIN      servoshell 二进制（默认 /root/g0c/target-linux/debug/servoshell）
#   PROCESSES           并发进程数（默认 4）
#   TIMEOUT_MULTIPLIER  超时倍数（默认 4，debug 构建下 NodeList 等慢测试需要）
#   LOG_DIR             日志目录（默认 /root/g3）
set -u
export PATH=/root/.local/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
SERVO_DIR="${SERVO_DIR:-/root/g0c/servo}"
SERVOSHELL_BIN="${SERVOSHELL_BIN:-/root/g0c/target-linux/debug/servoshell}"
PROCESSES="${PROCESSES:-4}"
TIMEOUT_MULTIPLIER="${TIMEOUT_MULTIPLIER:-4}"
LOG_DIR="${LOG_DIR:-/root/g3}"

name="${1:?usage: wpt-run.sh <log-name> <paths...>}"
shift
if [ "$#" -eq 0 ]; then
  echo "usage: wpt-run.sh <log-name> <paths...>" >&2
  exit 2
fi

mkdir -p "$LOG_DIR"
log="$LOG_DIR/wpt-$name.log"
cd "$SERVO_DIR" || exit 1
./mach test-wpt --bin "$SERVOSHELL_BIN" --no-manifest-update \
  --processes "$PROCESSES" --timeout-multiplier "$TIMEOUT_MULTIPLIER" "$@" > "$log" 2>&1
code=$?
echo "WPT_${name}_EXIT=$code" >> "$log"
echo "log: $log (exit $code)"
exit "$code"
