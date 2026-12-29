# Gate 3 · WPT 结果汇总（真实 Servo `servoshell`）

> 环境：WSL2 Ubuntu 24.04；`servoshell` = fork 构建（`/root/g0c/target-linux/debug/servoshell`，`--features "bundled,harfrust,js_jit,multiprocess,gamepad"`）；命令见 [`wpt-run.sh`](wpt-run.sh)（`--no-manifest-update --processes 4 --timeout-multiplier 4`）。
> 日志在 WSL `/root/g3/wpt-*.log`，并镜像到 `D:/capy-build/wpt-logs/`。完整证据与说明见 [`探针清单.md`](探针清单.md) B16。

## 汇总表

| 运行 | 目录 / 范围 | 测试数 | as expected | 意外结果 | 日志 | 结论 |
| --- | --- | --- | --- | --- | --- | --- |
| dom-full | `dom/`（全量） | 865 | 863 | 1 TIMEOUT（`dom/nodes/moveBefore/moveBefore-range-iframe-crash.html`）+ 1 CRASH [expected TIMEOUT]（`dom/xpath-evaluation-detached-nodes.html`） | `/root/g3/wpt-dom-full.log` | 已跑完；2 项为既有记录（debug 慢 / runner 归类差异） |
| dom-subset | 核心子集 19 测试（`dom/nodes` + `dom/events` + `html/dom`） | 19 | 19 | 0 | `/root/g3/wpt-subset.log` | 全过 |
| dom-nodes | `dom/nodes` | 453 | 450 | 3 CRASH（`NodeList-static-length-getter-tampered-indexOf-{1,2,3}` debug 77s 超时）；`--timeout-multiplier 4` 重跑 3 个全过 | `/root/g3/wpt-dom-nodes.log`、`wpt-crash-retry.log` | 超时非崩溃 |
| dom-events | `dom/events` | 218 | 217 | 1 subtest（`Event-timestamp-high-resolution.https.html`：GamepadEvent 未暴露） | `/root/g3/wpt-dom-events.log` | 见 gamepad-retest |
| html-dom | `html/dom` | 391 | 391 | 0 | `/root/g3/wpt-html-dom.log` | 全过 |
| dom-more | `dom/collections` + `dom/abort` + `dom/traversal` + `dom/ranges` | 118 | 118 | 0 | `/root/g3/wpt-dom-more.log` | 全过 |
| dom-rest | `dom/lists` + `dom/observable` + 6 个顶层 dom 测试 | 62 | 61 | 1 CRASH [expected TIMEOUT]（`dom/xpath-evaluation-detached-nodes.html`） | `/root/g3/wpt-dom-rest.log` | runner 归类差异 |
| expand | `dom/events dom/nodes url console hr-time gamepad touch-events storage` | 868 | 825 | 1 TIMEOUT + 36 unexpected subtest（22 个 `/storage/` Storage Buckets 未实现 + GamepadEvent + 其余） | `/root/g3/wpt-expand.log` | `url`/`console`/`hr-time`/`gamepad`/`touch-events` 全过 |
| gamepad-retest | `dom/events/Event-timestamp-high-resolution.https.html`（启用 `gamepad` feature 重编后） | 1 | 1 | 0 | `/root/g3/wpt-gamepad-retest.log` | 通过（默认构建未启用 `gamepad` feature） |
| html-subset | `html/rendering`、`html/syntax`、`html/webappapis`、`html/interaction`、`html/editing` | 1821 | 1816 | 4 CRASH（`video-aspect-ratio.html`、`video-default-object-width-constrained-by-max-height.html`、`video-default-object-height-constrained-by-max-width.html`、`document-write/contentType.window.html`）+ 1 subtest（`document-write/iframe_005.html` PASS [expected FAIL]） | `/root/g3/wpt-html-subset.log` | 视频用例 CRASH 属媒体栈缺失 |
| html-semantics | `html/semantics` | 3208 | 3031 | 150 CRASH + 5 ERROR + 18 TIMEOUT + 16 unexpected subtest | `/root/g3/wpt-html-semantics.log` | 失败集中在媒体栈：`media-elements` 110 CRASH/15 TIMEOUT、`the-video-element` 19 CRASH/1 TIMEOUT、`the-audio-element` 13 CRASH |
| html-canvas | `html/canvas` | 4099 | 4078 | 12 CRASH + 1 ERROR + 3 TIMEOUT + 1 passed unexpectedly + 8 unexpected subtest | `/root/g3/wpt-html-canvas.log` | 集中在 `imagebitmap/createImageBitmap-*` 与 `wide-gamut-canvas` 视频用例；`OffscreenRenderingContextId` 缺 `webgl` 枚举 |
| html-browsers | `html/browsers` | 841 | 进行中 | — | `/root/g3/wpt-html-browsers.log` | 设备离线时在 155/841 中断，已重启 |
| html-small | `html/cross-origin-*`、`infrastructure`、`user-activation`、`obsolete`、`links`、`capability-delegation`、`meta`、`the-xhtml-syntax` | ~430 | 排队中 | — | `/root/g3/wpt-html-small.log` | 待跑 |

## 失败归因（初步）

| 类别 | 例子 | 归因 |
| --- | --- | --- |
| 媒体栈缺失 | `embedded-content/media-elements/*`、`the-video-element/*`、`the-audio-element/*`、`canvas/.../video*.html` | Servo 0.9.0/fork 未实现完整媒体播放管线（CRASH/TIMEOUT） |
| WebGL 枚举 | `OffscreenRenderingContextId` 缺 `webgl` | servoshell 构建未启用 WebGL / OffscreenCanvas WebGL 上下文 |
| GamepadEvent | `dom/events/Event-timestamp-high-resolution.https.html` | 默认构建未启用 `gamepad` feature；启用后复测通过 |
| Storage Buckets | `/storage/` 22 个测试 | Servo 上游未实现 Storage Buckets API（`navigator.storageBuckets is undefined`） |
| debug 慢测试 | `NodeList-static-length-getter-tampered-indexOf-*` | debug 构建 77s 超时，`--timeout-multiplier 4` 重跑通过 |
| runner 归类差异 | `dom/xpath-evaluation-detached-nodes.html` | WPT 元数据预期 TIMEOUT，runner 记为 CRASH [expected TIMEOUT] |
