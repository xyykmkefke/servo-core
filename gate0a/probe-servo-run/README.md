# probe-servo-run —— A0 探针：Servo 0.9.0 能不能在这台机器上构建 + 跑起来

**答案：能。** 2026-12-27 实机：`servo = "=0.9.0"` 在 Windows / MSVC 下**编过了**，并且真的起了窗口、建了 `WebView`、把 `data:` URL 加载到 `Complete`。详见 [RESULT.md](RESULT.md)。

## 这个 crate 是什么

- `src/main.rs` = Servo 0.9.0 crate 自带的 `examples/winit_minimal.rs` 的**原样拷贝**（保留 MPL-2.0 文件头），只改两处：

  1. `embedder_traits::EventLoopWaker` → `servo::EventLoopWaker`（servo 在根 `pub use embedder_traits::*`，不另加依赖）；
  2. 加载的 URL 换成 `data:text/html,<title>gate0a</title><h1>Gate0a probe</h1>`（不依赖外网），并加了 4 个 `println!("[probe] …")` 观察点（load status / page title / crashed / webview id）。

- `Cargo.toml`：`servo = "=0.9.0"` + `winit 0.30` / `euclid 0.22` / `url 2` / `webrender_api 0.70` / `tracing 0.1` / `raw-window-handle 0.6` / `rustls 0.23 (aws_lc_rs)`。
- `Cargo.lock`：本次实测解析出来的锁（含 1039+ 依赖）。

## 跑法

```text
cmd /c build.bat            →  cargo build -j 2
target\debug\probe-servo.exe        →  开窗口、加载 data URL，打印 [probe] 行；窗口开着时 Ctrl+C 退出
```

## 三条实测注意（不写会踩）

1. **`-j 2`（或更少）**：本机 15.6 GB 总内存、当时只剩 3.3 GB 可用；默认并行度会让 rustc 成批 `0xc000009a`（`STATUS_INSUFFICIENT_RESOURCES`）退出。
2. **要用 `vcvars64.bat`**：本机 PATH 里 MSYS 的 `/usr/bin/link.exe` 会抢在 MSVC `link.exe` 前面 → 报 `link: extra operand …`。`build.bat` 先 `vcvars64.bat` 再 `cargo build`。
3. **`mozjs_sys` 的预编译包是默认路径，而且能下**：`libmozjs-x86_64-pc-windows-msvc.tar.gz`（90.8 MB）从 GitHub Release 自动下载（实测缓存在 `target/debug/build/mozjs_sys/*/out/` 下）→ **本机没有 libclang / bindgen 也能过**。没有这个包才会回落「从源码建 SpiderMonkey」。
4. （构建时还会踩）rsproxy 镜像 504：`mozjs_locale_glue` / `mozjs_collator_glue` 的 build script 会**嵌套跑 cargo** 下载 `icu_locale_data` 等 → 本次是把 3 个缺失的 `.crate` 直接从 static.crates.io 放进 rsproxy 缓存目录（`~/.cargo/registry/cache/rsproxy.cn-*/`）才过的。见 [`../A0-构建尝试记录.md`](../A0-构建尝试记录.md)。

## 这个 crate 没有做什么

- 没有 `take_window()` / `set_window()`（那是 **A1**）—— 窗口用的仍是 `WindowRenderingContext`；
- 没有 `HeadlessTileContext`（那是 **P1**，surfman 层已实测，见 `../probe-surfman/`）；也没有 P2–P8。