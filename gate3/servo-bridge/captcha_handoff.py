#!/usr/bin/env python3
"""Gate 3 · 验证码/挑战页人机共驾接管流程（本地 mock 挑战页，不自动求解验证码）。

流程：
  1. Agent-Owned 会话（域白名单 127.0.0.1）navigate 到含 CAPTCHA 的挑战页
  2. browserd-mcp 检测到挑战标记 → 会话挂起为 Handoff-Suspended（-32005）
  3. 人类 handoff.release → 会话恢复 Human-Owned（released=true, was_suspended=true）
  4. 人类 navigate 到挑战页并手动填写/提交（模拟人类完成验证）→ 页面显示 Verified

用法：python3 captcha_handoff.py
环境变量：E2E_ROOT / SERVO_BRIDGE_BIN / BROWSERD_MCP_BIN（默认值同 e2e_drive.py）。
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

PORT = 8793
ROOT = os.environ.get("E2E_ROOT", "/root/g3/e2e-captcha")
BRIDGE = os.environ.get("SERVO_BRIDGE_BIN", "/root/g0c/target-linux/debug/servo-bridge")
MCP = os.environ.get("BROWSERD_MCP_BIN", "/root/g3/servo-core/target/debug/browserd-mcp")
HUMAN = "human-socketpair-token"
AGENT = "agent-pairing-issued-token"
CAPTCHA_URL = f"http://127.0.0.1:{PORT}/captcha.html"

shutil.rmtree(ROOT, ignore_errors=True)
os.makedirs(os.path.join(ROOT, "www"), exist_ok=True)
os.makedirs(os.path.join(ROOT, "spool"), exist_ok=True)

page = """<!doctype html><html><head><title>Mock CAPTCHA Challenge</title></head>
<body><h1>Security check</h1>
<p>Please complete the CAPTCHA to continue. Verify you are human.</p>
<input id="captcha" type="text" placeholder="Enter code">
<button id="verify" onclick="document.getElementById('result').textContent = (document.getElementById('captcha').value === 'HUMAN-OK') ? 'Verified by human' : 'Wrong code'">Verify</button>
<p id="result">pending</p></body></html>"""
with open(os.path.join(ROOT, "www", "captcha.html"), "w") as f:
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
env["BROWSERD_STREAM"] = "captcha-handoff"
env["BROWSERD_WHITELIST"] = "agent-c1"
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


# 1. Agent-Owned 会话（域白名单 127.0.0.1）
call(
    1,
    "session.create",
    {
        "_capability_token": AGENT,
        "session_id": "agent-c1",
        "agent_id": "a7",
        "domains": ["127.0.0.1"],
        "lease_epoch": 1,
        "request_id": "c1",
    },
)
# 2. Agent navigate 到挑战页 → 检测到挑战 → Handoff-Suspended（-32005）
r = call(
    2,
    "navigate",
    {
        "_capability_token": AGENT,
        "session_id": "agent-c1",
        "url": CAPTCHA_URL,
        "lease_epoch": 1,
        "request_id": "n1",
    },
)
err = r.get("error", {})
suspended = err.get("code") == -32005 and "challenge detected" in str(err.get("message", ""))
print("suspended_by_challenge:", suspended)

# 3. session.list 可见 handoff_suspended
r = call(3, "session.list", {"_capability_token": HUMAN})
sessions = r.get("result", {}).get("sessions", [])
listed = next((s for s in sessions if s.get("session_id") == "agent-c1"), {})
print("listed handoff_suspended:", listed.get("handoff_suspended"))

# 4. 人类 handoff.release → 恢复 Human-Owned
r = call(4, "handoff.release", {"_capability_token": HUMAN, "session_id": "agent-c1"})
rel = r.get("result", {})
released = rel.get("released") is True and rel.get("was_suspended") is True and rel.get("owner") == "human"
print("released:", released)

# 5. 人类 navigate 到挑战页（Human-Owned 不触发挑战挂起）
r = call(
    5,
    "navigate",
    {
        "_capability_token": HUMAN,
        "session_id": "agent-c1",
        "url": CAPTCHA_URL,
        "lease_epoch": 1,
        "request_id": "n2",
    },
)
nav = r.get("result", {})
human_nav_ok = nav.get("navigated") is True and "CAPTCHA" in str(nav.get("title", ""))
print("human_nav_ok:", human_nav_ok, "title:", nav.get("title"))

# 6. 人类手动填写验证码并提交（模拟人类完成验证）
call(
    6,
    "step_action",
    {
        "_capability_token": HUMAN,
        "session_id": "agent-c1",
        "action": "type",
        "target": "#captcha",
        "text": "HUMAN-OK",
        "lease_epoch": 1,
        "request_id": "s1",
    },
)
call(
    7,
    "step_action",
    {
        "_capability_token": HUMAN,
        "session_id": "agent-c1",
        "action": "click",
        "target": "#verify",
        "lease_epoch": 1,
        "request_id": "s2",
    },
)
r = call(
    8,
    "step_action",
    {
        "_capability_token": HUMAN,
        "session_id": "agent-c1",
        "action": "evaluate",
        "script": "document.getElementById('result').textContent",
        "lease_epoch": 1,
        "request_id": "s3",
    },
)
result_text = str(r.get("result", {}).get("result", ""))
verified = "Verified by human" in result_text
print("verified_by_human:", verified, "result:", result_text)

ok = suspended and released and human_nav_ok and verified
print("captcha_handoff_ok:", ok)

proc.stdin.close()
try:
    proc.wait(timeout=30)
except subprocess.TimeoutExpired:
    proc.kill()
stderr_file.close()
httpd.shutdown()
sys.exit(0 if ok else 1)
