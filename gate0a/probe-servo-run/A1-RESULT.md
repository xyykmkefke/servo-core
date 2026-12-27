# A1 结果 · 2026-12-27（通过）

**A1 的问题**：上游的 `WindowRenderingContext::take_window()` / `set_window()` 能不能当作「关窗 / 重开」用？
**答案：能。** 关窗后 WebView 还活着、还能出帧（改 DOM 就出）；`read_to_image()` 仍返回图；`set_window()` 之后画面回来了。

探针：`gate0a/probe-servo-run/src/main.rs`（`winit_minimal` 变体 + A1 流程；`[A1] …` 行是探针自报）。

---

## 1. 流程与实测输出（run 2：带「关窗期间改 DOM」）

```
[probe] load status = HeadParsed
[probe] load status = Complete
[A1] phase = Loaded → take_window()
[A1] read_to_image(before take_window) -> Some(800x600)     ← 关窗前基准，non-solid = true
[A1] before: non-solid = true
[A1] take_window() -> Ok(())
[A1] read_to_image(right after take_window) -> Some(800x600)  ← 判据 2：仍能读
[A1] mutate DOM (phase = TakenDown)                         ← 关窗期间 evaluate_javascript 改 DOM
[A1] evaluate_javascript -> ok=true
[A1] phase = TakenDown → set_window()（关窗期间收到 notify_new_frame_ready 2 次）  ← 判据 1
[A1] set_window(size=PhysicalSize { width: 800, height: 600 }) -> Ok(())
[A1] mutate DOM (phase = Restored)
[A1] evaluate_javascript -> ok=true
[A1] phase = Restored → compare（重开后 notify_new_frame_ready 2 次）
[A1] read_to_image(after set_window) -> Some(800x600)
[A1] diff: 2922/1920000 通道差>32 → 0.1522% ；after non-solid = true
A1 PASS
```

**run 1（不带关窗期间改 DOM）**：`take_window()` → Ok；`read_to_image` 仍 Some；`set_window()` → Ok；**diff = 0/1920000 → 0.0000%**；但「关窗期间 `notify_new_frame_ready`」= 0 次（因为加载完之后静态 `data:` 页面本来就不再有新帧，不是死了）。
→ 所以 run 2 里加了「关窗期间 `evaluate_javascript("document.body.insertAdjacentHTML(...)")`」来**逼一帧**：结果关窗期间真的收到 **2 次** `notify_new_frame_ready`，`evaluate_javascript` 回调 ok=true。

## 2. 三条判据怎么算的

| 判据 | 结果 | 证据 |
| --- | --- | --- |
| 1. `take_window()` 后不 panic，仍收到 `notify_new_frame_ready` | **通过** | 进程没崩；关窗期间（`Phase::TakenDown`）计数 = **2**（由关窗期间那次 DOM 改动触发的） |
| 2. `take_window()` 后 `read_to_image()` 仍返回非空（或明确记录不可读） | **通过** | 立刻读：`Some(800x600)`（`framebuffer()==None` → 走 GL framebuffer 0 的 `ReadPixels`，拿到的是最近一帧） |
| 3. `set_window()` 后画面回来（非空、与关窗前 diff ≤ 0.5%） | **通过** | after `Some(800x600)`、non-solid；diff = **0.1522%**（就是那次 DOM 改动多出来的一行 `<p>mutated</p>`）；run 1 无改动时 **0.0000%** |

**额外一条重要意味**：run 2 的 diff 非零（0.1522%）恰恰说明**重开后的画面是新画出来的**（包含了在无窗期间改的那段 DOM），不是留在旧 surface 里的残影。

## 3. 值得记下的两个观察

1. **无窗时渲染管线照走**：没有绑定 surface（`context_surface_info == None`）时，改 DOM 仍能触发 `notify_new_frame_ready` 并把帧算完（`paint()` → `present()` 里 `present_bound_surface` 会 `warn!` 失败但只是 warn）。
   → 这就是「`Detached-Semantic`：Layout 完整算，`DisplayList` 之后的事可以截断」的现成佐证（A1 的路径不靠我们改 Servo 就成立）。
2. **`set_window()` 可以直接复用同一个 winit 窗口**：`set_window(window_handle, size)` 用当前窗口 handle 就用（本探针没销毁/重建 winit 窗口，只解绑并销毁了 surfman surface）。真正「销毁 OS 窗口 → 再建窗口」的版本还要再做，但**上游这一对钩子本身可用**。

## 4. 复现

```text
cd servo-core\gate0a\probe-servo-run      （Cargo.lock 已含 A1 所需全部依赖）
cmd /c build.bat                           :: -j 2
target\debug\probe-servo.exe               :: ~6 秒后自打 A1 PASS/FAIL 并 exit(0/1)
```

（本次实跑是在 `%TEMP%\probe-servo` 用同一份 `src/main.rs` 编译的，target 目录 `C:/tmp/g0-rust/target` 复用了 A0 的编译产物；见 `../A0-构建尝试记录.md` 的坑。）

## 5. 没做的事

- 没测「真的销毁 OS 窗口再新建窗口」的变体（只测了 `take_window()` + `set_window(同窗口)`）。
- 没测 `take_window()` 后 `resize` / 鼠标事件 / 缩放。
- **P2**（自写 `HeadlessTileContext`，真的无窗口）还没做 —— 下一步。