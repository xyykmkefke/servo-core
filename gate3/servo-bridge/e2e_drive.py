#!/usr/bin/env python3
"""Gate 3 · browserd-mcp + servo-bridge + bg-cli 真实 Servo 端到端驱动（WSL2/Linux）。

用法：python3 e2e_drive.py [--multiprocess]
  --multiprocess 时设置 SERVO_BRIDGE_MULTIPROCESS=1，servo 以真实内容子进程运行。
"""
import http.server
import json
import os
import shutil
import socketserver
import subprocess
import sys
import threading

PORT = 8792
ROOT = os.environ.get("E2E_ROOT", "/root/g3/e2e")
BRIDGE = os.environ.get("SERVO_BRIDGE_BIN", "/root/g0c/target-linux/debug/servo-bridge")
MCP = os.environ.get("BROWSERD_MCP_BIN", "/root/g3/servo-core/target/debug/browserd-mcp")
BG_CLI = os.environ.get("BG_CLI_BIN", "/root/g3/browse-graph/target/debug/bg-cli")
HUMAN = "human-socketpair-token"
AGENT = "agent-pairing-issued-token"
MULTIPROCESS = "--multiprocess" in sys.argv

shutil.rmtree(ROOT, ignore_errors=True)
os.makedirs(os.path.join(ROOT, "www"), exist_ok=True)
os.makedirs(os.path.join(ROOT, "spool"), exist_ok=True)
os.makedirs(os.path.join(ROOT, "graph"), exist_ok=True)

page = """<!doctype html><html><head><title>Servo Bridge E2E</title></head>
<body><h1>真实 Servo 语义树</h1>
<p id="p">Servo 渲染管线与沙箱隔离 password=hunter2</p>
<button id="btn" onclick="document.body.insertAdjacentHTML('beforeend','<p id=after>clicked-by-step-action</p>')">Go</button>
<a href="/next.html">next</a></body></html>"""
with open(os.path.join(ROOT, "www", "page.html"), "w") as f:
    f.write(page)


class Handler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *a, **kw):
        super().__init__(*a, directory=os.path.join(ROOT, "www"), **kw)

    def log_message(self, *a):
        pass


socketserver.TCPServer.allow_reuse_address = True
httpd = socketserver.TCPServer(("127.0.0.1", PORT), Handler)
threading.Thread(target=httpd.serve_forever, daemon=True).start()

env = os.environ.copy()
env["BROWSERD_SERVO_BRIDGE"] = BRIDGE
env["BROWSERD_SPOOL"] = os.path.join(ROOT, "spool")
env["BROWSERD_STREAM"] = "mcp-e2e"
env["BROWSERD_WHITELIST"] = "agent-a7-s1"
if MULTIPROCESS:
    env["SERVO_BRIDGE_MULTIPROCESS"] = "1"
stderr_path = os.path.join(ROOT, "mcp-stderr.log")
stderr_file = open(stderr_path, "w")
proc = subprocess.Popen(
    [MCP],
    stdin=subprocess.PIPE,
    stdout=subprocess.PIPE,
    stderr=stderr_file,
    text=True,
    env=env,
)


def call(i, method, params):
    req = {"jsonrpc": "2.0", "id": i, "method": method, "params": params}
    proc.stdin.write(json.dumps(req) + "\n")
    proc.stdin.flush()
    line = proc.stdout.readline()
    print(f"[{method}] -> {line.strip()[:900]}")
    return json.loads(line)


call(1, "session.create", {"_capability_token": HUMAN, "session_id": "human-s1", "lease_epoch": 1, "request_id": "c1"})
call(
    2,
    "navigate",
    {
        "_capability_token": HUMAN,
        "session_id": "human-s1",
        "url": f"http://127.0.0.1:{PORT}/page.html",
        "lease_epoch": 1,
        "request_id": "n1",
    },
)
r = call(3, "semantic.get_tree", {"_capability_token": HUMAN, "session_id": "human-s1"})
nodes = r.get("result", {}).get("nodes", [])
print(f"semantic nodes: {len(nodes)}")
for n in nodes[:10]:
    print("  ", json.dumps(n, ensure_ascii=False))

# step_action：真实 WebView 中点击按钮 → DOM 变更 → 语义树出现新节点
call(
    4,
    "step_action",
    {
        "_capability_token": HUMAN,
        "session_id": "human-s1",
        "action": "click",
        "target": "#btn",
        "lease_epoch": 1,
        "request_id": "s1",
    },
)
r = call(5, "semantic.get_tree", {"_capability_token": HUMAN, "session_id": "human-s1"})
nodes2 = r.get("result", {}).get("nodes", [])
names2 = [n.get("name", "") for n in nodes2]
print(f"semantic nodes after click: {len(nodes2)}; has clicked-by-step-action = {any('clicked-by-step-action' in x for x in names2)}")

call(6, "spool.status", {"_capability_token": HUMAN})
proc.stdin.close()
try:
    proc.wait(timeout=30)
except subprocess.TimeoutExpired:
    proc.kill()
stderr_file.close()
print("--- browserd-mcp stderr tail ---")
with open(stderr_path) as f:
    print(f.read()[-3000:])
httpd.shutdown()

print("--- bg-cli ingest ---")
if os.path.exists(BG_CLI):
    subprocess.run([BG_CLI, "--root", os.path.join(ROOT, "graph"), "ingest", os.path.join(ROOT, "spool")], check=False)
    print("--- bg-cli search 语义树 ---")
    subprocess.run([BG_CLI, "--root", os.path.join(ROOT, "graph"), "search", "语义树"], check=False)
    print("--- bg-cli search hunter2 ---")
    subprocess.run([BG_CLI, "--root", os.path.join(ROOT, "graph"), "search", "hunter2"], check=False)
    print("--- bg-cli stats ---")
    subprocess.run([BG_CLI, "--root", os.path.join(ROOT, "graph"), "stats"], check=False)
else:
    print(f"bg-cli not found at {BG_CLI}; skipping Spool ingest/search/stats (set BG_CLI_BIN to enable)")
