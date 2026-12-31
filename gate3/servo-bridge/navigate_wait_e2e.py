#!/usr/bin/env python3
"""servo-bridge navigate 等待策略回归：慢站提前返回 HeadParsed / 下一页回填上一页标题与正文。

场景：
  1. navigate 本地快页 A → title/text 是 A
  2. navigate 慢页 B（服务端延迟 3s）→ 必须等到 Complete 且 title/text 是 B（不再提前返回 HeadParsed）
  3. 立刻 navigate 快页 C → title/text 必须是 C（不再回填 B）
  4. 同 URL 重载 A → title/text 仍是 A，complete=true

用法（WSL2）：
  SERVO_BRIDGE_BIN=/root/g3/bin/servo-bridge BROWSERD_MCP_BIN=/root/g3/bin/browserd-mcp python3 navigate_wait_e2e.py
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

PORT = int(os.environ.get("NAVWAIT_PORT", "8795"))
ROOT = os.environ.get("NAVWAIT_ROOT", "/root/g3/navwait")
BRIDGE = os.environ.get("SERVO_BRIDGE_BIN", "/root/g3/bin/servo-bridge")
MCP = os.environ.get("BROWSERD_MCP_BIN", "/root/g3/bin/browserd-mcp")
HUMAN = os.environ.get("BROWSERD_HUMAN_TOKEN", "human-socketpair-token")

shutil.rmtree(ROOT, ignore_errors=True)
os.makedirs(os.path.join(ROOT, "www"), exist_ok=True)
os.makedirs(os.path.join(ROOT, "spool"), exist_ok=True)

PAGES = {
    "a.html": ("<title>Page A</title><h1>Page A</h1><p>alpha-body</p>", 0),
    "slow.html": ("<title>Slow Page B</title><h1>Slow Page B</h1><p>bravo-body</p>", 3),
    "c.html": ("<title>Page C</title><h1>Page C</h1><p>charlie-body</p>", 0),
}
for name, (body, _) in PAGES.items():
    with open(os.path.join(ROOT, "www", name), "w") as f:
        f.write(f"<!doctype html><html><head>{body}</head><body>{body}</body></html>")


class Handler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *a, **kw):
        super().__init__(*a, directory=os.path.join(ROOT, "www"), **kw)

    def do_GET(self):
        name = self.path.lstrip("/").split("?")[0]
        delay = PAGES.get(name, ("", 0))[1]
        if delay:
            time.sleep(delay)
        super().do_GET()

    def log_message(self, *a):
        pass


socketserver.TCPServer.allow_reuse_address = True
httpd = socketserver.TCPServer(("127.0.0.1", PORT), Handler)
threading.Thread(target=httpd.serve_forever, daemon=True).start()

env = os.environ.copy()
env["BROWSERD_SERVO_BRIDGE"] = BRIDGE
env["BROWSERD_SPOOL"] = os.path.join(ROOT, "spool")
env["BROWSERD_STREAM"] = "mcp-navwait"
stderr_file = open(os.path.join(ROOT, "mcp-stderr.log"), "w")
proc = subprocess.Popen(
    [MCP], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=stderr_file, text=True, env=env
)

_seq = [0]


def call(method, params):
    _seq[0] += 1
    req = {"jsonrpc": "2.0", "id": _seq[0], "method": method, "params": params}
    proc.stdin.write(json.dumps(req) + "\n")
    proc.stdin.flush()
    return json.loads(proc.stdout.readline())


def ok(resp):
    return "result" in resp and not resp["result"].get("isError")


session = "navwait-human-s1"
r = call(
    "session.create",
    {"_capability_token": HUMAN, "session_id": session, "lease_epoch": 1, "request_id": "s0"},
)
assert ok(r), f"session.create failed: {json.dumps(r)[:300]}"

failures = []


def navigate(name, expect_title, expect_text):
    t0 = time.time()
    r = call(
        "navigate",
        {
            "_capability_token": HUMAN,
            "session_id": session,
            "url": f"http://127.0.0.1:{PORT}/{name}",
            "lease_epoch": 1,
            "request_id": f"n-{name}-{int(t0 * 1000)}",
        },
    )
    dt = time.time() - t0
    if not ok(r):
        failures.append(f"{name}: rpc error {json.dumps(r)[:200]}")
        print(f"[navwait] {name} RPC_ERROR {json.dumps(r)[:200]}")
        return
    res = r["result"]
    title = res.get("title", "")
    status = res.get("load_status", "")
    complete = res.get("complete")
    tree = call("semantic.get_tree", {"_capability_token": HUMAN, "session_id": session})
    names = []
    if ok(tree):
        for n in tree["result"].get("nodes", []):
            names.append(n.get("name", ""))
            names.append(n.get("value", ""))
    joined = chr(10).join(names)
    text_has = expect_text in joined
    good = title == expect_title and text_has and status == "Complete" and complete is True
    print(
        f"[navwait] {name} dt={dt:.2f}s title={title!r} status={status} complete={complete} "
        f"text_has={text_has} ok={good}"
    )
    if not good:
        failures.append(
            f"{name}: title={title!r} status={status} complete={complete} tree={joined[:120]!r}"
        )


navigate("a.html", "Page A", "alpha-body")
navigate("slow.html", "Slow Page B", "bravo-body")
navigate("c.html", "Page C", "charlie-body")
navigate("a.html", "Page A", "alpha-body")

proc.stdin.close()
try:
    proc.wait(timeout=30)
except subprocess.TimeoutExpired:
    proc.kill()
stderr_file.close()
httpd.shutdown()

if failures:
    print("[navwait] FAILURES:")
    for f in failures:
        print("  -", f)
    print("NAVWAIT_FAIL")
    sys.exit(1)
print("NAVWAIT_OK")
