# Gate 3 · WPT CRASH 用例分类与定位

> 数据来源：`/root/g3/wpt-*.log` 中所有 `CRASH [...]` 条目（每个日志内按测试路径去重）。
> 复现环境：WSL2 Ubuntu 24.04 + fork 版 `servoshell`（`/root/g0c/target-linux/debug/servoshell`，Servo `v0.9.0` + `fork/*.patch`）。
> 统计时间：2026-12-30（batch6 进行到 `web-animations` 时）。

## 总览

各日志去重后共 **212** 条 CRASH 记录，其中 **173** 条与媒体（`video` / `audio` / `media`）相关，**39** 条非媒体。

| 日志 | CRASH（去重） | 媒体相关 | 非媒体 | 备注 |
| --- | --- | --- | --- | --- |
| wpt-html-semantics | 150 | 145 | 5 | 几乎全部为 `media-elements` / `the-video-element` / `the-audio-element` |
| wpt-html-canvas | 12 | 4 | 8 | 4 个 `video`/`pattern-from-video`，8 个 `createImageBitmap-*` |
| wpt-css4-css-contain | 7 | 4 | 3 | `content-visibility-video` 与 `media-events-*` 属媒体；`contain-size-replaced-003a/b/c` 非媒体 |
| wpt-top2-mixed-content | 6 | 5 | 1 | `video-tag` / `audio-upgrade` / `video-upgrade` 属媒体 |
| wpt-js-misc | 6 | 1 | 5 | `fetch/orb` 3、`fetch/metadata/track`、`fetch/range/non-matching-range-response` |
| wpt-top2-webaudio | 5 | 5 | 0 | `mediaelementaudiosourcenode-interface` |
| wpt-html-browsers | 4 | 2 | 2 | `read-media/*video*` 属媒体；`window-open-aboutblank`、`indexed-browsing-contexts-02` 非媒体 |
| wpt-html-subset | 4 | 3 | 1 | `video-aspect-ratio` 等；`document-write/contentType.window.html` 非媒体 |
| wpt-top-content-security-policy | 4 | 3 | 1 | `media-src-*` 属媒体；`sharedworker-import-data` 非媒体 |
| wpt-dom-nodes | 3 | 0 | 3 | `NodeList-static-length-getter-tampered-indexOf-{1,2,3}`（debug 77s 超时被判 CRASH；`--timeout-multiplier 4` 重跑全过） |
| wpt-top-webvtt / wpt-top2-webvtt-parsing | 2 / 2 | 0 | 2 / 2 | 同 2 个用例：`VTTRegion/non-visible-cue-with-region.html`、`parsing/file-parsing/tests/header-regions.html` |
| wpt-css-sizing | 1 | 0 | 1 | `aspect-ratio/replaced-element-003.html` |
| wpt-css4-css-masking | 1 | 1 | 0 | `clip-path-scaled-video.html` |
| wpt-html-small | 1 | 0 | 1 | `user-activation/navigate-sameorigin-chain.html` |
| wpt-html-rest | 1 | 0 | 1 | `window-open-nourl.html` |
| wpt-top2-shadow-dom | 1 | 0 | 1 | `build-deep-detached-shadow-then-append-text.html` |
| wpt-dom-full / wpt-dom-rest | 1 / 1 | 0 | 1 / 1 | `dom/xpath-evaluation-detached-nodes.html`（WPT 元数据预期 TIMEOUT，runner 归类差异，非新增崩溃） |

## 非媒体 CRASH 清单（39 条）

| 类别 | 用例 | 目录 | 说明 |
| --- | --- | --- | --- |
| Shadow DOM 深树 | `shadow-dom/build-deep-detached-shadow-then-append-text.html` | shadow-dom | **已独立复现**：`thread 'Script#1' has overflowed its stack` → `fatal runtime error: stack overflow, aborting`（exit 139）。测试自身链接 Servo 上游 issue #43998；999 层嵌套 shadow root 触发递归栈溢出 |
| 窗口 / 浏览上下文 | `html/browsers/browsing-the-web/navigating-across-documents/initial-empty-document/window-open-aboutblank.html`、`window-open-nourl.html`、`html/browsers/the-window-object/accessing-other-browsing-contexts/indexed-browsing-contexts-02.html`、`html/user-activation/navigate-sameorigin-chain.html` | html/browsers、html/rest、html/small | 独立运行（未加 WPT 的 `--hard-fail`）未复现；需在 WPT harness 下抓 panic |
| document.write | `html/webappapis/dynamic-markup-insertion/document-write/contentType.window.html` | html/subset | 同上 |
| iframe sandbox | `html/semantics/embedded-content/the-iframe-element/sandbox-inherit-to-blank-document-unsandboxed.html`、`sandbox_002.htm` | html/semantics | 同上 |
| 新特性表单/交互 | `html/semantics/forms/the-select-element/customizable-select/select-appearance-button-after-option.html`、`html/semantics/interestfor/interestfor-plain-inline-element.tentative.html`、`html/semantics/interactive-elements/the-summary-element/interactive-content.html` | html/semantics | 同上 |
| fetch | `fetch/orb/tentative/{known-mime-type,nosniff,status}.sub.any.html`、`fetch/metadata/track.https.sub.html`、`fetch/range/non-matching-range-response.html` | js-misc | `orb` 3 项为 `expected ERROR` 却 CRASH；`.sub` 用例需 WPT 服务器替换，独立运行无法复现 |
| CSS 替换元素 | `css/css-sizing/aspect-ratio/replaced-element-003.html`、`css/css-contain/contain-size-replaced-003a/b/c.html` | css-sizing、css-contain | 独立运行未复现（待 WPT harness 下复现） |
| WebVTT | `webvtt/api/VTTRegion/non-visible-cue-with-region.html`、`webvtt/parsing/file-parsing/tests/header-regions.html` | webvtt | 两个日志中重复出现，同一对用例 |
| CSP | `content-security-policy/gen/top.http-rp/script-src-self/sharedworker-import-data.http.html` | content-security-policy | 生成的用例（`.http.html`） |
| 非崩溃（归类差异 / 超时） | `dom/xpath-evaluation-detached-nodes.html`（expected TIMEOUT）、`dom/nodes/NodeList-static-length-getter-tampered-indexOf-{1,2,3}`（debug 超时） | dom | 不是真实崩溃：前者为 WPT runner 对超时的归类；后者在 `--timeout-multiplier 4` 下重跑 3 个全过 |

## 媒体栈 CRASH（173 条，主要类别）

| 子类 | 代表用例 | 归因 |
| --- | --- | --- |
| `media-elements` 事件/状态 | `event_canplay.html`、`event_loadedmetadata.html`、`readyState_during_*`、`networkState_during_*`、`seeking/*` | Servo `v0.9.0` 媒体栈（`video`/`audio` 解码与播放管线）未实现/不完整，加载媒体资源即崩溃 |
| `the-video-element` / `the-audio-element` 懒加载 | `video-loading-lazy-*`、`audio-loading-lazy-*`、`video-loading-eager.html` | 同上 |
| `<track>` / TextTrack | `track-cues-*`、`track-mode-*`、`TextTrack/activeCues.html` | 同上（媒体轨道依赖媒体栈） |
| Canvas / ImageBitmap 视频源 | `draw-element-image/video*.html`、`pattern-from-video-*`、`canvas-createImageBitmap-video-resize.html`、`createImageBitmap-*` | 视频帧获取路径崩溃；`createImageBitmap-*` 另与图像解码栈有关 |
| `content-visibility` 媒体事件 | `media-events-deferred-*`、`content-visibility-video.html` | 媒体栈 + content-visibility 交互 |
| WebAudio 媒体元素音源 | `mediaelementaudiosourcenode-interface/*` | 依赖媒体栈 |
| mixed-content / CSP media-src | `video-tag`、`audio-upgrade`、`video-upgrade`、`media-src-*` | 加载被升级/拦截的媒体资源时崩溃 |
| 其他 | `css-masking/clip-path/clip-path-scaled-video.html`、`fetch/security/dangling-markup/media.html`、`html/browsers/.../read-media/*` | 媒体栈 |

## 复现方法与结论

1. **独立运行（不带 WPT harness 参数）**：在 `/root/g0c/servo/tests/wpt/tests` 起 `python3 -m http.server 8899`，用 `servoshell --headless --exit http://127.0.0.1:8899/<test>`（超时 40s）跑非媒体用例，结果如下：

| 用例 | 独立运行结果 | 结论 |
| --- | --- | --- |
| `shadow-dom/build-deep-detached-shadow-then-append-text.html` | **EXIT=139**：`thread 'Script#1' has overflowed its stack` → `fatal runtime error: stack overflow, aborting` → `Caught signal 11` | 真实崩溃（脚本线程栈溢出），测试自身链接 Servo 上游 issue #43998 |
| `window-open-aboutblank.html`、`window-open-nourl.html`、`indexed-browsing-contexts-02.html`、`navigate-sameorigin-chain.html`、`document-write/contentType.window.html`、`sandbox-inherit-to-blank-document-unsandboxed.html` | EXIT=0（页面正常加载退出） | 独立运行不崩溃；WPT 下的 CRASH 需带 WPT 参数复现（见下） |
| `sandbox_002.htm`、`select-appearance-button-after-option.html`、`interestfor-plain-inline-element.tentative.html`、`interactive-content.html`、`aspect-ratio/replaced-element-003.html`、`contain-size-replaced-003a/b/c.html`、`VTTRegion/non-visible-cue-with-region.html`、`parsing/file-parsing/tests/header-regions.html`、`fetch/range/non-matching-range-response.html` | EXIT=124（40s 超时） | 页面加载挂起（hang）；WPT 对「浏览器无响应」记为 CRASH |

2. **带 WPT 相同参数再跑**（`--hard-fail --ignore-certificate-errors --enable-experimental-web-platform-features --window-size 800x600 --headless --prefs-file resources/wpt-prefs.json`，`RUST_BACKTRACE=1`）：结果与上表一致——只有 `shadow-dom/build-deep-detached-shadow-then-append-text.html` 崩溃（未测到新 panic）；`window-open-*`、`indexed-browsing-contexts-02`、`navigate-sameorigin-chain`、`document-write/contentType.window`、`sandbox-inherit-*` 仍 `EXIT=0`；`sandbox_002.htm`、`aspect-ratio/replaced-element-003.html`、`contain-size-replaced-003a.html`、`VTTRegion/non-visible-cue-with-region.html`、`header-regions.html` 仍 40s 超时（`EXIT=124`）。
3. **差异原因**：WPT 启动 `servoshell` 时带 `--hard-fail`、`--enable-experimental-web-platform-features`、`--prefs-file resources/wpt-prefs.json`、`HOST_FILE` 与 `RUST_BACKTRACE=1`（见 `tests/wpt/tests/tools/wptrunner/wptrunner/browsers/servo.py`），通过 WebDriver 驱动并在浏览器无响应时判 `CRASH`；因此 WPT 的 CRASH 包含「真实崩溃 / 线程 panic 退出（`--hard-fail`）/ 挂起无响应」三种情况，且部分用例依赖 WPT 服务器的资源替换（`.sub` / `.https.`）与 harness 注入。
4. **下一步**（batch6 结束后）：用 `./mach test-wpt --bin /root/g0c/target-linux/debug/servoshell --no-manifest-update --timeout-multiplier 4 --log-raw /tmp/<name>.log <单个用例>` 复现，抓取 panic 栈后再判断是否可在 `fork/*.patch` 内修复，或整理为上游 Servo issue。复现辅助脚本见 [`wpt-crash-repro.sh`](wpt-crash-repro.sh)。
5. 媒体栈 173 条属 Servo 上游 `v0.9.0` 媒体管线缺失，不在本项目 fork 补丁范围内（fork 补丁只涉及渲染计数、Detached 语义、沙箱、进程轮换、预热池、macOS Seatbelt、受信任输入）。
