#!/usr/bin/env python3
"""Agent 接入示例：用 browserd-mcp 的 stdio JSON-RPC 2.0 完成一次完整的 Agent 流程。

流程：
  1. Agent 创建白名单会话（domains 限定 127.0.0.1）
  2. navigate 本地页面 → semantic.get_tree（脱敏后语义树）
  3. step_action click 按钮 → 语义树出现新节点
  4. 越域导航触发出口 PEP：-32007 + Handoff-Suspended；人类 handoff.release 接管
  5. 人类 audit.tail / spool.status；bg-cli ingest + search 校验脱敏 Spool 闭环

用法（WSL2）：
  SERVO_BRIDGE_BIN=/root/g3/bin/servo-bridge \
  BROWSERD_MCP_BIN=/root/g3/bin/browserd-mcp \
  BG_CLI_BIN=/root/g3/bin/bg-cli \
  python3 agent_quickstart.py
"""
import http.server
import json
import os
import shutil
import socketserver
import subprocess
import sys
import threading

PORT = int(os.environ.get("AGENT_QUICKSTART_PORT", "8793"))
ROOT = os.environ.get("AGENT_QUICKSTART_ROOT", "/root/g3/agent-quickstart")
BRIDGE = os.environ.get("SERVO_BRIDGE_BIN", "/root/g3/bin/servo-bridge")
MCP = os.environ.get("BROWSERD_MCP_BIN", "/root/g3/bin/browserd-mcp")
BG_CLI = os.environ.get("BG_CLI_BIN", "/root/g3/bin/bg-cli")
HUMAN = os.environ.get("BROWSERD_HUMAN_TOKEN", "human-socketpair-token")
AGENT = os.environ.get("BROWSERD_AGENT_TOKEN", "agent-pairing-issued-token")
AGENT_SESSION = os.environ.get("BROWSERD_WHITELIST", "agent-a7-s1").split(",")[0].strip()
AGENT_ID = os.environ.get("BROWSERD_AGENT_ID", "a7")

shutil.rmtree(ROOT, ignore_errors=True)
os.makedirs(os.path.join(ROOT, "www"), exist_ok=True)
os.makedirs(os.path.join(ROOT, "spool"), exist_ok=True)
os.makedirs(os.path.join(ROOT, "graph"), exist_ok=True)

PAGE = """<!doctype html><html><head><title>Agent Quickstart</title></head>
<body><h1>Agent 接入示例</h1>
<p id="p">语义树与脱敏演示 password=hunter2</p>
<button id="btn" onclick="document.body.insertAdjacentHTML('beforeend','<p id=after>clicked-by-agent</p>')">Go</button>
</body></html>"""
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

env = os.environ.copy()
env["BROWSERD_SERVO_BRIDGE"] = BRIDGE
env["BROWSERD_SPOOL"] = os.path.join(ROOT, "spool")
env["BROWSERD_STREAM"] = "mcp-quickstart"
env["BROWSERD_WHITELIST"] = AGENT_SESSION
stderr_file = open(os.path.join(ROOT, "mcp-stderr.log"), "w")
proc = subprocess.Popen(
    [MCP], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=stderr_file, text=True, env=env
)

_seq = [0]


def call(method, params, quiet=False):
    _seq[0] += 1
    req = {"jsonrpc": "2.0", "id": _seq[0], "method": method, "params": params}
    proc.stdin.write(json.dumps(req) + "\n")
    proc.stdin.flush()
    resp = json.loads(proc.stdout.readline())
    if not quiet:
        print(f"[{method}] -> {json.dumps(resp, ensure_ascii=False)[:300]}")
    return resp


def ok(resp):
    return "result" in resp and not resp["result"].get("isError")


# 1. Agent 创建白名单会话
r = call(
    "session.create",
    {
        "_capability_token": AGENT,
        "session_id": AGENT_SESSION,
        "agent_id": AGENT_ID,
        "domains": ["127.0.0.1"],
        "lease_epoch": 1,
        "request_id": "c1",
    },
)
epoch = r["result"]["lease_epoch"]
assert ok(r), "session.create failed"

# 2. navigate + semantic.get_tree
r = call(
    "navigate",
    {
        "_capability_token": AGENT,
        "session_id": AGENT_SESSION,
        "url": f"http://127.0.0.1:{PORT}/page.html",
        "lease_epoch": epoch,
        "request_id": "n1",
    },
)
assert ok(r), "navigate failed"
epoch = r["result"].get("lease_epoch", epoch)
r = call("semantic.get_tree", {"_capability_token": AGENT, "session_id": AGENT_SESSION})
nodes = r["result"]["nodes"]
names = [n.get("name", "") for n in nodes]
print(f"semantic nodes: {len(nodes)}; redacted={any('[REDACTED]' in x for x in names)}; leaked={any('hunter2' in x for x in names)}")
assert ok(r) and not any("hunter2" in x for x in names), "semantic tree leaked secret"

# 3. step_action click → 语义树出现新节点
r = call(
    "step_action",
    {
        "_capability_token": AGENT,
        "session_id": AGENT_SESSION,
        "action": "click",
        "target": "#btn",
        "lease_epoch": epoch,
        "request_id": "s1",
    },
)
assert ok(r), "step_action click failed"
r = call("semantic.get_tree", {"_capability_token": AGENT, "session_id": AGENT_SESSION})
names2 = [n.get("name", "") for n in r["result"]["nodes"]]
clicked = any("clicked-by-agent" in x for x in names2)
print(f"semantic nodes after click: {len(names2)}; has clicked-by-agent={clicked}")
assert clicked, "click did not take effect"

# 4. 越域导航 → 出口 PEP：-32007 + Handoff-Suspended；人类 handoff.release
r = call(
    "navigate",
    {
        "_capability_token": AGENT,
        "session_id": AGENT_SESSION,
        "url": "http://example.com/not-in-whitelist",
        "lease_epoch": epoch,
        "request_id": "n2",
    },
)
err = r.get("error", {})
print(f"egress PEP: code={err.get('code')} message={err.get('message', '')[:80]}")
assert err.get("code") == -32007, "expected -32007 egress PEP"
r = call(
    "handoff.release",
    {"_capability_token": HUMAN, "session_id": AGENT_SESSION, "lease_epoch": epoch, "request_id": "h1"},
)
print(f"handoff.release: released={r['result'].get('released')} was_suspended={r['result'].get('was_suspended')}")
assert ok(r) and r["result"].get("released") is True

# 5. 人类侧审计与 Spool 状态
call("audit.tail", {"_capability_token": HUMAN, "limit": 5}, quiet=True)
r = call("spool.status", {"_capability_token": HUMAN})
print(f"spool.status: next_seq={r['result'].get('next_seq')} events={r['result'].get('events')}")

proc.stdin.close()
try:
    proc.wait(timeout=30)
except subprocess.TimeoutExpired:
    proc.kill()
stderr_file.close()
httpd.shutdown()

# 6. bg-cli ingest + search：脱敏 Spool 闭环
if os.path.exists(BG_CLI):
    graph = os.path.join(ROOT, "graph")
    spool = os.path.join(ROOT, "spool")
    subprocess.run([BG_CLI, "--root", graph, "ingest", spool], check=False)
    subprocess.run([BG_CLI, "--root", graph, "search", "语义树"], check=False)
    subprocess.run([BG_CLI, "--root", graph, "search", "hunter2"], check=False)
    subprocess.run([BG_CLI, "--root", graph, "stats"], check=False)

print("AGENT_QUICKSTART_OK")
