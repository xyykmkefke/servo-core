# Gate 3 · WPT 失败可执行清单（#1 拆解）

> 对应 issue：[servo-core#1 WPT 失败归类追踪（未实现 API 与引擎差异，Servo v0.9.0）](https://github.com/xyykmkefke/servo-core/issues/1)。
> 数据来源：[`wpt-results.md`](wpt-results.md)（累计 66821 测试 / 58372 as expected，87.4%）、[`wpt-crash-triage.md`](wpt-crash-triage.md)、[`探针清单.md`](探针清单.md) B16，以及本 fork 的补丁回归（`fork/README.md`）。
> 目的：把 #1 里按目录罗列的大量「未实现 / 差异」，拆成**能直接动手的工单**（改哪个文件、跑哪个 WPT 用例、验收标准是什么），并明确哪些**不该**在本 fork 里碰。

## 0. 判据：什么算「fork 能落地」

满足以下全部条件才进 A 类（fork 补丁）：

1. 根因在单个组件内、改动面通常 < ~150 行（IDL/WebIDL + 一个 DOM 实现文件，或 net 里一处逻辑）；
2. 有一条 WPT 单用例（或一个子测试）能在 `servoshell` 上稳定复现 `FAIL`，打完补丁后稳定 `PASS`（`./mach test-wpt ... <path>` 退出码 0、`Unexpected 0`）；
3. 不依赖媒体解码栈、Service Worker、多进程架构重写、SpiderMonkey 新特性；
4. 行为与规范一致（哪怕只是「规范要求拒绝时正确拒绝」这种最小语义），不是为了让测试变绿而写假实现。

不满足的进 B 类（上游/大改）或 C 类（不可做：媒体栈 CRASH/TIMEOUT、runner 归类差异）。

## 1. 已落地的 fork 修复（回归基线）

| 补丁 | 目标 WPT | 修复前 | 修复后 | 证据 |
| --- | --- | --- | --- | --- |
| `0004` + `0005` | `shadow-dom/`（999 层嵌套 shadow root） | CRASH（`bind_to_tree` 递归栈溢出 / StyleThread 栈不足） | 单用例 `EXIT=0`，`shadow-dom/` 390/390 | `fork/README.md` #9/#10，`wpt-crash-triage.md` |
| `0006` | `html/semantics/forms/the-select-element/*`（embedder `<select>` 下拉） | 点击 `<select>` 无反应（focus 事件立刻把下拉控件隐藏） | `shell-launch` 回归 `select open/submit` 全过 | `fork/README.md` #11，`human-shell/tools/shell-launch/regression.sh` |
| `0007` | 长时导航 RSS（非 WPT，探针） | 1500 次导航 HWM 385 MiB，GC 后谷值 331→349 MiB 爬升 | HWM 325 MiB，平台期 322→325 MiB | `探针清单.md`（`rss_probe.py`） |
| `0008` | 长时**单页** RSS（非 WPT，探针） | 单页持续分配时按 SpiderMonkey 自身 ~37 MiB 阈值才回收 | 消息循环按「上次 GC 后存活 + 8 MiB」回收 | 本文件 §1.1、`探针清单.md` |
| `0009` | `window-management/additional-windowing-controls.tentative.https.html` | 4 FAIL（`window.maximize/minimize/restore/setResizable is not a function`）+ 1 FAIL（方法未暴露） | **5/5 子测试通过**；`window-management/` 5/5 as expected（原 4/5） | `/root/g3/wpt-fix-0009.log`、`/root/g3/wpt-fixdir-window-management.log` |
| `0010` | `beacon/beacon-basic.https.window.html` | 2 FAIL（`Payload size restriction should be accumulated: type = string / arraybuffer`） | **25/25 子测试通过**；`beacon/` 17/17 as expected（原 16/17） | `/root/g3/wpt-fix-0010.log`、`/root/g3/wpt-fixdir-beacon.log` |
| `0011` | `installedapp/`（`installedapp.https.window.html` + `idlharness.https.window.html`） | 0/2（`getInstalledRelatedApps` 未定义；iframe 内 `TypeError` 而非 `InvalidStateError`） | **2/2 as expected** | `/root/g3/wpt-cand-installedapp2.log` |

### 1.1 `0008` 的验收口径（单页 / 空闲场景）

- 探针页面：`setInterval(50ms)` 每轮分配 400 ×（1 KiB 字符串 + 对象 + 游离 `<div>`），单页不导航。
- 对比：`servoshell.pre-0010`（仅 0007）vs `servoshell`（0008+0009+0010），`--headless` 跑 60 s，每 1 s 采 `/proc/<pid>/status` 的 `VmRSS`/`VmHWM`。
- 通过标准：0008 构建的 RSS 平台期明显低于 0007 构建，且 0007 的导航探针（`PROBE_N=1500`）不因 0008 回退。

## 2. A 类：下一批可 fork 落地的小 bug（按优先级）

| 优先级 | 目标 | 现状（证据） | 入口 | 验收 |
| --- | --- | --- | --- | --- |
| ~~P1~~ 已完成 | `installedapp/*`（2 用例） | 已由 fork `0011` 修复：`getInstalledRelatedApps()` 在 iframe 内以 `InvalidStateError` 拒绝、顶层解析为空序列；`installedapp/` 2/2 as expected | `components/script/dom/navigator/navigator.rs`、`Navigator.webidl`、`Bindings.conf` | 已验证 `/root/g3/wpt-cand-installedapp2.log`（`EXIT=0`） |
| ~~P1~~ 已验证通过 | `webmessaging/postMessage_CryptoKey_insecure.sub.html` | 0008–0011 构建单用例复跑 `EXIT=0`（`Expected results: 2 / Unexpected results: 0`）；top3 批次的 `TIMEOUT [expected OK]` 未再复现（疑似 debug 构建慢/超时倍率），保留记录，若回归再查 | `components/script/dom/window/window.rs` `postMessage` | `/root/g3/wpt-cand-postmessage.log` |
| ~~P2~~ 已验证（无需补丁） | `trusted-types` 中 `script-src CSP directive is properly set.` | 2026-12-30 的 top2-trusted-types 批次 250 测试 / 248 as expected，仅 `script-enforcement-008/009.https.html` 该子测试报 `TypeError: can't access property "digest", window.crypto.subtle is undefined`；根因不是 Trusted Types：当时所用 servoshell 未暴露 `crypto.subtle`。当前 fork 构建（`--features "bundled,harfrust,js_jit,multiprocess,gamepad"`，默认 features → `servo/default_web_features` → `subtlecrypto`；`script_webcrypto/subtlecrypto` 已转发 `script_bindings/subtlecrypto`，满足 `Crypto.webidl` 的 `// skip-unless CARGO_FEATURE_SUBTLECRYPTO`）已暴露 `crypto.subtle`：两用例复跑 **2/2 as expected**（`/root/g3/wpt-cand-tt-subtle.log`，exit 0），`WebCryptoAPI/digest/` **2/2 as expected**（`/root/g3/wpt-cand-webcrypto-digest.log`，exit 0），全目录 `trusted-types/` **250 测试 / 249 as expected**（`/root/g3/wpt-cand-tt-full.log`；唯一意外 `trusted-types-navigation.html?21-25` 在单进程复跑 0 unexpected，`/root/g3/wpt-cand-tt-nav.log`） | `components/script_bindings/webidls/Crypto.webidl`、`components/script/Cargo.toml`（`subtlecrypto`）、`components/script_webcrypto/Cargo.toml` | 无需 fork 补丁；`wpt-results.md` 的 `cand-tt-full` 行 |
| P2 | `beacon/beacon-redirect.https.window.html` 等已全过，作为回归基线 | `beacon/` 17/17 as expected（0010 后） | `components/net/fetch/methods.rs` | 每次动 fetch/keepalive 都重跑 `beacon/` |
| P3 | `webstorage` 中 `FAIL [expected TIMEOUT] StorageKey: test 3P about:blank window opened from a 3P iframe` | top3-webstorage：54/53，属 WPT 期望（TIMEOUT）与 runner 归类差异，非引擎 bug | — | 不改；记录在 `wpt-results.md` |
| P3 | `dom/xpath-evaluation-detached-nodes.html` `CRASH [expected TIMEOUT]` | dom-rest：62/61，runner 归类差异 | — | 不改；记录在 `wpt-crash-triage.md` |

> 备注：A 类候选中 `installedapp/` 与 `webmessaging` 尚未在本轮验证，重跑命令与日志命名沿用 `gate3/wpt-run.sh <name> <path>`；通过后按 §4 流程补 `fork/00xx-*.patch` 并更新 `fork/README.md` 与 CI 补丁链。

## 3. B 类：需要上游实现 / 大改（不在本 fork 做）

按 #1 的目录归类，失败根因是整块 API 缺失或架构差异，单靠小补丁无法通过：

- **整块 API 未实现**：Navigation API（`navigation-api/` 534 测试）、Service Worker + Cache Storage（`service-workers/` 336、`background-fetch/`、`content-index/`、`periodic-background-sync/`、`connection-allowlist/`）、WebRTC（`webrtc/` 271、`webrtc-encoded-transform/`）、WebXR（`webxr/` 182）、Scroll-driven animations（`scroll-animations/` 288）、Speculation Rules（`speculation-rules/` 551）、Web Animations 时间线（`web-animations/` 208）、Web Locks（`web-locks/` 91）、Worklets / Animation Worklet（`worklets/`、`animation-worklet/`）、Element Timing / Layout Instability / Long Tasks / Long Animation Frames / `requestIdleCallback` / Scheduler API（`element-timing/`、`layout-instability/`、`longtask-timing/`、`long-animation-frame/`、`requestidlecallback/`、`scheduler/`）、Picture-in-Picture（`picture-in-picture/` 18）、Font Access（`font-access/` 12）、WebCrypto（`WebCryptoAPI/` 4995 中 4647 as expected；2026-12-30 批次的 `crypto.subtle is undefined` 来自当时未暴露 `crypto.subtle` 的旧 servoshell，当前构建已暴露：`WebCryptoAPI/digest/` 2/2 as expected，`/root/g3/wpt-cand-webcrypto-digest.log`；剩余为算法/错误类型缺口）、OPFS（`fs/` 103）、WebMCP（`webmcp/` 86）、AI API（`ai/` 200）、传感器类（`orientation-sensor/`、`accelerometer/`、`ambient-light/`、`gyroscope/`、`magnetometer/`、`proximity/`、`generic-sensor/`）、Payment Request（`payment-method-manifest/` 11）、Soft navigation heuristics（`soft-navigation-heuristics/` 96）、Signed Exchange（`signed-exchange/` 60）、Web Bundle（`web-bundle/` 29）、Shape Detection（`shape-detection/` 28）、Self Profiling（`js-self-profiling/` 28）、Storage Access API（`storage-access-api/` 42）、Compute Pressure（`compute-pressure/` 45）、Digital Credentials（`digital-credentials/` 32）、Device Bound Session Credentials（`device-bound-session-credentials/` 34）。
- **架构/多进程相关**：`html/cross-origin-opener-policy`、`html/cross-origin-embedder-policy`、`html/document-isolation-policy`、`html/infrastructure`（SharedArrayBuffer 等 245 unexpected subtest）、`webdriver/`（BiDi 未实现）、`wai-aria/` + `accname/` + `core-aam/`（无障碍树映射差异）、`permissions-policy/`、`client-hints/`、`cookies/`（SameSite 跨站行为）。
- **CSS 排版长尾**：`css-text`（18）、`css-flexbox`（1）、`css-fonts`（4）、`css-sizing`（26，依赖 Web Animations）等，属于 Stylo 与参考实现的细节差异，收益低。

## 4. C 类：不可做（媒体栈 CRASH / TIMEOUT）

以下目录的意外结果以 **CRASH / TIMEOUT** 为主，根因是 Servo 媒体解码栈缺失或 debug 构建超时，不是 DOM/API 逻辑 bug；已在 [`wpt-crash-triage.md`](wpt-crash-triage.md) 与 issue #2 归类：

- `webaudio/`（358/350）、`mixed-content/`（388/366）、`mediasession/`（`media-session-artwork-fetch.https.html` CRASH）、`mimesniff/`（`media-sniff.window.html` CRASH）、`navigation-timing/`（`dom-interactive-media-document.html` CRASH）、`paint-timing/`（`fcp-video-frame.html` TIMEOUT）、`resource-timing/`（`initiator-type/audio.html` 3 个 subtest + `video.html` CRASH）、`css-overflow/`（`overflow-video*.html` TIMEOUT）、`html/semantics/media-elements`（110 CRASH / 15 TIMEOUT）等。
- 处理方式：在 `wpt-results.md` 记录、不追补丁；等上游媒体栈（或换 release 构建）再复测。

## 5. 执行流程（每个 A 类工单照做）

1. 复现：`cd /root/g3/servo-core/gate3 && SERVOSHELL_BIN=/root/g3/bin/servoshell PROCESSES=1 TIMEOUT_MULTIPLIER=4 ./wpt-run.sh <name> <path>`，日志 `/root/g3/wpt-<name>.log`，确认失败子测试与根因文件。
2. 改 fork：在 `/root/g0c/servo`（WSL）与 `D:/capy-build/g0-fork/servo`（Windows）同步改动；必要时在 `components/script_bindings/codegen/Bindings.conf` 登记 `realm`/`cx` 方法（见 `0009`）。
3. 生成补丁：`git diff -- <files>` → `servo-core/fork/00xx-<slug>.patch`，并在 `fork/README.md` 补一行（编号、改动、上游背景）。
4. 验证补丁链：`bash C:/tmp/check-patch-chain.sh`（在纯净 v0.9.0 worktree 上按 CI 顺序重放全部补丁，输出 `CHAIN_APPLY_OK`）。
5. 重建并回归：`rebuild-servoshell-0010.sh`（WSL）→ 重跑目标 WPT（单用例 + 所属目录），再跑一次 `beacon/`、`window-management/` 等已修目录防止回退；Windows 侧重建 `shell-launch.exe`（`build-shell-launch-win.ps1`）。
6. 记录：更新 `wpt-results.md` 对应行、`fork/README.md`、`探针清单.md`（新探针/回归命令），并在 #1 评论进展。
