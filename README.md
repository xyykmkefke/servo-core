# servo-core · 工作文件夹

> **项目一**：面向管线级重构与人机共驾的多进程浏览器内核
> **状态**：已立项（v3.4）·　**Gate 0a ✔ 通过**（2026-12-27）　|　**Gate 0b ✔ 通过**（B0–B4）　|　**Gate 0c ✔ 通过**：C0/C1a/C1b/C3a/C4a ☑、C3 真 Servo 强杀 ☑（fork 版，`gate0c/c3/`）、C4 真 Servo 热轮换 ☑（fork 版，`gate0c/c4/`）、C2 macOS Seatbelt ☑（CI，`gate0c/c2/`）→ **Gate 0 全通**　|　**Gate 1 ✔ 通过**（2026-12-28）：G1/G2/G3a/G3b/G4/G5 全过，详 [`gate1/探针清单.md`](gate1/探针清单.md)　|　**Gate 3（`servo-core` 侧）✔ 通过**（2026-12-28）：`browserd-mcp` 完整控制面适配器（契约二 ACL 矩阵全方法域、写三元组/幂等/抢占/失败重试、出口 PEP + `Handoff-Suspended` + `handoff.release`、出口脱敏 Spool → 真 `bg-cli` 闭环、审计日志）+ `zenith-arbiter`（租约感知 `Cold-Evicted` 内存仲裁与 `-32008` 背压）+ `zenith-shm`（违约写槽丢帧/安全事件/强杀信号；Linux 真实 `memfd` 双映射 + `rkyv` 归档校验）+ `zenith-pool`（真实子进程强杀轮换 + `producer_epoch`/`GAP_MARKER`；`RealContentPool` + `bin/pool-ctl` 管理真实 Servo Content Worker）+ `bin/chaos-suite`（5 场景系统级混沌套件：SHM 违约 / 强杀轮换 / 高内存并发冷驱逐与背压 / `lease.preempt` + 幂等 / Spool CRC 门控与 ack 水位）+ 适配器 ↔ 子进程池联动（`session.create` 取 Worker、`close`/`evict_cold` 关闭、`lease.preempt` 强杀轮换）+ 语义树返回脱敏（`semantic.get_tree`/`session.list` 经 `mask_secrets`）+ MCP 协议兼容（`initialize`/`tools/list`/`tools/call` 映射控制面方法）+ SHM 帧校验与强杀轮换联动（违约丢帧计 `shm_violations`，连续 3 次触发 Worker 轮换）+ `gate3/servo-bridge` 在 WSL2 Linux 与 Windows 上驱动真实 Servo 无窗口 `WebView`（`navigate` 回填真实标题/正文、`step_action` 执行 JS、`semantic.get_tree` 返回真实无障碍树并脱敏、多进程内容子进程、Spool → 真 `bg-cli` 闭环）+ WPT 核心子集回归（19 个 `dom/nodes` + `dom/events` + `html/dom` 测试全部 `ran as expected`；全目录：`dom/nodes` 453 测试 450 通过 + 3 个 `NodeList-static-length-getter-tampered-indexOf` debug 超时（`--timeout-multiplier 4` 重跑 3 个全部通过）、`dom/events` 218 测试 217 通过 + 1 个 GamepadEvent 未实现、`html/dom` 391 测试全过）+ 常访问站点公开页基线（docs.rs / baidu.com / bing.com / example.com 均 `Complete`），详 [`gate3/探针清单.md`](gate3/探针清单.md)
> **立项书**：[立项说明书.md](立项说明书.md)　|　**Gate 0a 探针清单**：[gate0a/探针清单.md](gate0a/探针清单.md)　|　总书：[co-driving-browser/00-总书/个人人机共驾浏览器集群-立项总书-v3.4.md](https://github.com/xyykmkefke/co-driving-browser/blob/main/00-总书/个人人机共驾浏览器集群-立项总书-v3.4.md)

- **交付形态**：Rust 核心库 Workspace（供 `human-shell` 静态链接） + 独立沙箱内容子进程二进制 `servo-content-worker`
- **上游基线**：Servo v0.9.0 tag（fork，`Cargo.lock` 入库）
- **在集群中的角色**：契约 1–5 的控制面 owner；Gate 0 全部 + Gate 1（控制面与 Spool）

## 目录约定（`gate0a/`、`gate0b/`、`gate0c/` 探针已落盘；以下 `crates/` / `bin/` 待 Gate 0 全通后创建）

```text
gate0a/探针清单.md               # Gate 0a 探针（A0、A1、P1–P8）+ 判据 + 结果表（§7；fork 版 P5–P7 见 §9/§10）—— 已通过
gate0a/A0-构建尝试记录.md       # A0：servo 0.9.0 在本机的构建尝试卡点记录（后已绕过，A0 通过）
gate0a/probe-surfman/          # P1 探针的 Rust crate（surfman 层，实跑：Intel PASS / NVIDIA FAIL）
gate0a/probe-servo-run/        # A0/A1/P2/P3/P4/P8 探针：servo 0.9.0 + winit_minimal 变体 + HeadlessTileContext（无窗口）+ 实时语义树 socket 服务
gate0b/探针清单.md               # Gate 0b 探针（B0–B4：0px 几何等价 / DisplayList 截断 / SHM 令牌双缓冲 + 违约写槽）—— 已通过
gate0c/探针清单.md               # Gate 0c 探针（C0–C4：Linux/macOS 沙箱 + 250ms 热轮换）—— ✔ 通过
gate0c/c1a/ gate0c/c1b/ gate0c/c2/ gate0c/c3/ gate0c/c4/ gate0c/mock/   # 0c 实测证据（C1a 原语、C1b 沙箱、C2 macOS Seatbelt(CI)、C3 强杀、C4 热轮换 + 各自补丁、C3a/C4a mock）
fork/                         # fork 补丁存档：v0.9.0 + gate0a-p6p7 四个补丁（0001–0003 + c1b.patch）+ webrender 计数 wr.diff
crates/zenith-constellation/   # 调度中心：信任域(ScriptEventLoop)隔离 / 预热池 / 崩溃恢复 / EvictedSessionRecord
crates/zenith-render/          # 无窗口 surfman::Device / AdaptiveRenderingContext / RefreshDriver 接驳
crates/zenith-ipc/             # 双缓冲 SHM（memfd 双映射 + rkyv::access）/ UDS JSON-RPC 2.0 / Spool 写入器
crates/zenith-policy/          # Capability 鉴权 / 方法级 ACL / lease_epoch / Egress PEP / 脱敏过滤器
crates/zenith-sandbox/         # Linux seccomp-bpf + userns / macOS Seatbelt / SetTrustedInputValue 桥
bin/servo-content-worker/      # 内容子进程（入口：servo::run_content_process）
tests/gate0a/                  # 两周证伪探针（无窗口缓存驻留 + 关窗语义查询 + 重开零重载）
tests/gate0b/                  # SHM 违约子进程用例 + 0px 测量器
```

## 下一步

1. **Gate 0a ✔ 通过**（2026-12-27）：无窗口 `surfman::Device` + `WebRender` 上下文存活、关窗后 `semantic.get_tree` 仍答、真重开零重载 → [gate0a/探针清单.md](gate0a/探针清单.md) §7 / §9（P6/P7 fork）/ §10（P5 真重开）。
2. **Gate 0b ✔ 通过**（2026-12-27）：B0/B1 0px 几何等价（`max_dev=0.000000px`）、B2 DisplayList 截断绘制归零、B3/B4 令牌双缓冲 SHM + 违约写槽 0 panic → [gate0b/探针清单.md](gate0b/探针清单.md) §7。
3. **Gate 0c ✔ 通过（2026-12-28）**（[gate0c/探针清单.md](gate0c/探针清单.md)）：Linux 侧 C0/C1a/C1b/C3/C4 + C3a/C4a；macOS 侧 C2（`gate0c/c2/`，CI `macos-latest` macOS 26 arm64，`sandbox_init` + `sandbox_check` 证据）。**→ Gate 0 全通（0a/0b/0c）**。
4. **总书 6.4 最小端到端（真实 Servo 语义树）✔ 跑通（2026-12-28）**：`tools/emit_spool.py` 复用 fork 探针 `gate0b-probe.exe --capture <A|B> attached` 的真实语义树，按 `browse-graph/docs/spool-format.md` 写 Envelope + CRC32（含契约三出口前置脱敏）→ 真 `bg-cli.exe ingest` → `ledger.jsonl` + CAS + FTS5 → `bg-cli search 语义树` 命中 2 个真实 VisitNode、1 条 LINK_CLICK 因果边；重复 ingest `skipped_acked=3`、`rebuild missing_cas=0`。正式 Spool 写入器归 `crates/zenith-ipc`。
5. **Gate 1 ✔ 通过（2026-12-28）**：已建 `crates/zenith-ipc` + `bin/browserd-mcp-test`；G1（ACL 矩阵）、G2（写三元组/幂等/lease 抢占）、G3a（SessionPolicy/TrustedInputValue）、G3b（fork 原生 `SetTrustedInputValue` 入口，提交 `21bcc1547`，补丁 `gate1/g3b/g3b.patch`）、G4（入口脱敏）、G5（Rust SpoolWriter → 真 `bg-cli` 闭环）全过，见 [`gate1/探针清单.md`](gate1/探针清单.md) §4。
6. **Gate 3（`servo-core` 侧）✔ 通过（2026-12-28）**：新增 `bin/browserd-mcp` 完整适配器（`tests/gate3.rs` 10 个测试，含 Worker 池联动、语义树脱敏、MCP 协议兼容与 SHM 帧校验联动）+ `crates/zenith-arbiter`（2 个测试）+ `crates/zenith-shm`（Windows 6 / Linux 7 个测试，含真实 `memfd` 双映射与 `rkyv` 归档校验）+ `crates/zenith-pool`（`tests/gate3_pool.rs` 2 个测试，真实 `mock-worker` 子进程强杀轮换）+ `bin/chaos-suite`（`tests/gate3_chaos.rs` 1 个测试，实跑 `5/5 PASS`）；修复 `is_write_method` 把只读 `session.list` 误判为写操作；stdio 实跑 → 脱敏 Spool → 真 `bg-cli` 消费闭环，见 [`gate3/探针清单.md`](gate3/探针清单.md) §3。
7. **真实 Servo 联调（WSL2 Linux，2026-12-28）**：新增 `gate3/servo-bridge`（无窗口 `HeadlessTileContext` + AccessKit 语义树 + stdio 行 JSON 协议），`browserd-mcp` 通过 `BROWSERD_SERVO_BRIDGE` 接入；实跑 `navigate` 回填真实标题/正文、`step_action` 执行 JS、`semantic.get_tree` 返回真实无障碍节点（`password=[REDACTED]`）、多进程内容子进程、脱敏 Spool → 真 `bg-cli` 闭环，见 [`gate3/探针清单.md`](gate3/探针清单.md) B14 与 [`gate3/servo-bridge/README.md`](gate3/servo-bridge/README.md)。
8. **真实内容进程池（B15，WSL2 + Windows，2026-12-28）**：`zenith-pool` 新增 `RealContentPool`（`discover` / `kill_and_rotate` 写 `GAP_MARKER` + 递增 epoch）与 `bin/pool-ctl` CLI；fork 补丁 `gate3/zenith-content-worker.patch`（Linux）与 `gate3/zenith-content-worker-win.patch`（Windows）让 `ZENITH_CONTENT_WORKER` 指定外部内容进程；WSL2 实跑注册 PID → `pool-ctl discover/rotate` → 新内容进程拉起、`navigate` 仍 `Complete`、`bg-cli ingest events=2 gaps=2`；Windows 实跑 `discover`/`rotate`（`taskkill /F`）/`GAP_MARKER`/`bg-cli gaps=2`，并移植 Gate 0c C3 的 `dead_event_loops`/`handle_process_removed`（`gate3/gate0c-c3-win.patch`）+ `opts.hard_fail=false` 后，强杀后再次 `navigate` 自动拉起新内容进程（`new content worker spawned: True`、语义树 11 节点）。
9. **WPT 核心子集与站点基线（B16/B17，WSL2，2026-12-28）**：`./mach test-wpt --bin servoshell` 跑 19 个 `dom/nodes` + `dom/events` + `html/dom` 测试全部 `ran as expected`（exit 0）；全目录：`dom/nodes` 453 个测试 450 通过 + 3 个 `NodeList-static-length-getter-tampered-indexOf-{1,2,3}.html` 在 debug 构建下超时被判 CRASH、`dom/events` 218 个测试 217 通过 + 1 个 `Event-timestamp-high-resolution.https.html` 因 GamepadEvent 未实现失败、`html/dom` 391 个测试全过；另跑 `dom/collections` + `dom/abort` + `dom/traversal` + `dom/ranges` 118 个测试全部 `ran as expected`（exit 0）；再跑 `dom/lists` + `dom/observable` + 6 个顶层 dom 测试 62 个：61 通过、1 个 `dom/xpath-evaluation-detached-nodes.html`（预期 TIMEOUT）被记为 CRASH；`site_baseline.py` 实跑 docs.rs / baidu.com / bing.com / example.com 均 `Complete`。
10. **真实站点登录/登出/负向/验证码接管（B18，WSL2，2026-12-28）**：`gate3/servo-bridge` 新增 `wait` 方法（请求间隙 spin 事件循环，让点击触发的 `window.location.href` 导航继续推进），`browserd-mcp` `step_action` 新增 `wait` 动作；`login_flow.py` 实跑 practicetestautomation.com 公开凭据登录成功（`Logged In Successfully`、`Congratulations student`、`Log out`，`login_ok: True`）；`login_flow_negative.py` 错误密码出现 `Your password is invalid!` 且不跳转（`negative_login_ok: True`）；`logout_flow.py` 登录后点击 `Log out` 回到登录页（`logout_ok: True`）；`login_flow_site2.py` 在 demo.guru99.com 真实 form POST 到 `success.html` 出现 `Successfully Logged in...` 且 `bg-cli search secret123` 无命中（`password_leaked_in_spool: False`）；`browserd-mcp` `navigate` 新增挑战检测（Agent-Owned 会话遇 captcha/人机验证标记 → `-32005 Handoff-Suspended`），`captcha_handoff.py` 实跑挂起 → `handoff.release` → 人类手动完成验证（`Verified by human`，不自动求解验证码）。
11. **Windows 真实 Servo 联调（2026-12-28）**：`servo-bridge.exe`（`C:/tmp/g0-rust/target/debug`）在 Windows 上实跑单进程与 `--multiprocess`：`navigate` 回填 `load_status=Complete`、标题 `Servo Bridge E2E`，`semantic.get_tree` 19 节点（`password=[REDACTED]`），`step_action click #btn` 后 19→21 且出现 `clicked-by-step-action`，Spool → 真 `bg-cli` 闭环；`ServoBridge` 客户端跳过 surfman 在 stdout 打印的非 JSON 警告行。
12. **macOS CI 验证（B14 macOS 侧，2026-12-29）**：`b14-macos-servo-bridge`（`macos-latest` arm64 runner，run 52451488704）全绿：clone servo v0.9.0 + gate0c/gate1/gate3 补丁、构建 `servo-bridge` 与 `browserd-mcp`、`e2e_drive.py` 单进程（`navigate` `Complete`/`Servo Bridge E2E`、语义树 19→21 节点、`clicked-by-step-action=True`、`spool.status next_seq=2`）与多进程（17→19 节点、`content-process` 拉起、`multiprocess=true`）均通过；`bg-cli` 步骤在 macOS runner 上因未构建 `browse-graph` 而跳过（`BG_CLI_BIN` 可指定）。
13. **真实键盘事件与截图（WSL2，2026-12-29）**：`servo-bridge` 新增 `key` 方法（`WebView::notify_input_event(InputEvent::Keyboard(...))` 注入真实按下/抬起事件，支持 `Enter`/`Tab`/`Escape`/方向键/字母数字与 `Control`/`Shift`/`Alt`/`Meta` 修饰键）与 `screenshot` 方法（`WebView::take_screenshot` → `png` 编码 + base64）；`browserd-mcp` `step_action` 新增 `key`/`press` 动作、新增 Human-only `session.screenshot` 工具；`key_screenshot_e2e.py` 实跑：`type #q "hello"` + `key Enter` → 表单 GET 提交 `submitted.html?q=hello`（`key_submit_ok: True`），`key a` + `Control` → `keydown:a+ctrl`（`modifier_key_ok: True`），`session.screenshot` → 800×600 PNG 6725 字节、`non_blank_pixels=479481/480000`（`screenshot_ok: True`，`KEY_SCREENSHOT_EXIT=0`）。
14. **真实鼠标/滚轮/历史导航（WSL2，2026-12-29）**：`servo-bridge` 新增 `mouse`（`InputEvent::MouseMove/MouseButton/Wheel`）与 `history`（`WebView::go_back/go_forward/reload`）方法；`browserd-mcp` `step_action` 新增 `click_at`/`hover`/`wheel`/`back`/`forward`/`reload` 动作；`interaction_e2e.py` 实跑：`click_at 80,40` → `real-click`、`hover 120,100` → `hovered`、`wheel 400,300 -600` → `scrollY=600`、`back` `Page B → Page A`、`forward` `Page B`、`reload` 后 `window.__marker=undefined`（`INTERACTION_EXIT=0`）。
15. **真实表单控件（WSL2，2026-12-29）**：`servo-bridge` 新增 `type`（逐字符 `InputEvent::Keyboard` Down/Up）、`scroll`（`notify_scroll_event(Scroll::Delta(...))`）、`select`（`WebViewDelegate::show_embedder_control` 捕获 `EmbedderControl::SelectElement` → `select()` + `submit()`）方法；`browserd-mcp` `step_action` 新增 `type_keys`/`scroll_by`/`select` 动作；`form_controls_e2e.py` 实跑：`type_keys #q "abc"` → `value=abc`、`scroll_by 600` → `scrollY=600`（`-600` 回 `0`）、`select` 按 index 1 → `b|1`、按 label `Gamma` → `c|2`（`FORM_CONTROLS_EXIT=0`）。后续：更大规模 WPT 子集。

> 止损：总书 6.3 —— 触发即按表执行，一次复盘（≤ 30 分钟），不追加投入。

内容由AI生成

---
AIGC:
  Label: "1"
  ContentProducer: 001191340100MA8QP9WJ5400000
  ProduceID: cca8523b-7473-4501-a25b-4e8e18ed81ff:5ab32a72-5e50-42bf-9fa5-0505b8def053
  ReservedCode1: ""
  ContentPropagator: 001191340100MA8QP9WJ5400000
  PropagateID: cca8523b-7473-4501-a25b-4e8e18ed81ff:5ab32a72-5e50-42bf-9fa5-0505b8def053
  ReservedCode2: ""
---
