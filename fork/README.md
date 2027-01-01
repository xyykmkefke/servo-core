# fork 补丁存档（Gate 0a / 0b / 0c 的 fork 改动）

**上游基线**：`servo/servo` tag **`v0.9.0`** → commit `d3c09dcb1e33f1106af961a2bb2e9db953b1edf8`
**fork 分支**：`gate0a-p6p7`（从 v0.9.0 起 **8 个提交**：Windows 侧 3 个 + WSL 侧 5 个：C1b、C3、C4、C2、G3b）
**工作副本（在工作区外，临时目录，随时可能没了）**：
- Windows：`C:/tmp/g0-fork/servo` → 到 `a0d9025ef`
- WSL2：`/root/g0c/servo` → 到 `21bcc1547`（多 C1b、C3、C4、C2、G3b 五个提交）

**为什么把补丁放仓库**：fork 与探针 crate 都在 `C:/tmp` 与 WSL ext4 上 —— 临时位置。这四个补丁进库，fork 丢了也能从上游 v0.9.0 重放。

## 补丁清单（16 个）

| # | 提交 | 是什么 | 文件 |
| --- | --- | --- | --- |
| 1 | `de76d9c73` | gate0a **P6/P7**：WebRender 计数（glyph atlas alloc / texture upload / render call / gl draw）+ `WebView::set_rendering_context`；接 `[patch.crates-io] webrender = ../webrender-patch` | `0001-gate0a-P6-...patch` |
| 2 | `dee1016a3` | gate0a **P5**：`PainterSurfmanDetailsMap` 允许在换 RenderingContext 时就地替换 surfman details（保留 `insert` 断言） | `0002-gate0a-P5-...patch` |
| 3 | `a0d9025ef` | gate0b **B2**：`WebView::set_detached_semantic(bool)` —— Detached 下提交空 DisplayList 并跳过 `renderer.update/clear/render` | `0003-gate0b-B2-...patch` |
| 4 | `af4407b4b` | gate0c **C1b**：`gate0c_sandbox.rs`（userns + seccomp-bpf）+ `create_sandbox` 改接 + 语义树 dump 钩子 | `../gate0c/c1b/c1b.patch` |
| 5 | `32a09231c` | gate0c **C3**：content 进程死后忘掉死 `EventLoop`（`process_manager` 打 `ScriptEventLoopId` 标签 + `handle_process_removed`）+ `handle_send_error` 忽略死 loop 的管线（不再盖崩溃页） | `../gate0c/c3/c3.patch` |
| 6 | `e87edf145` | gate0c **C4**：预热备用池 `standby_event_loops`（`EventLoop::spawn` + `about:blank` pipeline，`GATE0C_C4_STANDBY`）+ `get_or_create_event_loop_for_new_pipeline` 取备用 loop | `../gate0c/c4/c4.patch` |
| 7 | `2dc06be78` | gate0c **C2**：macOS Seatbelt（`gate0c_macos.rs`，`sandbox_init` + `(deny default)` 白名单；`create_sandbox()` 加 `target_os="macos"` 分支，含 aarch64） | `../gate0c/c2/c2.patch` |
| 8 | `21bcc1547` | gate1 **G3b**：原生 `SetTrustedInputValue` 入口（`WebView::set_trusted_input_value` → Constellation → ScriptThread → `HTMLInputElement::set_trusted_value`，`embedder_trusted` 标记、跳过页面 JS setter、`SecretString` 用后清零；语义树里受信任输入的值脱敏为 `[TRUSTED_INPUT]`）+ 集成测试 `components/servo/tests/trusted_input.rs` | `../gate1/g3b/g3b.patch` |
| 9 | `1973ee4eb`（WSL 本地） | gate3 shadow：`ShadowRoot::bind_to_tree` 只在 `context.is_shadow_tree == IsShadowTree::No` 时做 `ShadowIncluding::Yes` 遍历，`attachShadow` 以 `IsShadowTree::No` 新建上下文 → 999 层嵌套 shadow root 不再递归栈溢出（上游 servo/servo#43998 根因与修复思路，见 `../gate3/wpt-crash-triage.md`） | `0004-gate3-shadow-root-bind-to-tree-deep-nesting.patch`（`git diff` 格式） |
| 10 | `61bc13680`（WSL 本地） | gate3 shadow：`.cargo/config.toml` `SERVO_STYLE_THREAD_STACK_SIZE_KB` 8192 → 32768（配合第 9 条：单用例 `EXIT=0`、`shadow-dom/` 390/390；只打第 9 条时崩溃点移到 `StyleThread#1`） | `0005-gate3-style-thread-stack-32mb.patch`（`git diff` 格式） |
| 11 | WSL/Windows 本地工作树 | gate3 **select**：`HTMLSelectElement::handle_event` 只在 `blur` 时调 `embedder_controls().hide_control()`（原条件 `!= "blur"` 让 `show_menu` 之后的 focus 事件立即把下拉控件隐藏，点击 `<select>` 无任何反应）；上游 `servo/servo` main 已把该条件改为 `== "blur"`（2026-12-31 经 raw.githubusercontent 核对） | `0006-gate3-select-hide-control-on-blur.patch`（`git diff` 格式） |
| 12 | WSL/Windows 本地工作树 | gate3 **RSS / GC**：`ScriptThread::handle_exit_pipeline_msg` 在退出管线的收尾处，若 `JSGC_BYTES` 超过 8 MiB 就 `JS_GC(cx, GCReason::API)`。根因是每次导航都会在共享的 script thread / JS runtime 里新建 Window+Document（旧文档随会话历史淘汰后 `tear_down()`+`clear_js_runtime()` 已把引用清干净，GC 后存活堆只有 ~1.2–4.3 MiB），但 SpiderMonkey 的分配触发阈值要等 GC 堆涨到 ~37 MiB 才回收一次，于是 250–305 KB/次的旧文档在两次 GC 之间累积，表现为 RSS 线性上涨（1500 次导航 HWM 385 MiB、GC 后谷值 331→349 MiB 爬升）；补上 0007 后 1500 次导航 RSS 在 ~105 次时到 322 MiB 平台期、1500 次 325 MiB（HWM 325 MiB），1500 次导航耗时不变（30.5 s） | `0007-gate3-script-gc-after-pipeline-exit.patch`（`git diff` 格式） |

| 13 | WSL/Windows 本地工作树 | gate3 **RSS / GC（长时单页）**：`ScriptThread::handle_messages` 在每批消息处理完、渲染更新之前，读取 `JSGC_BYTES`，超过「上次 GC 后存活字节 + 8 MiB」就 `JS_GC(cx, GCReason::API)` 并把 GC 后存活字节写回 thread-local `LAST_GC_LIVE_BYTES`。0007 只在管线退出时回收，长时存活页面（不导航、持续分配 DOM/JS 对象）仍要等 SpiderMonkey 自己 ~37 MiB 的触发阈值；0008 把回收阈值绑到存活堆 + 8 MiB，重页面不会每批消息都 GC（阈值随存活堆抬高），空闲/单页场景的 RSS 平台期明显降低 | `0008-gate3-script-gc-live-heap-threshold.patch`（`git diff` 格式，叠在 0007 之上） |
| 14 | WSL/Windows 本地工作树 | gate3 **Additional Windowing Controls**（WICG tentative）：给 `Window` 加 `maximize()` / `minimize()` / `restore()` / `setResizable(boolean)`（`Window.webidl` + `Bindings.conf` 的 `realm` 列表 + `window.rs`），当前 Servo 没有「已安装 Web App 作用域」概念，因此按规范一律返回以 `InvalidStateError` 拒绝的 Promise（浏览器普通标签页的正确行为）。`window-management/additional-windowing-controls.tentative.https.html` 5/5 子测试由 4 个 FAIL 转为全过 | `0009-gate3-window-management-reject-outside-web-app.patch`（`git diff` 格式） |
| 15 | WSL/Windows 本地工作树 | gate3 **Beacon / keep-alive 配额累计**：`Navigator.sendBeacon` 的 64 KiB 配额检查读的是 net 侧「在途 keep-alive 记录」表，但记录原本在 `fetch()` 被 poll 时才插入（`spawn_task` 之后），连续同步调用 `sendBeacon()` 时后续调用可能看不到前一条在途记录（`beacon-basic.https.window.html` 的 `Payload size restriction should be accumulated: type = string / arraybuffer` 稳定失败；blob 因流式 body 需要回到 script 线程取块而碰巧通过）。改为在 `CoreResourceManager::fetch` 收到 `CoreResourceMsg::Fetch` 时就同步登记记录（`request.keep_alive && request.is_subresource_request()`），`fetch()` 里只保留结束时移除记录 | `0010-gate3-beacon-keepalive-record-sync.patch`（`git diff` 格式） |

| 16 | WSL/Windows 本地工作树 | gate3 **Get Installed Related Apps API**（WICG）：`Navigator.webidl` 新增 `RelatedApplication` 字典与 `[SecureContext] Promise<sequence<RelatedApplication>> getInstalledRelatedApps()`，`Bindings.conf` 的 `Navigator.realm` 列表登记该方法，`navigator.rs` 实现：嵌套浏览上下文（iframe）返回以 `InvalidStateError` 拒绝的 Promise，顶层返回解析为空序列的 Promise（Servo 没有已安装 Web App 注册表）。`installedapp/` 2 测试由 0/2 转为 2/2 as expected（`installedapp.https.window.html` 两个子测试 + `idlharness.https.window.html`） | `0011-gate3-get-installed-related-apps.patch`（`git diff` 格式） |

前三个与第 5 个是 `git format-patch` 产物（`git am` 可直接用）；第 4 个是 `git show` 风格（也见 `gate0c/c1b/c1b.patch`）；第 9、10、11 个是 `git diff` 格式（`git apply` 应用）。

## webrender 计数补丁（单独）

webrender **不在** `servo/servo` 树内（根 `Cargo.toml` 是 crates.io 的 `webrender 0.70.1`）。计数的改动是把 `webrender-0.70.1` 复制到 `C:/tmp/g0-fork/webrender-patch` 后直接改源码，再经 `[patch.crates-io] webrender = { path = ... }` 接入。
本目录 **`wr.diff`** 是它相对 crates.io `webrender-0.70.1` 的 diff（4 个文件：`src/device/gl.rs`、`src/lib.rs`、`src/renderer/mod.rs`、`src/texture_cache.rs`），新增 `gate0a_counters`（`GLYPH_ATLAS_ALLOC` / `TEXTURE_UPLOAD_COUNT|BYTES` / `VERTEX_DATA_UPLOAD_*` / `RENDER_CALL_COUNT` / `GL_DRAW_CALL_COUNT`）。

## 恢复方法（v0.9.0 → 当前 fork 状态）

```text
git clone --depth 1 --branch v0.9.0 https://github.com/servo/servo.git servo
cd servo
git am < 0001-...patch  &&  git am < 0002-...patch  &&  git am < 0003-...patch
git apply < ../gate0c/c1b/c1b.patch        # 只在需要 C1b 时（Linux 侧）
git am < ../gate0c/c3/c3.patch             # C3 崩溃轮换（在 C1b 之上）
git am < ../gate0c/c4/c4.patch             # C4 预热备用池（在 C3 之上）
git am < ../gate0c/c2/c2.patch             # C2 macOS Seatbelt（在 C4 之上；或单独在 C1b 之上）
git am < ../gate1/g3b/g3b.patch            # G3b 原生 SetTrustedInputValue 入口（在 C2 之上）
git apply < 0004-gate3-shadow-root-bind-to-tree-deep-nesting.patch  # gate3 shadow 深树递归修复（在 G3b 之上）
git apply < 0005-gate3-style-thread-stack-32mb.patch              # gate3 shadow 样式线程栈 32 MiB（在 0004 之上）
git apply < 0006-gate3-select-hide-control-on-blur.patch          # gate3 select 只在 blur 时隐藏 embedder 下拉控件（在 0005 之上）
git apply < 0007-gate3-script-gc-after-pipeline-exit.patch          # gate3 管线退出后按 GC 堆阈值主动回收（在 0006 之上）
git apply < 0008-gate3-script-gc-live-heap-threshold.patch        # gate3 长时单页：消息循环里按「存活堆 + 8 MiB」回收（在 0007 之上）
git apply < 0009-gate3-window-management-reject-outside-web-app.patch  # gate3 Additional Windowing Controls：无 web app 作用域时以 InvalidStateError 拒绝
git apply < 0010-gate3-beacon-keepalive-record-sync.patch         # gate3 sendBeacon keep-alive 记录同步登记，修复配额累计
git apply < 0011-gate3-get-installed-related-apps.patch            # gate3 getInstalledRelatedApps（iframe 拒绝 InvalidStateError，顶层返回空序列）
# webrender：
#   把 crates.io 的 webrender-0.70.1 解出 → git apply wr.diff，再在根 Cargo.toml 里
#   [patch.crates-io] webrender = { path = "../webrender-patch" }
```

（探针 crate `p6p7-probe` / `gate0b-probe` / `gate0b-shm-probe` 仍只在 `C:/tmp/g0-fork/`，没有进库。）

## Windows 侧重建记录（2026-12-31，`shell-launch.exe` M5）

- 基线：`gh api repos/servo/servo/tarball/d3c09dcb1 > D:/capy-build/servo-base.tar.gz`（166MB）→ 解压到 `D:/capy-build/g0-fork/servo`（`--strip-components=1`）；`webrender-patch` 复制到 `D:/capy-build/g0-fork/webrender-patch`。
- 补丁：按上面顺序 `git apply` 全部 10 个补丁；差异点：
  - `gate0c/c1b/c1b.patch` 需先 `awk '/^diff --git/{f=1} f'` 提取 diff，`git apply --exclude=Cargo.lock`（Windows 不启用 Linux 的 `libc` 依赖，Cargo.lock 由 cargo 自行补齐）。
  - `gate1/g3b/g3b.patch` 在 Windows 上 `components/servo/webview.rs` 两处（`SecretString` import、`set_trusted_input_value` 方法）因与 0001 的 `set_rendering_context` 相邻上下文顺序不同无法直接 apply（WSL 侧 `git am` 是 3-way 合并），用 `--exclude=components/servo/webview.rs` 应用其余 hunk 后手动补这两处。
  - 其余（0001–0003、c3、c4、c2、0004、0005、`gate3/zenith-content-worker.patch`）在 Windows 上均干净应用；完成后与 WSL fork 的 33 个改动文件 md5 逐一一致。
- 构建：`MOZJS_ARCHIVE=D:/capy-build/mozjs-archive/libmozjs-x86_64-pc-windows-msvc.tar.gz`（`gh release download mozjs-sys-v153.8.0-0 -R servo/mozjs -p libmozjs-x86_64-pc-windows-msvc.tar.gz`）——`mozjs_sys` 构建脚本内置 `curl` 在 DNS 受限环境下失败后会回退源码构建，而 Windows 分支的 `cargo_target_dir` 要求 target 目录名必须叫 `target`（`build.rs:725` panic），指定预编译包即可绕过；`CARGO_TARGET_DIR=D:/capy-build/servo-target`、`CARGO_PROFILE_DEV_DEBUG=0`、`cargo build -j 2 --offline --config "patch.crates-io.servo.path='D:/capy-build/g0-fork/servo/components/servo'"`（Cargo 1.100 布局把 rlib 放在 `debug/build/<crate>/<hash>/out/`）。


## 上游参考（2026-12-31 调研）

- `0004` 的思路与上游已合并 PR 一致：servo/servo#44016（`script: Reduce ShadowRoot::bind_to_tree complexity from O(2^N) to O(N)`，2026-04-08 merged，修 #43998）；另有 servo/servo#44052（`Skip clearing subtree layout boxes of detached element when attaching shadow to it`，2026-04-09 merged）。
- `0005` 对应的上游背景：servo/servo#43888（把 Stylo 线程栈调到 8 MiB）；本 fork 在 debug 构建下再提到 32 MiB 才能跑通 999 层 shadow 嵌套用例。
- `0004` + `0005` + `0006` + `0007` + `0008` + `0009` + `0010` + `0011` 已加入 CI 补丁链：`b14-macos-servo-bridge.yml`、`wpt-smoke.yml`、`fork/build-servoshell-linux.sh` 与 `human-shell/.github/workflows/release.yml` 都会在 v0.9.0 + 前序补丁上 `git apply` 这些补丁（`0008`/`0009`/`0010` 在 v0.9.0 干净重放已在 WSL worktree 上验证：`CHAIN_APPLY_OK`）（0004/0005 的 `git apply --check` 已验证干净，b14 的 clone+patches 步骤已在 GitHub Actions 通过；0006 在 WSL/Windows fork 上反向 `git apply --check -R` 通过，改动只有 `htmlselectelement.rs` 一行）。
- `0007` 的上游背景：Servo 在 `Runtime` 初始化时从 prefs 设置 SpiderMonkey GC 参数（`js_mem_gc_*`、`js_mem_max`），默认 `js_mem_gc_malloc_threshold_base_mb = 38`、堆增长因子 150%；实测调小 `js_mem_gc_malloc_threshold_base_mb`（38 → 8）不影响触发点（GC 仍在 ~37 MiB 才发生），故 0007 直接在管线退出路径按 `JSGC_BYTES > 8 MiB` 触发 `JS_GC(cx, GCReason::API)`（与 `internals.gc()` 走的 `TriggerGarbageCollection` 同一调用）。
- `0006` 对应的上游修复：`servo/servo` main 分支 `components/script/dom/html/form_controls/htmlselectelement.rs` 的 `handle_event` 已写成 `*event.upcast::<Event>().type_() == *"blur"`（本 fork 在 v0.9.0 上改为同一写法）；升级上游基线时可删除此补丁。
- 上游状态说明：这两个补丁是 **v0.9.0 之后的 fork 规避**；如上游 v0.9.x 后续版本包含 #44016/#44052，可在升级上游基线时删除对应补丁。
- `0008` 的上游背景：SpiderMonkey 的分配触发阈值按 `js_mem_gc_malloc_threshold_base_mb`（默认 38 MiB）+ 增长因子（150%）计算，本 fork 实测调小到 8 MiB 不影响触发点，故在消息循环里直接按 `JSGC_BYTES` 判定并调用 `JS_GC(cx, GCReason::API)`；没有在管线退出时一次性回收的页面也能被覆盖。
- `0009` 的上游背景：`additional-windowing-controls` 是 WICG tentative 规范（`explainers-by-googlers/additional-windowing-controls`），上游 Servo 未实现；本 fork 只实现「非 web app 作用域 → `InvalidStateError` 拒绝」这一可验证的最小语义。
- `0010` 的上游背景：WPT `beacon/beacon-basic.https.window.html` 的 `Payload size restriction should be accumulated`（string / arraybuffer）在 v0.9.0 上失败，根因是 keep-alive fetch record 的登记发生在 `spawn_task` 之后的 `fetch()` 里，与脚本侧同步的 `sendBeacon()` 调用存在竞态；记录登记提前到资源线程处理 `CoreResourceMsg::Fetch` 时（同一 IPC 顺序内）即可稳定通过。
- `0011` 的上游背景：Get Installed Related Apps 是 WICG 规范（`wicg.github.io/get-installed-related-apps`），上游 Servo 未实现；本 fork 实现「iframe 内以 `InvalidStateError` 拒绝、顶层解析为空序列」这一可验证语义（与 `0009` 的「无 web app 作用域」一致）。
