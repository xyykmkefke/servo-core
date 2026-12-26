# probe-surfman —— Gate 0a 的 P1 探针（surfman 层）

只回答一件事：**不建任何 winit / 可见 OS 窗口，surfman 能不能给出 `Device` + `Context` + 离屏 `Surface`，清屏读回对不对；把 Surface 解绑销毁（= 关窗）后 Context 是否还活着、再建 Surface（= 重开）还能不能渲染。**

- 结果与结论：[RESULT.md](RESULT.md)（2026-12-27，Windows 实机：Intel 适配器 PASS / NVIDIA 适配器 FAIL）
- 范围：**不含 Servo、不含 WebRender、不含 SHM**（P2 及以后才需要它们）

## 跑法

```text
cmd /c _build.bat                    # = vcvars64.bat + cargo build（Windows/MSVC 必需）
target\debug\probe-surfman.exe low   # Intel（LowPower）→ P1 PASS，退出码 0
target\debug\probe-surfman.exe high  # NVIDIA（HighPerformance）→ P1 FAIL，退出码 1
target\debug\probe-surfman.exe default | software
```

`_build.bat` 解决两件本机小事：MSYS 的 `/usr/bin/link.exe` 会抢在 MSVC `link.exe` 前面（所以要 `vcvars64.bat` 把 VC 的 bin 放前面 + 给 `LIB`），以及把 `%USERPROFILE%\.cargo\bin` 加进 PATH。

## 文件

| 文件 | 是什么 |
| --- | --- |
| `src/main.rs` | 探针本体（P1a–P1g，每项 `[PASS]/[FAIL]`；panic 用 `catch_unwind` 接住记为 FAIL） |
| `Cargo.toml` | surfman 0.14 + euclid 0.22 + gl 0.14 |
| `_build.bat` | 构建脚本（vcvars64 + cargo build） |
| `RESULT.md` | 结果、适配器矩阵、「无窗口」的真实含义、对 Gate 0a 的影响 |

## 读代码前先知道的两件事

1. `surfman::declare_surfman!()` 一加，`create_adapter()`（= HighPerformance）就会把 NVIDIA/AMD 的显卡选择符号置 1 → 本机落到 NVIDIA → `bind_surface_to_context` 在 `DXLockObjectsNV` 处 panic（surfman 自己 `assert`）。**本机实测：必须显式 `create_low_power_adapter()`**。
2. Windows/WGL 后端**不是零 HWND**：`Device::new` / `create_context` 里 surfman 会起一个线程 + 一个不可见的 Win32 窗口（`SurfmanHiddenWindow`）跑消息循环。「无窗口」在这里只等于「无可见窗口 / 无 winit 窗口」。