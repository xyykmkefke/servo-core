# Gate 3 · 证据索引与复现命令（`servo-core` 侧，B1–B18）

> 本文件只列**可复现命令**与**预期关键输出**；完整实测记录、原始日志摘录与未覆盖边界见 [`探针清单.md`](探针清单.md)。
> 环境：WSL2 Ubuntu 24.04（`/root/g3/servo-core` 为仓库同步副本；`/root/g0c/servo` 为 fork；`/root/g0c/target-linux` 为 Servo 构建缓存）；Windows 侧二进制在 `D:/capy-build/g0-g1-target/debug/` 与 `D:/capy-build/servo-target/debug/`（`C:/tmp/g0-g1-target`、`C:/tmp/g0-rust/target` 为指向 D: 的目录 junction，旧路径仍可用）。

## 0. 单元/集成测试（B1–B13）

```bash
# WSL2（29 个测试全过）
cd /root/g3/servo-core && cargo test --offline --workspace -j 4

# Windows（Git Bash 下通过 bat 调 vcvars64）
C:\tmp\servo-test.bat test --offline --workspace -j 2
```

| 探针 | 测试/命令 | 预期关键输出 |
| --- | --- | --- |
| B1 ACL 矩阵 | `bin/browserd-mcp/tests/gate3.rs::acl_matrix_full_adapter` | Human 全方法域允许；Agent 仅白名单会话 + 允许方法；Graph 全拒 |
| B2 写三元组/幂等/抢占/重试 | `gate3.rs::write_triplet_idempotency_preempt_and_retry` | 缺 `request_id`/过期 `lease_epoch` → `-32003`；同三元组重放返回首次结果；`lease.preempt` 递增 epoch 并清空待执行动作 |
| B3 出口 PEP 与租约归属 | `gate3.rs::agent_egress_pep_handoff_release_and_lease` | Agent 越域 → `-32007` + `Handoff-Suspended`；`handoff.release` 后恢复 |
| B4 脱敏 Spool + 真 `bg-cli` | `gate3.rs::spool_export_desensitized_and_status`；`e2e_drive.py` 末尾 `bg-cli ingest/search/stats` | Spool 中 `password=[REDACTED]`；`bg-cli search hunter2` 0 命中、`search 语义树` 命中 |
| B5 审计日志 | `gate3.rs::acl_matrix_full_adapter`；stdio `audit.tail` | 允许/拒绝均记录 `(actor, method, session_id, outcome, detail)` |
| B6 内存仲裁/冷驱逐/背压 | `cargo test -p zenith-arbiter` | 超预算触发 `ResourceExhausted` 与 `Cold-Evicted`；`lease.preempt` 幂等 |
| B7 SHM 违约校验 | `cargo test -p zenith-shm` | 篡改帧被 `rkyv::access` + CRC 拒绝（Linux 真实 `memfd` 双映射） |
| B8 强杀轮换 + `GAP_MARKER` | `cargo test -p zenith-pool --test gate3_pool` | 强杀后备用 Worker 接管并记录 gap |
| B9 混沌套件 | `/root/g3/servo-core/target/debug/chaos-suite`（Windows：`D:/capy-build/g0-g1-target/debug/chaos-suite.exe`） | 5 场景全 PASS（SHM 违约 / 强杀轮换 / 高内存冷驱逐 / `lease.preempt` 幂等 / Spool CRC 门控） |
| B10 适配器 ↔ 子进程池 | `gate3.rs::worker_pool_integration` | `session.create` 返回 `worker_id`；`session.evict_cold` 关闭 Worker |
| B11 语义树脱敏 | `gate3.rs::semantic_tree_is_desensitized` | 节点 `name`/`url` 经 `mask_secrets`，`password=[REDACTED]` |
| B12 MCP 协议兼容 | `gate3.rs::mcp_protocol_compat` | `initialize` 返回 `serverInfo.name=browserd-mcp`；`tools/list`/`tools/call` 可用 |
| B13 SHM 帧校验 × 强杀轮换 | `gate3.rs::shm_frame_validation_and_kill_rotate` | 篡改帧 → `-32006` 并轮换 Worker；新 Worker 语义树正常 |

## 1. B14 真实 Servo `WebView`（`gate3/servo-bridge`）

```bash
# 构建（WSL2）
cd /root/g3/servo-core/gate3/servo-bridge
CARGO_TARGET_DIR=/root/g0c/target-linux cargo build --offline \
  --config 'patch.crates-io.servo.path="/root/g0c/servo/components/servo"' -j 4
cd /root/g3/servo-core && cargo build --offline --bin browserd-mcp -j 4

# 构建（Windows，bat 内已设 D: target + `C:\tmp\disk-guard.ps1` 磁盘守卫；mozjs 预编译包预置在 D: target）
# cmd.exe /c 'C:\tmp\servo-bridge-win-key.bat'   # → D:/capy-build/servo-target/debug/servo-bridge.exe
# cmd.exe /c 'C:\tmp\g0-g1-win.bat'              # → D:/capy-build/g0-g1-target/debug/{browserd-mcp,bg-cli,pool-ctl,chaos-suite,mock-worker}.exe

# 端到端（单进程 / 多进程）
cd /root/g3/servo-core/gate3/servo-bridge
python3 e2e_drive.py
python3 e2e_drive.py --multiprocess

# 真实键盘事件 + 截图
python3 key_screenshot_e2e.py

# 真实鼠标/滚轮/历史导航
python3 interaction_e2e.py

# 真实表单控件（type_keys / scroll_by / select）
python3 form_controls_e2e.py
```

预期关键输出：

- `e2e_drive.py`：`[navigate] -> {"load_status":"Complete","title":"Servo Bridge E2E"}`；`semantic nodes: 19`；`step_action click #btn` 后 `semantic nodes after click: 21; has clicked-by-step-action = True`；`[spool.status] -> {"next_seq":2}`；`--multiprocess` 时 `[servo-bridge] ready (accessibility tree active, multiprocess=true)` 且 `content-process` 子进程拉起。
- `key_screenshot_e2e.py`：`after Enter submit: Submitted|http://127.0.0.1:8793/submitted.html?q=hello|?q=hello`；`keylog after Ctrl+a: keydown:a+ctrl`；`screenshot: width=800 height=600 bytes=6725 non_blank_pixels=479481 total_pixels=480000 png_magic_ok=True`；`KEY_SCREENSHOT_EXIT=0`。
- `interaction_e2e.py`：`after click_at: real-click`；`after hover: hovered`；`after wheel: scrollY=600`；`back: Page B -> Page A`；`forward: Page B`；`after reload: window.__marker=undefined`；`INTERACTION_EXIT=0`。
- `form_controls_e2e.py`：`after type_keys: value=abc`；`after scroll_by: scrollY=600`；`after select index 1: b|1`；`after select label Gamma: c|2`；`FORM_CONTROLS_EXIT=0`。
- macOS：GitHub Actions `b14-macos-servo-bridge`（`macos-latest` arm64）全绿（run 52451488704：补丁应用 + 构建 + e2e 单进程/多进程；`key_screenshot_e2e.py` 步骤已加入 workflow，由后续 run 验证）。
- Windows：`D:/capy-build/servo-target/debug/servo-bridge.exe`（2026-12-29 17:09 重编，含全部桥方法）+ `D:/capy-build/g0-g1-target/debug/browserd-mcp.exe`（17:21 重编，含 `type_keys`/`scroll_by`/`select`）实跑 `e2e_drive.py`（单进程 + `--multiprocess`）、`key_screenshot_e2e.py`、`interaction_e2e.py`、`form_controls_e2e.py` 全部通过（见 `探针清单.md` §3）。

## 2. B15 `RealContentPool` + `pool-ctl`

```bash
# WSL2 / Windows 均可（环境变量见探针清单 §3）
python3 gate3/servo-bridge/real_worker_e2e.py
```

预期：`rotate` 后 `navigate` 加载目标页、语义树 11 节点、`registered content worker pids after rotate` 含新 PID、`new content worker spawned: True`、`bg-cli ingest events=2 gaps=2`。

## 3. B16 WPT（真实 Servo `servoshell`）

推荐用脚本（参数化目录、进程数、日志）：

```bash
cd /root/g3/servo-core/gate3
./wpt-run.sh dom-full dom/                          # 全量 dom/（865 测试）
./wpt-run.sh html-semantics html/semantics/         # 3208 测试
./wpt-run.sh html-canvas html/canvas/               # 4099 测试
./wpt-run.sh css-color css/css-color/               # css 代表目录
```

等价的手动命令（`--processes 4 --timeout-multiplier 4`）：

```bash
export PATH=/root/.local/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
cd /root/g0c/servo
./mach test-wpt --bin /root/g0c/target-linux/debug/servoshell --no-manifest-update \
  --processes 4 --timeout-multiplier 4 dom/
# GamepadEvent 复测（需 gamepad feature 重编 servoshell）
RUSTUP_TOOLCHAIN=1.99.1-x86_64-unknown-linux-gnu CARGO_TARGET_DIR=/root/g0c/target-linux \
  cargo build --offline --bin servoshell --no-default-features \
  --features "bundled,harfrust,js_jit,multiprocess,gamepad" -j 4
```

预期：全量 `dom/` `Ran 865 tests … 863 ran as expected`；`html/semantics` `3031 ran as expected`（媒体栈缺失导致 150 CRASH / 18 TIMEOUT）；`html/canvas` `4078 ran as expected`；`html/browsers` 841（833 as expected）；`html/` 小目录 614（358 as expected + 91 skipped）；`js-misc` 合集 4995（4647 as expected，WebCryptoAPI `crypto.subtle is undefined`）；`css/` 全量 86 目录 35148（30925 as expected，88%，49 个目录 `EXIT=0`）；batch5/6：`referrer-policy` 1483（全过）、`svg` 1594（1593）、`content-security-policy` 958（923）、`mathml` 630（628）、`webvtt/parsing+api` 75（73）、`navigation-api` 534（10）、`service-workers` 336（67）、`shadow-dom` 390（389）、`mixed-content` 388（366）、`scroll-animations` 288（25）、`speculation-rules` 551（30）、`wasm` 626（全过，`EXIT=0`）、`webaudio` 358（350）、`wai-aria` 35（3）、`trusted-types` 250（248）、`web-animations` 208（97）——累计 **71598 测试 / 60071 as expected（83.9%）**（batch8 已含：`mediasession` 9（8）、`permissions` 19（全过，`EXIT=0`）、`savedata` 2（0）、`serial` 9（0）、`server-timing` 10（1）、`trust-tokens` 3（0）、`ua-client-hints` 4（0）、`urlpattern` 30（全过，`EXIT=0`）、`vibration` 4（1）、`viewport` 1（0）、`virtual-keyboard` 3（0）、`visual-viewport` 21（全过，`EXIT=0`）、`window-management` 5（4）、`xml` 33（18））（batch8 已含：`battery-status` 17（1）、`beacon` 17（16）、`compression` 78（42）、`contenteditable` 6（全过，`EXIT=0`）、`document-policy` 10（0）、`encrypted-media` 100（0）、`fedcm` 82（79）、`file-system-access` 10（0）、`forced-colors-mode` 64（15）、`geolocation` 24（全过，`EXIT=0`）、`html-aam` 36（13）、`html-media-capture` 2（0）、`https-upgrades` 6（1）、`import-maps` 59（全过，`EXIT=0`）、`inert` 29（全过，`EXIT=0`）、`input-events` 35（13）、`keyboard-lock` 7（0）、`loading` 53（18）、`media-capabilities` 12（0）、`media-source` 99（1）、`mediacapture-streams` 60（44）、`netinfo` 3（0）、`network-error-logging` 12（0）、`orientation-event` 29（18）、`payment-request` 33（13）、`permissions-request` 2（全过，`EXIT=0`）、`permissions-revoke` 2（全过，`EXIT=0`）、`pointerlock` 20（7）、`presentation-api` 13（0）、`push-api` 18（2）、`screen-capture` 15（10）、`speech-api` 18（5）、`uievents` 75（全过，`EXIT=0`）、`web-share` 15（8）、`webhid` 6（1）、`webmidi` 1（0）、`webnn` 610（93）、`webrtc-extensions` 14（0）、`webrtc-stats` 11（2）、`webtransport` 151（0）、`webusb` 49（2））（batch8 已含：`webcodecs` 364（5）、`webauthn` 56（47））（batch8 已含：`webgl` 29（2））（batch7 已含：`webdriver` 699（251））（batch7 已含：`animation-worklet` 39（0）、`font-access` 12（4）、`screen-orientation` 15（13）、`screen-wake-lock` 19（全过，`EXIT=0`）、`credential-management` 16（全过，`EXIT=0`））（batch7 已含：`clipboard-apis` 62（全过，`EXIT=0`）、`notifications` 31（全过，`EXIT=0`）、`web-locks` 91（5））（batch7 已含：`picture-in-picture` 18（2））（batch7 已含：`page-visibility` 11（全过，`EXIT=0`）、`page-lifecycle` 6（1）、`compat` 41（全过，`EXIT=0`）、`quirks` 55（全过，`EXIT=0`）、`imagebitmap-renderingcontext` 14（全过，`EXIT=0`）、`fullscreen` 102（全过，`EXIT=0`））（batch7 已含：`requestidlecallback` 21（0））（batch7 已含：`longtask-timing` 22（0）、`scheduler` 118（0））（batch7 已含：`largest-contentful-paint` 75（71）、`layout-instability` 83（6））（batch7 已含：`performance-timeline` 76（全过，`EXIT=0`）、`user-timing` 61（全过，`EXIT=0`）、`element-timing` 53（0）、`event-timing` 77（64）、`navigation-timing` 62（61）、`paint-timing` 59（57））（batch7 已含：`preload` 90（87））（batch7 已含：`subresource-integrity` 39（38））（batch7 已含：`x-frame-options` 6（全过，`EXIT=0`）、`secure-contexts` 13（全过，`EXIT=0`））（batch7 已含：`cookies` 89（72）、`encoding-detection` 75（全过，`EXIT=0`）、`mimesniff` 7（6））（batch7 已含：`editing` 891（全过，`EXIT=0`）、`domparsing` 100（全过，`EXIT=0`）、`domxpath` 37（全过，`EXIT=0`）、`webstorage` 54（53）、`webmessaging` 167（166）、`eventsource` 109（全过，`EXIT=0`））（batch7 已含：`infrastructure` 192（167））（batch7 已含：`xhr` 442（全过，`EXIT=0`）、`webidl` 63（全过，`EXIT=0`））（batch6 全部 23 个目录完成）。 batch10（21 个剩余顶层目录，`/root/g3/wpt-top6-*.log`）：`ai` 200（5）、`connection-allowlist` 90（9）、`cookiestore` 76（76）、`accessibility` 60（59）、`js-self-profiling` 28（0）、`svg-aam` 7（2）、`content-dpr` 6（1）、`delegated-ink` 5（3）、`acid` 3（3）、`background-sync` 3（0）、`cssom` 2（2）、`installedapp` 2（0）、`print` 1（1）、`dpub-aam` 1（0）、`graphics-aria` 1（0），另 6 个目录（`annotation-model`/`annotation-protocol`/`annotation-vocab`/`dpub-aria`/`graphics-aam`/`conformance-checkers`）无 WPT 测试；累计 **71598 测试 / 60071 as expected（83.9%）**。各目录汇总表与失败归因见 [`wpt-results.md`](wpt-results.md)，CRASH 用例分类与复现见 [`wpt-crash-triage.md`](wpt-crash-triage.md) 与 [`wpt-crash-repro.sh`](wpt-crash-repro.sh)。日志：`/root/g3/wpt-*.log`（镜像 `D:/capy-build/wpt-logs/`）。

`css/` 全量复跑（逐目录单独日志）：

```bash
cd /root/g0c/servo
for d in tests/wpt/tests/css/*/; do
  name=$(basename "$d")
  ./mach test-wpt --bin /root/g0c/target-linux/debug/servoshell --no-manifest-update \
    --processes 4 --timeout-multiplier 4 "css/$name/" > /root/g3/wpt-css4-$name.log 2>&1
done
```

单个用例复现（抓崩溃 / 挂起，配合 `wpt-crash-triage.md`）：

```bash
cd /root/g0c/servo
./mach test-wpt --bin /root/g0c/target-linux/debug/servoshell --no-manifest-update \
  --timeout-multiplier 4 --log-raw /tmp/one.log \
  html/browsers/the-window-object/accessing-other-browsing-contexts/indexed-browsing-contexts-02.html
# 或脱离 WPT harness 直接跑（见 wpt-crash-repro.sh）
```

## 4. B17 站点基线与性能基线

```bash
cd /root/g3/servo-core/gate3/servo-bridge
python3 site_baseline.py https://docs.rs https://www.baidu.com https://www.bing.com https://example.com \
  https://www.wikipedia.org https://developer.mozilla.org/en-US/ https://news.ycombinator.com https://demo.guru99.com/test/login.html
python3 perf_baseline.py
```

预期：各站 `load_status=Complete` 并记录 `title`/`semantic_nodes`/登录或挑战标记；性能基线 `navigate p50 244.1ms / p95 6079.1ms`、`semantic.get_tree p50 1700.0ms / p95 6471.9ms`（5 站 × 3 次）。日志：`/root/g3/perf-baseline.log`、`/root/g3/site-baseline-8.log`。

复跑记录（2026-12-31，PLAN-15H-3，WSL2 Xvfb）：6 个 e2e 脚本 + 5 个真实站点流程 + `perf_baseline.py`（`navigate p50 475.4ms / p95 1615.2ms`、`semantic.get_tree p50 6042.4ms / p95 8855.1ms`）+ `site_baseline.py`（8 站 `EXIT=0`，wikipedia/HN 本机 DNS 污染 `Error loading page`）全部 `EXIT=0`，日志 `/root/g3/sec42.log`、`/root/g3/e2e-sec41.log`。

复跑记录（2026-12-29，WSL2 Xvfb）：网络恢复后 6/8 站正常（`docs.rs` `Docs.rs` 440 节点、`baidu.com` 847、`bing.com` 496、`example.com` 523、`developer.mozilla.org` 2143、`demo.guru99.com` `Login Page` 411），`wikipedia.org` 与 `news.ycombinator.com` 本机网络 curl 15s 超时不可达（`Error loading page`）；`perf_baseline.py`：`navigate p50=444.0ms / p95=1622.9ms`（min 49.7 / max 5052.6）、`semantic.get_tree p50=5369.3ms / p95=8303.3ms`（min 542.2 / max 10129.7）。首次复跑时因网络抖动 + 并发 WPT 出现 `docs.rs` 3 次 30s 超时与 4 站 `Error loading page`；详见 `探针清单.md` §3。

## 5. B18 真实站点流程（公开凭据 / 本地 mock 挑战页）

```bash
cd /root/g3/servo-core/gate3/servo-bridge
python3 login_flow.py            # practicetestautomation.com：student / Password123 → Logged In Successfully
python3 login_flow_negative.py   # 错误密码 → Your password is invalid!（不跳转）
python3 logout_flow.py           # 登录后点击 Log out → 回到登录页
python3 login_flow_site2.py      # demo.guru99.com 真实 form POST → Successfully Logged in... + Spool 无明文密码
python3 captcha_handoff.py       # 本地 mock 挑战页 → Agent 会话 -32005 Handoff-Suspended → 人类接管手动完成验证
```

预期：`LOGIN_EXIT=0` / `NEG_EXIT=0` / `LOGOUT_EXIT=0` / `SITE2_EXIT=0` / `CAPTCHA_EXIT=0`；`password_leaked_in_spool: False`；验证码**不自动求解**，按人机共驾协议转人工接管。日志：`/root/g3/{login-flow,login-flow-neg,logout-flow,login-flow-site2,captcha-handoff}.log`。

复跑记录（2026-12-29/30，WSL2 Xvfb）：5 个流程全部 `EXIT=0`（`login_ok: True`、`negative_result: Your password is invalid!`、`logout_ok: True`、`site2_login_ok: True`、`captcha_handoff_ok: True`）。三个 `practicetestautomation.com` 脚本改为等待 `document.readyState === 'complete'` 且 `#username`/`#password`/`#submit` 就绪（最多 150s）后再输入，`logout_flow.py` 的 `request_id` 改为全局唯一计数，避免慢加载与 browserd-mcp 幂等缓存导致的假失败。日志：`/root/g3/{login-flows4.log,logout-flow5.log}`。

## 6. 证据文件位置

| 类型 | 位置 |
| --- | --- |
| 探针清单（判据/结果/证据/未覆盖） | `servo-core/gate3/探针清单.md` |
| 端到端脚本 | `servo-core/gate3/servo-bridge/{e2e_drive,key_screenshot_e2e,interaction_e2e,form_controls_e2e,login_flow,login_flow_negative,logout_flow,login_flow_site2,captcha_handoff,perf_baseline,site_baseline,real_worker_e2e}.py` |
| 桥源码 | `servo-core/gate3/servo-bridge/src/main.rs` |
| 适配器源码 | `servo-core/bin/browserd-mcp/src/{lib.rs,servo_bridge.rs}` |
| fork 补丁存档 | `servo-core/gate0c/c1b/c1b.patch`、`gate0c/c3/c3.patch`、`gate0c/c4/c4.patch`、`gate0c/c2/c2.patch`、`gate1/g3b/g3b.patch`、`gate3/zenith-content-worker.patch` |
| CI workflow | `servo-core/.github/workflows/{b14-macos-servo-bridge.yml,linux-tests.yml}` |
| WSL 日志 | `/root/g3/*.log`（`wpt-expand.log`、`wpt-gamepad-retest.log`、`perf-baseline.log`、`key-screenshot.log`、`site-baseline-8.log`、`login-flow*.log`、`captcha-handoff.log`、`ime-ibus.log`） |
