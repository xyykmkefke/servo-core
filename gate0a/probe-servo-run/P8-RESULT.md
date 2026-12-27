# P8 soak 结果 · 2026-12-27（通过）

**P8 的问题**：无窗口常驻 30 分钟，RSS 涨不涨？`semantic.get_tree` 是不是每次都答？会不会崩？
**做法**：复用 P4 的二进制（`p4_semantic_server.exe 1800`，argv[1]=soak 秒数，默认 60）。无窗口 `HeadlessTileContext` 上加载 `data:` 页面 → 打开无障碍树 → 本地 socket 上挂着 `semantic.get_tree` → 空转 1800 秒，**每 60 s 调一次** `semantic.get_tree` 并采一次 RSS。

---

## 1. 实测输出（节选）

```
[P4] RSS 起始 = Some(201956) KB；空转 1800 秒…
[P4]   t=60s RSS=Some(202020) KB  semantic.get_tree ok=true (1/1)
[P4]   t=549s RSS=Some(202228) KB  semantic.get_tree ok=true (9/9)
[P4]   t=610s RSS=Some(202272) KB  semantic.get_tree ok=true (10/10)
[P4]   t=671s RSS=Some(109720) KB  semantic.get_tree ok=true (11/11)     ← 掉了 ~90 MB
[P4]   t=916s RSS=Some(109628) KB  semantic.get_tree ok=true (15/15)
…
[P4]   t=1769s RSS=Some(109652) KB  semantic.get_tree ok=true (29/29)
[P4] RSS 起 = Some(201956) KB，止 = Some(109652) KB，涨 -90.1 MB
[P4] soak 内 semantic.get_tree 答了 29/29 次
P4 PASS
```

| 判据 | 结果 |
| --- | --- |
| RSS 增长 < 20 MB 且无持续线性上涨 | **-90.1 MB**（201,956 → 109,652 KB）。先缓涨 0.3 MB（0–10 分钟），t≈671 s 一次掉到 109.7 MB，之后基本平（±几十 KB）。**没有持续线性上涨** |
| `semantic.get_tree` 每次都答 | **29 / 29**，每一次都与会话内快照逐字节一致 |
| 无 panic | 无；程序自己打了 `P4 PASS` 后 exit 0 |

## 2. 那个 -90 MB 的台阶是什么

t≈671 s 时 WorkingSet 从 202,272 KB 一步掉到 109,720 KB（≈ -90.5 MB）。**不是进程崩掉重来**（同一 PID、之后 29 次请求全对、计数连续），而是 **Windows 把闲置进程的工作集做了 trim（换出到 pagefile）** —— `WorkingSet64` 只数物理驻留部分，所以看起来 「RSS 掉了」。
读数上，「增长」为负，满足「< 20 MB 且无持续线性上涨」，但**要如实标注**：这是 OS 的 working-set trimming，不代表我们主动释放过内存。若要更硬的指标，下次应同时读 **PrivateUsage / Commit**（不受 trim 影响的那种计数）。

## 3. 复现

```text
cd servo-core\gate0a\probe-servo-run
cmd /c build.bat
target\debug\p4_semantic_server.exe 1800     :: 约 30 分钟（+ 启动十几秒）
```

（本次是在 `%TEMP%\probe-servo` 用仓库里同一份 `src/bin/p4_semantic_server.rs` 编译的，target 复用 `C:/tmp/g0-rust/target`。）