#!/usr/bin/env python3
"""Gate 3 · zenith-pool 管理真实 Servo 内容子进程（WSL2/Linux）。

流程：
1. 以多进程模式启动 servo-bridge（ZENITH_CONTENT_WORKER 指向自身，ZENITH_POOL_REGISTRY 记录内容子进程 PID）；
2. navigate → 真实内容子进程拉起并注册 PID；
3. pool-ctl discover / rotate <pid> → 强杀真实内容进程、写 GAP_MARKER、producer_epoch 递增；
4. 再次 navigate → servo 重新拉起新的内容子进程（新 PID），页面仍加载完成；
5. bg-cli ingest pool-spool → gaps=1。
"""
import http.server
import json
import os
import shutil
import socketserver
import subprocess
import threading

PORT = 8793
ROOT = os.environ.get("E2E_ROOT", "/root/g3/real-worker")
BRIDGE = os.environ.get("SERVO_BRIDGE_BIN", "/root/g0c/target-linux/debug/servo-bridge")
MCP = os.environ.get("BROWSERD_MCP_BIN", "/root/g3/servo-core/target/debug/browserd-mcp")
POOL_CTL = os.environ.get("POOL_CTL_BIN", "/root/g3/servo-core/target/debug/pool-ctl")
BG_CLI = os.environ.get("BG_CLI_BIN", "/root/g3/browse-graph/target/debug/bg-cli")
HUMAN = "human-socketpair-token"
REGISTRY = os.path.join(ROOT, "content-workers.txt")
POOL_SPOOL = os.path.join(ROOT, "pool-spool")

shutil.rmtree(ROOT, ignore_errors=True)
os.makedirs(os.path.join(ROOT, "www"), exist_ok=True)
os.makedirs(POOL_SPOOL, exist_ok=True)
os.makedirs(os.path.join(ROOT, "graph"), exist_ok=True)
with open(os.path.join(ROOT, "www", "page.html"), "w") as f:
    f.write(
        "<!doctype html><html><head><title>Real Content Worker</title></head>"
        "<body><h1>真实内容子进程</h1><p>zenith-pool 管理 Servo Content Worker</p></body></html>"
    )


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
env["SERVO_BRIDGE_MULTIPROCESS"] = "1"
env["ZENITH_CONTENT_WORKER"] = BRIDGE
env["ZENITH_POOL_REGISTRY"] = REGISTRY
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
    print(f"[{method}] -> {line.strip()[:500]}")
    return json.loads(line)


def registry_pids():
    if not os.path.exists(REGISTRY):
        return []
    pids = []
    for line in open(REGISTRY):
        parts = line.split()
        if parts and parts[0].isdigit() and int(parts[0]) not in pids:
            pids.append(int(parts[0]))
    return pids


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
print("semantic nodes before rotate:", len(r.get("result", {}).get("nodes", [])))
pids_before = registry_pids()
print("registered content worker pids:", pids_before)

print("--- pool-ctl discover ---")
subprocess.run(
    [POOL_CTL, "--registry", REGISTRY, "--spool", POOL_SPOOL, "--stream", "pool-real", "--epoch", "1", "discover"],
    check=False,
)
epoch = 1
for pid in reversed(pids_before):
    print(f"--- pool-ctl rotate {pid} (epoch {epoch}) ---")
    subprocess.run(
        [POOL_CTL, "--registry", REGISTRY, "--spool", POOL_SPOOL, "--stream", "pool-real", "--epoch", str(epoch), "rotate", str(pid)],
        check=False,
    )
    epoch += 1

call(
    4,
    "navigate",
    {
        "_capability_token": HUMAN,
        "session_id": "human-s1",
        "url": f"http://127.0.0.1:{PORT}/page.html?after=rotate",
        "lease_epoch": 1,
        "request_id": "n2",
    },
)
# 内容进程死亡后 Servo 先显示 crash page（"Servo crashed!"），再次导航加载目标页
call(
    5,
    "navigate",
    {
        "_capability_token": HUMAN,
        "session_id": "human-s1",
        "url": f"http://127.0.0.1:{PORT}/page.html?after=rotate2",
        "lease_epoch": 1,
        "request_id": "n3",
    },
)
r = call(6, "semantic.get_tree", {"_capability_token": HUMAN, "session_id": "human-s1"})
print("semantic nodes after rotate:", len(r.get("result", {}).get("nodes", [])))
pids_after = registry_pids()
print("registered content worker pids after rotate:", pids_after)
print("new content worker spawned:", any(p not in pids_before for p in pids_after))

proc.stdin.close()
try:
    proc.wait(timeout=30)
except subprocess.TimeoutExpired:
    proc.kill()
stderr_file.close()
print("--- browserd-mcp stderr tail ---")
with open(stderr_path) as f:
    print(f.read()[-1500:])
httpd.shutdown()

print("--- bg-cli ingest pool-spool ---")
subprocess.run([BG_CLI, "--root", os.path.join(ROOT, "graph"), "ingest", POOL_SPOOL], check=False)
print("--- bg-cli gaps ---")
subprocess.run([BG_CLI, "--root", os.path.join(ROOT, "graph"), "gaps"], check=False)
print("--- bg-cli stats ---")
subprocess.run([BG_CLI, "--root", os.path.join(ROOT, "graph"), "stats"], check=False)
