# C2 macOS Seatbelt 沙箱 Content 子进程 —— 实测记录（2026-12-27/28，GitHub Actions macOS 26 / arm64）

> 探针：`.github/workflows/c2-macos-servo.yml`（run `52153839741`，success）· 补丁：`c2/c2.patch`（WSL fork `2dc06be78`）
> 平台：GitHub Actions `macos-latest` —— macOS 26（Darwin 25.6），**Apple M1 (Virtual) / arm64**
> 结论：**通过（macOS arm64）** —— Seatbelt `sandbox_init` 加载成功；沙箱外路径读取被拒（`sandbox_check=1`）；页面加载 + 语义树 dump 正常（9 NODE）；主进程 0 panic。

---

## 1. 为什么需要自己写（上游没这条路）

Servo 0.9.0 上游的 `create_sandbox()` cfg **把 `aarch64` 排除了**（命中 `panic!("Sandboxing is not supported on … ARM …")`），
它原来的 macOS 沙箱（gaol）也只覆盖 x86_64。所以 Apple Silicon 上 `-S` 直接 panic。

**补丁 `c2.patch`（WSL fork `2dc06be78`，3 文件 +97/−4）**：

| 文件 | 改动 |
| --- | --- |
| `components/servo/gate0c_macos.rs`（新） | `sandbox_init(profile)`（libSystem，deprecated 但可用）+ 一份 `(deny default)` 白名单 profile；`GATE0C_MACOS_PROBE` 打开时在沙箱内试读 `/etc/passwd`（应被拒）与 `/usr/lib/dyld`（应允许）并打 stderr `[gate0c-macos] …` |
| `components/servo/servo.rs` | `create_sandbox()` 加 `#[cfg(all(feature="multiprocess", target_os="macos"))]` 分支 → `gate0c_macos::create_sandbox()`；原 Linux 分支加 `not(target_os="macos")`；原 `panic!` 分支把 macOS 排除（`all(not(target_os="macos"), any(aarch64…))`） |
| `components/servo/lib.rs` | `#[cfg(all(feature = "multiprocess", target_os = "macos"))] mod gate0c_macos;` |

**profile（482 字节，`(deny default)` 基线）**：`file-read*` 白名单 `/`、`/System`、`/usr`、`/bin`、`/sbin`、`/Library`、`/private/var`、`/private/tmp`、`/dev`、可执行文件所在目录（`current_exe().parent()`）；
`file-write*` `/private/var/folders`、`/private/tmp`、`/dev/null`；`sysctl-read`；`mach-lookup`（全）；`signal (target self)`。
> 诚实备注：白名单**偏宽**（`mach-lookup` 全放、`/private/var` 整段）——不是「最小」白名单，只是「够 Servo 跑起来、且 `/etc` `/private/etc` 不在内」。

## 2. CI 怎么跑（`.github/workflows/c2-macos-servo.yml`，run 52153839741）

```
checkout servo-core ─ clone servo/servo v0.9.0
  → awk '…git diff…' c1b.patch → git apply --exclude=Cargo.lock
  → commit → git am gate0c/c2/c2.patch        （C1b + C2，不带 gate0a/c3/c4 补丁）
  → cargo build -p servoshell --no-default-features --features "bundled,harfrust,js_jit,multiprocess" -j 4   （~10 min）
  → GATE0C_SEMANTIC_DUMP=out/sem.txt GATE0C_MACOS_PROBE=1 \
      servoshell -z -M -S --pref accessibility_enabled=true "data:text/html,<title>c2</title><h1>Gate0c C2 on macOS</h1>"
  → pgrep -P <main> → 拿 content pid → 跑 sbcheck（C 小工具：sandbox_check(pid,"file-read-data",SANDBOX_FILTER_PATH,<path>)）
```

`sbcheck.c` 要**手写** `extern int sandbox_check(pid_t, const char*, int, ...);` —— 公共 `sandbox.h` 不导出它（第一次 CI 就是卡在 `call to undeclared function 'sandbox_check'`）。

## 3. 实测输出（`ci-run-excerpt.txt`，run 52153839741）

```text
---- children of 17632:
17635
---- main alive: yes
---- out/run.log:
[gate0c-macos] sandbox_init ok (profile 482 bytes)
[gate0c-macos] PROBE read /etc/passwd -> Err(Operation not permitted (os error 1))
[gate0c-macos] PROBE read /usr/lib/dyld -> Ok (allowed)
---- sbcheck C helper (sandbox_check on the content pid):
sandbox_check(pid=17635, file-read-data, /etc/passwd) = 1 (DENY)
sandbox_check(pid=17635, file-read-data, /etc/hosts)  = 1 (DENY)
sandbox_check(pid=17635, file-read-data, /usr/lib/dyld) = 0 (allow)
---- run.log grep panic: 0
---- sem.txt head:
TREE_UPDATE … nodes=2
NODE id=#0 role=ScrollView bounds=(0.00,0.00,1024.00,740.00)
NODE id=#1 role=GenericContainer bounds=none
TREE_UPDATE … nodes=7
NODE id=#5 role=Heading bounds=(8.00,21.43,1016.00,59.45)
NODE id=#2 role=RootWebArea bounds=(8.00,21.43,1016.00,745.43)
…（共 9 行 NODE）
---- sem NODE lines: 9
```

| 判据（0c 清单 C2） | 结果 |
| --- | --- |
| ① Seatbelt profile 加载成功，`sandbox_check` 对越权路径返回拒绝 | ✔ `sandbox_init ok`；content pid 17635 的 `sandbox_check(file-read-data, /etc/passwd)=1`、`/etc/hosts=1`（DENY）；沙箱内直读 `/etc/passwd` → `Operation not permitted` |
| ② 页面加载与语义树查询正常 | ✔ a11y dump：3 次 `TREE_UPDATE`、9 个 `NODE`（`RootWebArea`、`Heading bounds=(8.00,21.43,1016.00,59.45)`、`TextRun`…） |
| ③ 主进程 0 panic | ✔ `main alive: yes`；`run.log` panic 计数 0 |

## 4. 口径与限制（照实）

1. **平台是 CI 的 macOS 26 arm64 虚拟机（M1 Virtual）**，不是实体 Mac。`macos-latest` 排队约 10 分钟/次、构建 ~10 分钟/次（本轮共 3 次 CI run：2 次失败 → 1 次成功；另有一次 seatbelt 小探针因排队被取消）。
2. **只跑了 `-z -M -S` + `data:` 静态页**（同 C1b）：单 WebView、无网络导航；语义树走 `GATE0C_SEMANTIC_DUMP`（a11y `TreeUpdate` dump，不是 0a 的 UDS `semantic.get_tree`）。
3. **白名单偏宽**（见 §1 注）：「最小白名单」只做到「`/etc`、`/private/etc`、用户目录等不在名单内」；要收紧需再迭代（每次 CI 约 20–30 分钟）。
4. **`sandbox_init` / `sandbox_check` 都是 deprecated API**（`sandbox.h` 标 10.8 deprecated），现代 macOS 上仍可用；`sandbox_check` 不在公共头里，靠手写 extern。
5. **没有用 gaol**（上游 macOS x86_64 的 gaol 路径仍留着；aarch64 走本补丁）。C2 的 CI 只打了 C1b + C2 两个补丁（没带 gate0a/c3/c4）。
6. 「主进程 0 panic」来自 `run.log` 的 panic 计数与 `main alive`；主进程最后是被 `kill -15` 收掉的（预期）。
7. CI 运行花费：3 次 macOS run（含 2 次失败 + 1 次成功 + 1 次取消）。macOS 分钟按 10× 计费，属实验成本。

## 5. 文件

| 文件 | 是什么 |
| --- | --- |
| `c2.patch` | fork 提交 `2dc06be78` 的 `git format-patch`（`gate0c_macos.rs` 新 + `servo.rs` / `lib.rs` cfg） |
| `ci-run-excerpt.txt` | 成功 run `52153839741` 的关键输出（沙箱证据 + 语义树 + panic 计数） |
| `../../.github/workflows/c2-macos-servo.yml` | 上面这套 CI 的定义（clone→补丁→build→-S 探针→sbcheck→dump） |