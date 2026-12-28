# Gate 3 · `servo-bridge`（真实 Servo 无窗口 WebView 桥）

> 对应：总书 **第五部分 Gate 3** 第 1 项（`browserd-mcp` 驱动真实 Servo `WebView`）
> 平台：Linux（本机在 WSL2 Ubuntu 24.04 上构建与实跑）；Windows 侧 `browserd-mcp` 默认走内置占位状态机。

## 作用

`browserd-mcp` 的控制面状态机（ACL / 写三元组 / 出口 PEP / 脱敏 Spool / SHM 校验）保持不变，
通过环境变量 `BROWSERD_SERVO_BRIDGE=<servo-bridge 可执行文件>` 把 `navigate` 与 `semantic.get_tree`
接到真实 Servo 无窗口 `WebView`：

- `navigate`：真实 `WebView::load(url)` → 等 `LoadStatus::Complete` + 帧 → `page_title()` /
  `evaluate_javascript("document.body.innerText")` / `url()` 回填会话与 Spool；
- `step_action`：`browserd-mcp` 把 `click`（`target` 选择器）/ `type`（`target` + `text`）/
  `scroll`（`target` 为 y 像素）/ `evaluate`（`script`）翻译为 JS，经桥的 `evaluate` 在真实 WebView 执行并回填结果；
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
{"id":4,"method":"ping"} / {"id":5,"method":"shutdown"}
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
