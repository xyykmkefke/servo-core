# Gate 3 · WPT 结果汇总（真实 Servo `servoshell`）

> 环境：WSL2 Ubuntu 24.04；`servoshell` = fork 构建（`/root/g0c/target-linux/debug/servoshell`，`--features "bundled,harfrust,js_jit,multiprocess,gamepad"`）；命令见 [`wpt-run.sh`](wpt-run.sh)（`--no-manifest-update --processes 4 --timeout-multiplier 4`）。
> 日志在 WSL `/root/g3/wpt-*.log`，并镜像到 `D:/capy-build/wpt-logs/`。完整证据与说明见 [`探针清单.md`](探针清单.md) B16；崩溃（CRASH）用例的分类与复现见 [`wpt-crash-triage.md`](wpt-crash-triage.md)。
> 追踪 issue：[#1 未实现 API 与引擎差异](https://github.com/xyykmkefke/servo-core/issues/1) · [#2 CRASH 用例](https://github.com/xyykmkefke/servo-core/issues/2) · [#3 覆盖扩展](https://github.com/xyykmkefke/servo-core/issues/3)。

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
| html-browsers | `html/browsers` | 841 | 833 | 4 CRASH + 1 unexpectedly OK + 4 unexpected subtest | `/root/g3/wpt-html-browsers.log` | 3690.6s；4 CRASH：`read-media/cross-origin-video.html`、`read-media/pageload-video.html`、`navigating-across-documents/initial-empty-document/window-open-aboutblank.html`、`the-window-object/accessing-other-browsing-contexts/indexed-browsing-contexts-02.html`；意外子测试：`navigation-unload-same-origin-fragment.html`（PASS [expected FAIL]）、`refresh/same-document-refresh.html`（PASS [expected FAIL]）、`cross-origin-top-navigation-with-user-activation-in-parent.window.html`（OK [expected TIMEOUT]，子测试 FAIL）、`replace-before-load/window-open-popup.html`（子测试 FAIL） |
| html-small | `html/cross-origin-opener-policy`、`html/cross-origin-embedder-policy`、`html/document-isolation-policy`、`html/infrastructure`、`html/user-activation`、`html/obsolete`、`html/links`、`html/capability-delegation`、`html/meta`、`html/the-xhtml-syntax` | 614 | 358（另有 91 skipped） | 1 CRASH + 13 ERROR + 29 TIMEOUT + 1 unexpectedly OK + 245 unexpected subtest | `/root/g3/wpt-html-small.log` | 2959.3s；失败集中在 Reporting API（`cross-origin-opener-policy/reporting` 50、`historical` 10）、Service Worker / Cache Storage（`cross-origin-embedder-policy/credentialless` 25，`navigator.serviceWorker is undefined` / `caches is not defined`）、SharedArrayBuffer（`infrastructure/safe-passing-of-structured-data` 21，`SharedArrayBuffer is not defined`）；1 CRASH 为 `user-activation/navigate-sameorigin-chain.html` |
| js-misc | `fetch/`、`workers/`、`encoding/`、`streams/`、`FileAPI/`、`IndexedDB/`、`WebCryptoAPI/`、`pointerevents/`、`resize-observer/`、`intersection-observer/`、`selection/`、`focus/` | 4995 | 4647 | 6 CRASH + 140 ERROR + 3 TIMEOUT + 1 unexpectedly OK + 201 unexpected subtest | `/root/g3/wpt-js-misc.log` | 3978.0s；失败集中在 WebCryptoAPI（`crypto.subtle is undefined`、`modern-algos`/`secure-curves`、错误类型 `SyntaxError`/`DataError` 实际为 `TypeError`）与少量 `fetch/`（content-encoding br/zstd、orb、metadata、range）与 IndexedDB sharedworker 超时 |
| css-color | `css/css-color` | 396 | 396 | 0 | `/root/g3/wpt-css-color.log` | 75.5s，全过（`EXIT=0`） |
| css-variables | `css/css-variables` | 252 | 252 | 0 | `/root/g3/wpt-css-variables.log` | 69.8s，全过（`EXIT=0`） |
| css-cascade | `css/css-cascade` | 162 | 162 | 0 | `/root/g3/wpt-css-cascade.log` | 14.8s，全过（`EXIT=0`） |
| css-selectors | `css/selectors` | 842 | 842 | 0 | `/root/g3/wpt-css-selectors.log` | 314.2s，全过（`EXIT=0`） |
| css-grid | `css/css-grid` | 2617 | 2617 | 0 | `/root/g3/wpt-css-grid.log` | 166.0s，全过（`EXIT=0`） |
| css-text | `css/css-text` | 2070 | 2052 | 18 个测试/子测试（`PASS [expected FAIL]` 与 `FAIL [expected PASS]`） | `/root/g3/wpt-css-text.log` | 198.2s；`line-break/*-hyphens-001`、`word-break/*`、`white-space-intrinsic-size-023`、`hanging-punctuation-inline-001`、`segment-break-transformation-unremovable-1..4` 等排版差异 |
| css-flexbox | `css/css-flexbox` | 1445 | 1444 | 1 FAIL（`flexbox-align-self-horiz-001-block.xhtml`） | `/root/g3/wpt-css-flexbox.log` | 174.5s |
| css-overflow | `css/css-overflow` | 1028 | 1026 | 2 TIMEOUT（`overflow-video.html`、`overflow-video-hidden.html`） | `/root/g3/wpt-css-overflow.log` | 336.2s；视频栈缺失 |
| css-sizing | `css/css-sizing` | 883 | 830 | 1 CRASH + 26 unexpected subtest | `/root/g3/wpt-css-sizing.log` | 325.0s；`contain-intrinsic-size`（Web Animations 未支持：`'from' value should be supported`、`Web Animations should be supported`） |
| css-fonts | `css/css-fonts` | 576 | 572 | 4（`font-variant-emoji-1.html`、`test-synthetic-italic.html`、`matching/font-unicode-presented-as-emoji-outline.html` 等） | `/root/g3/wpt-css-fonts.log` | 224.3s |
| css-backgrounds | `css/css-backgrounds` | 669 | 669 | 0 | `/root/g3/wpt-css-backgrounds.log` | 575.4s，全过（`EXIT=0`） |
| css-writing-modes | `css/css-writing-modes` | 1272 | 1272 | 0 | `/root/g3/wpt-css-writing-modes.log` | 80.3s，全过（`EXIT=0`） |
| css-ui | `css/css-ui` | 1089 | 1089 | 0 | `/root/g3/wpt-css-ui.log` | 241.8s，全过（`EXIT=0`） |
| css-transforms | `css/css-transforms` | 937 | 937 | 0 | `/root/g3/wpt-css-transforms.log` | 571.0s，全过（`EXIT=0`） |
| css-rest | `css/` 其余 72 个目录（`CSS2`、`compositing`、`css-align` … `reference`，batch4） | 20910 | 16765 | 40 个目录 `EXIT=0`；失败集中在 `css-view-transitions`（30/558）、`css-typed-om`（13/412）、`css-highlight-api`（15/141）、`css-anchor-position`（82/555）、`css-contain`（266/605）、`css-counter-styles`（68/272）、`css-layout-api`（19/154）、`motion`（17/158）、`css-multicol`（317/727）、`css-ruby`（74/182）、`css-scroll-snap`（46/227）、`css-scroll-anchoring`（28/86）、`css-viewport`（41/155）、`css-masking`（348/598）、`css-break`（1129/1315）、`CSS2`（6352/6353） | `/root/g3/wpt-css4-*.log`（逐目录） | 72 个目录共 20910 测试、16765 as expected（80%）；`EXIT=0` 的 40 个目录：`css-align`、`css-animations`、`css-color-hdr`、`css-content`、`css-device-adapt`、`css-easing`、`css-env`、`css-font-loading`、`css-forms`、`css-gaps`、`css-image-animation`、`css-images`、`css-link-params`、`css-lists`、`css-logical`、`css-motion-path`、`css-navigation`、`css-nesting`、`css-paint-api`、`css-painting`、`css-position`、`css-properties-values-api`、`css-pseudo`、`css-shadow`、`css-style-attr`、`css-syntax`、`css-tables`、`css-transitions`、`css-values`、`css-will-change`、`css-zoom`、`cssom`、`cssom-view`、`fetching`、`fill-stroke`、`filter-effects`、`geometry`、`mediaqueries`、`printing`、`reference` |
| css-total | `css/` 全部 86 个目录（14 代表 + 72 batch4） | 35148 | 30925 | 见上 | `/root/g3/wpt-css*.log` | 合计 35148 测试、30925 as expected（88%）；49 个目录 `EXIT=0` |
| top-referrer-policy | `referrer-policy/` | 1483 | 1483 | 0 | `/root/g3/wpt-top-referrer-policy.log` | 10494.4s（约 2.9h，大量 iframe 用例），全过（`EXIT=0`） |
| top-svg | `svg/` | 1594 | 1593 | 1 | `/root/g3/wpt-top-svg.log` | 1292.5s |
| top-csp | `content-security-policy/` | 958 | 923 | 35 项失败 | `/root/g3/wpt-top-content-security-policy.log` | 1101.1s |
| top-mathml | `mathml/` | 630 | 628 | 2 | `/root/g3/wpt-top-mathml.log` | 3718.1s |
| top-webvtt | `webvtt/`（`rendering` 含视频用例，运行 129/328 后取消） | 328（部分） | — | 视频 cue 用例大量 TIMEOUT | `/root/g3/wpt-top-webvtt.log` | 视频渲染用例 4x 超时过慢，已取消并改跑 `webvtt/parsing` + `webvtt/api`（见下） |
| top2-webvtt-parsing | `webvtt/parsing/` + `webvtt/api/` | 75 | 73 | 2 | `/root/g3/wpt-top2-webvtt-parsing.log` | 83.8s |
| top2-navigation-api | `navigation-api/` | 534 | 10 | 524 项失败 | `/root/g3/wpt-top2-navigation-api.log` | 595.9s；Navigation API 未实现（`navigation` 对象/`navigate` 事件缺失） |
| top2-service-workers | `service-workers/` | 336 | 67 | 269 项失败 | `/root/g3/wpt-top2-service-workers.log` | 7423.9s（约 2h，Service Worker 用例超时为主）；Servo 未实现 Service Worker |
| top2-shadow-dom | `shadow-dom/` | 390 | 389 | 1（`build-deep-detached-shadow-then-append-text.html` 栈溢出 CRASH） | `/root/g3/wpt-top2-shadow-dom.log` | 114.5s；fork 补丁 0004+0005 后复跑 390/390（`/root/g3/shadow-fix-dir32.log`） |
| top2-mixed-content | `mixed-content/` | 388 | 366 | 22 项（媒体栈 CRASH 为主） | `/root/g3/wpt-top2-mixed-content.log` | 2837.0s；失败集中在 `video-tag`/`audio-tag`/`video-upgrade` 等媒体栈用例（CRASH）与部分 `autoupgrades` |
| top2-scroll-animations | `scroll-animations/` | 288 | 25 | 263 项（TIMEOUT 为主） | `/root/g3/wpt-top2-scroll-animations.log` | 776.5s；Servo 未实现 Scroll-driven animations（`scroll-timeline`/`view-timeline` 相关用例超时） |
| top2-speculation-rules | `speculation-rules/` | 551 | 30 | 521 项（TIMEOUT 为主） | `/root/g3/wpt-top2-speculation-rules.log` | 406.1s；Servo 未实现 Speculation Rules API（`<script type="speculationrules">`） |
| top2-wasm | `wasm/` | 626 | 626 | 0 | `/root/g3/wpt-top2-wasm.log` | 194.3s，全过（`EXIT=0`） |
| top2-webaudio | `webaudio/` | 358 | 350 | 8 项（媒体元素音源 CRASH + 多声道 TIMEOUT） | `/root/g3/wpt-top2-webaudio.log` | 584.8s；失败集中在 `mediaelementaudiosourcenode`（CRASH）与 `audiobuffersource-multi-channels`（TIMEOUT） |
| top2-wai-aria | `wai-aria/` | 35 | 3 | 32 项（unexpected subtest） | `/root/g3/wpt-top2-wai-aria.log` | 35.4s；ARIA role/属性计算差异为主 |
| top2-trusted-types | `trusted-types/` | 250 | 248 | 2 项（unexpected subtest） | `/root/g3/wpt-top2-trusted-types.log` | 596.6s；`script-src` 等 2 项子测试差异（根因：当时 servoshell 未暴露 `crypto.subtle`） |
| cand-tt-subtle | `trusted-types/script-enforcement-008.https.html` + `009` | 2 | 2 | 0 | `/root/g3/wpt-cand-tt-subtle.log` | `EXIT=0`；`script-src CSP directive is properly set.` 通过（`crypto.subtle` 已暴露） |
| cand-tt-full | `trusted-types/`（全量，`cand-tt-subtle` 同一二进制） | 250 | 249 | 1 项（unexpected subtest：`trusted-types-navigation.html?21-25`，并行 debug 负载下偶发） | `/root/g3/wpt-cand-tt-full.log` | 792.2s；单跑 `trusted-types-navigation.html` → `Ran 44 checks (36 subtests, 8 tests) … Got 0 unexpected results`（`/root/g3/wpt-cand-tt-nav.log`，exit 0） |
| cand-webcrypto-digest | `WebCryptoAPI/digest/` | 2 | 2 | 0 | `/root/g3/wpt-cand-webcrypto-digest.log` | `EXIT=0`；`crypto.subtle` 可用 |
| cand-webcrypto-all | `WebCryptoAPI/`（全量，当前 16 补丁链 servoshell） | 340 | 340 | 0 | `/root/g3/wpt-cand-webcrypto-all.log` | 226.4s，**全过**（`EXIT=0`）；js-misc 批次的 WebCryptoAPI 失败全部来自当时未暴露 `crypto.subtle` 的旧二进制 |
| top2-web-animations | `web-animations/` | 208 | 97 | 1 ERROR + 2 FAIL + 23 TIMEOUT + 90 unexpected subtest | `/root/g3/wpt-top2-web-animations.log` | 484.1s；Web Animations 部分实现（时间线/合成/子测试差异） |
| top2-webrtc | `webrtc/` | 271 | 16 | 255 项失败 | `/root/g3/wpt-top2-webrtc.log` | Servo 未实现 WebRTC API（`RTCPeerConnection is not defined`） |
| top2-upgrade-insecure-requests | `upgrade-insecure-requests/` | 194 | 188 | 6 项 | `/root/g3/wpt-top2-upgrade-insecure-requests.log` | 整体通过（96.9%） |
| top2-custom-elements | `custom-elements/` | 227 | 225 | 2 项 | `/root/g3/wpt-top2-custom-elements.log` | 整体通过（99.1%） |
| top2-html-ruby-extensions | `html-ruby-extensions/` | 84 | 4 | 80 项 | `/root/g3/wpt-top2-html-ruby-extensions.log` | HTML Ruby 扩展（`rb`/`rtc`/`ruby-position` 等）未实现/差异 |
| top2-resource-timing | `resource-timing/` | 176 | 174 | 2 项 | `/root/g3/wpt-top2-resource-timing.log` | 整体通过（98.9%） |
| top2-core-aam | `core-aam/` | 1 | 0 | 1 项 | `/root/g3/wpt-top2-core-aam.log` | 1 个核心 AAM 映射用例差异 |
| top2-accname | `accname/` | 22 | 14 | 8 项 | `/root/g3/wpt-top2-accname.log` | 可访问名称计算差异 |
| top2-webxr | `webxr/` | 182 | 68 | 114 项 | `/root/g3/wpt-top2-webxr.log` | WebXR 部分实现/差异（`navigator.xr` 支持不完整） |
| top2-permissions-policy | `permissions-policy/` | 125 | 26 | 99 项 | `/root/g3/wpt-top2-permissions-policy.log` | Permissions Policy 部分特性未实现/差异 |
| top2-client-hints | `client-hints/` | 132 | 47 | 85 项 | `/root/g3/wpt-top2-client-hints.log` | Client Hints 部分实现/差异 |
| top2-websockets | `websockets/` | 800 | 800 | 0 | `/root/g3/wpt-top2-websockets.log` | 全过（`EXIT=0`） |
| top3-xhr | `xhr/` | 442 | 442 | 全过（`EXIT=0`） | `/root/g3/wpt-top3-xhr.log` | 全过（`EXIT=0`） |
| top3-webidl | `webidl/` | 63 | 63 | 全过（`EXIT=0`） | `/root/g3/wpt-top3-webidl.log` | 全过（`EXIT=0`） |
| top3-infrastructure | `infrastructure/` | 192 | 167 | 25 项失败 | `/root/g3/wpt-top3-infrastructure.log` | 25 项失败 |
| top3-editing | `editing/` | 891 | 891 | 全过（`EXIT=0`） | `/root/g3/wpt-top3-editing.log` | 全过（`EXIT=0`） |
| top3-domparsing | `domparsing/` | 100 | 100 | 全过（`EXIT=0`） | `/root/g3/wpt-top3-domparsing.log` | 全过（`EXIT=0`） |
| top3-domxpath | `domxpath/` | 37 | 37 | 全过（`EXIT=0`） | `/root/g3/wpt-top3-domxpath.log` | 全过（`EXIT=0`） |
| top3-webstorage | `webstorage/` | 54 | 53 | 1 项差异 | `/root/g3/wpt-top3-webstorage.log` | 1 项差异 |
| top3-webmessaging | `webmessaging/` | 167 | 166 | 1 项差异 | `/root/g3/wpt-top3-webmessaging.log` | 1 项差异 |
| top3-eventsource | `eventsource/` | 109 | 109 | 全过（`EXIT=0`） | `/root/g3/wpt-top3-eventsource.log` | 全过（`EXIT=0`） |
| top3-cookies | `cookies/` | 89 | 72 | 17 项差异 | `/root/g3/wpt-top3-cookies.log` | 17 项差异 |
| top3-encoding-detection | `encoding-detection/` | 75 | 75 | 全过（`EXIT=0`） | `/root/g3/wpt-top3-encoding-detection.log` | 全过（`EXIT=0`） |
| top3-mimesniff | `mimesniff/` | 7 | 6 | 1 项差异 | `/root/g3/wpt-top3-mimesniff.log` | 1 项差异 |
| top3-x-frame-options | `x-frame-options/` | 6 | 6 | 全过（`EXIT=0`） | `/root/g3/wpt-top3-x-frame-options.log` | 全过（`EXIT=0`） |
| top3-secure-contexts | `secure-contexts/` | 13 | 13 | 全过（`EXIT=0`） | `/root/g3/wpt-top3-secure-contexts.log` | 全过（`EXIT=0`） |
| top3-subresource-integrity | `subresource-integrity/` | 39 | 38 | 1 项差异 | `/root/g3/wpt-top3-subresource-integrity.log` | 1 项差异 |
| top3-preload | `preload/` | 90 | 87 | 3 项差异 | `/root/g3/wpt-top3-preload.log` | 3 项差异 |
| top3-performance-timeline | `performance-timeline/` | 76 | 76 | 全过（`EXIT=0`） | `/root/g3/wpt-top3-performance-timeline.log` | 全过（`EXIT=0`） |
| top3-user-timing | `user-timing/` | 61 | 61 | 全过（`EXIT=0`） | `/root/g3/wpt-top3-user-timing.log` | 全过（`EXIT=0`） |
| top3-element-timing | `element-timing/` | 53 | 0 | 53 项失败（Element Timing 未实现） | `/root/g3/wpt-top3-element-timing.log` | 53 项失败（Element Timing 未实现） |
| top3-event-timing | `event-timing/` | 77 | 64 | 13 项差异 | `/root/g3/wpt-top3-event-timing.log` | 13 项差异 |
| top3-navigation-timing | `navigation-timing/` | 62 | 61 | 1 项差异 | `/root/g3/wpt-top3-navigation-timing.log` | 1 项差异 |
| top3-paint-timing | `paint-timing/` | 59 | 57 | 2 项差异 | `/root/g3/wpt-top3-paint-timing.log` | 2 项差异 |
| top3-largest-contentful-paint | `largest-contentful-paint/` | 75 | 71 | 4 项差异 | `/root/g3/wpt-top3-largest-contentful-paint.log` | 4 项差异 |
| top3-layout-instability | `layout-instability/` | 83 | 6 | 77 项失败（Layout Instability / CLS 未实现） | `/root/g3/wpt-top3-layout-instability.log` | 77 项失败（Layout Instability / CLS 未实现） |
| top3-longtask-timing | `longtask-timing/` | 22 | 0 | 22 项失败（Long Tasks API 未实现） | `/root/g3/wpt-top3-longtask-timing.log` | 22 项失败（Long Tasks API 未实现） |
| top3-scheduler | `scheduler/` | 118 | 0 | 118 项失败（Scheduler API 未实现） | `/root/g3/wpt-top3-scheduler.log` | 118 项失败（Scheduler API 未实现） |
| top3-requestidlecallback | `requestidlecallback/` | 21 | 0 | 21 项失败（requestIdleCallback 未实现） | `/root/g3/wpt-top3-requestidlecallback.log` | 21 项失败（requestIdleCallback 未实现） |
| top3-page-visibility | `page-visibility/` | 11 | 11 | 全过（`EXIT=0`） | `/root/g3/wpt-top3-page-visibility.log` | 全过（`EXIT=0`） |
| top3-page-lifecycle | `page-lifecycle/` | 6 | 1 | 5 项失败（Page Lifecycle 未实现） | `/root/g3/wpt-top3-page-lifecycle.log` | 5 项失败（Page Lifecycle 未实现） |
| top3-compat | `compat/` | 41 | 41 | 全过（`EXIT=0`） | `/root/g3/wpt-top3-compat.log` | 全过（`EXIT=0`） |
| top3-quirks | `quirks/` | 55 | 55 | 全过（`EXIT=0`） | `/root/g3/wpt-top3-quirks.log` | 全过（`EXIT=0`） |
| top3-imagebitmap-renderingcontext | `imagebitmap-renderingcontext/` | 14 | 14 | 全过（`EXIT=0`） | `/root/g3/wpt-top3-imagebitmap-renderingcontext.log` | 全过（`EXIT=0`） |
| top3-fullscreen | `fullscreen/` | 102 | 102 | 全过（`EXIT=0`） | `/root/g3/wpt-top3-fullscreen.log` | 全过（`EXIT=0`） |
| top3-picture-in-picture | `picture-in-picture/` | 18 | 2 | 16 项失败（Picture-in-Picture 未实现） | `/root/g3/wpt-top3-picture-in-picture.log` | 16 项失败（Picture-in-Picture 未实现） |
| top3-clipboard-apis | `clipboard-apis/` | 62 | 62 | 全过（`EXIT=0`） | `/root/g3/wpt-top3-clipboard-apis.log` | 全过（`EXIT=0`） |
| top3-notifications | `notifications/` | 31 | 31 | 全过（`EXIT=0`） | `/root/g3/wpt-top3-notifications.log` | 全过（`EXIT=0`） |
| top3-web-locks | `web-locks/` | 91 | 5 | 86 项失败（Web Locks 部分实现） | `/root/g3/wpt-top3-web-locks.log` | 86 项失败（Web Locks 部分实现） |
| top3-animation-worklet | `animation-worklet/` | 39 | 0 | 39 项失败（Animation Worklet 未实现） | `/root/g3/wpt-top3-animation-worklet.log` | 39 项失败（Animation Worklet 未实现） |
| top3-font-access | `font-access/` | 12 | 4 | 8 项差异 | `/root/g3/wpt-top3-font-access.log` | 8 项差异 |
| top3-screen-orientation | `screen-orientation/` | 15 | 13 | 2 项差异 | `/root/g3/wpt-top3-screen-orientation.log` | 2 项差异 |
| top3-screen-wake-lock | `screen-wake-lock/` | 19 | 19 | 全过（`EXIT=0`） | `/root/g3/wpt-top3-screen-wake-lock.log` | 全过（`EXIT=0`） |
| top3-credential-management | `credential-management/` | 16 | 16 | 全过（`EXIT=0`） | `/root/g3/wpt-top3-credential-management.log` | 全过（`EXIT=0`） |
| top3-webdriver | `webdriver/` | 699 | 251 | 447 项子测试差异 + 1 TIMEOUT（WebDriver/BiDi 部分实现） | `/root/g3/wpt-top3-webdriver.log` | 447 项子测试差异 + 1 TIMEOUT（WebDriver/BiDi 部分实现） |
| top4-webgl | `webgl/` | 29 | 2 | 27 项失败（WebGL 未实现/软件渲染缺失） | `/root/g3/wpt-top4-webgl.log` | 27 项失败（WebGL 未实现/软件渲染缺失） |
| top4-webcodecs | `webcodecs/` | 364 | 5 | 359 项失败（WebCodecs 未实现/部分） | `/root/g3/wpt-top4-webcodecs.log` | 359 项失败（WebCodecs 未实现/部分） |
| top4-webauthn | `webauthn/` | 56 | 47 | 9 项差异 | `/root/g3/wpt-top4-webauthn.log` | 9 项差异 |
| top4-battery-status | `battery-status/` | 17 | 1 | 16 项失败（Battery Status 未实现） | `/root/g3/wpt-top4-battery-status.log` | 16 项失败（Battery Status 未实现） |
| top4-beacon | `beacon/` | 17 | 16 | 1 项差异 | `/root/g3/wpt-top4-beacon.log` | 1 项差异 |
| top4-compression | `compression/` | 78 | 42 | 36 项差异 | `/root/g3/wpt-top4-compression.log` | 36 项差异 |
| top4-contenteditable | `contenteditable/` | 6 | 6 | 全过（`EXIT=0`） | `/root/g3/wpt-top4-contenteditable.log` | 全过（`EXIT=0`） |
| top4-document-policy | `document-policy/` | 10 | 0 | 10 项失败 | `/root/g3/wpt-top4-document-policy.log` | 10 项失败 |
| top4-encrypted-media | `encrypted-media/` | 100 | 0 | 100 项失败（EME 未实现） | `/root/g3/wpt-top4-encrypted-media.log` | 100 项失败（EME 未实现） |
| top4-fedcm | `fedcm/` | 82 | 79 | 3 项差异 | `/root/g3/wpt-top4-fedcm.log` | 3 项差异 |
| top4-file-system-access | `file-system-access/` | 10 | 0 | 10 项失败（File System Access 未实现） | `/root/g3/wpt-top4-file-system-access.log` | 10 项失败（File System Access 未实现） |
| top4-forced-colors-mode | `forced-colors-mode/` | 64 | 15 | 49 项差异 | `/root/g3/wpt-top4-forced-colors-mode.log` | 49 项差异 |
| top4-geolocation | `geolocation/` | 24 | 24 | 全过（`EXIT=0`） | `/root/g3/wpt-top4-geolocation.log` | 全过（`EXIT=0`） |
| top4-html-aam | `html-aam/` | 36 | 13 | 23 项差异 | `/root/g3/wpt-top4-html-aam.log` | 23 项差异 |
| top4-html-media-capture | `html-media-capture/` | 2 | 0 | 2 项失败 | `/root/g3/wpt-top4-html-media-capture.log` | 2 项失败 |
| top4-https-upgrades | `https-upgrades/` | 6 | 1 | 5 项失败 | `/root/g3/wpt-top4-https-upgrades.log` | 5 项失败 |
| top4-import-maps | `import-maps/` | 59 | 59 | 全过（`EXIT=0`） | `/root/g3/wpt-top4-import-maps.log` | 全过（`EXIT=0`） |
| top4-inert | `inert/` | 29 | 29 | 全过（`EXIT=0`） | `/root/g3/wpt-top4-inert.log` | 全过（`EXIT=0`） |
| top4-input-events | `input-events/` | 35 | 13 | 22 项差异 | `/root/g3/wpt-top4-input-events.log` | 22 项差异 |
| top4-keyboard-lock | `keyboard-lock/` | 7 | 0 | 7 项失败（Keyboard Lock 未实现） | `/root/g3/wpt-top4-keyboard-lock.log` | 7 项失败（Keyboard Lock 未实现） |
| top4-loading | `loading/` | 53 | 18 | 35 项差异 | `/root/g3/wpt-top4-loading.log` | 35 项差异 |
| top4-media-capabilities | `media-capabilities/` | 12 | 0 | 12 项失败（Media Capabilities 未实现） | `/root/g3/wpt-top4-media-capabilities.log` | 12 项失败（Media Capabilities 未实现） |
| top4-media-source | `media-source/` | 99 | 1 | 98 项失败（MSE 未实现） | `/root/g3/wpt-top4-media-source.log` | 98 项失败（MSE 未实现） |
| top4-mediacapture-streams | `mediacapture-streams/` | 60 | 44 | 16 项差异 | `/root/g3/wpt-top4-mediacapture-streams.log` | 16 项差异 |
| top4-netinfo | `netinfo/` | 3 | 0 | 3 项失败（Network Information 未实现） | `/root/g3/wpt-top4-netinfo.log` | 3 项失败（Network Information 未实现） |
| top4-network-error-logging | `network-error-logging/` | 12 | 0 | 12 项失败（NEL 未实现） | `/root/g3/wpt-top4-network-error-logging.log` | 12 项失败（NEL 未实现） |
| top4-orientation-event | `orientation-event/` | 29 | 18 | 11 项差异 | `/root/g3/wpt-top4-orientation-event.log` | 11 项差异 |
| top4-payment-request | `payment-request/` | 33 | 13 | 20 项差异 | `/root/g3/wpt-top4-payment-request.log` | 20 项差异 |
| top4-permissions-request | `permissions-request/` | 2 | 2 | 全过（`EXIT=0`） | `/root/g3/wpt-top4-permissions-request.log` | 全过（`EXIT=0`） |
| top4-permissions-revoke | `permissions-revoke/` | 2 | 2 | 全过（`EXIT=0`） | `/root/g3/wpt-top4-permissions-revoke.log` | 全过（`EXIT=0`） |
| top4-pointerlock | `pointerlock/` | 20 | 7 | 13 项差异 | `/root/g3/wpt-top4-pointerlock.log` | 13 项差异 |
| top4-presentation-api | `presentation-api/` | 13 | 0 | 13 项失败（Presentation API 未实现） | `/root/g3/wpt-top4-presentation-api.log` | 13 项失败（Presentation API 未实现） |
| top4-push-api | `push-api/` | 18 | 2 | 16 项失败（Push API 未实现） | `/root/g3/wpt-top4-push-api.log` | 16 项失败（Push API 未实现） |
| top4-screen-capture | `screen-capture/` | 15 | 10 | 5 项差异 | `/root/g3/wpt-top4-screen-capture.log` | 5 项差异 |
| top4-speech-api | `speech-api/` | 18 | 5 | 13 项失败（Speech API 未实现） | `/root/g3/wpt-top4-speech-api.log` | 13 项失败（Speech API 未实现） |
| top4-uievents | `uievents/` | 75 | 75 | 全过（`EXIT=0`） | `/root/g3/wpt-top4-uievents.log` | 全过（`EXIT=0`） |
| top4-web-share | `web-share/` | 15 | 8 | 7 项差异 | `/root/g3/wpt-top4-web-share.log` | 7 项差异 |
| top4-webhid | `webhid/` | 6 | 1 | 5 项失败（WebHID 未实现） | `/root/g3/wpt-top4-webhid.log` | 5 项失败（WebHID 未实现） |
| top4-webmidi | `webmidi/` | 1 | 0 | 1 项失败（WebMIDI 未实现） | `/root/g3/wpt-top4-webmidi.log` | 1 项失败（WebMIDI 未实现） |
| top4-webnn | `webnn/` | 610 | 93 | 517 项失败（WebNN 部分实现） | `/root/g3/wpt-top4-webnn.log` | 517 项失败（WebNN 部分实现） |
| top4-webrtc-extensions | `webrtc-extensions/` | 14 | 0 | 14 项失败（WebRTC 未实现） | `/root/g3/wpt-top4-webrtc-extensions.log` | 14 项失败（WebRTC 未实现） |
| top4-webrtc-stats | `webrtc-stats/` | 11 | 2 | 9 项失败（WebRTC 未实现） | `/root/g3/wpt-top4-webrtc-stats.log` | 9 项失败（WebRTC 未实现） |
| top4-webtransport | `webtransport/` | 151 | 0 | 151 项失败（WebTransport 未实现） | `/root/g3/wpt-top4-webtransport.log` | 151 项失败（WebTransport 未实现） |
| top4-webusb | `webusb/` | 49 | 2 | 47 项失败（WebUSB 未实现） | `/root/g3/wpt-top4-webusb.log` | 47 项失败（WebUSB 未实现） |
| top4-mediasession | `mediasession/` | 9 | 8 | 1 项差异 | `/root/g3/wpt-top4-mediasession.log` | 1 项差异 |
| top4-permissions | `permissions/` | 19 | 19 | 全过（`EXIT=0`） | `/root/g3/wpt-top4-permissions.log` | 全过（`EXIT=0`） |
| top4-savedata | `savedata/` | 2 | 0 | 2 项失败（Save-Data 未实现） | `/root/g3/wpt-top4-savedata.log` | 2 项失败（Save-Data 未实现） |
| top4-serial | `serial/` | 9 | 0 | 9 项失败（Web Serial 未实现） | `/root/g3/wpt-top4-serial.log` | 9 项失败（Web Serial 未实现） |
| top4-server-timing | `server-timing/` | 10 | 1 | 9 项差异 | `/root/g3/wpt-top4-server-timing.log` | 9 项差异 |
| top4-trust-tokens | `trust-tokens/` | 3 | 0 | 3 项失败（Trust Tokens 未实现） | `/root/g3/wpt-top4-trust-tokens.log` | 3 项失败（Trust Tokens 未实现） |
| top4-ua-client-hints | `ua-client-hints/` | 4 | 0 | 4 项失败（UA Client Hints 未实现） | `/root/g3/wpt-top4-ua-client-hints.log` | 4 项失败（UA Client Hints 未实现） |
| top4-urlpattern | `urlpattern/` | 30 | 30 | 全过（`EXIT=0`） | `/root/g3/wpt-top4-urlpattern.log` | 全过（`EXIT=0`） |
| top4-vibration | `vibration/` | 4 | 1 | 3 项失败（Vibration 未实现） | `/root/g3/wpt-top4-vibration.log` | 3 项失败（Vibration 未实现） |
| top4-viewport | `viewport/` | 1 | 0 | 1 项失败 | `/root/g3/wpt-top4-viewport.log` | 1 项失败 |
| top4-virtual-keyboard | `virtual-keyboard/` | 3 | 0 | 3 项失败（VirtualKeyboard 未实现） | `/root/g3/wpt-top4-virtual-keyboard.log` | 3 项失败（VirtualKeyboard 未实现） |
| top4-visual-viewport | `visual-viewport/` | 21 | 21 | 全过（`EXIT=0`） | `/root/g3/wpt-top4-visual-viewport.log` | 全过（`EXIT=0`） |
| top4-window-management | `window-management/` | 5 | 4 | 1 项差异 | `/root/g3/wpt-top4-window-management.log` | 1 项差异 |
| top4-xml | `xml/` | 33 | 18 | 15 项差异 | `/root/g3/wpt-top4-xml.log` | 15 项差异 |
| top5-FileAPI | `FileAPI/` | 116 | 116 | 全过（`EXIT=0`）；js-misc/dom 合集单独复跑，不重复计入累计 | `/root/g3/wpt-top5-FileAPI.log` | 全过（`EXIT=0`）；js-misc/dom 合集单独复跑，不重复计入累计 |
| top5-IndexedDB | `IndexedDB/` | 820 | 818 | 2 项差异（`EXIT=1`）；js-misc/dom 合集单独复跑，不重复计入累计 | `/root/g3/wpt-top5-IndexedDB.log` | 2 项差异（`EXIT=1`）；js-misc/dom 合集单独复跑，不重复计入累计 |
| top5-accelerometer | `accelerometer/` | 12 | 2 | 10 项差异（`EXIT=1`） | `/root/g3/wpt-top5-accelerometer.log` | 10 项差异（`EXIT=1`） |
| top5-ambient-light | `ambient-light/` | 10 | 2 | 8 项差异（`EXIT=1`） | `/root/g3/wpt-top5-ambient-light.log` | 8 项差异（`EXIT=1`） |
| top5-apng | `apng/` | 2 | 2 | 全过（`EXIT=0`） | `/root/g3/wpt-top5-apng.log` | 全过（`EXIT=0`） |
| top5-appmanifest | `appmanifest/` | 0 | 0 | 无测试（Unable to find any tests） | `/root/g3/wpt-top5-appmanifest.log` | 无测试（Unable to find any tests） |
| top5-audio-output | `audio-output/` | 10 | 6 | 4 项差异（`EXIT=1`） | `/root/g3/wpt-top5-audio-output.log` | 4 项差异（`EXIT=1`） |
| top5-audio-session | `audio-session/` | 3 | 0 | 3 项差异（`EXIT=1`） | `/root/g3/wpt-top5-audio-session.log` | 3 项差异（`EXIT=1`） |
| top5-autoplay-policy-detection | `autoplay-policy-detection/` | 3 | 0 | 3 项差异（`EXIT=1`） | `/root/g3/wpt-top5-autoplay-policy-detection.log` | 3 项差异（`EXIT=1`） |
| top5-avif | `avif/` | 2 | 0 | 2 项差异（`EXIT=1`） | `/root/g3/wpt-top5-avif.log` | 2 项差异（`EXIT=1`） |
| top5-badging | `badging/` | 8 | 0 | 8 项差异（`EXIT=1`） | `/root/g3/wpt-top5-badging.log` | 8 项差异（`EXIT=1`） |
| top5-bluetooth | `bluetooth/` | 158 | 154 | 4 项差异（`EXIT=1`） | `/root/g3/wpt-top5-bluetooth.log` | 4 项差异（`EXIT=1`） |
| top5-captured-mouse-events | `captured-mouse-events/` | 4 | 0 | 4 项差异（`EXIT=1`） | `/root/g3/wpt-top5-captured-mouse-events.log` | 4 项差异（`EXIT=1`） |
| top5-clear-site-data | `clear-site-data/` | 15 | 3 | 12 项差异（`EXIT=1`） | `/root/g3/wpt-top5-clear-site-data.log` | 12 项差异（`EXIT=1`） |
| top5-close-watcher | `close-watcher/` | 70 | 70 | 全过（`EXIT=0`） | `/root/g3/wpt-top5-close-watcher.log` | 全过（`EXIT=0`） |
| top5-compute-pressure | `compute-pressure/` | 45 | 0 | 45 项差异（`EXIT=1`） | `/root/g3/wpt-top5-compute-pressure.log` | 45 项差异（`EXIT=1`） |
| top5-console | `console/` | 19 | 19 | 全过（`EXIT=0`）；js-misc/dom 合集单独复跑，不重复计入累计 | `/root/g3/wpt-top5-console.log` | 全过（`EXIT=0`）；js-misc/dom 合集单独复跑，不重复计入累计 |
| top5-contacts | `contacts/` | 1 | 0 | 1 项差异（`EXIT=1`） | `/root/g3/wpt-top5-contacts.log` | 1 项差异（`EXIT=1`） |
| top5-container-timing | `container-timing/` | 51 | 51 | 全过（`EXIT=0`） | `/root/g3/wpt-top5-container-timing.log` | 全过（`EXIT=0`） |
| top5-cors | `cors/` | 27 | 27 | 全过（`EXIT=0`） | `/root/g3/wpt-top5-cors.log` | 全过（`EXIT=0`） |
| top5-density-size-correction | `density-size-correction/` | 22 | 7 | 15 项差异（`EXIT=1`） | `/root/g3/wpt-top5-density-size-correction.log` | 15 项差异（`EXIT=1`） |
| top5-device-bound-session-credentials | `device-bound-session-credentials/` | 34 | 1 | 33 项差异（`EXIT=1`） | `/root/g3/wpt-top5-device-bound-session-credentials.log` | 33 项差异（`EXIT=1`） |
| top5-device-posture | `device-posture/` | 5 | 4 | 1 项差异（`EXIT=1`） | `/root/g3/wpt-top5-device-posture.log` | 1 项差异（`EXIT=1`） |
| top5-digital-credentials | `digital-credentials/` | 32 | 4 | 28 项差异（`EXIT=1`） | `/root/g3/wpt-top5-digital-credentials.log` | 28 项差异（`EXIT=1`） |
| top5-direct-sockets | `direct-sockets/` | 4 | 0 | 4 项差异（`EXIT=1`） | `/root/g3/wpt-top5-direct-sockets.log` | 4 项差异（`EXIT=1`） |
| top5-document-picture-in-picture | `document-picture-in-picture/` | 22 | 11 | 11 项差异（`EXIT=1`） | `/root/g3/wpt-top5-document-picture-in-picture.log` | 11 项差异（`EXIT=1`） |
| top5-ecmascript | `ecmascript/` | 2 | 2 | 全过（`EXIT=0`） | `/root/g3/wpt-top5-ecmascript.log` | 全过（`EXIT=0`） |
| top5-encoding | `encoding/` | 1349 | 1349 | 全过（`EXIT=0`）；js-misc/dom 合集单独复跑，不重复计入累计 | `/root/g3/wpt-top5-encoding.log` | 全过（`EXIT=0`）；js-misc/dom 合集单独复跑，不重复计入累计 |
| top5-entries-api | `entries-api/` | 6 | 6 | 全过（`EXIT=0`） | `/root/g3/wpt-top5-entries-api.log` | 全过（`EXIT=0`） |
| top5-eyedropper | `eyedropper/` | 2 | 1 | 1 项差异（`EXIT=1`） | `/root/g3/wpt-top5-eyedropper.log` | 1 项差异（`EXIT=1`） |
| top5-fenced-frame | `fenced-frame/` | 9 | 6 | 3 项差异（`EXIT=1`） | `/root/g3/wpt-top5-fenced-frame.log` | 3 项差异（`EXIT=1`） |
| top5-fs | `fs/` | 103 | 0 | 103 项差异（`EXIT=1`） | `/root/g3/wpt-top5-fs.log` | 103 项差异（`EXIT=1`） |
| top5-generic-sensor | `generic-sensor/` | 3 | 1 | 2 项差异（`EXIT=1`） | `/root/g3/wpt-top5-generic-sensor.log` | 2 项差异（`EXIT=1`） |
| top5-geolocation-sensor | `geolocation-sensor/` | 1 | 1 | 全过（`EXIT=0`） | `/root/g3/wpt-top5-geolocation-sensor.log` | 全过（`EXIT=0`） |
| top5-gif | `gif/` | 1 | 0 | 1 项差异（`EXIT=1`） | `/root/g3/wpt-top5-gif.log` | 1 项差异（`EXIT=1`） |
| top5-gpc | `gpc/` | 7 | 0 | 7 项差异（`EXIT=1`） | `/root/g3/wpt-top5-gpc.log` | 7 项差异（`EXIT=1`） |
| top5-gyroscope | `gyroscope/` | 10 | 2 | 8 项差异（`EXIT=1`） | `/root/g3/wpt-top5-gyroscope.log` | 8 项差异（`EXIT=1`） |
| top5-hr-time | `hr-time/` | 22 | 22 | 全过（`EXIT=0`）；js-misc/dom 合集单独复跑，不重复计入累计 | `/root/g3/wpt-top5-hr-time.log` | 全过（`EXIT=0`）；js-misc/dom 合集单独复跑，不重复计入累计 |
| top5-hsts | `hsts/` | 1 | 0 | 1 项差异（`EXIT=1`） | `/root/g3/wpt-top5-hsts.log` | 1 项差异（`EXIT=1`） |
| top5-idle-detection | `idle-detection/` | 12 | 7 | 5 项差异（`EXIT=1`） | `/root/g3/wpt-top5-idle-detection.log` | 5 项差异（`EXIT=1`） |
| top5-input-device-capabilities | `input-device-capabilities/` | 3 | 0 | 3 项差异（`EXIT=1`） | `/root/g3/wpt-top5-input-device-capabilities.log` | 3 项差异（`EXIT=1`） |
| top5-intersection-observer | `intersection-observer/` | 166 | 165 | 1 项差异（`EXIT=1`）；js-misc/dom 合集单独复跑，不重复计入累计 | `/root/g3/wpt-top5-intersection-observer.log` | 1 项差异（`EXIT=1`）；js-misc/dom 合集单独复跑，不重复计入累计 |
| top5-is-input-pending | `is-input-pending/` | 12 | 11 | 1 项差异（`EXIT=1`） | `/root/g3/wpt-top5-is-input-pending.log` | 1 项差异（`EXIT=1`） |
| top5-jpegxl | `jpegxl/` | 65 | 3 | 62 项差异（`EXIT=1`） | `/root/g3/wpt-top5-jpegxl.log` | 62 项差异（`EXIT=1`） |
| top5-js | `js/` | 35 | 35 | 全过（`EXIT=0`） | `/root/g3/wpt-top5-js.log` | 全过（`EXIT=0`） |
| top5-keyboard-map | `keyboard-map/` | 8 | 0 | 8 项差异（`EXIT=1`） | `/root/g3/wpt-top5-keyboard-map.log` | 8 项差异（`EXIT=1`） |
| top5-long-animation-frame | `long-animation-frame/` | 54 | 0 | 54 项差异（`EXIT=1`） | `/root/g3/wpt-top5-long-animation-frame.log` | 54 项差异（`EXIT=1`） |
| top5-magnetometer | `magnetometer/` | 10 | 2 | 8 项差异（`EXIT=1`） | `/root/g3/wpt-top5-magnetometer.log` | 8 项差异（`EXIT=1`） |
| top5-measure-memory | `measure-memory/` | 16 | 0 | 16 项差异（`EXIT=1`） | `/root/g3/wpt-top5-measure-memory.log` | 16 项差异（`EXIT=1`） |
| top5-mediacapture-extensions | `mediacapture-extensions/` | 13 | 2 | 11 项差异（`EXIT=1`） | `/root/g3/wpt-top5-mediacapture-extensions.log` | 11 项差异（`EXIT=1`） |
| top5-mediacapture-fromelement | `mediacapture-fromelement/` | 12 | 1 | 11 项差异（`EXIT=1`） | `/root/g3/wpt-top5-mediacapture-fromelement.log` | 11 项差异（`EXIT=1`） |
| top5-mediacapture-image | `mediacapture-image/` | 24 | 9 | 15 项差异（`EXIT=1`） | `/root/g3/wpt-top5-mediacapture-image.log` | 15 项差异（`EXIT=1`） |
| top5-mediacapture-insertable-streams | `mediacapture-insertable-streams/` | 20 | 5 | 15 项差异（`EXIT=1`） | `/root/g3/wpt-top5-mediacapture-insertable-streams.log` | 15 项差异（`EXIT=1`） |
| top5-mediacapture-record | `mediacapture-record/` | 120 | 59 | 61 项差异（`EXIT=1`） | `/root/g3/wpt-top5-mediacapture-record.log` | 61 项差异（`EXIT=1`） |
| top5-mediacapture-region | `mediacapture-region/` | 1 | 0 | 1 项差异（`EXIT=1`） | `/root/g3/wpt-top5-mediacapture-region.log` | 1 项差异（`EXIT=1`） |
| top5-merchant-validation | `merchant-validation/` | 4 | 1 | 3 项差异（`EXIT=1`） | `/root/g3/wpt-top5-merchant-validation.log` | 3 项差异（`EXIT=1`） |
| top5-mst-content-hint | `mst-content-hint/` | 4 | 0 | 4 项差异（`EXIT=1`） | `/root/g3/wpt-top5-mst-content-hint.log` | 4 项差异（`EXIT=1`） |
| top5-nav-tracking-mitigations | `nav-tracking-mitigations/` | 2 | 0 | 2 项差异（`EXIT=1`） | `/root/g3/wpt-top5-nav-tracking-mitigations.log` | 2 项差异（`EXIT=1`） |
| top5-orientation-sensor | `orientation-sensor/` | 16 | 3 | 13 项差异（`EXIT=1`） | `/root/g3/wpt-top5-orientation-sensor.log` | 13 项差异（`EXIT=1`） |
| top5-payment-method-basic-card | `payment-method-basic-card/` | 4 | 0 | 4 项差异（`EXIT=1`） | `/root/g3/wpt-top5-payment-method-basic-card.log` | 4 项差异（`EXIT=1`） |
| top5-payment-method-id | `payment-method-id/` | 1 | 0 | 1 项差异（`EXIT=1`） | `/root/g3/wpt-top5-payment-method-id.log` | 1 项差异（`EXIT=1`） |
| top5-png | `png/` | 65 | 65 | 全过（`EXIT=0`） | `/root/g3/wpt-top5-png.log` | 全过（`EXIT=0`） |
| top5-pointerevents | `pointerevents/` | 263 | 262 | 1 项差异（日志无 EXIT 行）；js-misc/dom 合集单独复跑，不重复计入累计 | `/root/g3/wpt-top5-pointerevents.log` | 1 项差异（日志无 EXIT 行）；js-misc/dom 合集单独复跑，不重复计入累计 |
| top5-proximity | `proximity/` | 4 | 1 | 3 项差异（`EXIT=1`） | `/root/g3/wpt-top5-proximity.log` | 3 项差异（`EXIT=1`） |
| top5-remote-playback | `remote-playback/` | 9 | 0 | 9 项差异（`EXIT=1`） | `/root/g3/wpt-top5-remote-playback.log` | 9 项差异（`EXIT=1`） |
| top5-reporting | `reporting/` | 34 | 34 | 全过（`EXIT=0`） | `/root/g3/wpt-top5-reporting.log` | 全过（`EXIT=0`） |
| top5-resize-observer | `resize-observer/` | 41 | 41 | 全过（`EXIT=0`）；js-misc/dom 合集单独复跑，不重复计入累计 | `/root/g3/wpt-top5-resize-observer.log` | 全过（`EXIT=0`）；js-misc/dom 合集单独复跑，不重复计入累计 |
| top5-sanitizer-api | `sanitizer-api/` | 51 | 49 | 2 项差异（`EXIT=1`） | `/root/g3/wpt-top5-sanitizer-api.log` | 2 项差异（`EXIT=1`） |
| top5-scroll-to-text-fragment | `scroll-to-text-fragment/` | 39 | 11 | 28 项差异（`EXIT=1`） | `/root/g3/wpt-top5-scroll-to-text-fragment.log` | 28 项差异（`EXIT=1`） |
| top5-secure-payment-confirmation | `secure-payment-confirmation/` | 20 | 18 | 2 项差异（`EXIT=1`） | `/root/g3/wpt-top5-secure-payment-confirmation.log` | 2 项差异（`EXIT=1`） |
| top5-selection | `selection/` | 233 | 233 | 全过（`EXIT=0`）；js-misc/dom 合集单独复跑，不重复计入累计 | `/root/g3/wpt-top5-selection.log` | 全过（`EXIT=0`）；js-misc/dom 合集单独复跑，不重复计入累计 |
| top5-shape-detection | `shape-detection/` | 28 | 0 | 28 项差异（`EXIT=1`） | `/root/g3/wpt-top5-shape-detection.log` | 28 项差异（`EXIT=1`） |
| top5-signed-exchange | `signed-exchange/` | 60 | 5 | 55 项差异（`EXIT=1`） | `/root/g3/wpt-top5-signed-exchange.log` | 55 项差异（`EXIT=1`） |
| top5-soft-navigation-heuristics | `soft-navigation-heuristics/` | 96 | 59 | 37 项差异（日志无 EXIT 行） | `/root/g3/wpt-top5-soft-navigation-heuristics.log` | 37 项差异（日志无 EXIT 行） |
| top5-storage-access-api | `storage-access-api/` | 42 | 0 | 42 项差异（`EXIT=1`） | `/root/g3/wpt-top5-storage-access-api.log` | 42 项差异（`EXIT=1`） |
| top5-storage | `storage/` | 56 | 18 | 38 项差异（`EXIT=1`）；js-misc/dom 合集单独复跑，不重复计入累计 | `/root/g3/wpt-top5-storage.log` | 38 项差异（`EXIT=1`）；js-misc/dom 合集单独复跑，不重复计入累计 |
| top5-streams | `streams/` | 318 | 318 | 全过（`EXIT=0`）；js-misc/dom 合集单独复跑，不重复计入累计 | `/root/g3/wpt-top5-streams.log` | 全过（`EXIT=0`）；js-misc/dom 合集单独复跑，不重复计入累计 |
| top5-subapps | `subapps/` | 8 | 1 | 7 项差异（`EXIT=1`） | `/root/g3/wpt-top5-subapps.log` | 7 项差异（`EXIT=1`） |
| top5-touch-events | `touch-events/` | 15 | 15 | 全过（`EXIT=0`）；js-misc/dom 合集单独复跑，不重复计入累计 | `/root/g3/wpt-top5-touch-events.log` | 全过（`EXIT=0`）；js-misc/dom 合集单独复跑，不重复计入累计 |
| top5-url | `url/` | 79 | 79 | 全过（`EXIT=0`）；js-misc/dom 合集单独复跑，不重复计入累计 | `/root/g3/wpt-top5-url.log` | 全过（`EXIT=0`）；js-misc/dom 合集单独复跑，不重复计入累计 |
| top5-video-rvfc | `video-rvfc/` | 8 | 0 | 8 项差异（`EXIT=1`） | `/root/g3/wpt-top5-video-rvfc.log` | 8 项差异（`EXIT=1`） |
| top5-viewport-segments | `viewport-segments/` | 3 | 3 | 全过（`EXIT=0`） | `/root/g3/wpt-top5-viewport-segments.log` | 全过（`EXIT=0`） |
| top5-web-based-payment-handler | `web-based-payment-handler/` | 13 | 4 | 9 项差异（`EXIT=1`） | `/root/g3/wpt-top5-web-based-payment-handler.log` | 9 项差异（`EXIT=1`） |
| top5-web-bundle | `web-bundle/` | 29 | 0 | 29 项差异（`EXIT=1`） | `/root/g3/wpt-top5-web-bundle.log` | 29 项差异（`EXIT=1`） |
| top5-web-install | `web-install/` | 5 | 1 | 4 项差异（`EXIT=1`） | `/root/g3/wpt-top5-web-install.log` | 4 项差异（`EXIT=1`） |
| top5-web-monetization | `web-monetization/` | 1 | 0 | 1 项差异（`EXIT=1`） | `/root/g3/wpt-top5-web-monetization.log` | 1 项差异（`EXIT=1`） |
| top5-web-nfc | `web-nfc/` | 11 | 1 | 10 项差异（`EXIT=1`） | `/root/g3/wpt-top5-web-nfc.log` | 10 项差异（`EXIT=1`） |
| top5-webmcp | `webmcp/` | 86 | 3 | 83 项差异（`EXIT=1`） | `/root/g3/wpt-top5-webmcp.log` | 83 项差异（`EXIT=1`） |
| top5-webrtc-encoded-transform | `webrtc-encoded-transform/` | 42 | 25 | 17 项差异（`EXIT=1`） | `/root/g3/wpt-top5-webrtc-encoded-transform.log` | 17 项差异（`EXIT=1`） |
| top5-webrtc-ice | `webrtc-ice/` | 1 | 0 | 1 项差异（`EXIT=1`） | `/root/g3/wpt-top5-webrtc-ice.log` | 1 项差异（`EXIT=1`） |
| top5-webrtc-identity | `webrtc-identity/` | 4 | 0 | 4 项差异（`EXIT=1`） | `/root/g3/wpt-top5-webrtc-identity.log` | 4 项差异（`EXIT=1`） |
| top5-webrtc-priority | `webrtc-priority/` | 2 | 0 | 2 项差异（`EXIT=1`） | `/root/g3/wpt-top5-webrtc-priority.log` | 2 项差异（`EXIT=1`） |
| top5-webrtc-svc | `webrtc-svc/` | 5 | 0 | 5 项差异（`EXIT=1`） | `/root/g3/wpt-top5-webrtc-svc.log` | 5 项差异（`EXIT=1`） |
| top5-workers | `workers/` | 339 | 339 | 全过（`EXIT=0`）；js-misc/dom 合集单独复跑，不重复计入累计 | `/root/g3/wpt-top5-workers.log` | 全过（`EXIT=0`）；js-misc/dom 合集单独复跑，不重复计入累计 |
| top6-accessibility | `accessibility/` | 60 | 59 | 1 项差异（`EXIT=1`） | `/root/g3/wpt-top6-accessibility.log` | 1 项差异（`EXIT=1`） |
| top6-acid | `acid/` | 3 | 3 | 全过（`EXIT=0`） | `/root/g3/wpt-top6-acid.log` | 全过（`EXIT=0`） |
| top6-ai | `ai/` | 200 | 5 | 195 项差异（`EXIT=1`；`LanguageModel`/`Summarizer`/`Rewriter`/`Writer`/`Translator` 等 AI API 未定义） | `/root/g3/wpt-top6-ai.log` | 195 项差异（`EXIT=1`；`LanguageModel`/`Summarizer`/`Rewriter`/`Writer`/`Translator` 等 AI API 未定义） |
| top6-background-sync | `background-sync/` | 3 | 0 | 3 项差异（`EXIT=1`；`SyncManager` 未定义） | `/root/g3/wpt-top6-background-sync.log` | 3 项差异（`EXIT=1`；`SyncManager` 未定义） |
| top6-connection-allowlist | `connection-allowlist/` | 90 | 9 | 81 项差异（`EXIT=1`；`navigator.serviceWorker`/`RTCPeerConnection` 未实现 + fetch 拦截断言） | `/root/g3/wpt-top6-connection-allowlist.log` | 81 项差异（`EXIT=1`；`navigator.serviceWorker`/`RTCPeerConnection` 未实现 + fetch 拦截断言） |
| top6-content-dpr | `content-dpr/` | 6 | 1 | 5 项差异（`EXIT=1`；`Content-DPR` 头处理与像素对比） | `/root/g3/wpt-top6-content-dpr.log` | 5 项差异（`EXIT=1`；`Content-DPR` 头处理与像素对比） |
| top6-cookiestore | `cookiestore/` | 76 | 76 | 全过（`EXIT=0`） | `/root/g3/wpt-top6-cookiestore.log` | 全过（`EXIT=0`） |
| top6-cssom | `cssom/` | 2 | 2 | 全过（`EXIT=0`） | `/root/g3/wpt-top6-cssom.log` | 全过（`EXIT=0`） |
| top6-delegated-ink | `delegated-ink/` | 5 | 3 | 2 项差异（`EXIT=1`；`navigator.ink` 未实现） | `/root/g3/wpt-top6-delegated-ink.log` | 2 项差异（`EXIT=1`；`navigator.ink` 未实现） |
| top6-dpub-aam | `dpub-aam/` | 1 | 0 | 1 项差异（`EXIT=1`；`doc-*` 角色映射为 `none`） | `/root/g3/wpt-top6-dpub-aam.log` | 1 项差异（`EXIT=1`；`doc-*` 角色映射为 `none`） |
| top6-graphics-aria | `graphics-aria/` | 1 | 0 | 1 项差异（`EXIT=1`；`graphics-*` 角色未映射） | `/root/g3/wpt-top6-graphics-aria.log` | 1 项差异（`EXIT=1`；`graphics-*` 角色未映射） |
| top6-installedapp | `installedapp/` | 2 | 0 | 2 项差异（`EXIT=1`；`InvalidStateError` 未抛出等） | `/root/g3/wpt-top6-installedapp.log` | 2 项差异（`EXIT=1`；`InvalidStateError` 未抛出等） |
| top6-js-self-profiling | `js-self-profiling/` | 28 | 0 | 28 项差异（`EXIT=1`；`Profiler` 未定义） | `/root/g3/wpt-top6-js-self-profiling.log` | 28 项差异（`EXIT=1`；`Profiler` 未定义） |
| top6-print | `print/` | 1 | 1 | 全过（`EXIT=0`） | `/root/g3/wpt-top6-print.log` | 全过（`EXIT=0`） |
| top6-svg-aam | `svg-aam/` | 7 | 2 | 5 项差异（`EXIT=1`；`get_computed_label` 不支持 op + 角色映射） | `/root/g3/wpt-top6-svg-aam.log` | 5 项差异（`EXIT=1`；`get_computed_label` 不支持 op + 角色映射） |
| top6-annotation-model | `annotation-model/` | 0 | 0 | 无 WPT 测试（harness `Unable to find any tests`，目录内为规范文档/非 testharness html，`EXIT=0`） | `/root/g3/wpt-top6-annotation-model.log` | 无测试，不计入累计 |
| top6-annotation-protocol | `annotation-protocol/` | 0 | 0 | 无 WPT 测试（harness `Unable to find any tests`，目录内为规范文档/非 testharness html，`EXIT=0`） | `/root/g3/wpt-top6-annotation-protocol.log` | 无测试，不计入累计 |
| top6-annotation-vocab | `annotation-vocab/` | 0 | 0 | 无 WPT 测试（harness `Unable to find any tests`，目录内为规范文档/非 testharness html，`EXIT=0`） | `/root/g3/wpt-top6-annotation-vocab.log` | 无测试，不计入累计 |
| top6-dpub-aria | `dpub-aria/` | 0 | 0 | 无 WPT 测试（harness `Unable to find any tests`，目录内为规范文档/非 testharness html，`EXIT=0`） | `/root/g3/wpt-top6-dpub-aria.log` | 无测试，不计入累计 |
| top6-graphics-aam | `graphics-aam/` | 0 | 0 | 无 WPT 测试（harness `Unable to find any tests`，目录内为规范文档/非 testharness html，`EXIT=0`） | `/root/g3/wpt-top6-graphics-aam.log` | 无测试，不计入累计 |
| top6-conformance-checkers | `conformance-checkers/` | 0 | 0 | 无 WPT 测试（harness `Unable to find any tests`，目录内为规范文档/非 testharness html，`EXIT=0`） | `/root/g3/wpt-top6-conformance-checkers.log` | 无测试，不计入累计 |
| batch11-background-fetch | `background-fetch/` | 16 | 0 | 15 项 unexpected subtest + 1 ERROR（`idlharness.https.any.serviceworker.html`，`navigator.serviceWorker` 未定义） | `/root/g3/wpt-batch11.log` | Background Fetch API 未实现（`ServiceWorkerRegistration.backgroundFetch` 缺失、`set_permission` 不支持 `background-fetch`）；用例本身跑完不挂起 |
| batch11-content-index | `content-index/` | 5 | 0 | 4 项 unexpected subtest + 1 ERROR（`idlharness.https.any.serviceworker.html`） | `/root/g3/wpt-batch11.log` | Content Index API 未实现 |
| batch11-cpu-performance | `cpu-performance/` | 1 | 0 | 1 项 unexpected subtest | `/root/g3/wpt-batch11.log` | `Performance.measureUserAgentSpecificMemory` 相关接口未实现 |
| batch11-deprecation-reporting | `deprecation-reporting/` | 2 | 2 | 全过（`EXIT=0`） | `/root/g3/wpt-batch11.log` | `idlharness.any.html` + `any.worker.html` 通过 |
| batch11-device-memory | `device-memory/` | 4 | 0 | 4 项 unexpected subtest | `/root/g3/wpt-batch11.log` | `navigator.deviceMemory` 未实现 |
| batch11-intervention-reporting | `intervention-reporting/` | 2 | 2 | 全过（`EXIT=0`） | `/root/g3/wpt-batch11.log` | `idlharness.any.html` + `any.worker.html` 通过 |
| batch11-managed | `managed/` | 2 | 0 | 2 项 unexpected subtest | `/root/g3/wpt-batch11.log` | Managed Configuration API 未实现 |
| batch11-media-playback-quality | `media-playback-quality/` | 1 | 0 | 1 项 unexpected subtest | `/root/g3/wpt-batch11.log` | `VideoPlaybackQuality` 相关接口差异 |
| batch11-mediacapture-handle | `mediacapture-handle/` | 1 | 0 | 1 项 unexpected subtest | `/root/g3/wpt-batch11.log` | `MediaDevices.setCaptureHandleConfig` 未实现 |
| batch11-payment-method-manifest | `payment-method-manifest/` | 11 | 0 | 11 项 unexpected subtest | `/root/g3/wpt-batch11.log` | `PaymentRequest is not defined`（Payment Request API 未实现） |
| batch11-periodic-background-sync | `periodic-background-sync/` | 3 | 0 | 3 项 unexpected subtest | `/root/g3/wpt-batch11.log` | Periodic Background Sync 未实现（Service Worker 缺失） |
| batch11-private-click-measurement | `private-click-measurement/` | 1 | 0 | 1 项 unexpected subtest | `/root/g3/wpt-batch11.log` | `attributionSourceId` 未暴露 |
| batch11-screen-details | `screen-details/` | 3 | 0 | 3 项 unexpected subtest | `/root/g3/wpt-batch11.log` | `getScreenDetails()` / Screen Details API 未实现 |
| batch11-scroll-performance-timing | `scroll-performance-timing/` | 1 | 0 | 1 项 unexpected subtest | `/root/g3/wpt-batch11.log` | `scroll` 性能条目类型差异 |
| batch11-timing-entrytypes-registry | `timing-entrytypes-registry/` | 3 | 3 | 全过（`EXIT=0`） | `/root/g3/wpt-batch11.log` | `registry.any.html` + `any.worker.html` + `window.html` 通过 |
| batch11-web-otp | `web-otp/` | 1 | 0 | 1 项 unexpected subtest | `/root/g3/wpt-batch11.log` | Web OTP API 未实现 |
| batch11 | 剩余 16 个顶层目录（`web-extensions/` 无测试未计入） | 57 | 7 | 48 项 unexpected subtest + 2 ERROR；无 CRASH/TIMEOUT | `/root/g3/wpt-batch11.log`（`WPT_batch11_EXIT=1`） | 35.0s；3 个目录全过（`deprecation-reporting`、`intervention-reporting`、`timing-entrytypes-registry`），其余集中在未实现的 API |
| triage2 | 非媒体 CRASH 复核：`window-open-nourl.html`、`contentType.window.js`、`select-appearance-button-after-option.html`、`interestfor-plain-inline-element.tentative.html`、`dom/xpath-evaluation-detached-nodes.html`、`NodeList-static-length-getter-tampered-indexOf-{1,2,3}.html`（`PROCESSES=2 TIMEOUT_MULTIPLIER=4`） | 7 | 6 | 1 CRASH [expected TIMEOUT]（`dom/xpath-evaluation-detached-nodes.html`） | `/root/g3/wpt-triage2.log` | 205.5s；挂起/flaky 候选全部按预期通过（`contentType` 不再 0:57 挂起、`window-open-nourl` 无 SIGSEGV）；仅剩 WPT 元数据预期 TIMEOUT 的 runner 归类差异 |
| nourl1/2/3 | `html/browsers/.../initial-empty-document/window-open-nourl.html` ×3 单独复跑 | 3 | 3 | 0（三次均 `EXIT=0`） | `/root/g3/wpt-nourl{1,2,3}.log` | 原先 1 次 `EXIT=139` 未复现，确认间歇性 flaky |
| wpt-total | 全部已完成目录（dom / html / css / js-misc / batch5-11） | 71655 | 60078 | 见各目录 | `/root/g3/wpt-*.log` | 合计 71655 测试、60078 as expected（83.8%）；batch6 全部 23 个目录完成；batch7 全部完成（`/root/g3/wpt-batch7.done`）；batch8（剩余顶层目录，61 个目录）全部完成（`/root/g3/wpt-batch8.done`），日志镜像到 `D:/capy-build/wpt-logs/`；batch9（94 个目录，其中 14 个为 js-misc/dom 合集目录的单独复跑，不重复计入累计）全部完成（`/root/g3/wpt-batch9.done`），新增 80 个目录 1787 测试 / 781 as expected（复跑 14 个目录 3836 / 3794）；batch9 合计 5623 测试 / 4575 as expected（81.4%）；batch10（21 个剩余顶层目录，15 个有测试 + 6 个无 WPT 测试）全部完成（`/root/g3/wpt-batch10.done`），新增 485 测试 / 161 as expected（33.2%，集中在 `ai` 200/5、`connection-allowlist` 90/9、`js-self-profiling` 28/0）；batch11（剩余 16 个顶层目录，`web-extensions/` 无测试）全部完成（`/root/g3/wpt-batch11.log`），新增 57 测试 / 7 as expected（12.3%，集中在未实现的 Background Fetch / Content Index / Payment Request / Screen Details 等 API），无 CRASH/TIMEOUT |
| fix-0009（2027-01-01，fork `0009` 后复测） | `window-management/`（含 `additional-windowing-controls.tentative.https.html`） | 5 | 5 | 0（`EXIT=0`，`additional-windowing-controls` 5/5 子测试通过，原 4 个 FAIL） | `/root/g3/wpt-fixdir-window-management.log`、`/root/g3/wpt-fix-0009.log` | 5 ran as expected（原 top4 为 4/5） |
| fix-0010（2027-01-01，fork `0010` 后复测） | `beacon/`（含 `beacon-basic.https.window.html`） | 17 | 17 | 0（`EXIT=0`，`beacon-basic` 25/25 子测试通过，原 2 个 `Payload size restriction should be accumulated: type = string / arraybuffer` FAIL） | `/root/g3/wpt-fixdir-beacon.log`、`/root/g3/wpt-fix-0010.log` | 17 ran as expected（原 top4 为 16/17） |
| fix-0011（2027-01-01，fork `0011` 后复测） | `installedapp/`（`installedapp.https.window.html` + `idlharness.https.window.html`） | 2 | 2 | 0（`EXIT=0`；原 0/2：`getInstalledRelatedApps` 未定义、iframe 内应 `InvalidStateError`） | `/root/g3/wpt-cand-installedapp2.log` | 2 ran as expected |
| cand-postmessage（2027-01-01，0008–0011 构建复测） | `webmessaging/postMessage_CryptoKey_insecure.sub.html` | 2 checks（1 subtest + 1 test） | 2 | 0（`EXIT=0`；top3-webmessaging 中曾为 `TIMEOUT [expected OK]`） | `/root/g3/wpt-cand-postmessage.log` | Expected results: 2 / Unexpected results: 0 |

## 失败归因（初步）

| 类别 | 例子 | 归因 |
| --- | --- | --- |
| 媒体栈缺失 | `embedded-content/media-elements/*`、`the-video-element/*`、`the-audio-element/*`、`canvas/.../video*.html`、`html/browsers/browsing-the-web/read-media/*.html` | Servo 0.9.0/fork 未实现完整媒体播放管线（CRASH/TIMEOUT） |
| WebGL 枚举 | `OffscreenRenderingContextId` 缺 `webgl` | servoshell 构建未启用 WebGL / OffscreenCanvas WebGL 上下文 |
| GamepadEvent | `dom/events/Event-timestamp-high-resolution.https.html` | 默认构建未启用 `gamepad` feature；启用后复测通过 |
| Storage Buckets | `/storage/` 22 个测试 | Servo 上游未实现 Storage Buckets API（`navigator.storageBuckets is undefined`） |
| debug 慢测试 | `NodeList-static-length-getter-tampered-indexOf-*` | debug 构建 77s 超时，`--timeout-multiplier 4` 重跑通过 |
| runner 归类差异 | `dom/xpath-evaluation-detached-nodes.html` | WPT 元数据预期 TIMEOUT，runner 记为 CRASH [expected TIMEOUT] |
| window.open / 初始空文档 | `html/browsers/.../initial-empty-document/window-open-aboutblank.html`（CRASH）、`replace-before-load/window-open-popup.html`（子测试 FAIL：`SecurityError: Location's relevant Document is not same origin-domain`） | Servo `window.open` 新上下文初始化 / same-origin-domain 判定实现差异 |
| 浏览上下文集合 | `the-window-object/accessing-other-browsing-contexts/indexed-browsing-contexts-02.html`（CRASH） | Servo 多浏览上下文索引遍历崩溃 |
| WPT 预期偏保守 | `navigation-unload-same-origin-fragment.html`、`refresh/same-document-refresh.html`（PASS [expected FAIL]） | Servo 行为已满足测试断言，WPT 元数据仍标 FAIL |
| Reporting API 缺失 | `cross-origin-opener-policy/reporting/*`（50）、`cross-origin-opener-policy/historical/*`（10）、`cross-origin-embedder-policy/reporting-*` | Servo 0.9.0 未实现 `ReportingObserver` / `report-to` 上报端点，COOP/COEP 报告类测试 TIMEOUT/子测试 FAIL |
| Service Worker / Cache Storage | `cross-origin-embedder-policy/credentialless/*`（25）、`*-service-worker*.https.html`、`cache-storage-reporting-*.https.html` | `navigator.serviceWorker is undefined`、`caches is not defined`（Servo 上游未实现 Service Worker 与 Cache Storage） |
| SharedArrayBuffer / 跨源隔离 | `infrastructure/safe-passing-of-structured-data/shared-array-buffers/*`（21） | `SharedArrayBuffer is not defined`（servoshell 未开启跨源隔离相关能力） |
| 用户激活导航 | `user-activation/navigate-sameorigin-chain.html`（CRASH） | 连续同源导航链触发崩溃 |
| ~~WebCryptoAPI 未实现~~ 已排除 | `WebCryptoAPI/*`（340 个测试：`generateKey`、`modern-algos`、`derive_bits_keys`、`import_export`、`secure-curves`、`serialization`、`sign_verify`、`encrypt_decrypt`、`wrapKey_unwrapKey` 等） | 2026-12-30 批次的 `crypto.subtle is undefined` 来自当时未暴露 `crypto.subtle` 的旧 servoshell；当前构建 `WebCryptoAPI/` 全目录 **340/340 as expected**（`/root/g3/wpt-cand-webcrypto-all.log`，226.4s，`EXIT=0`），无需 fork 补丁 |
| fetch 编码/范围 | `fetch/content-encoding/{br,zstd,gzip}/*`、`fetch/orb/*`（CRASH）、`fetch/metadata/track.https.sub.html`（CRASH）、`fetch/range/non-matching-range-response.html`（CRASH） | Brotli/Zstd 解码与 fetch 部分特性未实现/崩溃 |
| IndexedDB sharedworker | `IndexedDB/idbobjectstore-rename-store.any.sharedworker.html`、`IndexedDB/transaction-abort-index-metadata-revert.any.sharedworker.html`（TIMEOUT） | SharedWorker 下 IndexedDB 用例超时 |
| CSS 文本排版差异 | `css-text/line-break/*-hyphens-001`、`word-break/*`、`white-space-intrinsic-size-023`、`hanging-punctuation-inline-001` | 断行/词内换行/固有尺寸排版与参考实现差异（部分 `PASS [expected FAIL]` 为 WPT 预期偏保守） |
| Web Animations 未支持 | `css-sizing/contain-intrinsic-size/*`（26 unexpected subtest） | `Web Animations should be supported` / `'from' value should be supported` 断言失败 |
| 视频栈缺失（CSS） | `css-overflow/overflow-video.html`、`overflow-video-hidden.html`（TIMEOUT） | 同媒体栈缺失 |
| View Transitions 未实现 | `css-view-transitions/*`（30/558） | Servo 未实现 View Transitions API |
| CSS Typed OM 未实现 | `css-typed-om/*`（13/412） | `CSSStyleValue`/`CSSUnitValue` 等 Typed OM 接口未实现 |
| CSS Highlight API 未实现 | `css-highlight-api/*`（15/141） | `CSS.highlights`/`Highlight` 未实现 |
| Anchor positioning 未实现 | `css-anchor-position/*`（82/555） | `anchor-name`/`position-anchor` 等未实现 |
| Container queries 部分未实现 | `css-contain/*`（266/605） | `container-type`/`@container` 相关子测试失败 |
| Counter styles 部分未实现 | `css-counter-styles/*`（68/272） | 自定义 `@counter-style` 子测试失败 |
| CSS Layout API 未实现 | `css-layout-api/*`（19/154） | `layout()` worklet 未实现 |
| Motion path 部分未实现 | `motion/*`（17/158） | `offset-path` 相关子测试失败 |
| Multicol / Ruby / Scroll snap / Scroll anchoring / Scrollbars / Viewport | `css-multicol`（317/727）、`css-ruby`（74/182）、`css-scroll-snap`（46/227）、`css-scroll-anchoring`（28/86）、`css-scrollbars`（19/57）、`css-viewport`（41/155） | 分栏/注音/滚动对齐与锚定/滚动条/视口单位子测试差异 |
| Masking / Break | `css-masking`（348/598）、`css-break`（1129/1315） | SVG mask/clip 引用与分页/分栏断点差异 |
| Exclusions / Parser API | `css-exclusions`（0/12）、`css-parser-api`（0/1） | 已废弃/未实现规范 |
| Navigation API 未实现 | `navigation-api/*`（10/534） | Servo 未实现 Navigation API（`window.navigation`） |
| Service Worker 未实现 | `service-workers/*`（67/336） | Servo 未实现 Service Worker（同 COEP credentialless 失败原因） |
| CSP 部分失败 | `content-security-policy/*`（923/958） | CSP 部分指令/报告行为差异 |
| SVG / MathML / Shadow DOM | `svg`（1593/1594）、`mathml`（628/630）、`shadow-dom`（389/390；fork 0004+0005 后 390/390） | 各 1–2 项边缘用例差异，整体通过率 >99% |
| WebVTT 视频渲染 | `webvtt/rendering/*`（视频用例 TIMEOUT） | 媒体栈缺失（视频元素无法加载/播放） |
| Scroll-driven animations 未实现 | `scroll-animations/*`（25/288） | Servo 未实现 `scroll-timeline`/`view-timeline`（相关用例 TIMEOUT） |
| Speculation Rules 未实现 | `speculation-rules/*`（30/551） | Servo 未实现 Speculation Rules API（`<script type="speculationrules">` 不生效、错误事件不触发） |
| Web Animations 部分实现 | `web-animations/*`（97/208） | 时间线/合成/事件子测试差异（23 TIMEOUT、2 FAIL、1 ERROR、90 unexpected subtest） |
| WebRTC 未实现 | `webrtc/*`（16/271） | Servo 未实现 WebRTC API（`RTCPeerConnection is not defined`） |
| HTML Ruby 扩展未实现 | `html-ruby-extensions/*`（4/84） | `rb`/`rtc`/`ruby-position` 等 Ruby 扩展未实现/差异 |
| WebXR 部分实现 | `webxr/*`（68/182） | WebXR 设备/会话 API 支持不完整 |
| WebAudio 媒体元素音源 | `webaudio/the-audio-api/the-mediaelementaudiosourcenode-interface/*`（CRASH）、`audiobuffersource-multi-channels.html`（TIMEOUT） | 媒体元素音源与多声道渲染栈缺失/超时 |
| Mixed content 媒体升级 | `mixed-content/gen/*/video-tag`、`tentative/autoupgrades/*`（CRASH） | 媒体栈缺失；`autoupgrades` 部分用例行为差异 |
| Element Timing 未实现 | `element-timing/*`（0/53） | `PerformanceElementTiming` 等未实现（`is not implemented`） |
| Scheduler API 未实现 | `scheduler/*`（0/118） | `scheduler` / `TaskController` / `TaskSignal` 未定义 |
| Layout Instability 未实现 | `layout-instability/*`（6/83） | `layoutShift` / `layoutShiftAttribution` 未定义（CLS 未实现） |
| Long Tasks API 未实现 | `longtask-timing/*`（0/22） | Long Tasks API 未实现 |
| requestIdleCallback 未实现 | `requestidlecallback/*`（0/21） | `requestIdleCallback` 未定义 |
| Worklets / Animation Worklet 未实现 | `worklets/*`（0/22）、`animation-worklet/*`（0/39） | `CSS.paintWorklet` / `animationWorklet` 缺失、`WorkletAnimation` 未定义 |
| Web Locks 部分实现 | `web-locks/*`（5/91） | `navigator.locks` 部分实现，锁请求/回调子测试失败 |
| Picture-in-Picture 未实现 | `picture-in-picture/*`（2/18） | PiP 未实现（30 CRASH + 4 TIMEOUT） |
| Page Lifecycle 未实现 | `page-lifecycle/*`（1/6） | `pagehide` / `freeze` / `resume` 生命周期未实现 |
| Font Access 未实现 | `font-access/*`（4/12） | `queryLocalFonts` 未定义 |
| Cookies 部分差异 | `cookies/*`（72/89） | SameSite 属性与跨站请求 cookie 行为差异 |
| Infrastructure 差异 | `infrastructure/*`（167/192） | 编码/IDL/基础设施子测试差异 |
| WebDriver / BiDi 部分实现 | `webdriver/*`（251/699） | 447 项子测试差异（BiDi 部分未实现，pytest async fixture 报错） |
| WebGL 未实现 | `webgl/*`（2/29） | servoshell 构建未启用 WebGL / 软件渲染缺失（batch8） |
| WebCodecs 未实现 | `webcodecs/*`（5/364） | Servo 未实现/仅部分实现 `VideoDecoder`/`AudioDecoder` 与编解码器（batch8） |
| EME 未实现 | `encrypted-media/*`（0/100） | `navigator.requestMediaKeySystemAccess` 未实现（EME，batch8） |
| MSE 未实现 | `media-source/*`（1/99） | `MediaSource`/`SourceBuffer` 未实现（batch8） |
| WebTransport 未实现 | `webtransport/*`（0/151） | `WebTransport` 未实现（batch8） |
| WebUSB / WebHID / WebMIDI / Web Serial | `webusb/*`（2/49）、`webhid/*`（1/6）、`webmidi/*`（0/1）、`serial/*`（0/9） | 设备类 API 未实现（batch8） |
| WebNN 部分实现 | `webnn/*`（93/610） | WebNN 后端/算子支持不完整（batch8） |
| Media Capabilities 未实现 | `media-capabilities/*`（0/12） | `navigator.mediaCapabilities` 未实现（batch8） |
| Media Capture / Streams | `mediacapture-streams/*`（44/60） | 摄像头/麦克风采集设备与约束支持不完整（batch8） |
| WebRTC stats / extensions | `webrtc-stats/*`（2/11）、`webrtc-extensions/*`（0/14） | `RTCPeerConnection` 未实现（batch8） |
| Payment Request / Secure Payment | `payment-request/*`（13/33） | Payment Request API 部分实现/差异（batch8） |
| Presentation API 未实现 | `presentation-api/*`（0/13） | `navigator.presentation` 未实现（batch8） |
| Speech API 未实现 | `speech-api/*`（5/18） | `SpeechSynthesis`/`SpeechRecognition` 部分未实现（batch8） |
| Push API 未实现 | `push-api/*`（2/18） | `PushManager`/Service Worker 未实现（batch8） |
| File System Access 未实现 | `file-system-access/*`（0/10） | `showOpenFilePicker` 等未实现（batch8） |
| Trust Tokens 未实现 | `trust-tokens/*`（0/3） | Trust Tokens API 未实现（batch8） |
| UA Client Hints 未实现 | `ua-client-hints/*`（0/4） | `navigator.userAgentData` 未实现（batch8） |
| VirtualKeyboard 未实现 | `virtual-keyboard/*`（0/3） | `navigator.virtualKeyboard` 未实现（batch8） |
| Save-Data 未实现 | `savedata/*`（0/2） | `navigator.connection.saveData` 未实现（batch8） |
| Vibration 未实现 | `vibration/*`（1/4） | `navigator.vibrate` 未实现（batch8） |
| Network Error Logging 未实现 | `network-error-logging/*`（0/12） | NEL `NEL`/`Report-To` 响应头未实现（batch8） |
| Network Information 未实现 | `netinfo/*`（0/3） | `navigator.connection` 未实现（batch8） |
| Keyboard Lock 未实现 | `keyboard-lock/*`（0/7） | `navigator.keyboard.lock` 未实现（batch8） |
| Battery Status 未实现 | `battery-status/*`（1/17） | `navigator.getBattery` 未实现（batch8） |
| Screen Capture / Pointer Lock | `screen-capture/*`（10/15）、`pointerlock/*`（7/20） | 屏幕采集与指针锁定权限/事件差异（batch8） |
| Loading / Document Policy | `loading/*`（18/53）、`document-policy/*`（0/10） | 资源加载提示与 Document Policy 部分未实现（batch8） |
| FedCM 部分实现 | `fedcm/*`（79/82） | 3 项子测试差异（batch8） |
| Compression | `compression/*`（42/78） | `CompressionStream` 的 Brotli/Zstd 等算法未实现（batch8） |
| Forced colors / HTML AAM / Input events | `forced-colors-mode/*`（15/64）、`html-aam/*`（13/36）、`input-events/*`（13/35） | 无障碍映射与输入事件子测试差异（batch8） |
| HTML media capture / HTTPS upgrades | `html-media-capture/*`（0/2）、`https-upgrades/*`（1/6） | 媒体采集未实现；HTTPS 升级差异（batch8） |
| Orientation Event / Window Management / XML / Server Timing | `orientation-event/*`（18/29）、`window-management/*`（4/5）、`xml/*`（18/33）、`server-timing/*`（1/10） | 传感器/窗口管理/XML 序列化与 Server-Timing 子测试差异（batch8） |
| Mediasession / Beacon / Web Share | `mediasession/*`（8/9）、`beacon/*`（16/17）、`web-share/*`（8/15） | 1 项/1 项/7 项差异（batch8） |
| WebMCP 未实现 | `webmcp/*`（3/86） | `navigator.modelContext` / WebMCP API 未实现（batch9） |
| File System（OPFS）未实现 | `fs/*`（0/103） | `navigator.storage.getDirectory()` / `FileSystemHandle` 未实现（batch9） |
| Soft navigation heuristics 未实现 | `soft-navigation-heuristics/*`（59/96） | soft navigation 入口/启发式未实现（batch9） |
| JPEG XL / AVIF / GIF 解码缺失 | `jpegxl/*`（3/65）、`avif/*`（0/2）、`gif/*`（0/1） | 图像解码器缺失（batch9）；`png`（65/65）与 `apng`（2/2）全过 |
| Signed Exchange 未实现 | `signed-exchange/*`（5/60） | SXG 未实现（batch9） |
| Long Animation Frames 未实现 | `long-animation-frame/*`（0/54） | LoAF API 未实现（batch9） |
| Compute Pressure 未实现 | `compute-pressure/*`（0/45） | `PressureObserver` 未实现（batch9） |
| Storage Access API 未实现 | `storage-access-api/*`（0/42） | `document.hasStorageAccess`/`requestStorageAccess` 未实现（batch9） |
| WebRTC encoded transform | `webrtc-encoded-transform/*`（25/42） | `RTCPeerConnection` 未实现（batch9） |
| Scroll to text fragment 部分实现 | `scroll-to-text-fragment/*`（11/39） | 文本片段滚动部分未实现（batch9） |
| Device Bound Session Credentials | `device-bound-session-credentials/*`（1/34） | `DeviceBoundSessionRegistrationObserver` 等未定义（batch9） |
| Digital Credentials 未实现 | `digital-credentials/*`（4/32） | `navigator.credentials` 数字凭据未实现（batch9） |
| Web Bundle 未实现 | `web-bundle/*`（0/29） | Web Bundles 未实现（batch9） |
| Shape Detection 未实现 | `shape-detection/*`（0/28） | `FaceDetector`/`BarcodeDetector` 等未实现（batch9） |
| MediaCapture 系列 | `mediacapture-record/*`（59/120）、`mediacapture-image/*`（9/24）、`mediacapture-insertable-streams/*`（5/20）、`mediacapture-extensions/*`（2/13）、`mediacapture-fromelement/*`（1/12）、`mediacapture-region/*`（0/1） | 采集/录制栈不完整（batch9） |
| Density size correction / Picture-in-Picture / Secure Payment | `density-size-correction/*`（7/22）、`document-picture-in-picture/*`（11/22）、`secure-payment-confirmation/*`（18/20） | 子测试差异（batch9） |
| 传感器类 API 未实现 | `orientation-sensor/*`（3/16）、`accelerometer/*`（2/12）、`ambient-light/*`（2/10）、`gyroscope/*`（2/10）、`magnetometer/*`（2/10）、`proximity/*`（1/4）、`generic-sensor/*`（1/3）、`geolocation-sensor/*`（1/1）、`device-posture/*`（4/5） | Generic Sensor 系列未实现/部分（batch9） |
| Clear-Site-Data / Measure Memory / Idle Detection / Remote Playback | `clear-site-data/*`（3/15）、`measure-memory/*`（0/16）、`idle-detection/*`（7/12）、`remote-playback/*`（0/9） | 子测试差异/未实现（batch9） |
| Web NFC / Badging / Keyboard Map / Video RVFC / Web Install / Subapps | `web-nfc/*`（1/11）、`badging/*`（0/8）、`keyboard-map/*`（0/8）、`video-rvfc/*`（0/8）、`web-install/*`（1/5）、`subapps/*`（1/8） | 未实现/差异（batch9） |
| 其他小目录 | `fenced-frame/*`（6/9）、`web-based-payment-handler/*`（4/13）、`audio-output/*`（6/10）、`is-input-pending/*`（11/12）、`merchant-validation/*`（1/4）、`mst-content-hint/*`（0/4）、`payment-method-basic-card/*`（0/4）、`captured-mouse-events/*`（0/4）、`direct-sockets/*`（0/4）、`gpc/*`（0/7）、`eyedropper/*`（1/2）、`nav-tracking-mitigations/*`（0/2）、`hsts/*`（0/1）、`web-monetization/*`（0/1）、`contacts/*`（0/1）、`payment-method-id/*`（0/1） | 子测试差异/未实现（batch9） |
| AI API 未实现（batch10） | `ai/*`（5/200） | `LanguageModel`/`Summarizer`/`Rewriter`/`Writer`/`Translator` 等内置 AI API 未定义（batch10） |
| Service Worker / WebRTC 未实现（batch10） | `connection-allowlist/*`（9/90）、`background-sync/*`（0/3） | `navigator.serviceWorker` / `RTCPeerConnection` / `SyncManager` 未实现，connection-allowlist 的 fetch 拦截断言连带失败（batch10） |
| Self Profiling 未实现（batch10） | `js-self-profiling/*`（0/28） | `Profiler` 未定义（batch10） |
| Accessibility 角色映射差异（batch10） | `dpub-aam/*`（0/1）、`graphics-aria/*`（0/1）、`svg-aam/*`（2/7）、`accessibility/*`（59/60） | `doc-*`/`graphics-*` 角色映射为 `none`、`get_computed_label` 不支持 op、SVG-AAM 角色未映射（batch10） |
| Installed App / Delegated Ink / Content-DPR（batch10） | `installedapp/*`（0/2）、`delegated-ink/*`（3/5）、`content-dpr/*`（1/6） | `InvalidStateError` 未抛出、`navigator.ink` 未实现、`Content-DPR` 头处理与像素对比差异（batch10） |
| Background Fetch / Content Index / Periodic Background Sync 未实现（batch11） | `background-fetch/*`（0/16）、`content-index/*`（0/5）、`periodic-background-sync/*`（0/3） | `ServiceWorkerRegistration.backgroundFetch`/`contentIndex`/`periodicSync` 未定义，Service Worker 未实现；`background-fetch` 另需 `set_permission` 的 `background-fetch` 权限（testdriver 返回 400） |
| Payment Request 未定义（batch11） | `payment-method-manifest/*`（0/11） | 11 个用例全部因 `PaymentRequest is not defined` 失败 |
| Device Memory / Managed / Screen Details / Web OTP 未实现（batch11） | `device-memory/*`（0/4）、`managed/*`（0/2）、`screen-details/*`（0/3）、`web-otp/*`（0/1） | `navigator.deviceMemory`、Managed Configuration、`getScreenDetails()`、Web OTP 均未实现 |
| 其余 batch11 小目录 | `cpu-performance/*`（0/1）、`media-playback-quality/*`（0/1）、`mediacapture-handle/*`（0/1）、`private-click-measurement/*`（0/1）、`scroll-performance-timing/*`（0/1） | `measureUserAgentSpecificMemory`、`VideoPlaybackQuality`、`setCaptureHandleConfig`、`attributionSourceId`、scroll 性能条目类型等接口缺失/差异 |
