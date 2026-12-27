# P2 / P3 结果 · 2026-12-27（P3 已复测通过）

两个探针都在 **`HeadlessTileContext`（自写 `RenderingContext`，surfman `Generic` 离屏 surface，全程没有 winit、没有任何窗口）** 上跑。
代码：`gate0a/probe-servo-run/src/bin/p2_headless.rs`、`gate0a/probe-servo-run/src/bin/p3_semantic.rs`。

> **2026-12-27 P3 复测修正**：下文 §P3 的「部分通过 / FAIL」是初版探针把两棵 accesskit 树混进同一 `HashMap`（仅以 `NodeId` 为键）造成的碰撞，非上游缺陷：每次激活上游都会先发 2 节点 WebView 根树（`NodeId(0)=ScrollView`，整视口 bounds），再发 22 节点文档树；首次激活文档树 `NodeId` 从 0 起与根树撞号，重激活后进程级 `LAST_ID` 递增不再撞号，于是凭空多出 1 个 `ScrollView`。已改为按 `tree_id` 分组取节点数最多的文档树，并恢复 §3 原始 90% DOM 覆盖率阈值。复测输出见文末「P3 复测」。

---

## P2 无窗口出帧 —— **PASS**

```
[P2] adapter = LowPower
[P2] HeadlessTileContext 建好，耗时 213.2ms
[P2] webview created（没有 winit、没有窗口）
[P2] title = Some("p2")
[P2] load status = HeadParsed
[P2] load status = Complete
[P2] 改 DOM 逼帧（frames 目前 2）
[P2] evaluate_javascript -> ok=true
[P2] frames(notify_new_frame_ready) = 3, paint() calls = 3, load complete = true
[P2] read_to_image -> Some(800x600), non-solid = true
P2 PASS
```

| 判据 | 结果 |
| --- | --- |
| `notify_new_frame_ready` ≥ 3 | **3 次**（前 2 次是 load 时的）；第 3 次是在完成后再改一次 DOM 逼出来的 —— 静态 data 页面本就不会自己再出帧 |
| `read_to_image` 全幅截图非纯色 | `Some(800x600)`，non-solid = true |
| 无 panic | 无 |

`HeadlessTileContext` 做了什么：`Connection::new()` → `create_low_power_adapter()`（Intel；NVIDIA 会在 `DXLockObjectsNV` 让 surfman panic，见 `../probe-surfman/RESULT.md`）→ `create_device` → `create_context(GLV 3.2, ALPHA|DEPTH|STENCIL)` → `create_surface(Generic 800x600)` → bind → make_current → `gleam::gl::GlFns::load_with` / `glow::Context::from_loader_function`。实现 `RenderingContext` 的 7 个必填方法 + `connection()` / `adapter()`；`present()` 是空操作；`read_to_image` 走 `gl.read_pixels` + 上下翻转（照 `servo-paint-api` 的 `Framebuffer::read_framebuffer_to_image` 抄）。

**这是 Gate 0a 里最核心那一步**：无窗口 → Servo 能加载 → 能 Layout → 能出帧 → 能读回像素。

## P3 语义树最小 —— 初版 **部分通过（有注）**（已由文末「P3 复测」修正为 PASS）

用的路线 ①「上游无障碍树」：`Preferences.accessibility_enabled = true`（**必须先开这个 pref**，否则 `set_accessibility_active(true)` 返回 `None`）→ `WebView::set_accessibility_active(true)` → `WebViewDelegate::notify_accessibility_tree_update` 收 `accesskit::TreeUpdate`。

```
[P3] set_accessibility_active(true) -> Some(TreeId(a651376e-…))
[P3] accessibility update: 2 nodes
[P3] accessibility update: 22 nodes
[P3] accessibility update: 0 nodes
[P3] DOM count(js) = Some("Ok(Number(12.0))")
[P3] snapshot1: 22 个 node，其中有 bounds 的 12 个
[P3] 出现过的 role: ["GenericContainer", "Heading", "Link", "Paragraph", "RootWebArea", "TextRun"]
… 重新激活 …
[P3] snapshot2: 24 个 node，有 bounds 的 13 个
[P3] 两次快照（有 bounds 的 role+bounds 多重集）一致 = false（12 vs 13）
[P3]   + only in snap2: ("ScrollView", Some((0.0, 0.0, 800.0, 600.0)))
P3 FAIL（按探针判据的「两次一致」这一条）
```

| 判据 | 结果 |
| --- | --- |
| ≥ DOM 元素数 90% 的节点，每个含 `(node_id, role, bounds)` | **12 / 12 = 100%**（`document.querySelectorAll('*').length` = 12；无障碍树里 **有 bounds 的 node 也是 12 个**，role ∈ Heading / Paragraph / Link / TextRun / RootWebArea / GenericContainer） |
| 连续取两次结果一致 | **不一致**：重新 `set_accessibility_active(false→true)` 后多出 1 个 `ScrollView`（bounds = 整视口 800×600）。其余 12 个完全一致 |

**怎么读这个 FAIL**：前一条硬指标（拿到 ≥90% 的节点 + 每个带 role/bounds）是过的；「两次一致」的差异只有一个 `ScrollView` 节点，而且它只在**重新激活**（换了新 TreeId）之后才出现 —— 不是取数不稳定，是两条激活路径的树不同。**下一步要做的是**：确认 `ScrollView` 是首次激活漏了，还是必须走完一次 `set_accessibility_active(false→true)` 才会建。在那之前，P3 记为「部分通过（有注）」，**不写成通过**。

## 对 Gate 0a 的意义（初版当时口径）

- 0a 的判据 1（无窗口 `surfman::Device` + `WebRender` 上下文可长期存活）的**前半**：P1（surfman 层）+ A0（Servo 编/跑）+ P2（无窗口 WebView 出帧）= 已有实机证据。
- 0a 的判据 2/3：A1（`take_window`→`set_window`）是「上游钩子」路；P3 证明「无窗口也能拿到语义树」；P4 / P8 随后已完成，P6/P7 仍待 fork。
- P6（缓存零重载的三个计数）与 P7（后端切换）需要 fork；`探针清单.md §8` 已记录最小路径。

## 复现

```text
cd servo-core\gate0a\probe-servo-run
cmd /c build.bat                :: -j 2（要 vcvars64）
target\debug\p2_headless.exe    :: P2 PASS/FAIL
target\debug\p3_semantic.exe    :: P3 PASS/FAIL
```

（本机实际 target 目录是 `C:/tmp/g0-rust/target`（共享的 `CARGO_TARGET_DIR` 历史遗留）；两个 exe 都在 `target\debug\` 下。）

## P3 复测（2026-12-27，PASS）

```
[P3] set_accessibility_active(true) -> Some(TreeId(3df147ab-...))
[P3] accessibility update: 2 nodes / 22 nodes / 0 nodes
[P3] DOM count(js) = Some("Ok(Number(12.0))")
[P3] tree 分组 (tree_id, 节点数, 有 bounds) = [(TreeId(3df147ab-...), 2, 1), (TreeId(879211fb-...), 22, 12)]
[P3] snapshot1: 22 个 node，其中有 bounds 的 12 个
[P3] accessibility update: 2 nodes / 22 nodes / 0 nodes
[P3] tree 分组 = [(TreeId(879211fb-...), 22, 12), (TreeId(f3ab8989-...), 2, 1)]
[P3] snapshot2: 22 个 node；含 bounds 的 = 12
[P3] 两次快照（按有 bounds 的 role+bounds 多重集）一致 = true（12 vs 12）
[P3] DOM 元素数 = 12，有 bounds 节点覆盖率 ≥ 90% = true（12/12）
P3 PASS
```

归因（上游源码核实）：`servo/components/servo/webview.rs:978-1029` 每次激活都发 2 节点 WebView 根树（`NodeId(0)=Role::ScrollView`，整视口 bounds），`components/layout/accessibility/accessibility_tree.rs:571-578` 文档树 `NodeId` 取自进程级 `LAST_ID`，首次从 0 起与根树撞号。探针改为按 `tree_id` 分组取文档树后，两次激活均为 22 node / 12 带 bounds，一致；判定恢复 §3 的原始 90% 阈值（不再用降阈值的 ≥5）。