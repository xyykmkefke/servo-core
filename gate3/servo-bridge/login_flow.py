#!/usr/bin/env python3
"""Gate 3 · 真实站点登录流程（公开演示站 practicetestautomation.com，公开测试凭据 student / Password123）。

用法：python3 login_flow.py
环境变量：E2E_ROOT / SERVO_BRIDGE_BIN / BROWSERD_MCP_BIN（默认值同 e2e_drive.py）。
"""
import json
import os
import shutil
import subprocess
import sys
import time

ROOT = os.environ.get("E2E_ROOT", "/root/g3/e2e-login")
BRIDGE = os.environ.get("SERVO_BRIDGE_BIN", "/root/g0c/target-linux/debug/servo-bridge")
MCP = os.environ.get("BROWSERD_MCP_BIN", "/root/g3/servo-core/target/debug/browserd-mcp")
HUMAN = "human-socketpair-token"
LOGIN_URL = "https://practicetestautomation.com/practice-test-login/"

shutil.rmtree(ROOT, ignore_errors=True)
os.makedirs(os.path.join(ROOT, "spool"), exist_ok=True)

env = os.environ.copy()
env["BROWSERD_SERVO_BRIDGE"] = BRIDGE
env["BROWSERD_SPOOL"] = os.path.join(ROOT, "spool")
env["BROWSERD_STREAM"] = "login-flow"
env["BROWSERD_WHITELIST"] = "agent-a7-s1"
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
time.sleep(1)
nav = None
for attempt in range(1, 4):
    nav = call(
        2,
        "navigate",
        {
            "_capability_token": HUMAN,
            "session_id": "human-s1",
            "url": LOGIN_URL,
            "lease_epoch": 1,
            "request_id": f"n{attempt}",
        },
    )
    nav_result = nav.get("result", {})
    if nav_result.get("title") or nav_result.get("url", "").startswith("https://practicetestautomation.com"):
        break
    time.sleep(2)
for attempt in range(1, 151):
    r = call(
        20 + attempt,
        "step_action",
        {
            "_capability_token": HUMAN,
            "session_id": "human-s1",
            "action": "evaluate",
            "script": "(() => { const u = document.querySelector('#username'); const p = document.querySelector('#password'); const s = document.querySelector('#submit'); return (u && p && s && document.readyState === 'complete') ? 'ready' : 'pending'; })()",
            "lease_epoch": 1,
            "request_id": f"rs{attempt}",
        },
    )
    if str(r.get("result", {}).get("result", "")) == "ready":
        break
    call(
        1000 + attempt,
        "step_action",
        {
            "_capability_token": HUMAN,
            "session_id": "human-s1",
            "action": "wait",
            "text": "1000",
            "lease_epoch": 1,
            "request_id": f"rsw{attempt}",
        },
    )
call(
    3,
    "step_action",
    {
        "_capability_token": HUMAN,
        "session_id": "human-s1",
        "action": "type",
        "target": "#username",
        "text": "student",
        "lease_epoch": 1,
        "request_id": "s1",
    },
)
call(
    4,
    "step_action",
    {
        "_capability_token": HUMAN,
        "session_id": "human-s1",
        "action": "type",
        "target": "#password",
        "text": "Password123",
        "lease_epoch": 1,
        "request_id": "s2",
    },
)
call(
    5,
    "step_action",
    {
        "_capability_token": HUMAN,
        "session_id": "human-s1",
        "action": "click",
        "target": "#submit",
        "lease_epoch": 1,
        "request_id": "s3",
    },
)
call(
    6,
    "step_action",
    {
        "_capability_token": HUMAN,
        "session_id": "human-s1",
        "action": "wait",
        "text": "4000",
        "lease_epoch": 1,
        "request_id": "s4",
    },
)
result = ""
for attempt in range(1, 6):
    r = call(
        6 + attempt,
        "step_action",
        {
            "_capability_token": HUMAN,
            "session_id": "human-s1",
            "action": "evaluate",
            "script": "document.title + ' | ' + location.href + ' | ' + (document.body ? document.body.innerText.slice(0, 300) : '')",
            "lease_epoch": 1,
            "request_id": f"s5-{attempt}",
        },
    )
    result = r.get("result", {}).get("result", "")
    if "Logged In Successfully" in str(result) or "logged-in-successfully" in str(result):
        break
    call(
        500 + attempt,
        "step_action",
        {
            "_capability_token": HUMAN,
            "session_id": "human-s1",
            "action": "wait",
            "text": "3000",
            "lease_epoch": 1,
            "request_id": f"w{attempt}",
        },
    )
print("login_result:", result)
ok = "Logged In Successfully" in str(result) or "logged-in-successfully" in str(result)
print("login_ok:", ok)
proc.stdin.close()
try:
    proc.wait(timeout=30)
except subprocess.TimeoutExpired:
    proc.kill()
stderr_file.close()
sys.exit(0 if ok else 1)
