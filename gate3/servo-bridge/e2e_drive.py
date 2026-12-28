#!/usr/bin/env python3
"""Gate 3 · browserd-mcp + servo-bridge + bg-cli 真实 Servo 端到端驱动（WSL2/Linux）。"""
import http.server
import json
import os
import shutil
import socketserver
import subprocess
import threading

PORT = 8791
ROOT = "/root/g3/e2e"
BRIDGE = "/root/g0c/target-linux/debug/servo-bridge"
MCP = "/root/g3/servo-core/target/debug/browserd-mcp"
BG_CLI = "/root/g3/browse-graph/target/debug/bg-cli"
HUMAN = "human-socketpair-token"
AGENT = "agent-pairing-issued-token"

shutil.rmtree(ROOT, ignore_errors=True)
os.makedirs(ROOT + "/www", exist_ok=True)
os.makedirs(ROOT + "/spool", exist_ok=True)
os.makedirs(ROOT + "/graph", exist_ok=True)

page = """<!doctype html><html><head><title>Servo Bridge E2E</title></head>
<body><h1>真实 Servo 语义树</h1>
<p id="p">Servo 渲染管线与沙箱隔离 password=hunter2</p>
<button>Go</button><a href="/next.html">next</a></body></html>"""
with open(ROOT + "/www/page.html", "w") as f:
    f.write(page)


class Handler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *a, **kw):
        super().__init__(*a, directory=ROOT + "/www", **kw)

    def log_message(self, *a):
        pass


socketserver.TCPServer.allow_reuse_address = True
httpd = socketserver.TCPServer(("127.0.0.1", PORT), Handler)
threading.Thread(target=httpd.serve_forever, daemon=True).start()

env = os.environ.copy()
env["BROWSERD_SERVO_BRIDGE"] = BRIDGE
env["BROWSERD_SPOOL"] = ROOT + "/spool"
env["BROWSERD_STREAM"] = "mcp-e2e"
env["BROWSERD_WHITELIST"] = "agent-a7-s1"
proc = subprocess.Popen(
    [MCP],
    stdin=subprocess.PIPE,
    stdout=subprocess.PIPE,
    stderr=subprocess.PIPE,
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
call(4, "spool.status", {"_capability_token": HUMAN})
proc.stdin.close()
try:
    proc.wait(timeout=30)
except subprocess.TimeoutExpired:
    proc.kill()
print("--- browserd-mcp stderr tail ---")
print(proc.stderr.read()[-2000:])
httpd.shutdown()

print("--- bg-cli ingest ---")
subprocess.run([BG_CLI, "--root", ROOT + "/graph", "ingest", ROOT + "/spool"], check=False)
print("--- bg-cli search 语义树 ---")
subprocess.run([BG_CLI, "--root", ROOT + "/graph", "search", "语义树"], check=False)
print("--- bg-cli search hunter2 ---")
subprocess.run([BG_CLI, "--root", ROOT + "/graph", "search", "hunter2"], check=False)
print("--- bg-cli stats ---")
subprocess.run([BG_CLI, "--root", ROOT + "/graph", "stats"], check=False)
