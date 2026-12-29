#!/usr/bin/env python3
"""Gate 3 · servo-bridge 真实表单控件交互端到端验证。

流程：
  1. `step_action type_keys` 逐字符真实键盘输入 → input.value 变化
  2. `step_action scroll_by` 真实 Scroll 事件 → window.scrollY 变化
  3. `step_action click_at` 点击 `<select>` → EmbedderControl(SelectElement) → `step_action select` 按 index / label 选择
"""
import http.server
import json
import os
import shutil
import socketserver
import subprocess
import threading

PORT = 8795
ROOT = os.environ.get("E2E_ROOT", "/root/g3/form-controls-e2e")
BRIDGE = os.environ.get("SERVO_BRIDGE_BIN", "/root/g0c/target-linux/debug/servo-bridge")
MCP = os.environ.get("BROWSERD_MCP_BIN", "/root/g3/servo-core/target/debug/browserd-mcp")
HUMAN = "human-socketpair-token"

shutil.rmtree(ROOT, ignore_errors=True)
os.makedirs(os.path.join(ROOT, "www"), exist_ok=True)
os.makedirs(os.path.join(ROOT, "spool"), exist_ok=True)

page = """<!doctype html><html><head><title>Form Controls</title>
<style>
body { margin: 0; height: 3000px; }
#q { position: absolute; left: 20px; top: 20px; width: 200px; height: 30px; }
#sel { position: absolute; left: 20px; top: 80px; width: 160px; height: 30px; }
</style></head>
<body>
<input id="q" type="text">
<select id="sel">
<option value="a">Alpha</option>
<option value="b">Beta</option>
<option value="c">Gamma</option>
</select>
</body></html>"""
with open(os.path.join(ROOT, "www", "form.html"), "w") as f:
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
env["BROWSERD_STREAM"] = "mcp-form-controls-e2e"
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
human(2, "navigate", url=f"http://127.0.0.1:{PORT}/form.html")

human(3, "step_action", action="type_keys", target="#q", text="abc")
typed_value = evaluate(4, "document.getElementById('q').value")
type_keys_ok = typed_value == "abc"
print(f"after type_keys: value={typed_value}")

human(5, "step_action", action="scroll_by", text="600")
human(6, "step_action", action="wait", text="300")
scroll_y = evaluate(7, "String(window.scrollY)")
scroll_by_ok = scroll_y not in ("", "0", "undefined")
print(f"after scroll_by: scrollY={scroll_y}")

human(8, "step_action", action="scroll_by", text="-600")
human(9, "step_action", action="wait", text="300")
scroll_back = evaluate(10, "String(window.scrollY)")
print(f"after scroll_by -600: scrollY={scroll_back}")

human(11, "step_action", action="click_at", target="80,95")
human(111, "step_action", action="click_at", target="80,95")
human(12, "step_action", action="select", target="1")
sel_value = evaluate(13, "document.getElementById('sel').value + '|' + document.getElementById('sel').selectedIndex")
select_index_ok = sel_value == "b|1"
print(f"after select index 1: {sel_value}")

human(14, "step_action", action="click_at", target="80,95")
human(15, "step_action", action="select", text="Gamma")
sel_value2 = evaluate(16, "document.getElementById('sel').value + '|' + document.getElementById('sel').selectedIndex")
select_label_ok = sel_value2 == "c|2"
print(f"after select label Gamma: {sel_value2}")

proc.stdin.close()
try:
    proc.wait(timeout=30)
except subprocess.TimeoutExpired:
    proc.kill()
stderr_file.close()
httpd.shutdown()

print(f"type_keys_ok: {type_keys_ok}")
print(f"scroll_by_ok: {scroll_by_ok}")
print(f"select_index_ok: {select_index_ok}")
print(f"select_label_ok: {select_label_ok}")
ok = type_keys_ok and scroll_by_ok and select_index_ok and select_label_ok
print(f"FORM_CONTROLS_EXIT={0 if ok else 1}")
