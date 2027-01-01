# servo-core

> 项目一 · 面向管线级重构与人机共驾的多进程浏览器内核（Servo v0.9.0 fork）· 契约 1–5 的控制面 owner
> Gate 0a / 0b / 0c、Gate 1、Gate 3（B1–B18）全部通过（本机可验证部分 + macOS CI）
> **macOS 已搁置（2026-12-31 决定：本项目暂不适配 macOS）**；macOS 相关项不再作为验收/后续任务。

- **fork `0007`（长时稳定性）**：`ScriptThread::handle_exit_pipeline_msg` 收尾 `JSGC_BYTES > 8 MiB` → `JS_GC(cx, GCReason::API)`，修掉多次导航后 RSS 线性上涨（GC 触发过懒，非泄漏）；`servo-bridge` 新增 `SERVO_BRIDGE_HISTORY_MAX`。见 `fork/README.md` 与 `gate3/探针清单.md`。

## 目录

- [立项信息](#立项信息)
- [仓库结构](#仓库结构)
- [交付物](#交付物)
- [快速开始](#快速开始)
- [测试与验收](#测试与验收)
- [未做与边界](#未做与边界)
- [更新日志](#更新日志)
- [许可证](#许可证)

## 立项信息

| 项目 | 内容 |
| --- | --- |
| 项目名 | servo-core · 面向管线级重构与人机共驾的多进程浏览器内核 |
| 版本 | v1.1.0（2026-12-30） |
| 仓库位置 | `co-driving-browser/servo-core/`（独立仓库 `xyykmkefke/servo-core`） |
| 状态 | Gate 0（0a/0b/0c）✔、Gate 1 ✔、Gate 3（B1–B18）✔ |
| 交付形态 | Rust 核心库 Workspace（供 `human-shell` 静态链接）+ 独立沙箱内容子进程二进制 + 无窗口真实 Servo `WebView` 桥 `gate3/servo-bridge` |
| 上游基线 | Servo v0.9.0 tag（fork，`Cargo.lock` 入库；补丁存档于 `fork/`、`gate*/`） |
| 在集群中的角色 | 契约 1–5 的控制面 owner；Gate 0 全部 + Gate 1 + Gate 3 全部（B1–B18） |
| 立项书 | [立项说明书.md](立项说明书.md) |
| 总书 | [co-driving-browser/00-总书/个人人机共驾浏览器集群-立项总书-v3.4.md](https://github.com/xyykmkefke/co-driving-browser/blob/main/00-总书/个人人机共驾浏览器集群-立项总书-v3.4.md) |

## 仓库结构

```text
servo-core/
├── crates/
│   ├── zenith-ipc/          # 双缓冲 SHM（Linux memfd 双映射 + rkyv 校验）/ UDS JSON-RPC 2.0 / SpoolWriter / 脱敏
│   ├── zenith-arbiter/      # 租约感知 Cold-Evicted 内存仲裁 + -32008 背压
│   ├── zenith-shm/          # SHM 帧校验（CRC/rkyv）、违约丢帧、强杀信号
│   └── zenith-pool/         # RealContentPool：真实 Servo Content Worker 强杀轮换 + GAP_MARKER + producer_epoch
├── bin/
│   ├── browserd-mcp/        # 控制面 MCP 适配器（ACL/写三元组/出口 PEP/脱敏 Spool/审计/挑战检测/真实桥接入）
│   ├── browserd-mcp-test/   # 适配器测试二进制
│   ├── chaos-suite/         # 5 场景系统级混沌套件
│   └── pool-ctl/            # 内容进程池 CLI（discover / rotate）
├── gate0a/ gate0b/ gate0c/ gate1/   # 各门禁探针清单 + 实测证据 + 补丁
├── gate3/
│   ├── 探针清单.md           # B1–B18 证据索引（含 WPT、真实站点、性能基线）
│   ├── REPRO.md             # 可复现命令与预期关键输出
│   ├── servo-bridge/        # 无窗口真实 Servo WebView 桥（Rust）+ e2e 脚本（Python）
│   └── *.patch              # fork 补丁（content-worker、Gate 0c C3 等）
├── fork/                    # fork 补丁存档（10 个：v0.9.0 + gate0a/0b/0c/1/3）+ build-servoshell-linux.sh
├── docs/                    # ARCHITECTURE.md（架构图）、AGENT_INTEGRATION.md（Agent 接入指南）
├── tools/emit_spool.py      # 真实语义树 → Spool（契约三出口前置脱敏）
├── .github/workflows/       # linux-tests / windows-tests / audit / coverage / release / b14-macos-servo-bridge / c2-macos-servo / wpt-smoke
├── Cargo.toml / Cargo.lock
├── CHANGELOG.md / LICENSE / NOTICE
└── 立项说明书.md
```

## 交付物

- **控制面**：`browserd-mcp`（ACL 矩阵、写三元组/幂等/lease 抢占/失败重试、出口 PEP + `Handoff-Suspended` + `handoff.release`、脱敏 Spool → 真 `bg-cli` 闭环、审计日志、MCP 协议兼容、语义树脱敏、挑战检测）。
- **内存与 IPC**：`zenith-arbiter`、`zenith-shm`（Linux 真实 `memfd` 双映射 + `rkyv` 归档校验）、`zenith-ipc`（SHM / UDS JSON-RPC / SpoolWriter）。
- **内容进程池**：`zenith-pool` `RealContentPool` + `bin/pool-ctl`（`servo-bridge --content-process` 注册 → `discover` → 强杀 `rotate` → `GAP_MARKER` + `producer_epoch` 递增 → 新内容进程拉起）。
- **真实 Servo 桥**：`gate3/servo-bridge`（无窗口 `HeadlessTileContext` + AccessKit 语义树 + stdio 行 JSON 协议）：
  - `navigate` / `evaluate` / `semantic.get_tree` / `wait` / `shutdown`
  - `key`（`InputEvent::Keyboard` 真实按下/抬起，支持 `Enter`/`Tab`/`Escape`/方向键/字母数字与 `Control`/`Shift`/`Alt`/`Meta`）
  - `screenshot`（`WebView::take_screenshot` → PNG base64）
  - `mouse`（`click_at`/`hover`/`wheel` 经 `InputEvent::MouseMove/MouseButton/Wheel`）
  - `history`（`WebView::go_back`/`go_forward`/`reload`）
  - `type`（逐字符键盘注入）、`scroll`（`notify_scroll_event(Scroll::Delta(...))`）、`select`（`EmbedderControl::SelectElement` → `select()` + `submit()`）
  - 多进程：`SERVO_BRIDGE_MULTIPROCESS=1` / `--multiprocess` → `--content-process` 内容子进程
- **真实站点流程（B18）**：登录 / 负向 / 登出 / 第二站点真实 form POST / 挑战页 `-32005 Handoff-Suspended` → 人类接管（不自动求解验证码）。
- **WPT**：`dom/` 全量 865 测试 + `html/` 子集 1821 测试（见下）。
- **混沌与性能**：`chaos-suite` 5/5 PASS；`perf_baseline.py`、`site_baseline.py`。

## 快速开始

```bash
# WSL2：单元/集成测试（34 passed）
cd /root/g3/servo-core && cargo test --offline --workspace -j 4

# Windows（Git Bash 下通过 bat 调 vcvars64；target 在 D:/capy-build/）
cmd.exe /c 'C:\tmp\servo-test.bat test --offline --workspace -j 2'
```

真实 Servo 桥构建与端到端（WSL2）：

```bash
cd gate3/servo-bridge
CARGO_TARGET_DIR=/root/g0c/target-linux cargo build --offline \
  --config 'patch.crates-io.servo.path="/root/g0c/servo/components/servo"' -j 4
cd ../.. && cargo build --offline --bin browserd-mcp -j 4

cd gate3/servo-bridge
python3 e2e_drive.py                 # 单进程
python3 e2e_drive.py --multiprocess  # 真实内容子进程
python3 key_screenshot_e2e.py        # 真实键盘事件 + 截图
python3 interaction_e2e.py           # 真实鼠标/滚轮/历史导航
python3 form_controls_e2e.py         # type_keys / scroll_by / select
```

Windows 构建（bat 内含磁盘守卫与 D 盘 target）：

```bat
C:\tmp\servo-bridge-win-key.bat   :: → D:/capy-build/servo-target/debug/servo-bridge.exe
C:\tmp\g0-g1-win.bat              :: → D:/capy-build/g0-g1-target/debug/{browserd-mcp,bg-cli,pool-ctl,chaos-suite,mock-worker}.exe
```

复现命令与预期关键输出：[`gate3/REPRO.md`](gate3/REPRO.md)；证据明细：[`gate3/探针清单.md`](gate3/探针清单.md)。

## 测试与验收

| 门禁 / 探针 | 状态 | 证据 |
| --- | --- | --- |
| Gate 0a（A0/A1/P1–P8） | ✔ 通过 | [`gate0a/探针清单.md`](gate0a/探针清单.md) |
| Gate 0b（B0–B4） | ✔ 通过 | [`gate0b/探针清单.md`](gate0b/探针清单.md) |
| Gate 0c（C0–C4） | ✔ 通过（含 macOS C2 via CI） | [`gate0c/探针清单.md`](gate0c/探针清单.md) |
| Gate 1（G1–G5） | ✔ 通过 | [`gate1/探针清单.md`](gate1/探针清单.md) |
| Gate 3（B1–B18） | ✔ 通过 | [`gate3/探针清单.md`](gate3/探针清单.md) |

- **测试规模**：`cargo test --workspace` **41 passed（Linux）/ 40 passed（Windows）**（`zenith-shm` 1 项 `cfg(target_os = "linux")`）；`chaos-suite` 5/5 PASS；`cargo fmt --check` 0 差异 / `cargo clippy -D warnings` 0 警告。
- **CI**：`linux-tests.yml`（fmt + clippy + `cargo test --workspace --locked` + `chaos-suite`）、`windows-tests.yml`（Windows `cargo test --workspace --locked`）、`audit.yml`（`cargo audit`，每日 + 依赖变更触发）、`coverage.yml`（`cargo llvm-cov --workspace --locked --lcov`，上传 `lcov.info`）、`release.yml`（tag `v*`：Linux/Windows/macOS release 二进制 `browserd-mcp`/`pool-ctl`/`chaos-suite`/`mock-worker` 打包并挂 GitHub Release）、`b14-macos-servo-bridge.yml`（补丁应用（含 fork `0004`/`0005`）+ `servo-bridge`/`browserd-mcp` 构建 + 4 个 e2e 脚本）、`c2-macos-servo.yml`（macOS Seatbelt）、`wpt-smoke.yml`（每日 18:00 UTC：构建带 fork 补丁的 `servoshell`，跑 `shadow-dom/` + `dom/collections`/`dom/abort`/`dom/traversal`；首次运行 success：`Ran 434 tests … 434 ran as expected`，run 52893756222）。
- **真实 Servo 端到端**（WSL2、Windows 原生、macOS CI 均通过）：
  - `e2e_drive.py`：`navigate` Complete、语义树 19→21 节点、`clicked-by-step-action=True`、`spool.status next_seq=2`、`bg-cli ingest events=1 visits=1`（多进程 17→19 节点）。
  - `key_screenshot_e2e.py`：`Enter` 表单提交 `submitted.html?q=hello`、`Ctrl+a` → `keydown:a+ctrl`、800×600 PNG `non_blank_pixels=479171/480000`。
  - `interaction_e2e.py`：`click_at`/`hover`/`wheel`（`scrollY=600`）/`back`/`forward`/`reload` 全 True。
  - `form_controls_e2e.py`：`type_keys` → `value=abc`、`scroll_by` → `scrollY=600`、`select` index 1 → `b|1`、label `Gamma` → `c|2`。
- **WPT**（`--processes 2 --timeout-multiplier 4`）：
  - 全量 `dom/`：`Ran 865 tests … 863 ran as expected`，1 TIMEOUT（`dom/nodes/moveBefore/moveBefore-range-iframe-crash.html`）、1 CRASH [expected TIMEOUT]（`dom/xpath-evaluation-detached-nodes.html`）。
  - `html/` 子集（`rendering`/`syntax`/`webappapis`/`interaction`/`editing`）：`Ran 1821 tests finished in 2916.1 seconds. 1816 ran as expected. 4 tests crashed unexpectedly • 1 tests had unexpected subtest results`（CRASH：`video-aspect-ratio.html`、`video-default-object-width-constrained-by-max-height.html`、`video-default-object-height-constrained-by-max-width.html`、`document-write/contentType.window.html`；unexpected：`document-write/iframe_005.html` PASS [expected FAIL]）。
  - `html/semantics`：`Ran 3208 tests finished in 6268.4 seconds. • 3031 ran as expected. • 150 tests crashed unexpectedly • 5 tests had errors unexpectedly • 18 tests timed out unexpectedly • 16 tests had unexpected subtest results`（失败集中在媒体栈：`media-elements` 110 CRASH/15 TIMEOUT、`the-video-element` 19 CRASH/1 TIMEOUT、`the-audio-element` 13 CRASH）。
  - `html/canvas`：`Ran 4099 tests finished in 631.4 seconds. • 4078 ran as expected. • 12 tests crashed unexpectedly • 1 tests had errors unexpectedly • 3 tests timed out unexpectedly • 1 tests passed unexpectedly • 8 tests had unexpected subtest results`（`imagebitmap/createImageBitmap-*` 与 `wide-gamut-canvas` 视频用例 CRASH/TIMEOUT；`OffscreenRenderingContextId` 缺 `webgl`）。
  - `html/browsers`：`Ran 841 tests finished in 3690.6 seconds. • 833 ran as expected. • 4 tests crashed unexpectedly • 1 tests unexpectedly okay • 4 tests had unexpected subtest results`（4 CRASH：`read-media/cross-origin-video.html`、`read-media/pageload-video.html`、`window-open-aboutblank.html`、`indexed-browsing-contexts-02.html`）。
  - `html/` 小目录（10 个目录）：`Ran 614 tests finished in 2959.3 seconds. • 358 ran as expected. • 91 skipped. • 1 tests crashed unexpectedly • 13 tests had errors unexpectedly • 29 tests timed out unexpectedly • 1 tests unexpectedly okay • 245 tests had unexpected subtest results`（失败集中在 Reporting API、Service Worker/Cache Storage、SharedArrayBuffer 未实现）。
  - `js-misc` 合集（12 个顶层目录）：`Ran 4995 tests finished in 3978.0 seconds. • 4647 ran as expected. • 6 tests crashed unexpectedly • 140 tests had errors unexpectedly • 3 tests timed out unexpectedly • 1 tests unexpectedly okay • 201 tests had unexpected subtest results`（失败集中在 WebCryptoAPI：`crypto.subtle is undefined`）。
  - `css/` 代表目录：`css-color` 396、`css-variables` 252、`css-cascade` 162、`selectors` 842、`css-grid` 2617、`css-backgrounds` 669、`css-writing-modes` 1272、`css-ui` 1089、`css-transforms` 937 全部 `EXIT=0`；`css-text` 2070（2052）、`css-flexbox` 1445（1444）、`css-overflow` 1028（1026）、`css-sizing` 883（830）、`css-fonts` 576（572）。
  - `css/` 其余 72 个目录：20910 测试、16765 as expected（80%），40 个目录 `EXIT=0`；低通过率：`css-view-transitions` 30/558、`css-typed-om` 13/412、`css-highlight-api` 15/141、`css-anchor-position` 82/555、`css-contain` 266/605、`css-layout-api` 19/154、`motion` 17/158、`css-multicol` 317/727（均为 Servo 未实现对应规范）。
  - 核心子集 19 测试全过；`html/dom` 391 全过；`GamepadEvent` 用 `--features "…,gamepad"` 重编后复测通过；`/storage/` 失败根因为 Servo 上游未实现 Storage Buckets API（`navigator.storageBuckets is undefined`）。

## 未做与边界

- WPT：所有顶层目录已跑完（`dom/`、`html/`、`css/` 全量、`js-misc` 与 batch5–11），累计 **71655 测试 / 60078 as expected（83.8%）**，剩余失败集中在未实现 API（Navigation API、Service Worker、WebRTC、WebXR、Web Animations 等）与媒体栈 CRASH；`js-misc` 合集 4995 测试（4647 as expected；其中 `crypto.subtle is undefined` 来自当时未暴露 `crypto.subtle` 的旧 servoshell，当前 16 补丁链构建 `WebCryptoAPI/` 全目录 **340/340 as expected**）；`css/` 已跑 14 个代表目录（`css-grid` 2617、`css-text` 2070、`css-flexbox` 1445、`css-writing-modes` 1272、`css-ui` 1089、`css-overflow` 1028、`css-transforms` 937、`css-sizing` 883、`css-backgrounds` 669、`css-fonts` 576、`css-color` 396、`css-variables` 252、`css-cascade` 162、`selectors` 842）；`css/` 其余 72 个目录 20910 测试（16765 as expected，40 个目录 `EXIT=0`）；`css/` 全量 86 目录合计 35148 测试、30925 as expected（88%）；`referrer-policy` 1483（全过）、`svg` 1594（1593）、`content-security-policy` 958（923）、`mathml` 630（628）、`navigation-api` 534（10）、`service-workers` 336（67）、`shadow-dom` 390（389；fork 0004+0005 后 390/390）、`mixed-content` 388（366）、`scroll-animations` 288（25）、`speculation-rules` 551（30）、`wasm` 626（全过）、`webaudio` 358（350）、`wai-aria` 35（3）、`trusted-types` 250（248）、`web-animations` 208（97）、`webrtc` 271（16）、`upgrade-insecure-requests` 194（188）、`custom-elements` 227（225）、`html-ruby-extensions` 84（4）、`resource-timing` 176（174）、`core-aam` 1（0）、`accname` 22（14）、`webxr` 182（68）、`permissions-policy` 125（26）、`client-hints` 132（47）、`websockets` 800（全过）、`xhr` 442（全过，`EXIT=0`）、`webidl` 63（全过，`EXIT=0`）、`infrastructure` 192（167）、`editing` 891（全过，`EXIT=0`）、`domparsing` 100（全过，`EXIT=0`）、`domxpath` 37（全过，`EXIT=0`）、`webstorage` 54（53）、`webmessaging` 167（166）、`eventsource` 109（全过，`EXIT=0`）、`cookies` 89（72）、`encoding-detection` 75（全过，`EXIT=0`）、`mimesniff` 7（6）、`x-frame-options` 6（全过，`EXIT=0`）、`secure-contexts` 13（全过，`EXIT=0`）、`subresource-integrity` 39（38）、`preload` 90（87）、`performance-timeline` 76（全过，`EXIT=0`）、`user-timing` 61（全过，`EXIT=0`）、`element-timing` 53（0）、`event-timing` 77（64）、`navigation-timing` 62（61）、`paint-timing` 59（57）、`largest-contentful-paint` 75（71）、`layout-instability` 83（6）、`longtask-timing` 22（0）、`scheduler` 118（0）、`requestidlecallback` 21（0）、`page-visibility` 11（全过，`EXIT=0`）、`page-lifecycle` 6（1）、`compat` 41（全过，`EXIT=0`）、`quirks` 55（全过，`EXIT=0`）、`imagebitmap-renderingcontext` 14（全过，`EXIT=0`）、`fullscreen` 102（全过，`EXIT=0`）、`picture-in-picture` 18（2）、`clipboard-apis` 62（全过，`EXIT=0`）、`notifications` 31（全过，`EXIT=0`）、`web-locks` 91（5）、`animation-worklet` 39（0）、`font-access` 12（4）、`screen-orientation` 15（13）、`screen-wake-lock` 19（全过，`EXIT=0`）、`credential-management` 16（全过，`EXIT=0`）、`webdriver` 699（251）、`webgl` 29（2）、`webcodecs` 364（5）、`webauthn` 56（47）、`battery-status` 17（1）、`beacon` 17（16）、`compression` 78（42）、`contenteditable` 6（全过，`EXIT=0`）、`document-policy` 10（0）、`encrypted-media` 100（0）、`fedcm` 82（79）、`file-system-access` 10（0）、`forced-colors-mode` 64（15）、`geolocation` 24（全过，`EXIT=0`）、`html-aam` 36（13）、`html-media-capture` 2（0）、`https-upgrades` 6（1）、`import-maps` 59（全过，`EXIT=0`）、`inert` 29（全过，`EXIT=0`）、`input-events` 35（13）、`keyboard-lock` 7（0）、`loading` 53（18）、`media-capabilities` 12（0）、`media-source` 99（1）、`mediacapture-streams` 60（44）、`netinfo` 3（0）、`network-error-logging` 12（0）、`orientation-event` 29（18）、`payment-request` 33（13）、`permissions-request` 2（全过，`EXIT=0`）、`permissions-revoke` 2（全过，`EXIT=0`）、`pointerlock` 20（7）、`presentation-api` 13（0）、`push-api` 18（2）、`screen-capture` 15（10）、`speech-api` 18（5）、`uievents` 75（全过，`EXIT=0`）、`web-share` 15（8）、`webhid` 6（1）、`webmidi` 1（0）、`webnn` 610（93）、`webrtc-extensions` 14（0）、`webrtc-stats` 11（2）、`webtransport` 151（0）、`webusb` 49（2）、`mediasession` 9（8）、`permissions` 19（全过，`EXIT=0`）、`savedata` 2（0）、`serial` 9（0）、`server-timing` 10（1）、`trust-tokens` 3（0）、`ua-client-hints` 4（0）、`urlpattern` 30（全过，`EXIT=0`）、`vibration` 4（1）、`viewport` 1（0）、`virtual-keyboard` 3（0）、`visual-viewport` 21（全过，`EXIT=0`）、`window-management` 5（4）、`xml` 33（18）；batch10（21 个剩余顶层目录，15 个有测试 + 6 个无 WPT 测试）新增 485 测试 / 161 as expected（`cookiestore` 76/76、`accessibility` 59/60、`acid` 3/3、`cssom` 2/2、`print` 1/1 全过/近全过；`ai` 5/200、`connection-allowlist` 9/90、`js-self-profiling` 0/28 为主）；累计 **71655 测试 / 60078 as expected（83.8%）**。
- Storage Buckets API 与 `StorageManager.estimate().usageDetails`：Servo 0.9.0/fork 未实现，属上游缺失（servo/servo#50077 为存储后端 RFC）。
- 真实站点流程依赖公开网络与站点结构（`login_flow*.py` 使用公开凭据 `student`/`Password123`、`tomsmith`/`SuperSecretPassword!`）；验证码不自动求解。
- Windows 构建需 `C:\tmp\*.bat`（vcvars64 + D 盘 target + 磁盘守卫）；`cargo fmt --all -- --check` 0 差异、`cargo clippy --workspace --all-targets` 0 警告（`zenith-ipc` 两个公开 API 的 `too_many_arguments` 以 `#[allow]` 保留）；CI 已加 `cargo fmt --check` 步骤。

## 更新日志

见 [CHANGELOG.md](CHANGELOG.md)。

## 参考与致谢

- 架构图（控制面 / SHM / 内容进程 / Spool → 图谱数据流）：[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)。
- Agent 接入指南（stdio JSON-RPC / MCP、方法域、错误码、可运行示例）：[`docs/AGENT_INTEGRATION.md`](docs/AGENT_INTEGRATION.md) + [`gate3/servo-bridge/agent_quickstart.py`](gate3/servo-bridge/agent_quickstart.py)。
- `navigate` 等待策略回归 [`gate3/servo-bridge/navigate_wait_e2e.py`](gate3/servo-bridge/navigate_wait_e2e.py)（`NAVWAIT_OK`）与长时稳定性基线 [`gate3/servo-bridge/soak.py`](gate3/servo-bridge/soak.py)（120s 69 轮 0 错误；`browserd-mcp` RSS max 7416KB、`servo-bridge` RSS max 329892KB）；`navigate` 结果新增 `complete`/`timed_out` 字段（超时返回可重试状态，下一站不再回填上一页标题/正文）。
- 可复现构建：`bash fork/build-servoshell-linux.sh`（v0.9.0 + 补丁 → `servoshell`）。
- 致谢：[Servo](https://servo.org/)（引擎核心，派生补丁见 `NOTICE`）、[Web Platform Tests](https://github.com/web-platform-tests/wpt)（结果见 `gate3/wpt-results.md`）、[AccessKit](https://accesskit.dev/)、[surfman](https://github.com/servo/surfman)、[WebRender](https://github.com/servo/webrender)、[jieba-rs](https://github.com/messense/jieba-rs)。

## 许可证

[MIT](LICENSE) © 2026 Human-AI Co-Driving Browser；派生自 Servo 的补丁按 MPL-2.0 处理，见 [NOTICE](NOTICE)。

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
