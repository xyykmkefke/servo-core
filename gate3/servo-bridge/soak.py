#!/usr/bin/env python3
"""长时稳定性基线：循环驱动 browserd-mcp（→ servo-bridge 真实 WebView）执行 navigate + semantic.get_tree，
持续采样 browserd-mcp / servo-bridge 的 RSS 峰值与错误数，输出 JSON 汇总。

用法（WSL2）：
  SOAK_SECONDS=120 SERVO_BRIDGE_BIN=/root/g3/bin/servo-bridge \
  BROWSERD_MCP_BIN=/root/g3/bin/browserd-mcp \
  python3 soak.py

环境变量：
  SOAK_SECONDS      持续秒数（默认 120）
  SOAK_INTERVAL     每轮间隔秒数（默认 1.0）
  SOAK_OUT          汇总 JSON 输出路径（可选）
  SOAK_ROOT         工作目录（默认 /root/g3/soak）
  SOAK_PAGE_URL     目标页（默认本地生成页）
"""
import http.server
import json
import os
import shutil
import socketserver
import subprocess
import sys
import threading
import time

PORT = int(os.environ.get("SOAK_PORT", "8794"))
ROOT = os.environ.get("SOAK_ROOT", "/root/g3/soak")
BRIDGE = os.environ.get("SERVO_BRIDGE_BIN", "/root/g3/bin/servo-bridge")
MCP = os.environ.get("BROWSERD_MCP_BIN", "/root/g3/bin/browserd-mcp")
HUMAN = os.environ.get("BROWSERD_HUMAN_TOKEN", "human-socketpair-token")
SECONDS = float(os.environ.get("SOAK_SECONDS", "120"))
INTERVAL = float(os.environ.get("SOAK_INTERVAL", "1.0"))
OUT = os.environ.get("SOAK_OUT", "")
NAVIGATE = os.environ.get("SOAK_NAVIGATE", "1") != "0"

shutil.rmtree(ROOT, ignore_errors=True)
os.makedirs(os.path.join(ROOT, "www"), exist_ok=True)
os.makedirs(os.path.join(ROOT, "spool"), exist_ok=True)

PAGE = """<!doctype html><html><head><title>Soak Page</title></head>
<body><h1>长时稳定性基线</h1><p>navigate + semantic.get_tree 循环</p>
<button id="btn" onclick="document.getElementById('p').textContent='clicked'">Go</button>
<p id="p">idle</p></body></html>"""
with open(os.path.join(ROOT, "www", "page.html"), "w") as f:
    f.write(PAGE)


class Handler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *a, **kw):
        super().__init__(*a, directory=os.path.join(ROOT, "www"), **kw)

    def log_message(self, *a):
        pass


socketserver.TCPServer.allow_reuse_address = True
httpd = socketserver.TCPServer(("127.0.0.1", PORT), Handler)
threading.Thread(target=httpd.serve_forever, daemon=True).start()

PAGE_URL = os.environ.get("SOAK_PAGE_URL", f"http://127.0.0.1:{PORT}/page.html")

env = os.environ.copy()
env["BROWSERD_SERVO_BRIDGE"] = BRIDGE
env["BROWSERD_SPOOL"] = os.path.join(ROOT, "spool")
env["BROWSERD_STREAM"] = "mcp-soak"
stderr_file = open(os.path.join(ROOT, "mcp-stderr.log"), "w")
proc = subprocess.Popen(
    [MCP], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=stderr_file, text=True, env=env
)

_seq = [0]


def call(method, params, timeout=40):
    _seq[0] += 1
    req = {"jsonrpc": "2.0", "id": _seq[0], "method": method, "params": params}
    proc.stdin.write(json.dumps(req) + "\n")
    proc.stdin.flush()
    resp = json.loads(proc.stdout.readline())
    return resp


def ok(resp):
    return "result" in resp and not resp["result"].get("isError")


def rss_kb():
    """返回 {comm: rss_kb} 中 browserd-mcp / servo-bridge 的 RSS（/proc 采样）。"""
    out = subprocess.run(
        ["ps", "-eo", "pid,ppid,rss,comm"], capture_output=True, text=True, check=False
    ).stdout
    found = {}
    for line in out.splitlines()[1:]:
        parts = line.split(None, 3)
        if len(parts) < 4:
            continue
        pid, ppid, rss, comm = parts
        if comm in ("browserd-mcp", "servo-bridge") or "servo-bridge" in comm:
            key = "mcp" if "browserd" in comm else "bridge"
            found[key] = max(found.get(key, 0), int(rss))
    return found


session = "soak-human-s1"
r = call(
    "session.create",
    {"_capability_token": HUMAN, "session_id": session, "lease_epoch": 1, "request_id": "s0"},
)
if not ok(r):
    print("[soak] session.create failed:", json.dumps(r)[:400])
    sys.exit(1)

cycles = 0
errors = 0
nodes_last = 0
max_rss = {"mcp": 0, "bridge": 0}
rss_samples = []
timeline = []
start = time.time()
next_report = start + 10.0

while time.time() - start < SECONDS:
    if NAVIGATE or cycles == 0:
        r = call(
            "navigate",
            {
                "_capability_token": HUMAN,
                "session_id": session,
                "url": PAGE_URL,
                "lease_epoch": 1,
                "request_id": f"n{cycles}",
            },
        )
        if not ok(r):
            errors += 1
            print(f"[soak] cycle {cycles} navigate failed: {json.dumps(r)[:300]}")
    r2 = call("semantic.get_tree", {"_capability_token": HUMAN, "session_id": session})
    if not ok(r2):
        errors += 1
        print(f"[soak] cycle {cycles} semantic failed: {json.dumps(r2)[:300]}")
    else:
        nodes_last = len(r2["result"].get("nodes", []))
    cycles += 1
    snap = rss_kb()
    for k, v in snap.items():
        max_rss[k] = max(max_rss.get(k, 0), v)
    rss_samples.append(snap)
    now = time.time()
    if now >= next_report:
        print(
            f"[soak] t={now - start:.0f}s cycles={cycles} errors={errors} nodes={nodes_last} "
            f"rss_mcp={snap.get('mcp', 0)}KB rss_bridge={snap.get('bridge', 0)}KB",
            flush=True,
        )
        timeline.append(
            {
                "t": round(now - start, 1),
                "cycles": cycles,
                "mcp_kb": snap.get("mcp", 0),
                "bridge_kb": snap.get("bridge", 0),
            }
        )
        next_report = now + 10.0
    time.sleep(INTERVAL)

elapsed = time.time() - start
proc.stdin.close()
try:
    proc.wait(timeout=30)
except subprocess.TimeoutExpired:
    proc.kill()
stderr_file.close()
httpd.shutdown()

def rss_at(i):
    return rss_samples[i] if rss_samples else {}

first = rss_at(0)
last = rss_at(-1)
summary = {
    "seconds": round(elapsed, 1),
    "cycles": cycles,
    "errors": errors,
    "nodes_last": nodes_last,
    "rss_kb_first": first,
    "rss_kb_last": last,
    "rss_kb_max": max_rss,
    "rss_timeline": timeline,
    "navigate_each_cycle": NAVIGATE,
    "page_url": PAGE_URL,
}
if OUT:
    with open(OUT, "w") as f:
        json.dump(summary, f, ensure_ascii=False, indent=2)
print("[soak] summary:", json.dumps(summary, ensure_ascii=False))
print(
    f"SOAK_{'OK' if errors == 0 and cycles > 0 else 'FAIL'} cycles={cycles} errors={errors} "
    f"rss_mcp_max={max_rss.get('mcp', 0)}KB rss_bridge_max={max_rss.get('bridge', 0)}KB"
)
sys.exit(0 if errors == 0 and cycles > 0 else 1)
