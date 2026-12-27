# P8 soak 结果 · 2026-12-27（通过；已用实时语义树版复测）

**P8 的问题**：无窗口常驻 30 分钟，RSS 涨不涨？`semantic.get_tree` 是不是每次都答？会不会崩？
**做法**：复用 P4 的二进制（`p4_semantic_server.exe 1800`，argv[1]=soak 秒数，默认 60）。无窗口 `HeadlessTileContext` 上加载 `data:` 页面 → 打开无障碍树 → 本地 socket 上挂着 `semantic.get_tree` → 空转 1800 秒，**每 60 s 调一次** `semantic.get_tree` 并采一次 RSS。

> **复测修正**：初版 P4/P8 的 socket 线程回显启动期缓存 JSON。已改为每次请求现算 `snapshot_json(&delegate.updates)`，并加入「无窗口改 DOM → 返回树同步变化」实时性自检（详见 `P4-RESULT.md`）。下方为实时查询版 30 min 复测输出；初版数据见文末「历史输出」。

---

## 1. 实测输出（节选，实时查询版）

```
[P4] 语义树 JSON：2003 字节
[P4] semantic.get_tree 本地往返 2.4437ms（2004 字节），与快照一致 = true
[P4] accessibility update: 3 nodes
[P4] 实时语义树自检：DOM 改动后 2003 -> 2149 字节，socket 返回与实时快照一致 = true
[P4] RSS 起始 = Some(204812) KB；空转 1800 秒…
[P4]   t=60s RSS=Some(204980) KB  semantic.get_tree ok=true (1/1)
[P4]   t=486s RSS=Some(192772) KB  semantic.get_tree ok=true (8/8)
[P4]   t=977s RSS=Some(192792) KB  semantic.get_tree ok=true (16/16)
[P4]   t=1039s RSS=Some(111432) KB  semantic.get_tree ok=true (17/17)    ← 一次 working-set trim
[P4]   t=1470s RSS=Some(111452) KB  semantic.get_tree ok=true (24/24)
[P4]   t=1777s RSS=Some(111412) KB  semantic.get_tree ok=true (29/29)
[P4] RSS 起 = Some(204812) KB，止 = Some(111416) KB，涨 -91.2 MB
[P4] soak 内 semantic.get_tree 答了 29/29 次
P4 PASS
```

| 判据 | 结果 |
| --- | --- |
| RSS 增长 < 20 MB 且无持续线性上涨 | **-91.2 MB**（204,812 → 111,416 KB）。先缓涨约 0.4 MB（0–7 分钟，峰值 205,260 KB @t=304 s），t≈425–486 s 与 t≈977–1039 s 出现两次 Windows working-set trim，之后基本平（±几十 KB）。**没有持续线性上涨** |
| `semantic.get_tree` 每次都答 | **29 / 29**，每次均与当次现算的语义树快照逐字节一致（非缓存回显） |
| 无 panic | 无；程序自己打了 `P4 PASS` 后 exit 0 |

## 2. 那两次 RSS 台阶是什么

t≈425→486 s：WorkingSet 从 205,220 KB 掉到 192,772 KB（≈ -12.2 MB）；t≈977→1039 s：从 192,792 KB 掉到 111,432 KB（≈ -79.5 MB）；累计较起点 -91.2 MB。**不是进程崩掉重来**（同一 PID、之后 29 次请求全对、计数连续），而是 **Windows 把闲置进程的工作集做了 trim（换出到 pagefile）** —— `WorkingSet64` 只数物理驻留部分，所以看起来 「RSS 掉了」。
读数上，「增长」为负，满足「< 20 MB 且无持续线性上涨」，但**要如实标注**：这是 OS 的 working-set trimming，不代表我们主动释放过内存。若要更硬的指标，下次应同时读 **PrivateUsage / Commit**（不受 trim 影响的那种计数）。

## 3. 复现

```text
cd servo-core\gate0a\probe-servo-run
cmd /c build.bat
target\debug\p4_semantic_server.exe 1800     :: 约 30 分钟（+ 启动十几秒）
```

（本次直接用仓库里的 `src/bin/p4_semantic_server.rs` 编译，target 复用 `C:/tmp/g0-rust/target`。）

## 4. 历史输出（初版缓存回显，仅作留档）

初版 RSS 201,956 → 109,652 KB（-90.1 MB），t≈671 s 发生 working-set trim，`semantic.get_tree` 29/29，但响应为启动期缓存串；「实时语义树」结论以 §1 复测版为准。