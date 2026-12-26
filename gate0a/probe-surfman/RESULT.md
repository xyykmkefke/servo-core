# P1 探针结果 · 2026-12-27

**探针**：`servo-core/gate0a/probe-surfman`（surfman 层；不含 Servo、不含 WebRender、不含 SHM）
**问题**：不创建任何 winit / 可见 OS 窗口，能否建立 `surfman::Device` + `Context` + 离屏 `Surface` 并读写像素？解绑销毁 Surface（= 关窗）后 Context 是否仍活，再建 Surface（= 重开）还能渲染？

**结论：P1 通过（有条件）** —— 在 Windows/WGL 后端、**Intel 集成显卡（`LowPower` 适配器）** 上 P1a–P1g 全过；在 **NVIDIA 独显（`HighPerformance` 适配器）** 上 surfman 在 `DXLockObjectsNV` 处 panic。且「无窗口」在 WGL 后端要打折扣：见 §3。

---

## 1. 运行环境

| 项 | 值 |
| --- | --- |
| 机器 | ASUS 笔记本（Windows，x64） |
| 显卡 | Intel UHD Graphics（驱动 32.0.101.6790）+ NVIDIA GeForce RTX 4060 Laptop（32.0.15.9174）+ MuMu Virtual Display Adapter |
| 工具链 | rustc / cargo 1.100.1，`x86_64-pc-windows-msvc`，VS 2022 BuildTools 14.44 + Windows SDK 10.0.26100（`vcvars64.bat` 环境） |
| surfman | 0.14.0（与 Servo 0.9.0 的 `servo-paint-api 0.9.0` 同一版本；Windows 默认后端 = `wgl`，未开 `sm-angle`） |
| gl | 0.14（与 surfman 的 `examples/offscreen.rs` 同法：`get_proc_address` 装 GL 函数） |
| 运行次数 | 每个适配器 1 次，结果可复现 |

**构建备注**：本机 `~/.cargo/config.toml` 的 rsproxy 镜像当时返回 504（重试后可下）；全局 PATH 里 MSYS 的 `/usr/bin/link.exe` 会抢在 MSVC `link.exe` 前面，且需要 `vcvars64.bat` 的 `LIB` 环境 → 本目录的 `_build.bat` 就是这两件事的封装（`vcvars64.bat` + 把 `%USERPROFILE%\.cargo\bin` 加进 PATH 后 `cargo build`）。

## 2. 结果（逐项）

| 项 | 结果（`low` → Intel） | 说明 |
| --- | --- | --- |
| P1a 无窗口建 `Device` + `Context`(GL 3.2) + `SurfaceType::Generic{1024x1024}` + bind + make_current | PASS | device+context 257–377 ms；surface 建立 4–12 ms |
| P1b GL 入口（`device.get_proc_address`）| PASS | `GL_VERSION = 3.2.0 - Build 32.0.101.6790`，`GL_RENDERER = Intel(R) RaptorLake-S Mobile Graphics Controller` |
| P1c 清屏 + `ReadPixels` 读回 | PASS | 写 `(0.25,0.5,0.75,1.0)` → 读回 `[64,128,191,255]`，与预期一致；`framebuffer_object = 1`（Generic 表面自带 FBO） |
| P1d `resize_bound_surface(512x512)` 后仍可渲染 | PASS | 读回 `[255,0,0,255]`，0.6–0.9 ms |
| P1e `unbind` + `destroy_surface`（= 关窗）后 `context_surface_info == None`，Context 仍可用 | PASS | |
| P1f 再建 Surface（= 重开）绑回同一 Context，渲染正常 | PASS | 读回 `[0,255,0,255]`；重开 5.5–6.2 ms |
| P1g 收尾：unbind → destroy_surface → destroy_context，无 panic | PASS | 先不解绑就 drop 会 panic（`Should have destroyed the surface first`）——收尾顺序必须这个样子 |

**适配器矩阵（同一台机器，同一个二进制，只换适配器选择）**

| `probe-surfman <arg>` | surfman 适配器 | 结果 |
| --- | --- | --- |
| `low` / `software`（同为 `LowPower`） | Intel UHD | **PASS**（上表 7 项全过） |
| `high` | NVIDIA RTX 4060 | **FAIL**：`bind_surface_to_context` → `lock_surface` → `DXLockObjectsNV` 返回 FALSE → surfman 自己 `assert_ne!(ok, FALSE)` panic（`wgl/device.rs:1187`，经 `wgl/device.rs:677`）；异常被探针 `catch_unwind` 接住记为 FAIL |
| `default`（`create_adapter()` = `create_hardware_adapter()`） | 因 `declare_surfman!()` 与 `Adapter::HighPerformance` 一起把 NVIDIA/AMD 选择符号置 1 → 也是 NVIDIA | **FAIL**，同上 |

> 第一次跑（未加 `declare_surfman!()` 宏时）`default` 反而 PASS —— 因为选择符号没被设置，驱动默认落到 Intel。一加上宏，`default` 就变 HighPerformance → NVIDIA → panic。**所以 Windows 上「靠默认适配器」是靠不住的，必须显式选。**

## 3. 「无窗口」的真实含义（重要，别自欺）

- 探针不建 winit 窗口、不建任何可见窗口 —— 这一点成立。
- **但 surfman 的 WGL 后端不是零 HWND**：`Device::new` / `create_context` 里会调内部的 `HiddenWindow::new()` —— 它会**起一个专用线程**，该线程 `RegisterClassA("SurfmanHiddenWindow")` + `CreateWindowExA(WS_OVERLAPPEDWINDOW, …)`（没给 `WS_VISIBLE`，所以看不见）并跑 `GetMessageA` 消息循环（`wgl/device.rs:1334–1400`）。
- 也就是说：Windows 上「关窗后把 OS 窗口销毁，Device/Context 还在」在 WGL 后端本来就**部分天然成立**（surfman 自己一直握着隐藏窗口），但代价是 **每个 Device 多一个线程 + 一个隐藏 HWND**；「全集群关窗 → 零窗口」的严格说法在 WGL 上做不到。
- macOS（CGL / IOSurface）与 Linux（EGL `surfaceless`）要另行探：`cgl` 与 `mesa_surfaceless` 是否同样有隐藏资源，未在本探针验证。

## 4. 对 Gate 0a 的影响

1. **P1 结论：通过（有条件）** —— 条件是：Windows 上必须显式选 `LowPower` 适配器（或绕开 `Generic` 的 DX-interop 路径），且接受「1 个隐藏 HWND + 1 个消息线程」的代价；NVIDIA 适配器在本机是**硬失败**（surfman 自己 panic，不是我们拦截的）。
2. **新风险登记**（写进 0a 的备注，不改门禁定义）：
   - N1：Windows 双显卡笔记本上，离散 GPU 的 `WGL_NV_DX_interop` 锁失败 → `Generic` 表面不可用（surfman 内部 assert，进程直接崩）。可选绕法：显式 `LowPower`；或 `Widget` 表面挂隐藏窗口；或开 `sm-angle` 后端另测。**这是「多窗格零拷贝走 DXGI 共享纹理」那条路线的前置风险**（`human-shell` 的 `surfman` 原生 Surface 合成，在 NVIDIA 上同样要过 DX interop 这关）。
   - N2：`declare_surfman!()` + `HighPerformance` 在 NVIDIA 上不是「选错卡」而**直接崩**，所以 `human-shell` 的适配器选择要放在最前面、做成可配置 + 可回退的。
   - N3：`surfman` 的 WGL 在后端层面自带隐藏窗口线程 —— 与「无窗口常驻」的设计叙述要改口径：说「无可见窗口」可以，说「零 OS 窗口」不行。
3. **还没做的**：P2（Servo 用这个 context 出帧）、P3（语义树）、P4–P6（关窗后查询 / 重开恢复 / 缓存计数）、P7（后端来回切 10 次）、P8（30 分钟空转）—— 都需要把 `servo` 0.9.0 crate 编译起来（本机尚无 Servo 构建；`servo` 依赖 mozjs/SpiderMonkey 的 Windows 构建，是下一步要试的最大不确定项）。

## 5. 复现

```text
cd servo-core/gate0a/probe-surfman
cmd /c _build.bat                       # vcvars64.bat + cargo build（需要 VS 2022 BuildTools）
target\debug\probe-surfman.exe low      # ← Intel：P1 PASS
target\debug\probe-surfman.exe high     # ← NVIDIA：P1 FAIL（surfman DXLockObjectsNV panic，已被 catch_unwind 接住）
```

`probe-surfman.exe low` 退出码 0；`high` 退出码 1。输出逐项 `[PASS]/[FAIL]`，最后一行 `P1 PASS/FAIL (adapter=…)`。