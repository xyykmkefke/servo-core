# Gate 3 · `servo-bridge`（真实 Servo 无窗口 WebView 桥）

> 对应：总书 **第五部分 Gate 3** 第 1 项（`browserd-mcp` 驱动真实 Servo `WebView`）
> 平台：Linux（WSL2 Ubuntu 24.04）、Windows 原生与 macOS（GitHub Actions）均已构建并实跑；未配置 `BROWSERD_SERVO_BRIDGE` 时 `browserd-mcp` 仍走内置占位状态机。Windows 二进制：`D:/capy-build/servo-target/debug/servo-bridge.exe` 与 `D:/capy-build/g0-g1-target/debug/browserd-mcp.exe`（由 `C:\tmp\servo-bridge-win-key.bat`、`C:\tmp\g0-g1-win.bat` 构建，target 在 D: 盘）。

## 作用

`browserd-mcp` 的控制面状态机（ACL / 写三元组 / 出口 PEP / 脱敏 Spool / SHM 校验）保持不变，
通过环境变量 `BROWSERD_SERVO_BRIDGE=<servo-bridge 可执行文件>` 把 `navigate` 与 `semantic.get_tree`
接到真实 Servo 无窗口 `WebView`：

- `navigate`：真实 `WebView::load(url)` → 等 `LoadStatus::Complete` + 帧 → `page_title()` /
  `evaluate_javascript("document.body.innerText")` / `url()` 回填会话与 Spool；
- `step_action`：`browserd-mcp` 把 `click`（`target` 选择器）/ `type`（`target` + `text`）/
  `scroll`（`target` 为 y 像素）/ `evaluate`（`script`）翻译为 JS，经桥的 `evaluate` 在真实 WebView 执行并回填结果；
  `wait`（`text` 为毫秒数）调用桥的 `wait` 方法在请求间隙 spin 事件循环，让点击触发的 `window.location.href`
  导航或异步任务继续推进；`key`/`press`（`target` 为键名如 `Enter`/`Tab`/`Escape`/`a`，`text` 为可选修饰键如
  `Control`/`Shift+Tab`）调用桥的 `key` 方法，经 `WebView::notify_input_event(InputEvent::Keyboard(...))`
  注入真实按下/抬起键盘事件（支持表单回车提交与快捷键）；
- `session.screenshot`（Human-only）：调用桥的 `screenshot` 方法，经 `WebView::take_screenshot` 回读真实渲染帧，
  用 `png` 编码并 base64 返回（`width`/`height`/`bytes`/`non_blank_pixels`/`total_pixels`/`png_base64`）；
- 真实鼠标/滚轮/历史导航：`step_action` 的 `click_at`（`target` 为 `"x,y"`，`text` 可选 `left`/`right`/`middle`）、
  `hover`（`target` 为 `"x,y"`）、`wheel`（`target` 为 `"x,y"`，`text` 为 `delta_y`，负值向下滚动）调用桥的 `mouse` 方法，
  经 `notify_input_event(InputEvent::MouseMove/MouseButton/Wheel)` 注入真实输入事件；`back`/`forward`/`reload`
  调用桥的 `history` 方法（`WebView::go_back/go_forward/reload`）并等待加载完成；
- 真实表单控件：`type_keys`（`target` 可选选择器先 `focus()`，`text` 为逐字符文本）调用桥的 `type` 方法，
  逐字符注入 `InputEvent::Keyboard` Down/Up；`scroll_by`（`text` 为 `dy`，`target` 可选 `"x,y"`）调用桥的 `scroll`
  方法（`WebView::notify_scroll_event(Scroll::Delta(...))`）；`select`（`target` 为选项下标或 `text` 为选项 label）
  调用桥的 `select` 方法，处理 `<select>` 触发的 `EmbedderControl::SelectElement`（`show_embedder_control` 回调捕获 →
  `select()` + `submit()`）；注意点击 `<select>` 第一次聚焦、第二次打开下拉（与真实浏览器一致）；
- 挑战检测：Agent-Owned 会话 `navigate` 到含挑战标记（`captcha`/`verify you are human`/`人机验证`/`验证码` 等）的页面时，
  `browserd-mcp` 自动把会话挂起为 `Handoff-Suspended`（`-32005`），等待人类 `handoff.release` 接管；不自动求解验证码；
- `semantic.get_tree`：从 AccessKit `TreeUpdate` 现算无障碍树（`node_id/role/name/value/bounds`），
  经 `browserd-mcp` 的 `mask_secrets` 脱敏后写入 `zenith-shm` 双缓冲槽并校验；
- 多进程模式：设置 `SERVO_BRIDGE_MULTIPROCESS=1`（或传 `--multiprocess`）后 servo 以
  `<current_exe> --content-process <token>` 拉起真实内容子进程，桥入口识别 `--content-process` 并调用
  `servo::run_content_process(token)`。

## 协议（stdin/stdout 行 JSON）

```text
{"id":1,"method":"navigate","url":"http://127.0.0.1:8765/page.html"}
  → {"id":1,"ok":true,"url":"...","title":"...","text":"...","load_status":"Complete"}
{"id":2,"method":"semantic.get_tree"}
  → {"id":2,"ok":true,"nodes":[{"node_id":"...","role":"...","name":"...","value":"...","bounds":{...}}],"count":N}
{"id":3,"method":"evaluate","script":"document.title"}
  → {"id":3,"ok":true,"result":"Servo Bridge E2E"}
{"id":4,"method":"wait","ms":4000}
  → {"id":4,"ok":true,"waited_ms":4000}
{"id":5,"method":"key","key":"Enter","modifiers":"Control"}
  → {"id":5,"ok":true,"key":"Enter","modifiers":8}
{"id":6,"method":"screenshot"}
  → {"id":6,"ok":true,"width":800,"height":600,"bytes":6725,"non_blank_pixels":479481,"total_pixels":480000,"png_base64":"iVBORw0KGgo..."}
{"id":7,"method":"history","direction":"back","amount":1}
  → {"id":7,"ok":true,"direction":"back","url":"...","title":"...","load_status":"Complete"}
{"id":8,"method":"mouse","kind":"click","x":80,"y":40,"button":"left"}
  → {"id":8,"ok":true,"kind":"click","x":80.0,"y":40.0}
{"id":9,"method":"type","text":"abc"}
  → {"id":9,"ok":true,"typed":3}
{"id":10,"method":"scroll","dx":0,"dy":600,"x":400,"y":300}
  → {"id":10,"ok":true,"dx":0.0,"dy":600.0}
{"id":11,"method":"select","index":1}
  → {"id":11,"ok":true,"selected":1,"options":[{"id":0,"label":"Alpha","disabled":false},...]}
{"id":12,"method":"ping"} / {"id":13,"method":"shutdown"}
```

## 构建（WSL2）

复用 fork 的 `servo`（`/root/g0c/servo/components/servo`）与已有 `target-linux` 缓存：

```bash
cd servo-core/gate3/servo-bridge
CARGO_TARGET_DIR=/root/g0c/target-linux cargo build \
  --config 'patch.crates-io.servo.path="/root/g0c/servo/components/servo"'
```

产物：`/root/g0c/target-linux/debug/servo-bridge`。

> 若 `mozjs_sys` 构建脚本尝试从 GitHub Releases 下载预编译包而网络超时，可把已有缓存
> `target-linux/debug/build/mozjs_sys-*/out/libmozjs-x86_64-unknown-linux-gnu.tar.gz`
> 复制到本次构建的 `mozjs_sys-*/out/` 目录后重跑（脚本检测到归档存在会跳过下载）。

## 端到端实跑（WSL2）

```bash
python3 -u gate3/servo-bridge/e2e_drive.py                 # 单进程
python3 -u gate3/servo-bridge/e2e_drive.py --multiprocess  # 真实内容子进程
```

脚本会起本地 HTTP 页面（含 `password=hunter2` 与中文正文），以
`BROWSERD_SERVO_BRIDGE=/root/g0c/target-linux/debug/servo-bridge` 启动 `browserd-mcp`，
依次 `session.create` → `navigate` → `semantic.get_tree` → `spool.status`，
再用真 `bg-cli ingest/search/stats` 验证脱敏 Spool 闭环。

## 真实站点流程与性能基线（WSL2）

```bash
cd gate3/servo-bridge
python3 login_flow.py            # practicetestautomation.com 公开凭据登录（student / Password123）→ Logged In Successfully
python3 login_flow_negative.py   # 错误密码 → Your password is invalid!（不跳转）
python3 logout_flow.py           # 登录后点击 Log out → 回到登录页
python3 login_flow_site2.py      # demo.guru99.com 真实 form POST → Successfully Logged in... + Spool 无明文密码
python3 captcha_handoff.py       # 本地 mock 挑战页 → Agent 会话 -32005 Handoff-Suspended → 人类接管手动完成验证
python3 key_screenshot_e2e.py    # 真实键盘事件（type + Enter 表单提交、Ctrl+a 修饰键）与 session.screenshot PNG 回读
python3 interaction_e2e.py       # 真实鼠标点击/悬停/滚轮 + back/forward/reload 历史导航
python3 form_controls_e2e.py     # 真实逐字符键盘输入 type_keys + 真实 Scroll 事件 scroll_by + <select> EmbedderControl select
python3 perf_baseline.py         # navigate / semantic.get_tree 延迟基线（5 站 × 3 次）
```

> 真实站点页面（WordPress 等）加载慢且 `DOMContentLoaded` 处理器可能晚于元素出现：`login_flow.py` / `login_flow_negative.py` /
> `logout_flow.py` 先轮询到 `document.readyState === 'complete'` 且 `#username`/`#password`/`#submit` 就绪（最多 150s）再输入/点击；
> 点击后需 `step_action wait` 让事件循环继续 spin，导航才会提交。`request_id` 必须全局唯一——`browserd-mcp` 按 `request_id` 幂等缓存响应，
> 重复的 `request_id` 会拿到旧响应。

## WPT（真实 `servoshell`）

- 复现脚本：[`../wpt-run.sh`](../wpt-run.sh)（`wpt-run.sh <日志名> <路径...>`，环境变量 `SERVO_DIR`/`SERVOSHELL_BIN`/`PROCESSES`/`TIMEOUT_MULTIPLIER`/`LOG_DIR`）。
- 结果汇总：[`../wpt-results.md`](../wpt-results.md)；判据、日志与归因见 [`../探针清单.md`](../探针清单.md) B16 与 §4。
