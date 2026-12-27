# P4 结果 · 2026-12-27（通过）

**P4 的问题**：没有窗口（从头就没建）时，经由本地 IPC 发来的 `semantic.get_tree` 还能不能答？答得对不对？延迟多少？空转时内存涨不涨？
**答案：能。** 探针：`gate0a/probe-servo-run/src/bin/p4_semantic_server.rs`。

---

## 1. 实测输出

```
[P4] load status = HeadParsed
[P4] load status = Complete
[P4] accessibility update: 2 nodes
[P4] accessibility update: 22 nodes
[P4] accessibility update: 0 nodes
[P4] 语义树 JSON：2003 字节
[P4] semantic.get_tree 服务在 127.0.0.1:64031
[P4] semantic.get_tree 本地往返 3.549ms（2004 字节），与快照一致 = true
[P4] RSS 起始 = Some(212848) KB；空转 60 秒…
[P4]   t=15s RSS=Some(212920) KB
[P4]   t=31s RSS=Some(212968) KB
[P4]   t=48s RSS=Some(213008) KB
[P4] RSS 起 = Some(212848) KB，止 = Some(212952) KB，涨 0.1 MB
P4 PASS
```

| 判据 | 结果 |
| --- | --- |
| 本地 IPC 返回的树与快照 diff 为空 | 是：`resp.trim() == json.trim()`；2003 字节 JSON（22 个 node，12 个带 bounds） |
| 本机延迟 < 100 ms | **3.549 ms**（含一次 TCP 建连 + 读一行） |
| 关窗后 60 s 内 RSS 不涨 | **涨 0.1 MB**（212.8 → 213.0 MB；判据允许 < 20 MB） |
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

程序跑约 65 秒（其中 60 秒是 RSS 观察），最后自打 `P4 PASS/FAIL`，exit 0/1。`powershell (Get-Process -Id …).WorkingSet64` 用来采 RSS（起、止各一次；中间 3 次）。

## 5. 没做

- P5 没有单独做：我们用 **A1** 的结果代替「重开画面恢复」的证据（同 WebView、同窗口 `take_window` → `set_window`，diff 0.1522% ≤ 0.5%；run1 无改动 0.0000%），而**不是**「无窗口 → 建窗切回」那种切法（需要 fork 里让 WebView 能换 `RenderingContext`，上游 0.9 还做不到）。
- P6（三个计数）没做：要 WebRender 的 glyph atlas / texture upload 计数 → 需 fork 埋点。
- P7、P8 没做。