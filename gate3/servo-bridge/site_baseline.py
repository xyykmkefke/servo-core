#!/usr/bin/env python3
"""Gate 3 · 常访问站点公开页基线（WSL2/Linux，真实 Servo WebView）。

对每个站点记录：load_status、title、正文长度、语义树节点数、登录/挑战标记命中情况。
说明：真实登录/验证码流程需要账号凭据与人工交互，本脚本只记录公开落地页基线。
"""
import json
import os
import shutil
import subprocess
import sys

ROOT = "/root/g3/site-baseline"
BRIDGE = "/root/g0c/target-linux/debug/servo-bridge"
MCP = "/root/g3/servo-core/target/debug/browserd-mcp"
HUMAN = "human-socketpair-token"
SITES = sys.argv[1:] or [
    "https://docs.rs",
    "https://www.baidu.com",
    "https://www.bing.com",
    "https://example.com",
]
MARKERS = ["登录", "Sign in", "sign in", "验证码", "captcha", "challenge", "人机验证", "Verify"]

shutil.rmtree(ROOT, ignore_errors=True)
os.makedirs(ROOT, exist_ok=True)
env = os.environ.copy()
env["BROWSERD_SERVO_BRIDGE"] = BRIDGE
stderr_path = ROOT + "/mcp-stderr.log"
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
    return json.loads(line)


call(1, "session.create", {"_capability_token": HUMAN, "session_id": "human-s1", "lease_epoch": 1, "request_id": "c1"})
results = []
for idx, url in enumerate(SITES, start=2):
    r = call(
        idx,
        "navigate",
        {
            "_capability_token": HUMAN,
            "session_id": "human-s1",
            "url": url,
            "lease_epoch": 1,
            "request_id": f"n{idx}",
        },
    )
    res = r.get("result", {})
    tree = call(100 + idx, "semantic.get_tree", {"_capability_token": HUMAN, "session_id": "human-s1"})
    nodes = tree.get("result", {}).get("nodes", [])
    names = " ".join(n.get("name", "") for n in nodes)
    hits = [m for m in MARKERS if m in names]
    row = {
        "url": url,
        "ok": "error" not in r,
        "load_status": res.get("load_status"),
        "title": res.get("title"),
        "semantic_nodes": len(nodes),
        "login_or_challenge_markers": hits,
    }
    results.append(row)
    print(json.dumps(row, ensure_ascii=False))

proc.stdin.close()
try:
    proc.wait(timeout=30)
except subprocess.TimeoutExpired:
    proc.kill()
stderr_file.close()
print("--- summary ---")
print(json.dumps(results, ensure_ascii=False, indent=2))
