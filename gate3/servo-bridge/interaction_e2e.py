#!/usr/bin/env python3
"""Gate 3 · servo-bridge 真实鼠标/滚轮/历史导航端到端验证。

流程：
  1. `step_action click_at` 在按钮坐标注入真实 MouseButton Down/Up → onclick 生效
  2. `step_action hover` 注入 MouseMove → onmouseover 生效
  3. `step_action wheel` 注入 Wheel 事件 → window.scrollY 变化
  4. `step_action back` / `forward` / `reload` → 真实会话历史与重载
"""
import http.server
import json
import os
import shutil
import socketserver
import subprocess
import threading

PORT = 8794
ROOT = os.environ.get("E2E_ROOT", "/root/g3/interaction-e2e")
BRIDGE = os.environ.get("SERVO_BRIDGE_BIN", "/root/g0c/target-linux/debug/servo-bridge")
MCP = os.environ.get("BROWSERD_MCP_BIN", "/root/g3/servo-core/target/debug/browserd-mcp")
HUMAN = "human-socketpair-token"

shutil.rmtree(ROOT, ignore_errors=True)
os.makedirs(os.path.join(ROOT, "www"), exist_ok=True)
os.makedirs(os.path.join(ROOT, "spool"), exist_ok=True)

page_a = """<!doctype html><html><head><title>Page A</title>
<style>
body { margin: 0; height: 3000px; }
#btn { position: absolute; left: 20px; top: 20px; width: 120px; height: 40px; }
#hover { position: absolute; left: 20px; top: 80px; width: 200px; height: 40px; background: #eee; }
#out { position: absolute; left: 20px; top: 140px; }
#to-b { position: absolute; left: 20px; top: 200px; }
</style></head>
<body>
<button id="btn" onclick="document.getElementById('out').textContent='real-click'">Click</button>
<div id="hover" onmouseover="document.getElementById('out').textContent='hovered'">hover me</div>
<p id="out">none</p>
<a id="to-b" href="/b.html">to B</a>
</body></html>"""
page_b = """<!doctype html><html><head><title>Page B</title></head>
<body><h1>Page B</h1></body></html>"""
with open(os.path.join(ROOT, "www", "a.html"), "w") as f:
    f.write(page_a)
with open(os.path.join(ROOT, "www", "b.html"), "w") as f:
    f.write(page_b)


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
env["BROWSERD_STREAM"] = "mcp-interaction-e2e"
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


def human(i, method, **kw):
    params = {"_capability_token": HUMAN, "session_id": "human-s1", "lease_epoch": 1, "request_id": f"r{i}"}
    params.update(kw)
    return call(i, method, params)


def evaluate(i, script):
    r = human(i, "step_action", action="evaluate", script=script)
    return r.get("result", {}).get("result", "")


human(1, "session.create")
human(2, "navigate", url=f"http://127.0.0.1:{PORT}/a.html")

human(3, "step_action", action="click_at", target="80,40")
out_click = evaluate(4, "document.getElementById('out').textContent")
click_at_ok = out_click == "real-click"
print(f"after click_at: {out_click}")

human(5, "step_action", action="hover", target="120,100")
out_hover = evaluate(6, "document.getElementById('out').textContent")
hover_ok = out_hover == "hovered"
print(f"after hover: {out_hover}")

human(7, "step_action", action="wheel", target="400,300", text="-600")
human(8, "step_action", action="wait", text="300")
scroll_y = evaluate(9, "String(window.scrollY)")
wheel_ok = scroll_y not in ("", "0", "undefined")
print(f"after wheel: scrollY={scroll_y}")

human(10, "navigate", url=f"http://127.0.0.1:{PORT}/b.html")
title_b = evaluate(11, "document.title")
human(12, "step_action", action="back")
title_back = evaluate(13, "document.title")
back_ok = title_b == "Page B" and title_back == "Page A"
print(f"back: {title_b} -> {title_back}")

human(14, "step_action", action="forward")
title_fwd = evaluate(15, "document.title")
forward_ok = title_fwd == "Page B"
print(f"forward: {title_fwd}")

evaluate(16, "window.__marker = 'x'; 'set'")
human(17, "step_action", action="reload")
marker_after = evaluate(18, "String(window.__marker)")
reload_ok = marker_after == "undefined"
print(f"after reload: window.__marker={marker_after}")

proc.stdin.close()
try:
    proc.wait(timeout=30)
except subprocess.TimeoutExpired:
    proc.kill()
stderr_file.close()
httpd.shutdown()

print(f"click_at_ok: {click_at_ok}")
print(f"hover_ok: {hover_ok}")
print(f"wheel_ok: {wheel_ok}")
print(f"back_ok: {back_ok}")
print(f"forward_ok: {forward_ok}")
print(f"reload_ok: {reload_ok}")
ok = click_at_ok and hover_ok and wheel_ok and back_ok and forward_ok and reload_ok
print(f"INTERACTION_EXIT={0 if ok else 1}")
