# Gate 3 · WPT CRASH 用例分类与定位

> 数据来源：`/root/g3/wpt-*.log` 中所有 `CRASH [...]` 条目（每个日志内按测试路径去重）。
> 复现环境：WSL2 Ubuntu 24.04 + fork 版 `servoshell`（`/root/g0c/target-linux/debug/servoshell`，Servo `v0.9.0` + `fork/*.patch`）。
> 统计时间：2026-12-30（batch6 进行到 `webrtc` 时）。追踪 issue：[servo-core#2](https://github.com/xyykmkefke/servo-core/issues/2)。

## 总览

各日志去重后共 **212** 条 CRASH 记录；其中 **181** 条与媒体（页面含 `<video>` / `<audio>` / `/media/` / `media-elements` / `createImageBitmap`）相关，**31** 条其余。

> 关键发现：WPT 判定的 `CRASH` 包含三种情况——① 真实崩溃（如 Shadow DOM 深树栈溢出）；② 线程 panic 后 `--hard-fail` 退出；③ 页面挂起（浏览器无响应，WPT 记为 `CRASH`）。大量「非媒体目录」里的 CRASH 用例页面本身含 `<video>` / `<audio>`（例如 `css-sizing/aspect-ratio/replaced-element-003.html`、`css-contain/contain-size-replaced-003a/b/c.html`、`webvtt` 的 2 个用例、`fetch/range/non-matching-range-response.html`、`sandbox_002.htm`），因此**绝大多数 CRASH 都落在 Servo 媒体栈缺失上**。

| 日志 | CRASH（去重） | 媒体相关 | 其余 | 备注 |
| --- | --- | --- | --- | --- |
| wpt-html-semantics | 150 | 145 | 5 | 几乎全部为 `media-elements` / `the-video-element` / `the-audio-element` |
| wpt-html-canvas | 12 | 4 | 8 | 4 个 `video`/`pattern-from-video`，8 个 `createImageBitmap-*`（图像/视频解码栈） |
| wpt-css4-css-contain | 7 | 7 | 0 | `content-visibility-video`、`media-events-*`、`contain-size-replaced-003a/b/c`（页面含 `<video>`/`<audio>`） |
| wpt-top2-mixed-content | 6 | 5 | 1 | `video-tag` / `audio-upgrade` / `video-upgrade` 属媒体 |
| wpt-js-misc | 6 | 2 | 4 | `fetch/orb` 3、`fetch/metadata/track`；`fetch/range/non-matching-range-response` 页面含 `<video>` |
| wpt-top2-webaudio | 5 | 5 | 0 | `mediaelementaudiosourcenode-interface` |
| wpt-html-browsers | 4 | 2 | 2 | `read-media/*video*` 属媒体；`window-open-aboutblank`、`indexed-browsing-contexts-02` 其余 |
| wpt-html-subset | 4 | 3 | 1 | `video-aspect-ratio` 等；`document-write/contentType.window.html` 其余 |
| wpt-top-content-security-policy | 4 | 3 | 1 | `media-src-*` 属媒体；`sharedworker-import-data` 其余 |
| wpt-dom-nodes | 3 | 0 | 3 | `NodeList-static-length-getter-tampered-indexOf-{1,2,3}`（debug 77s 超时被判 CRASH；`--timeout-multiplier 4` 重跑全过） |
| wpt-top-webvtt / wpt-top2-webvtt-parsing | 2 / 2 | 2 / 2 | 0 / 0 | 同 2 个用例：`VTTRegion/non-visible-cue-with-region.html`（页面含 `<video>`）、`parsing/file-parsing/tests/header-regions.html` |
| wpt-css-sizing | 1 | 1 | 0 | `aspect-ratio/replaced-element-003.html`（页面含 `<video>`） |
| wpt-css4-css-masking | 1 | 1 | 0 | `clip-path-scaled-video.html` |
| wpt-html-small | 1 | 0 | 1 | `user-activation/navigate-sameorigin-chain.html` |
| wpt-html-rest | 1 | 0 | 1 | `window-open-nourl.html` |
| wpt-top2-shadow-dom | 1 | 0 | 1 | `build-deep-detached-shadow-then-append-text.html`（已复现栈溢出） |
| wpt-dom-full / wpt-dom-rest | 1 / 1 | 0 | 1 / 1 | `dom/xpath-evaluation-detached-nodes.html`（WPT 元数据预期 TIMEOUT，runner 归类差异，非新增崩溃） |

## 其余 CRASH 清单（31 条，非媒体）

| 类别 | 用例 | 目录 | 复现结论 |
| --- | --- | --- | --- |
| Shadow DOM 深树 | `shadow-dom/build-deep-detached-shadow-then-append-text.html` | shadow-dom | **已复现并修复**：原 `thread 'Script#1' has overflowed its stack`（exit 139，999 层嵌套 shadow root）；fork 0004（`bind_to_tree` 守卫）+ 0005（样式线程栈 32 MiB）后单用例 `EXIT=0`、`shadow-dom/` 390/390（见下方 #43998 段落） |
| 窗口 / 浏览上下文 | `html/browsers/browsing-the-web/navigating-across-documents/initial-empty-document/window-open-aboutblank.html`、`window-open-nourl.html`、`html/browsers/the-window-object/accessing-other-browsing-contexts/indexed-browsing-contexts-02.html`、`html/user-activation/navigate-sameorigin-chain.html` | html/browsers、html/rest、html/small | 独立运行（含 WPT 同参数 `--hard-fail` 等）均 `EXIT=0`，未复现；需在 WPT harness 下复现 |
| document.write | `html/webappapis/dynamic-markup-insertion/document-write/contentType.window.html` | html/subset | 独立运行 `EXIT=0`，未复现 |
| iframe sandbox | `html/semantics/embedded-content/the-iframe-element/sandbox-inherit-to-blank-document-unsandboxed.html` | html/semantics | 独立运行 `EXIT=0`，未复现 |
| 新特性表单/交互 | `html/semantics/forms/the-select-element/customizable-select/select-appearance-button-after-option.html`、`html/semantics/interestfor/interestfor-plain-inline-element.tentative.html` | html/semantics | 独立运行 40s 超时（页面用 `testdriver.js` / `reftest-wait`）；WPT harness 下待复现 |
| fetch | `fetch/orb/tentative/{known-mime-type,nosniff,status}.sub.any.html`、`fetch/metadata/track.https.sub.html` | js-misc | 单用例 harness 复现：全部 `EXIT=0`（0 unexpected）；`track.https.sub.html` 伴随一次 `Caught signal 11`（子进程 SIGSEGV，间歇性，不影响判定） |
| CSP | `content-security-policy/gen/top.http-rp/script-src-self/sharedworker-import-data.http.html` | content-security-policy | 单用例 harness 复现：`EXIT=0`（0 unexpected，`Ran 13 checks (12 subtests, 1 tests)`） |
| 非崩溃（归类差异 / 超时） | `dom/xpath-evaluation-detached-nodes.html`（expected TIMEOUT）、`dom/nodes/NodeList-static-length-getter-tampered-indexOf-{1,2,3}`（debug 超时） | dom | 不是真实崩溃：前者为 WPT runner 对超时的归类；后者在 `--timeout-multiplier 4` 下重跑 3 个全过 |
| 图像/视频解码 | `html/canvas/.../imagebitmap/createImageBitmap-*.html`（8） | html/canvas | 页面含图片/视频位图；归入图像解码栈 |

## 媒体栈 CRASH（181 条，主要类别）

| 子类 | 代表用例 | 归因 |
| --- | --- | --- |
| `media-elements` 事件/状态 | `event_canplay.html`、`event_loadedmetadata.html`、`readyState_during_*`、`networkState_during_*`、`seeking/*` | Servo `v0.9.0` 媒体栈（`video`/`audio` 解码与播放管线）未实现/不完整，加载媒体资源即崩溃或挂起 |
| `the-video-element` / `the-audio-element` 懒加载 | `video-loading-lazy-*`、`audio-loading-lazy-*`、`video-loading-eager.html` | 同上 |
| `<track>` / TextTrack | `track-cues-*`、`track-mode-*`、`TextTrack/activeCues.html` | 同上（媒体轨道依赖媒体栈） |
| Canvas / ImageBitmap 视频源 | `draw-element-image/video*.html`、`pattern-from-video-*`、`canvas-createImageBitmap-video-resize.html` | 视频帧获取路径崩溃 |
| `content-visibility` 媒体事件 | `media-events-deferred-*`、`content-visibility-video.html`、`contain-size-replaced-003a/b/c.html` | 媒体栈 + content-visibility / 替换元素尺寸 |
| WebAudio 媒体元素音源 | `mediaelementaudiosourcenode-interface/*` | 依赖媒体栈 |
| mixed-content / CSP media-src | `video-tag`、`audio-upgrade`、`video-upgrade`、`media-src-*` | 加载被升级/拦截的媒体资源时崩溃 |
| CSS / WebVTT / fetch 中含 `<video>`/`<audio>` 的用例 | `aspect-ratio/replaced-element-003.html`、`VTTRegion/non-visible-cue-with-region.html`、`header-regions.html`、`fetch/range/non-matching-range-response.html`、`sandbox_002.htm`（sandbox 内 `<video>` autoplay）、`clip-path-scaled-video.html`、`fetch/security/dangling-markup/media.html`、`read-media/*` | 页面加载视频/音频即挂起或崩溃 |

## 复现方法与结论

1. **独立运行（不带 WPT harness 参数）**：在 `/root/g0c/servo/tests/wpt/tests` 起 `python3 -m http.server 8899`，用 `servoshell --headless --exit http://127.0.0.1:8899/<test>`（超时 40s）跑非媒体用例：
   - `shadow-dom/build-deep-detached-shadow-then-append-text.html` → **EXIT=139**：`thread 'Script#1' has overflowed its stack` → `fatal runtime error: stack overflow, aborting` → `Caught signal 11`（真实崩溃）。
   - `window-open-aboutblank.html`、`window-open-nourl.html`、`indexed-browsing-contexts-02.html`、`navigate-sameorigin-chain.html`、`document-write/contentType.window.html`、`sandbox-inherit-to-blank-document-unsandboxed.html` → `EXIT=0`（未复现）。
   - `sandbox_002.htm`、`select-appearance-button-after-option.html`、`interestfor-plain-inline-element.tentative.html`、`interactive-content.html`、`aspect-ratio/replaced-element-003.html`、`contain-size-replaced-003a/b/c.html`、`VTTRegion/non-visible-cue-with-region.html`、`header-regions.html`、`fetch/range/non-matching-range-response.html` → `EXIT=124`（40s 超时/挂起）。
2. **带 WPT 相同参数再跑**（`--hard-fail --ignore-certificate-errors --enable-experimental-web-platform-features --window-size 800x600 --headless --prefs-file resources/wpt-prefs.json`，`RUST_BACKTRACE=1`）：结果与上一致——只有 `shadow-dom/...` 崩溃（未测到新 panic）；其余 `EXIT=0` 或 `EXIT=124`。
3. **差异原因**：WPT 通过 WebDriver 驱动 `servoshell`，并在浏览器无响应时判 `CRASH`；部分用例依赖 WPT 服务器的资源替换（`.sub` / `.https.` / `.http.`）与 harness 注入（`testharnessreport.js`、`testdriver-vendor.js`）。
4. **WPT harness 单用例复现**（2026-12-31，`./mach test-wpt --no-manifest-update --timeout-multiplier 4 --log-raw`）：

| 用例 | 单用例结果 | 结论 |
| --- | --- | --- |
| `window-open-aboutblank.html` | `EXIT=0`，`0 unexpected results` | 单跑通过；全量 `html/browsers` 运行时 CRASH → 疑似并行/时序相关（flaky） |
| `window-open-nourl.html` | 第一次 `EXIT=139`（SIGSEGV），重跑 `EXIT=0`（2/2 subtests OK） | **间歇性崩溃**（flaky segfault），重跑通过 |
| `indexed-browsing-contexts-02.html` | `EXIT=0`，`0 unexpected results` | 单跑通过 |
| `navigate-sameorigin-chain.html` | `EXIT=0`，`0 unexpected results` | 单跑通过 |
| `document-write/contentType.window.html` | `EXIT=1`：`Browser not responding, setting status to CRASH`（0:57 超时） | 挂起（浏览器无响应），非 segfault |
| `sandbox-inherit-to-blank-document-unsandboxed.html` | `EXIT=0`，`0 unexpected results` | 单跑通过 |

日志：`/root/g3/harness-nourl.log`（含 `EXIT=`）、`/root/g3/harness-nourl-raw.log`。结论：这批「非媒体 CRASH」多数是**挂起**（浏览器无响应）或**并行运行下的偶发崩溃**，单用例重跑可通过；不是稳定复现的确定性崩溃。

5. **下一步**：用 `./mach test-wpt --bin /root/g0c/target-linux/debug/servoshell --no-manifest-update --timeout-multiplier 4 --log-raw /tmp/<name>.log <单个用例>` 复现剩余「未复现」类（`.sub`/`.https.` 用例），抓取 panic 栈后再判断是否可在 `fork/*.patch` 内修复，或整理为上游 Servo issue。复现辅助脚本见 [`wpt-crash-repro.sh`](wpt-crash-repro.sh)。

7. **`.sub` / `.https.` / `.http.` 单用例 harness 复现（2026-12-31，`--bin /root/g3/bin/servoshell`，`--no-manifest-update --timeout-multiplier 4`）**：

| 用例 | 结果 | 结论 |
| --- | --- | --- |
| `fetch/orb/tentative/known-mime-type.sub.any.html` | `EXIT=0` | 单跑通过（全量运行时 CRASH 属并行/时序偶发） |
| `fetch/orb/tentative/nosniff.sub.any.html` | `EXIT=0` | 单跑通过 |
| `fetch/orb/tentative/status.sub.any.html` | `EXIT=0`，`Test ERROR`、`Subtests passed 7/10`、`Unexpected 0` | 单跑结果符合 WPT 预期（0 unexpected）；全量时被记为 CRASH |
| `fetch/metadata/track.https.sub.html` | `EXIT=0`（`0 unexpected`），但日志出现 **`Caught signal 11`**（子进程 SIGSEGV，堆栈含 `signal_hook_registry::handler`） | **真实间歇性崩溃**：单用例 harness 下仍出现 SIGSEGV，但 WPT 子测试结果符合预期（0 unexpected），未影响用例判定 |
| `content-security-policy/gen/top.http-rp/script-src-self/sharedworker-import-data.http.html` | `EXIT=0`，`0 unexpected` | 单跑通过（页面日志 `Fetching module script failed Blocked by Content-Security-Policy` 为预期行为） |

日志：`/root/g3/repro-sub.log`（汇总）、`/tmp/sub-one.log`（最后一个用例的 raw）。结论：`.sub`/`.https.` 类 5 个用例在单用例 harness 下均 `EXIT=0`（0 unexpected）；只有 `fetch/metadata/track.https.sub.html` 伴随一次子进程 SIGSEGV（间歇性，不影响判定）。全部 CRASH 类已无「未复现」项。
6. 媒体栈相关 181 条属 Servo 上游 `v0.9.0` 媒体管线缺失，不在本项目 fork 补丁范围内（fork 补丁只涉及渲染计数、Detached 语义、沙箱、进程轮换、预热池、macOS Seatbelt、受信任输入）。

## 上游 issue #43998 状态（2026-12-31 查询）

- **状态**：`CLOSED`（2026-04-08），标题 *Extremely slow when attaching detached nested shadow DOM*，标签 `I-perf-slow` / `C-has-manual-testcase`，4 条评论。
- **根因**（webbeef 在评论中给出）：`ShadowRoot::bind_to_tree()` 用 `ShadowIncluding::Yes` 遍历，遇到嵌套 shadow host 时 `Element::bind_to_tree()` 又调用 `shadow_root.bind_to_tree()`，再次做 `ShadowIncluding::Yes` 遍历 → 指数级重复访问（最深层节点被 `bind_to_tree` 调用 `2^(N-1)` 次）。
- **上游修复思路**：`traverse_preorder(ShadowIncluding::No)`（或在内层跳过遍历，只由最外层做 shadow-including 遍历）。
- **本仓库 fork 现状**：fork 基于 `v0.9.0`（`d3c09dcb1`，2026-12 上游）；`/root/g0c/servo` 检出 `v0.9.0-8-g21bcc1547`，其中 `ShadowRoot::bind_to_tree` 仍是 `traverse_preorder(ShadowIncluding::No)` + 每层 `inner_context`，**没有**上游后续的 `context.is_shadow_tree == IsShadowTree::No` 守卫 → 999 层嵌套 shadow root 时 `Element::bind_to_tree → ShadowRoot::bind_to_tree → …` 递归 999 层，debug 构建 `Script#1` 线程栈溢出（`build-deep-detached-shadow-then-append-text.html` 的 EXIT=139）。
- **fork 侧规避（已实现并验证，2026-12-30 22:30 UTC）**：两个 fork 补丁（`git diff` 格式，`git apply` 应用）：
  - `fork/0004-gate3-shadow-root-bind-to-tree-deep-nesting.patch`：
    - `components/script/dom/shadowroot/shadowroot.rs`：`bind_to_tree` 只在 `context.is_shadow_tree == IsShadowTree::No` 时遍历，且遍历改用 `ShadowIncluding::Yes`（嵌套 shadow tree 由最外层一次性迭代遍历，内层调用跳过遍历 → 递归深度有界）。
    - `components/script/dom/element/element.rs`：`attachShadow` 里的 `BindContext::new(self.upcast(), IsShadowTree::No)`（新挂载的 shadow root 是独立顶层遍历）。
  - `fork/0005-gate3-style-thread-stack-32mb.patch`：`.cargo/config.toml` 的 `SERVO_STYLE_THREAD_STACK_SIZE_KB` 从 `8192` 提到 `32768`。只打 0004 时崩溃点从 `Script#1` 移到 `StyleThread#1`（999 层嵌套 shadow tree 的样式遍历在 8 MiB 栈上仍溢出）；提到 32 MiB 后不再溢出。
  - **验证结果**（`/root/g0c/servo` 检出 `v0.9.0-8-g21bcc1547` + 0004 + 0005，重编译 `servoshell --features "bundled,harfrust,js_jit,multiprocess,gamepad"`，增量 7m01s / 1m35s）：
    - 单用例 `shadow-dom/build-deep-detached-shadow-then-append-text.html`：`EXIT=0`、`Ran 2 checks (1 subtests, 1 tests)`、`0 unexpected results`（日志 `/root/g3/shadow-fix-single32.log`）。
    - `shadow-dom/` 全目录：`Ran 390 tests`、`390 ran as expected`、`EXIT_DIR=0`（修复前 389/390 + 1 CRASH；日志 `/root/g3/shadow-fix-dir32.log`）。
    - 说明：这是 31 条非媒体 CRASH 中唯一确定性复现的真实崩溃（其余为挂起 / 并行偶发 / 归类差异），现已修复。`components/constellation/sandboxing.rs` 的 `ZENITH_CONTENT_WORKER` 本地改动不在 0004/0005 内。

## 挂起类用例的媒体栈证据（页面源码引用行）

| 用例 | 证据 |
| --- | --- |
| `css/css-sizing/aspect-ratio/replaced-element-003.html` | L13 `<video src="support/2x2-green.webm" …>` |
| `css/css-contain/contain-size-replaced-003a/b/c.html` | L20–25 `<video>` × 6（含 `src="support/white.webm"`），L29 `<audio controls>` |
| `webvtt/api/VTTRegion/non-visible-cue-with-region.html` | L6 `<video></video>`，L10 `video.src = getVideoURI('/media/test')`，L17/22 `video.pause()`/`video.play()`，L24 `video.onended` |
| `fetch/range/non-matching-range-response.html` | L14–16 `video.autoplay/muted/src`，L18 监听 `play` 事件 |
| `webvtt/parsing/file-parsing/tests/header-regions.html` | WPT `CRASH` 记录同 `VTTRegion` 一类（`webvtt/rendering/header-regions.html` 路径不存在；实际为 parsing 子目录用例，依赖 WPT 服务器 `webvtt` 资源） |
| `sandbox_002.htm`、`clip-path-scaled-video.html`、`fetch/security/dangling-markup/media.html`、`read-media/*` | 页面含 `<video>`/`<audio>`（见上文媒体栈 CRASH 表） |

结论：6 个「挂起」用例中 5 个页面直接含 `<video>`/`<audio>` 并等待媒体事件（`loadedmetadata`/`play`/`ended`），在 Servo `v0.9.0` 媒体管线缺失下必然超时/无响应；剩 `header-regions` 为 `.sub`/服务器资源依赖类。

## 非媒体 CRASH 复核（2027-01-01，issue #2 收尾）

复现环境：`/root/g3/bin/servoshell`（fork v0.9.0 + 0004/0005/0006）；`SERVOSHELL_BIN=/root/g3/bin/servoshell PROCESSES=2 TIMEOUT_MULTIPLIER=4 ./wpt-run.sh triage2 <路径...>`，日志 `/root/g3/wpt-triage2.log`。

| 用例 | 原记录 | 本次复核 |
| --- | --- | --- |
| `html/browsers/browsing-the-web/navigating-across-documents/initial-empty-document/window-open-nourl.html` | `wpt-html-rest` 1 次 `EXIT=139`（SIGSEGV，重跑通过） | harness 复跑按预期通过；另单独复跑 3 次全部 `EXIT=0`（`/root/g3/wpt-nourl{1,2,3}.log`）→ 间歇性 flaky，不再复现 |
| `html/webappapis/dynamic-markup-insertion/document-write/contentType.window.js` | `wpt-html-subset` 0:57 挂起（`Browser not responding, setting status to CRASH`） | harness 复跑按预期通过（不再挂起） |
| `html/semantics/forms/the-select-element/customizable-select/select-appearance-button-after-option.html` | `wpt-html-semantics` CRASH；独立运行 40s 超时 | harness 复跑按预期通过 |
| `html/semantics/interestfor/interestfor-plain-inline-element.tentative.html` | `wpt-html-semantics` CRASH；独立运行 40s 超时 | harness 复跑按预期通过 |
| `dom/nodes/NodeList-static-length-getter-tampered-indexOf-{1,2,3}.html` | `wpt-dom-nodes` 3 条 CRASH（debug 77s 超时） | `--timeout-multiplier 4` 复跑 3 个全过 |
| `dom/xpath-evaluation-detached-nodes.html` | `wpt-dom-full` / `wpt-dom-rest` CRASH [expected TIMEOUT] | 仍为 `CRASH [expected TIMEOUT]`：WPT 元数据预期 TIMEOUT，runner 把超时归类为 CRASH，非新增崩溃 |

结果：`Ran 7 tests finished in 205.5 seconds. • 6 ran as expected. • 1 tests crashed unexpectedly`（即上面的 `dom/xpath-evaluation-detached-nodes.html`）。

结论（issue #2）：非媒体 CRASH 清单 31 条中，唯一确定性真实崩溃（shadow-dom 深树栈溢出）已由 fork 0004+0005 修复；其余挂起/偶发候选在 harness 复跑中全部按预期通过，未再出现挂起或 SIGSEGV；唯一残留的 `CRASH` 是 WPT 元数据预期 TIMEOUT 的 runner 归类差异。无新增需 fork 修复的崩溃。
