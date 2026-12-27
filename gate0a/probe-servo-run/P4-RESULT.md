# P4 结果 · 2026-12-27（通过；含实时语义树复测）

**P4 的问题**：没有窗口（从头就没建）时，经由本地 IPC 发来的 `semantic.get_tree` 还能不能答？答得对不对？延迟多少？空转时内存涨不涨？**返回的是不是当下现算的语义树，而不是启动期缓存串？**
**答案：能，且是现算的。** 探针：`gate0a/probe-servo-run/src/bin/p4_semantic_server.rs`。

> **2026-12-27 复测修正**：初版（复测前）的 `p4_semantic_server.rs` 把启动期 JSON 存进 `Arc<Mutex<String>>`，socket 线程每次只回显该缓存串，虽能证明无窗口进程与本地 IPC 存活 30 分钟，但**不能证明按需实时取语义树**。现已改为 `P4Delegate.updates: Arc<Mutex<Vec<TreeUpdate>>>`，每次请求现算 `snapshot_json`，并新增「无窗口下改 DOM → 树同步变化」的实时性自检；下方为复测实测输出（初版数据见文末「历史输出」）。

---

## 1. 实测输出（实时查询版）

```
[P4] load status = HeadParsed
[P4] load status = Complete
[P4] accessibility update: 2 nodes
[P4] accessibility update: 22 nodes
[P4] accessibility update: 0 nodes
[P4] 语义树 JSON：2003 字节
[P4] semantic.get_tree 服务在 127.0.0.1:51572
[P4] semantic.get_tree 本地往返 4.0133ms（2004 字节），与快照一致 = true
[P4] accessibility update: 3 nodes
[P4] evaluate_javascript -> ok=true
[P4] 实时语义树自检：DOM 改动后 2003 -> 2149 字节，socket 返回与实时快照一致 = true
[P4] RSS 起始 = Some(207728) KB；空转 60 秒…
[P4]   t=60s RSS=Some(207880) KB  semantic.get_tree ok=true (1/1)
[P4] RSS 起 = Some(207728) KB，止 = Some(207880) KB，涨 0.1 MB
[P4] soak 内 semantic.get_tree 答了 1/1 次
P4 PASS
```

| 判据 | 结果 |
| --- | --- |
| 本地 IPC 返回的树与当前快照 diff 为空 | 是：首次请求 `resp.trim() == json.trim()`，实时自检与 soak 均与当次现算 `snapshot_json(&delegate.updates)` 逐字节一致；2003 字节 JSON（22 个 node，12 个带 bounds） |
| 实时性（非缓存回显） | **通过**：无窗口下 `evaluate_javascript` 插入 `<p>` → 收到 3 node 的 `TreeUpdate` → JSON 2003 → 2149 字节 → socket 返回与现算快照一致（且 ≠ 旧串） |
| 本机延迟 < 100 ms | **4.0133 ms**（含一次 TCP 建连 + 读一行；初版 3.549 ms） |
| 关窗后 60 s 内 RSS 不涨 | **+0.1 MB**（207,728 → 207,880 KB，基本持平，属采样噪声；P4 判据为「60 s 内 RSS 不涨」，P8 才是 < 20 MB） |
| 无窗口 | 从头没建：`HeadlessTileContext`（P2 的），没有 winit、没有 winit 窗口 |

## 2. 与探针清单原文的两处「口径」要说清楚

1. **UDS → 本地 TCP（127.0.0.1）替身。** Windows 的 Rust 标准库没有 `std::os::unix::net`（Unix Domain Socket），本探针用 `TcpListener::bind("127.0.0.1:0")` 作替身，帧格式一样（一行 JSON 入、一行 JSON 出）。迁到 Linux/macOS 时换 UDS 即可，语义不变。**这一条要在 0a 的「通过」限定里写明**（不是「UDS 被测过」，而是「本地 IPC 的形状被测过」）。
2. **不是「把 WebView 的后端切成 HeadlessNoOp」**：我们的 WebView 生来就只有 `HeadlessTileContext` 一个后端，没有切过（上游 0.9 的 `WebView` 不能在创建后换 `RenderingContext`——文档自己也写了 TODO）。所以 P4 证的是「**无窗口**状态下 `semantic.get_tree` 照答」，**不是**「从可见态切到无窗口态还照答」——那一段要靠 A1（`take_window`/`set_window`）。

## 3. 语义树 JSON 的形状（2003 字节）

```json
{"method":"semantic.get_tree","nodes":[
  {"node_id":"…","role":"RootWebArea","bounds":{"x0":0.0,"y0":0.0,"x1":800.0,"y1":600.0}},
  {"node_id":"…","role":"Heading","bounds":{…}},
  {"node_id":"…","role":"Paragraph","bounds":{…}},
  {"node_id":"…","role":"Link","bounds":{…}},
  {"node_id":"…","role":"TextRun","bounds":null},
  …
]}
```

- 排序：按 `node_id` 字符串排序（确定性输出）。
- `bounds`：accesskit `Rect` 的 `x0/y0/x1/y1`（f64）；没有 bounds 的节点写 `null`（TextRun / GenericContainer 等）。
- 这是探针自己的临时 JSON 格式（**不是**最终 `semantic.get_tree` 的 schema；最终格式见 `servo-core` 立项书 3.4 的语义树约定，尚未定稿）。

## 4. 复现

```text
cd servo-core\gate0a\probe-servo-run
cmd /c build.bat              :: -j 2
target\debug\p4_semantic_server.exe
```

程序跑约 65 秒（其中 60 秒是 RSS 观察），最后自打 `P4 PASS/FAIL`，exit 0/1。`powershell (Get-Process -Id …).WorkingSet64` 用来采 RSS（起、止各一次；soak 中每 60 s 一次）。

## 5. 没做 / 后续

- P5 没有单独做：我们用 **A1** 的结果代替「重开画面恢复」的证据（同 WebView、同窗口 `take_window` → `set_window`，diff 0.1522% ≤ 0.5%；run1 无改动 0.0000%），而**不是**「无窗口 → 建窗切回」那种切法（需要 fork 里让 WebView 能换 `RenderingContext`，上游 0.9 还做不到）。
- P6（三个计数）没做：要 WebRender 的 glyph atlas / texture upload 计数 → 需 fork 埋点。
- P7 没做：同上，需 fork。
- P8 已随后完成（30 min soak，见同目录 `P8-RESULT.md`）。

## 6. 历史输出（初版缓存回显，仅作留档）

初版启动期一次快照 2003 字节、往返 3.549 ms（127.0.0.1:64031）、60 s RSS 212,848 → 212,952 KB（+0.1 MB），`P4 PASS`。该版 socket 响应是启动期缓存串，故「按需实时取语义树」这一条仅以 §1 复测版为准。