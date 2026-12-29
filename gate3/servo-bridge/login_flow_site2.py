#!/usr/bin/env python3
"""Gate 3 · 第二个真实站点登录流程（demo.guru99.com 公开演示登录页，真实 form POST 提交）。

流程：navigate → 等 readyState complete → 填 #email / #passwd → 点 #SubmitLogin（form POST success.html）
     → 页面出现 `Successfully Logged in...`；随后用 bg-cli 校验 Spool 中无明文密码。

用法：python3 login_flow_site2.py
环境变量：E2E_ROOT / SERVO_BRIDGE_BIN / BROWSERD_MCP_BIN / BG_CLI_BIN（默认值同 e2e_drive.py）。
"""
import json
import os
import shutil
import subprocess
import sys
import time

ROOT = os.environ.get("E2E_ROOT", "/root/g3/e2e-login2")
BRIDGE = os.environ.get("SERVO_BRIDGE_BIN", "/root/g0c/target-linux/debug/servo-bridge")
MCP = os.environ.get("BROWSERD_MCP_BIN", "/root/g3/servo-core/target/debug/browserd-mcp")
BG_CLI = os.environ.get("BG_CLI_BIN", "/root/g3/browse-graph/target/debug/bg-cli")
HUMAN = "human-socketpair-token"
LOGIN_URL = "https://demo.guru99.com/test/login.html"
EMAIL = "test@example.com"
PASSWORD = "secret123"

shutil.rmtree(ROOT, ignore_errors=True)
os.makedirs(os.path.join(ROOT, "spool"), exist_ok=True)
os.makedirs(os.path.join(ROOT, "graph"), exist_ok=True)

env = os.environ.copy()
env["BROWSERD_SERVO_BRIDGE"] = BRIDGE
env["BROWSERD_SPOOL"] = os.path.join(ROOT, "spool")
env["BROWSERD_STREAM"] = "login-flow-site2"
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


def step(i, action, **kw):
    params = {
        "_capability_token": HUMAN,
        "session_id": "human-s1",
        "action": action,
        "lease_epoch": 1,
        "request_id": f"s{i}",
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
    if nav_result.get("title") or nav_result.get("url", "").startswith("https://demo.guru99.com"):
        break
    time.sleep(2)
for attempt in range(1, 31):
    r = step(20 + attempt, "evaluate", script="document.readyState")
    if str(r.get("result", {}).get("result", "")) == "complete":
        break
    step(60 + attempt, "wait", text="500")
step(3, "type", target="#email", text=EMAIL)
step(4, "type", target="#passwd", text=PASSWORD)
step(5, "click", target="#SubmitLogin")
step(6, "wait", text="4000")
result = ""
for attempt in range(1, 6):
    r = step(
        6 + attempt,
        "evaluate",
        script="document.title + ' | ' + location.href + ' | ' + (document.body ? document.body.innerText.slice(0, 200) : '')",
    )
    result = str(r.get("result", {}).get("result", ""))
    if "Successfully Logged in" in result:
        break
    step(10 + attempt, "wait", text="3000")
print("site2_result:", result)
login_ok = "Successfully Logged in" in result

proc.stdin.close()
try:
    proc.wait(timeout=30)
except subprocess.TimeoutExpired:
    proc.kill()
stderr_file.close()

print("--- bg-cli ingest ---")
subprocess.run([BG_CLI, "--root", os.path.join(ROOT, "graph"), "ingest", os.path.join(ROOT, "spool")], check=False)
print("--- bg-cli search secret123 ---")
r1 = subprocess.run(
    [BG_CLI, "--root", os.path.join(ROOT, "graph"), "search", PASSWORD],
    capture_output=True,
    text=True,
)
print(r1.stdout[-800:])
print("--- bg-cli search Successfully ---")
r2 = subprocess.run(
    [BG_CLI, "--root", os.path.join(ROOT, "graph"), "search", "Successfully"],
    capture_output=True,
    text=True,
)
print(r2.stdout[-800:])
leaked = "(no hits" not in r1.stdout
print("password_leaked_in_spool:", leaked)
ok = login_ok and not leaked
print("site2_login_ok:", ok)
sys.exit(0 if ok else 1)
