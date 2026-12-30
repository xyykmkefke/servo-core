# Changelog

servo-core · 面向管线级重构与人机共驾的多进程浏览器内核（项目一）

## Unreleased

### Security

- `mask_secrets` 扩展：引号包裹的 `password`/`token` 值、`secret` / `api_key` / `apikey` / `access_token` / `refresh_token` / `client_secret`、`Basic` 认证、独立 JWT、邮箱、手机号；`mask_secrets_matrix` 追加 10 组用例（29 passed 不变，断言在既有测试内）。
- `mask_secrets` 新增 **Cookie 头脱敏**：`Cookie: ...`（含行首/分号后出现的 `cookie:`）整行值掩码为 `Cookie: [REDACTED]`；`mask_secrets_matrix` 再追加 8 组用例（URL query `access_token`、多行 `password=hunter2\nnext line stays`、小写 `bearer`、Unicode 前后缀、`refresh_token`、`client_secret`、`Cookie` 头）并断言多行值后文不被过度掩码。

### Tests

- `zenith-arbiter` 新增 5 个测试：LRU 多会话驱逐顺序（`lru_order_and_multi_eviction`）、精确预算不驱逐（`exact_budget_fit_does_not_evict`）、可驱逐性矩阵（`evictability_matrix`）、恢复预算与错误路径（`restore_respects_budget_and_errors`）、重复/缺失会话错误（`duplicate_and_missing_session_errors`）。
- `zenith-arbiter` 再新增 4 个边界测试：0 预算（只允许 0 字节会话、`ResourceExhausted{requested:1,budget:0,in_use:0}`）、超大请求背压不提交驱逐（`requested:600,budget:500,in_use:300`、`evicted` 仍为空）、`evict_cold`→`restore` 往返与重复 evict/remove 错误、`restore` 与现存会话冲突返回 `AlreadyExists` 且保留归档记录。
- `zenith-pool` 新增 3 个测试：`discover` 去重与坏行忽略（缺注册表返回空）、`kill_and_rotate` 递增 epoch 并记录 `GAP_MARKER` 区间、spawn 失败与空池（`WorkerPool::new` 备用 spawn 失败、`acquire` 现 spawn 失败、`close`/`kill_and_rotate` 缺失 worker 错误）。
- `cargo test --workspace`：**41 passed（Linux）/ 40 passed（Windows）**（差异为 `zenith-shm` 的 1 项 `cfg(target_os = "linux")` 测试）；`cargo fmt --all -- --check` 0 差异、`cargo clippy --workspace --all-targets -- -D warnings` 0 警告（WSL2 与 Windows 原生各复跑）。
- WPT batch8（剩余 61 个顶层目录，全部完成）：`webgl` 29（2）、`webcodecs` 364（5）、`webauthn` 56（47）、`battery-status` 17（1）、`beacon` 17（16）、`compression` 78（42）、`contenteditable` 6（全过）、`document-policy` 10（0）、`encrypted-media` 100（0）、`fedcm` 82（79）、`file-system-access` 10（0）、`forced-colors-mode` 64（15）、`geolocation` 24（全过）、`html-aam` 36（13）、`html-media-capture` 2（0）、`https-upgrades` 6（1）、`import-maps` 59（全过）、`inert` 29（全过）、`input-events` 35（13）、`keyboard-lock` 7（0）、`loading` 53（18）、`media-capabilities` 12（0）、`media-source` 99（1）、`mediacapture-streams` 60（44）、`mediasession` 9（8）、`netinfo` 3（0）、`network-error-logging` 12（0）、`orientation-event` 29（18）、`payment-request` 33（13）、`permissions` 19（全过）、`permissions-request` 2（全过）、`permissions-revoke` 2（全过）、`pointerlock` 20（7）、`presentation-api` 13（0）、`push-api` 18（2）、`savedata` 2（0）、`screen-capture` 15（10）、`serial` 9（0）、`server-timing` 10（1）、`speech-api` 18（5）、`trust-tokens` 3（0）、`ua-client-hints` 4（0）、`uievents` 75（全过）、`urlpattern` 30（全过）、`vibration` 4（1）、`viewport` 1（0）、`virtual-keyboard` 3（0）、`visual-viewport` 21（全过）、`web-share` 15（8）、`webhid` 6（1）、`webmidi` 1（0）、`webnn` 610（93）、`webrtc-extensions` 14（0）、`webrtc-stats` 11（2）、`webtransport` 151（0）、`webusb` 49（2）、`window-management` 5（4）、`xml` 33（18）（`webgpu`/`html-longdesc`/`interfaces` 目录无测试）；**累计 69326 测试 / 59129 as expected（85.3%）**；`gate3/wpt-results.md` 失败归因表新增 31 行 batch8 归因（WebGL/WebCodecs/EME/MSE/WebTransport/设备类 API/WebNN/Media Capabilities/Payment Request 等）。
- `gate3/wpt-crash-triage.md`：WPT harness 单用例复现（`window-open-nourl` 间歇 `EXIT=139`、`document-write/contentType.window` 挂起、其余 `EXIT=0`）；查询上游 servo/servo#43998 为 `CLOSED`（2026-04-08，`ShadowRoot::bind_to_tree` 重复遍历根因）；补 5 个挂起用例的 `<video>`/`<audio>` 源码行号证据；新增 fork 补丁 `fork/0004-gate3-shadow-root-bind-to-tree-deep-nesting.patch`（`shadowroot.rs` 加 `is_shadow_tree == IsShadowTree::No` 守卫并改 `ShadowIncluding::Yes` 遍历，`element.rs` `attachShadow` 用 `IsShadowTree::No`）与 `fork/README.md` 补丁清单第 9 行。
- WPT 扩展（`gate3/wpt-results.md`、`gate3/探针清单.md` B16/§4）：`html/semantics` 3208（3031 as expected）、`html/canvas` 4099（4078 as expected）、`html/browsers` 841（833 as expected）、`html/` 小目录 10 个 614（358 as expected + 91 skipped）、`js-misc` 12 个 JS API 目录 4995（4647 as expected）、`css/` 全量 86 个目录 35148（30925 as expected，88%，49 个目录 `EXIT=0`）、`referrer-policy` 1483（全过）、`svg` 1594（1593）、`content-security-policy` 958（923）、`mathml` 630（628）、`navigation-api` 534（10）、`service-workers` 336（67）、`shadow-dom` 390（389）、`webvtt/parsing+api` 75（73）、`mixed-content` 388（366）、`scroll-animations` 288（25）、`speculation-rules` 551（30）、`wasm` 626（全过）、`webaudio` 358（350）、`wai-aria` 35（3）、`trusted-types` 250（248）、`web-animations` 208（97）、`webrtc` 271（16）、`upgrade-insecure-requests` 194（188）、`custom-elements` 227（225）、`html-ruby-extensions` 84（4）、`resource-timing` 176（174）、`core-aam` 1（0）、`accname` 22（14）、`webxr` 182（68）、`permissions-policy` 125（26）、`client-hints` 132（47）、`websockets` 800（全过）；batch7 剩余顶层目录：`xhr` 442（全过）、`webidl` 63（全过）、`infrastructure` 192（167）、`editing` 891（全过）、`domparsing` 100（全过）、`domxpath` 37（全过）、`webstorage` 54（53）、`webmessaging` 167（166）、`eventsource` 109（全过）、`cookies` 89（72）、`encoding-detection` 75（全过）、`mimesniff` 7（6）、`x-frame-options` 6（全过）、`secure-contexts` 13（全过）、`subresource-integrity` 39（38）、`preload` 90（87）、`performance-timeline` 76（全过）、`user-timing` 61（全过）、`element-timing` 53（0）、`event-timing` 77（64）、`navigation-timing` 62（61）、`paint-timing` 59（57）、`largest-contentful-paint` 75（71）、`layout-instability` 83（6）、`longtask-timing` 22（0）、`scheduler` 118（0）、`requestidlecallback` 21（0）、`page-visibility` 11（全过）、`page-lifecycle` 6（1）、`compat` 41（全过）、`quirks` 55（全过）、`imagebitmap-renderingcontext` 14（全过）、`fullscreen` 102（全过）、`picture-in-picture` 18（2）、`clipboard-apis` 62（全过）、`notifications` 31（全过）、`web-locks` 91（5）、`worklets` 22（0）、`animation-worklet` 39（0）、`font-access` 12（4）、`screen-orientation` 15（13）、`screen-wake-lock` 19（全过）、`credential-management` 16（全过）、`webdriver` 699（251）（`fonts`/`images` 目录无测试）；累计 6.68 万测试、5.84 万 as expected，约 87.4%；batch6 全部 23 个目录 + batch7 全部 43 个目录完成；新增 `gate3/wpt-run.sh` 复现脚本、`gate3/wpt-crash-triage.md`（CRASH 分类与复现：媒体栈 173、非媒体 39）与 `gate3/wpt-crash-repro.sh`；建 3 个 WPT 追踪 issue（#1 未实现 API、#2 CRASH、#3 覆盖扩展）。
- 端到端复跑（WSL2，fmt/clippy 后代码）：`e2e_drive.py`（单进程 + `--multiprocess`）、`key_screenshot_e2e.py`、`interaction_e2e.py`、`form_controls_e2e.py`、`real_worker_e2e.py`、`login_flow.py`、`login_flow_negative.py`、`logout_flow.py`、`login_flow_site2.py`、`captcha_handoff.py` 全部 `EXIT=0`。

### Fixed

- `gate3/servo-bridge/login_flow.py`、`login_flow_negative.py`、`logout_flow.py`：等待 `document.readyState === 'complete'` 且 `#username`/`#password`/`#submit` 就绪（最多 150s）后再输入，避免慢加载站点在 `DOMContentLoaded` 处理器挂载前点击导致 `not-found`/`Your username is invalid!`；`logout_flow.py` 的 `request_id` 改为全局唯一计数，避免 browserd-mcp 幂等缓存命中旧响应。

## v1.0.0 — 2026-12-29

### Highlights

- **Gate 0a（无窗口缓存驻留）**：`HeadlessTileContext` + `surfman::Device` + WebRender 上下文无窗口存活，关窗后 `semantic.get_tree` 仍答，真重开零重载（`gate0a/探针清单.md`）。
- **Gate 0b（合成与 SHM 契约）**：0px 几何等价（`max_dev=0.000000px`）、DisplayList 截断绘制归零、令牌双缓冲 SHM + 违约写槽 0 panic（`gate0b/探针清单.md`）。
- **Gate 0c（沙箱与热轮换）**：Linux seccomp-bpf + userns、macOS Seatbelt（CI `macos-latest`）、250ms 热轮换、真 Servo 强杀与热轮换（fork 补丁存档 `gate0c/`）。
- **Gate 1（控制面与 Spool）**：`crates/zenith-ipc`（SHM/UDS JSON-RPC/SpoolWriter）、ACL 矩阵、写三元组/幂等/lease 抢占、`SetTrustedInputValue`（fork 原生入口）、入口脱敏、Spool → 真 `bg-cli` 闭环（`gate1/探针清单.md`）。
- **Gate 3（B1–B18）**：
  - `bin/browserd-mcp` 完整控制面适配器：ACL、写三元组/幂等/抢占、出口 PEP + `Handoff-Suspended` + `handoff.release`、脱敏 Spool、审计日志、MCP 协议兼容、语义树脱敏、挑战检测。
  - `crates/zenith-arbiter`（租约感知 `Cold-Evicted` 内存仲裁 + `-32008` 背压）、`crates/zenith-shm`（违约写槽丢帧/安全事件/强杀信号；Linux 真实 `memfd` 双映射 + `rkyv` 归档校验）、`crates/zenith-pool`（`RealContentPool` + `bin/pool-ctl` 管理真实 Servo Content Worker，强杀轮换 + `GAP_MARKER` + `producer_epoch`）、`bin/chaos-suite`（5 场景混沌套件）。
  - `gate3/servo-bridge`：无窗口 `HeadlessTileContext` + AccessKit 语义树 + stdio 行 JSON 协议，驱动真实 Servo `WebView`：`navigate` / `evaluate` / `semantic.get_tree` / `wait` / `key` / `screenshot` / `mouse`（click_at/hover/wheel）/ `history`（back/forward/reload）/ `type` / `scroll` / `select`（`EmbedderControl::SelectElement`）；多进程内容子进程（`--content-process`）。
  - 真实站点流程（B18）：practicetestautomation.com 登录/负向/登出、demo.guru99.com 真实 form POST、挑战页 `-32005 Handoff-Suspended` → 人类接管（不自动求解验证码）。
  - WPT：核心子集 19 测试全过；全量 `dom/` 865 测试（`863 ran as expected`，1 TIMEOUT、1 CRASH [expected TIMEOUT]）；`html/` 子集 1821 测试（`1816 ran as expected`，4 CRASH、1 unexpected subtest）；`GamepadEvent` 定位为默认构建未启用 `gamepad` feature，重编后复测通过。
  - 性能与站点基线：`perf_baseline.py`、`site_baseline.py`（8 站）。
- **CI**：`linux-tests.yml`、`b14-macos-servo-bridge.yml`、`c2-macos-servo.yml`。
- **Windows 原生**：`servo-bridge.exe`（含全部桥方法）与 `browserd-mcp.exe`（含 `type_keys`/`scroll_by`/`select`）重编并实跑 4 个 e2e 脚本通过；构建 target 迁至 `D:/capy-build/`。

### Tests

- `cargo test --workspace`：27 passed（Windows）/ 29 passed（Linux，含 `mask_secrets_matrix`、真实 `memfd` 双映射）。
- 端到端：`e2e_drive.py`（单进程 + `--multiprocess`）、`key_screenshot_e2e.py`、`interaction_e2e.py`、`form_controls_e2e.py`、`real_worker_e2e.py`、`login_flow*.py`、`logout_flow.py`、`captcha_handoff.py`、`perf_baseline.py`、`site_baseline.py`。
