#!/usr/bin/env python3
"""Gate 3 · 性能基线：navigate / semantic.get_tree 延迟（WSL2/Linux，真实 Servo WebView）。

对每个站点重复 3 次，记录 navigate 与 semantic.get_tree 的耗时（ms），输出每站中位数与总体 p50/p95。

用法：python3 perf_baseline.py [url ...]
"""
import json
import os
import shutil
import statistics
import subprocess
import sys
import time

ROOT = os.environ.get("E2E_ROOT", "/root/g3/perf-baseline")
BRIDGE = os.environ.get("SERVO_BRIDGE_BIN", "/root/g0c/target-linux/debug/servo-bridge")
MCP = os.environ.get("BROWSERD_MCP_BIN", "/root/g3/servo-core/target/debug/browserd-mcp")
HUMAN = "human-socketpair-token"
SITES = sys.argv[1:] or [
    "https://example.com",
    "https://docs.rs",
    "https://www.bing.com",
    "https://www.baidu.com",
    "https://practicetestautomation.com/practice-test-login/",
]
RUNS = 3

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
time.sleep(1)

nav_ms = []
tree_ms = []
per_site = []
req_id = 10
for url in SITES:
    site_nav = []
    site_tree = []
    for run in range(RUNS):
        req_id += 1
        t0 = time.perf_counter()
        r = call(
            req_id,
            "navigate",
            {
                "_capability_token": HUMAN,
                "session_id": "human-s1",
                "url": url,
                "lease_epoch": 1,
                "request_id": f"n{req_id}",
            },
        )
        nav = (time.perf_counter() - t0) * 1000.0
        req_id += 1
        t0 = time.perf_counter()
        tree = call(req_id, "semantic.get_tree", {"_capability_token": HUMAN, "session_id": "human-s1"})
        tree_lat = (time.perf_counter() - t0) * 1000.0
        nodes = tree.get("result", {}).get("nodes", [])
        site_nav.append(nav)
        site_tree.append(tree_lat)
        nav_ms.append(nav)
        tree_ms.append(tree_lat)
        print(
            f"{url} run={run + 1} ok={'error' not in r} nav_ms={nav:.1f} tree_ms={tree_lat:.1f} nodes={len(nodes)}",
            flush=True,
        )
    per_site.append(
        {
            "url": url,
            "nav_median_ms": round(statistics.median(site_nav), 1),
            "tree_median_ms": round(statistics.median(site_tree), 1),
        }
    )


def pct(values, p):
    s = sorted(values)
    idx = min(len(s) - 1, max(0, int(round((p / 100.0) * (len(s) - 1)))))
    return round(s[idx], 1)


summary = {
    "runs_per_site": RUNS,
    "sites": per_site,
    "navigate_ms": {"p50": pct(nav_ms, 50), "p95": pct(nav_ms, 95), "min": round(min(nav_ms), 1), "max": round(max(nav_ms), 1)},
    "semantic_tree_ms": {"p50": pct(tree_ms, 50), "p95": pct(tree_ms, 95), "min": round(min(tree_ms), 1), "max": round(max(tree_ms), 1)},
}
print("--- summary ---")
print(json.dumps(summary, ensure_ascii=False, indent=2))

proc.stdin.close()
try:
    proc.wait(timeout=30)
except subprocess.TimeoutExpired:
    proc.kill()
stderr_file.close()
