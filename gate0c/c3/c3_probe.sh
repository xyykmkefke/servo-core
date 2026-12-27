#!/bin/bash
# Gate 0c · C3 真 Servo 强杀探针 v2（servoshell + WebDriver）
# 走 http://c3.test:8123（同名 host → 同一 ScriptEventLoop → 同 content 进程）
# 每次：kill -9 content → 主进程存活？→ 经 webdriver 再导航 → 标题对不对？→ content 是否换了新 pid？
set -u
BASE=/root/g0c/c3/c3run
SV=/root/g0c/target-linux/debug/servoshell
PORT=8123
HOST=c3.test

pkill -9 -f "servoshell -z -M -S --webdriver" 2>/dev/null
pkill -9 -f "http.server $PORT" 2>/dev/null
sleep 1
rm -rf $BASE && mkdir -p $BASE/www && cd $BASE

cat > www/pageA.html <<'HTML'
<!doctype html><html><head><title>C3-A</title></head><body><h1>c3 page A</h1><p>aaaaaaaa</p></body></html>
HTML
cat > www/pageB.html <<'HTML'
<!doctype html><html><head><title>C3-B</title></head><body><h1>c3 page B</h1><p>bbbbbbbb</p></body></html>
HTML
grep -q " $HOST\$" /etc/hosts || echo "127.0.0.1 $HOST" >> /etc/hosts

(cd www && setsid nohup python3 -m http.server $PORT --bind 127.0.0.1 > ../http.log 2>&1 &)
sleep 1
echo "http pageA=$(curl -s -m 5 -o /dev/null -w '%{http_code}' http://$HOST:$PORT/pageA.html) pageB=$(curl -s -m 5 -o /dev/null -w '%{http_code}' http://$HOST:$PORT/pageB.html)"

setsid nohup $SV -z -M -S --webdriver=7000 --pref accessibility_enabled=true "http://$HOST:$PORT/pageA.html" > main.log 2>&1 &
echo $! > main.pid
sleep 10
MAIN=$(cat main.pid)
echo "MAIN=$MAIN alive=$(kill -0 $MAIN 2>/dev/null && echo yes || echo no)"
kids() { ps --ppid $MAIN -o pid=,cmd= --no-headers 2>/dev/null | grep -- '--content-process' | awk '{print $1}' | sort -u | tr '\n' ' '; }
echo "content children: $(kids)"

J() { python3 -c "import sys,json;d=json.load(sys.stdin);print(eval(sys.argv[1]))" "$1"; }

R=$(curl -s -m 20 -X POST http://127.0.0.1:7000/session -H 'Content-Type: application/json' \
   -d '{"capabilities":{"alwaysMatch":{"browserName":"servo"}}}')
SID=$(printf '%s' "$R" | J 'd.get("value",{}).get("sessionId","")')
echo "SID=$SID"

get_title() { curl -s -m 10 "http://127.0.0.1:7000/session/$SID/title" | J 'd.get("value")' 2>/dev/null; }
wait_title() { local exp="$1" t=""; for k in $(seq 1 20); do t=$(get_title); [ "$t" = "$exp" ] && break; sleep 0.3; done; echo "$t"; }

T0=$(get_title); echo "title(after session) = $T0"

for i in 1 2 3 4 5; do
  B=$(kids)
  echo "===== round $i : content pids before = [$B]"
  for c in $B; do kill -9 $c 2>/dev/null; echo "  kill -9 $c -> rc=$?"; done
  sleep 0.5
  echo "  main alive after kill = $(kill -0 $MAIN 2>/dev/null && echo yes || echo no)"
  PAGE=$([ $((i % 2)) -eq 1 ] && echo pageB.html || echo pageA.html)
  EXP=$([ $PAGE = pageB.html ] && echo C3-B || echo C3-A)
  HS=$(date +%s%N)
  NR=$(curl -s -m 30 -o /tmp/nav_$i.out -w "%{http_code}" -X POST "http://127.0.0.1:7000/session/$SID/url" -H 'Content-Type: application/json' -d "{\"url\":\"http://$HOST:$PORT/$PAGE\"}")
  HE=$(date +%s%N)
  TT=$(wait_title "$EXP")
  A=$(kids)
  echo "  nav($PAGE) http=$NR nav_wall_ms=$(( (HE-HS)/1000000 )) title=[$TT] expect=[$EXP] $( [ "$TT" = "$EXP" ] && echo TITLE_OK || echo TITLE_BAD )"
  echo "  content pids after = [$A] $( [ -n "$A" ] && [ "$A" != "$B" ] && echo ROTATED || echo NO_ROTATION )"
  echo "  main alive = $(kill -0 $MAIN 2>/dev/null && echo yes || echo no)"
done

echo "===== final: main alive=$(kill -0 $MAIN 2>/dev/null && echo yes || echo no)"
echo "--- main.log (error lines):"; grep -E "ERROR|panic" main.log | tail -6
