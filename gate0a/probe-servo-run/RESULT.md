# A0 结果 · 2026-12-27（通过）

**A0 的问题**：Servo 0.9.0 能不能在这台 Windows 机器上构建、跑起来？
**答案：能。** 依赖 1039 包解析并拉齐 → 编过 → 真的起了窗口、建了 `WebView`、把 `data:` URL 加载到 `Complete`。

---

## 1. 运行与输出（实测）

环境：Windows x64，rustc/cargo 1.100.1（`x86_64-pc-windows-msvc`），VS 2022 BuildTools 14.44，Windows SDK 10.0.26100，cmake 4.3，Python 3.13；显卡 Intel UHD + NVIDIA RTX 4060 Laptop。

```
> target\debug\probe-servo.exe
surfman: Could not find the NVIDIA and/or AMD GPU selection symbols. …
[probe] webview created, id=WebViewId(PainterId(1), (0,1))
[probe] page title = Some("")
[probe] page title = Some("gate0a")
[probe] load status = HeadParsed; url = Some(Url { scheme: "data", … })
[probe] load status = Complete;   url = Some(Url { scheme: "data", … })
```

（运行 50 秒后被 `timeout` 杀掉 —— 事件循环本来不会自己退；`rc=124`。）

也就是说：**Servo 0.9.0 在这台机器上起了一个带 `winit` 窗口的 `WebView`，加载 `data:text/html,<title>gate0a</title><h1>Gate0a probe</h1>` 到 `Complete`，页面标题 `gate0a`。**
（用的是 `WindowRenderingContext`（默认窗口路径），不是无窗口；`surfman` 的第一行提示只是没调 `declare_surfman!()` 宏，这里没影响。）

## 2. 过程中的坑（都记下来了，复跑要照这个做）

| # | 坑 | 解法 |
| --- | --- | --- |
| 1 | 默认并行度 `cargo build` → 大量 rustc 以 `0xc000009a`（`STATUS_INSUFFICIENT_RESOURCES`）退出 | 本机 15.6 GB 总内存、当时只剩 3.3 GB 可用 → **`-j 2`**（`-j 1` 更稳） |
| 2 | PATH 里的 MSYS `/usr/bin/link.exe` 抢在 MSVC `link.exe` 前面 → `link: extra operand …` | 先 `vcvars64.bat` 再 `cargo build`（`build.bat`） |
| 3 | `mozjs_locale_glue` / `mozjs_collator_glue` 的 build script **嵌套跑 cargo** 下载 `icu_locale_data` 等，rsproxy 504 | 从 `static.crates.io` 把缺的 3 个 `.crate` 放进 `~/.cargo/registry/cache/rsproxy.cn-*/`（3 个：`icu_locale_data-2.4.0`、`icu_locale_fallback-2.4.0`、`icu_locale_fallback_data-2.4.0`）；也可临时把 `~/.cargo/config.toml` 移开走 crates.io 官方 sparse |
| 4 | `/tmp`（=`%TEMP%`）里别人项目的 `.cargo/config.toml` 设了 `target-dir = "/tmp/g0-rust/target"` | 别把 probe 放 `%TEMP%` 下；或显式设 `CARGO_TARGET_DIR`（本次 build 落在 `C:/tmp/g0-rust/target`，7 GB） |
| 5 | 没有 libclang / 无 LLVM / 无 nasm | **不需要**：`mozjs_sys` 默认走预编译包（`libmozjs-x86_64-pc-windows-msvc.tar.gz`，90.8 MB，GitHub Release 自动下载，实测缓存于 `target/debug/build/mozjs_sys/*/out/`）→ 不调 bindgen；`aws-lc` 也编过了 |

## 3. 结论与下一步

- **A0 = 通过**（在 Windows 上构建 + 运行 Servo 0.9.0 已被实测证实）。
- 接下来：**A1**（`WindowRenderingContext::take_window()` → 等几秒 → `set_window()`，看 WebView 是否还活、画面是否回来）、**P1**（surfman 层已通过：见 `../probe-surfman/RESULT.md`）、然后 **P2**（用 P1 的 headless context 建 WebView 出帧）。
- `v0.9.0` tag SHA 已核实 = `d3c09dcb1e33f1106af961a2bb2e9db953b1edf8`（2026-12-27 浅克隆 `servo/servo` tag v0.9.0）。
- 仍待确认：`servo` 的 `multiprocess` feature 在本机是否真的能起 `servo-content-worker` 子进程（这是 Gate 1 的事，A0 未碰）。

## 4. 复跑

```text
cd servo-core\gate0a\probe-servo-run
cmd /c build.bat                      :: vcvars64 + cargo build -j 2
target\debug\probe-servo.exe          :: 打印 [probe] 行
```