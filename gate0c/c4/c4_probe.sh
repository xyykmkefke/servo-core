#!/bin/bash
# Gate 0c C4 探针：预热备用池 + 独立 GET 导航边界热轮换（真 Servo, N=20 轮）
set -u
BASE=/root/g0c/c3/c4run
SV=/root/g0c/target-linux/debug/servoshell
PORT=8124
HOST=c4.test
N=${1:-20}

pkill -9 -f "servoshell -z -M -S" 2>/dev/null; pkill -9 -f "http.server $PORT" 2>/dev/null; sleep 1
rm -rf $BASE; mkdir -p $BASE/www; cd $BASE
printf '<!doctype html><html><head><title>C4-0</title></head><body><h1>c4 page 0</h1></body></html>' > www/page0.html
for i in $(seq 1 $N); do
  printf '<!doctype html><html><head><title>C4-%d</title></head><body><h1>c4 page %d</h1><p>%s</p></body></html>' $i $i "$(printf 'x%.0s' $(seq 1 $((i*50))))" > www/page$i.html
done
grep -q " $HOST\$" /etc/hosts || echo "127.0.0.1 $HOST" >> /etc/hosts
(cd www && setsid nohup python3 -m http.server $PORT --bind 127.0.0.1 > ../http.log 2>&1 &)
sleep 1

GATE0C_C4_STANDBY=1 GATE0C_SEMANTIC_DUMP=$BASE/sem.txt setsid nohup $SV -z -M -S --webdriver=7000 --pref accessibility_enabled=true "http://$HOST:$PORT/page0.html" > main.log 2>&1 &
echo $! > main.pid
sleep 12
MAIN=$(cat main.pid)
kids() { ps --ppid $MAIN -o pid= --no-headers 2>/dev/null | sort -n | tr '\n' ' ' | sed 's/  */ /g;s/^ //;s/ $//'; }
J() { python3 -c "import sys,json;d=json.load(sys.stdin);print(eval(sys.argv[1]))" "$1"; }
echo "MAIN=$MAIN alive=$(kill -0 $MAIN 2>/dev/null && echo yes || echo no) kids=[$(kids)]"
echo "prewarm lines: $(grep -c '^\[c4\] pre-warmed' main.log)  took lines: $(grep -c '^\[c4\] took a standby' main.log)"

R=$(curl -s -m 20 -X POST http://127.0.0.1:7000/session -H 'Content-Type: application/json' -d '{"capabilities":{"alwaysMatch":{"browserName":"servo"}}}')
SID=$(printf '%s' "$R" | J 'd.get("value",{}).get("sessionId","")')
echo "SID=$SID"
get_title() { curl -s -m 10 "http://127.0.0.1:7000/session/$SID/title" | J 'd.get("value")' 2>/dev/null; }
echo "title(init)=$(get_title)"

set -- $(kids); ACTIVE=${1:-}; STBY=${2:-}
echo "init ACTIVE=$ACTIVE STBY=$STBY"

echo "round,active_killed,standby_pid,kill_rc,nav_http,nav_ms,title_ok,children_after,sem_nodes,page_bytes,main_alive" > c4_table.csv
for i in $(seq 1 $N); do
  : > $BASE/sem.txt
  kill -9 $ACTIVE 2>/dev/null; KR=$?
  sleep 0.05
  HS=$(date +%s%N)
  NR=$(curl -s -m 30 -o /tmp/c4nav_$i.out -w "%{http_code}" -X POST "http://127.0.0.1:7000/session/$SID/url" -H 'Content-Type: application/json' -d "{\"url\":\"http://$HOST:$PORT/page$i.html\"}")
  T=""; for k in $(seq 1 50); do T=$(get_title); [ "$T" = "C4-$i" ] && break; sleep 0.02; done
  HE=$(date +%s%N); MS=$(( (HE-HS)/1000000 ))
  TOK=$([ "$T" = "C4-$i" ] && echo 1 || echo 0)
  K2=$(kids)
  NEWSTBY=""
  for p in $K2; do [ "$p" != "$STBY" ] && NEWSTBY=$p; done
  SN=$(grep -c '^NODE ' $BASE/sem.txt 2>/dev/null || true)
  PB=$(curl -s -m 5 "http://$HOST:$PORT/page$i.html" | wc -c)
  MA=$(kill -0 $MAIN 2>/dev/null && echo 1 || echo 0)
  echo "$i,$ACTIVE,$STBY,$KR,$NR,$MS,$TOK,[$K2],$SN,$PB,$MA" >> c4_table.csv
  echo "round $i: killed=$ACTIVE stby_was=$STBY rc=$KR http=$NR ms=$MS title_ok=$TOK kids=[$K2] sem=$SN bytes=$PB main=$MA"
  ACTIVE=$STBY; STBY=$NEWSTBY
done
echo "--- summary:"
echo "c4 lines: prewarmed=$(grep -c '^\[c4\] pre-warmed' main.log) took=$(grep -c '^\[c4\] took a standby' main.log)"
echo "final main alive=$(kill -0 $MAIN 2>/dev/null && echo yes || echo no)"
echo "--- ms:"; awk -F, 'NR>1{print $6}' c4_table.csv | sort -n | awk '{a[NR]=$1} END{print "n="NR" min="a[1]" p50="a[int((NR+1)/2)]" p95="a[int((NR*95+99)/100)]" max="a[NR]}'
echo "--- title_ok:"; awk -F, 'NR>1{print $7}' c4_table.csv | sort | uniq -c
echo "--- main.log err/panic:"; grep -E "ERROR|panic|panicked" main.log | tail -5 | cut -c1-200
