#!/usr/bin/env python3
"""Gate 3 · servo-bridge 真实键盘事件（key/press）与截图（session.screenshot）端到端验证。

流程：
  1. 本地表单页 → step_action type 填入 #q → step_action key Enter → 表单 GET 提交到 /submitted.html?q=hello
  2. 返回表单页 → step_action key a + Control → keydown 监听记录 `keydown:a+ctrl`
  3. session.screenshot → 返回 PNG（校验魔数、尺寸、非空像素）并落盘
"""
import base64
import http.server
import json
import os
import shutil
import socketserver
import subprocess
import threading

PORT = 8793
ROOT = os.environ.get("E2E_ROOT", "/root/g3/key-e2e")
BRIDGE = os.environ.get("SERVO_BRIDGE_BIN", "/root/g0c/target-linux/debug/servo-bridge")
MCP = os.environ.get("BROWSERD_MCP_BIN", "/root/g3/servo-core/target/debug/browserd-mcp")
HUMAN = "human-socketpair-token"

shutil.rmtree(ROOT, ignore_errors=True)
os.makedirs(os.path.join(ROOT, "www"), exist_ok=True)
os.makedirs(os.path.join(ROOT, "spool"), exist_ok=True)

form_page = """<!doctype html><html><head><title>Key E2E</title></head>
<body><h1>键盘与截图</h1>
<form action="/submitted.html" method="get">
<input id="q" name="q" type="text">
<button id="go" type="submit">Go</button>
</form>
<p id="keylog">none</p>
<script>
document.addEventListener('keydown', function(e){
  document.getElementById('keylog').textContent = 'keydown:' + e.key + (e.ctrlKey ? '+ctrl' : '');
});
</script>
</body></html>"""
submitted_page = """<!doctype html><html><head><title>Submitted</title></head>
<body><h1>submitted</h1><p id="echo"></p>
<script>document.getElementById('echo').textContent = location.search;</script>
</body></html>"""
with open(os.path.join(ROOT, "www", "form.html"), "w") as f:
    f.write(form_page)
with open(os.path.join(ROOT, "www", "submitted.html"), "w") as f:
    f.write(submitted_page)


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
env["BROWSERD_STREAM"] = "mcp-key-e2e"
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
    print(f"[{method}] -> {line.strip()[:600]}")
    return json.loads(line)


def human(i, method, **kw):
    params = {"_capability_token": HUMAN, "session_id": "human-s1", "lease_epoch": 1, "request_id": f"r{i}"}
    params.update(kw)
    return call(i, method, params)


human(1, "session.create")
human(2, "navigate", url=f"http://127.0.0.1:{PORT}/form.html")
human(3, "step_action", action="type", target="#q", text="hello")
human(4, "step_action", action="key", target="Enter")
human(5, "step_action", action="wait", text="1500")
r = human(6, "step_action", action="evaluate", script="document.title + '|' + location.href + '|' + (document.getElementById('echo') ? document.getElementById('echo').textContent : '')")
after_submit = r.get("result", {}).get("result", "")
print(f"after Enter submit: {after_submit}")
key_submit_ok = ("Submitted" in after_submit) and ("q=hello" in after_submit)

human(7, "navigate", url=f"http://127.0.0.1:{PORT}/form.html")
human(8, "step_action", action="key", target="a", text="Control")
human(9, "step_action", action="wait", text="300")
r = human(10, "step_action", action="evaluate", script="document.getElementById('keylog').textContent")
keylog = r.get("result", {}).get("result", "")
print(f"keylog after Ctrl+a: {keylog}")
modifier_key_ok = "keydown:a+ctrl" in keylog

r = human(11, "session.screenshot")
res = r.get("result", {})
png_b64 = res.get("png_base64", "")
png_bytes = base64.b64decode(png_b64) if png_b64 else b""
png_path = os.path.join(ROOT, "screenshot.png")
if png_bytes:
    with open(png_path, "wb") as f:
        f.write(png_bytes)
png_magic_ok = png_bytes[:8] == b"\x89PNG\r\n\x1a\n"
screenshot_ok = (
    r.get("result", {}).get("width") == 800
    and r.get("result", {}).get("height") == 600
    and png_magic_ok
    and (res.get("non_blank_pixels") or 0) > 0
)
print(f"screenshot: width={res.get('width')} height={res.get('height')} bytes={len(png_bytes)} non_blank_pixels={res.get('non_blank_pixels')} total_pixels={res.get('total_pixels')} png_magic_ok={png_magic_ok}")

proc.stdin.close()
try:
    proc.wait(timeout=30)
except subprocess.TimeoutExpired:
    proc.kill()
stderr_file.close()
httpd.shutdown()

print(f"key_submit_ok: {key_submit_ok}")
print(f"modifier_key_ok: {modifier_key_ok}")
print(f"screenshot_ok: {screenshot_ok}")
print(f"KEY_SCREENSHOT_EXIT={0 if (key_submit_ok and modifier_key_ok and screenshot_ok) else 1}")
