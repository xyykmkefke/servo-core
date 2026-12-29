#!/usr/bin/env python3
"""Gate 3 · 真实站点登录后登出流程（practicetestautomation.com，公开演示站）。

流程：登录 → `Logged In Successfully` → 点击页面 `Log out` 链接 → 回到登录页。

用法：python3 logout_flow.py
环境变量：E2E_ROOT / SERVO_BRIDGE_BIN / BROWSERD_MCP_BIN（默认值同 e2e_drive.py）。
"""
import json
import os
import shutil
import subprocess
import sys
import time

ROOT = os.environ.get("E2E_ROOT", "/root/g3/e2e-logout")
BRIDGE = os.environ.get("SERVO_BRIDGE_BIN", "/root/g0c/target-linux/debug/servo-bridge")
MCP = os.environ.get("BROWSERD_MCP_BIN", "/root/g3/servo-core/target/debug/browserd-mcp")
HUMAN = "human-socketpair-token"
LOGIN_URL = "https://practicetestautomation.com/practice-test-login/"

shutil.rmtree(ROOT, ignore_errors=True)
os.makedirs(os.path.join(ROOT, "spool"), exist_ok=True)

env = os.environ.copy()
env["BROWSERD_SERVO_BRIDGE"] = BRIDGE
env["BROWSERD_SPOOL"] = os.path.join(ROOT, "spool")
env["BROWSERD_STREAM"] = "logout-flow"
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


_req_counter = 0


def step(i, action, **kw):
    global _req_counter
    _req_counter += 1
    params = {
        "_capability_token": HUMAN,
        "session_id": "human-s1",
        "action": action,
        "lease_epoch": 1,
        "request_id": f"l{_req_counter}",
    }
    params.update(kw)
    return call(i, "step_action", params)


call(1, "session.create", {"_capability_token": HUMAN, "session_id": "human-s1", "lease_epoch": 1, "request_id": "c1"})
time.sleep(1)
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
    r = step(
        20 + attempt,
        "evaluate",
        script="(() => { const u = document.querySelector('#username'); const p = document.querySelector('#password'); const s = document.querySelector('#submit'); return (u && p && s && document.readyState === 'complete') ? 'ready' : 'pending'; })()",
    )
    if str(r.get("result", {}).get("result", "")) == "ready":
        break
    step(2000 + attempt, "wait", text="1000")
step(3, "type", target="#username", text="student")
step(4, "type", target="#password", text="Password123")
step(5, "click", target="#submit")
step(6, "wait", text="4000")
login_result = ""
for attempt in range(1, 6):
    r = step(
        6 + attempt,
        "evaluate",
        script="document.title + ' | ' + location.href + ' | ' + (document.body ? document.body.innerText.slice(0, 120) : '')",
    )
    login_result = str(r.get("result", {}).get("result", ""))
    if "Logged In Successfully" in login_result or "logged-in-successfully" in login_result:
        break
    step(50 + attempt, "wait", text="3000")
print("login_result:", login_result)
logged_in = "Logged In Successfully" in login_result or "logged-in-successfully" in login_result

step(
    30,
    "evaluate",
    script="(() => { const a = Array.from(document.querySelectorAll('a')).find(x => x.textContent.trim() === 'Log out'); if (!a) return 'not-found'; a.click(); return 'clicked-logout'; })()",
)
step(31, "wait", text="4000")
logout_result = ""
for attempt in range(1, 6):
    r = step(
        31 + attempt,
        "evaluate",
        script="document.title + ' | ' + location.href + ' | ' + (document.body ? document.body.innerText.slice(0, 120) : '')",
    )
    logout_result = str(r.get("result", {}).get("result", ""))
    if "practice-test-login" in logout_result and "Test Login" in logout_result:
        break
    step(40 + attempt, "wait", text="3000")
print("logout_result:", logout_result)
logged_out = "practice-test-login" in logout_result and "Test Login" in logout_result

ok = logged_in and logged_out
print("logout_ok:", ok)
proc.stdin.close()
try:
    proc.wait(timeout=30)
except subprocess.TimeoutExpired:
    proc.kill()
stderr_file.close()
sys.exit(0 if ok else 1)
