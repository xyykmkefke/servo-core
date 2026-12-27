# servo-core · 工作文件夹

> **项目一**：面向管线级重构与人机共驾的多进程浏览器内核
> **状态**：已立项（v3.4）·　**Gate 0a 进行中**：A0/A1/P2/P3/P4/P8 ☑、P1 ☑ 有条件、P5 ◑（A1 代）、**P6/P7 未做（需 fork）**
> **立项书**：[立项说明书.md](立项说明书.md)　|　**Gate 0a 探针清单**：[gate0a/探针清单.md](gate0a/探针清单.md)　|　总书：[co-driving-browser/00-总书/个人人机共驾浏览器集群-立项总书-v3.4.md](https://github.com/xyykmkefke/co-driving-browser/blob/main/00-总书/个人人机共驾浏览器集群-立项总书-v3.4.md)

- **交付形态**：Rust 核心库 Workspace（供 `human-shell` 静态链接） + 独立沙箱内容子进程二进制 `servo-content-worker`
- **上游基线**：Servo v0.9.0 tag（fork，`Cargo.lock` 入库）
- **在集群中的角色**：契约 1–5 的控制面 owner；Gate 0 全部 + Gate 1（控制面与 Spool）

## 目录约定（`gate0a/` 探针已落盘；以下 `crates/` / `bin/` 待 Gate 0a 通过后创建）

```text
gate0a/探针清单.md               # Gate 0a 探针（A0、A1、P1–P8）+ 判据 + 结果记录表（P1 已跑，见 §7）
gate0a/A0-构建尝试记录.md       # A0：servo 0.9.0 在本机的构建尝试卡点记录（后已绕过，A0 通过）
gate0a/probe-surfman/          # P1 探针的 Rust crate（surfman 层，实跑：Intel PASS / NVIDIA FAIL）
gate0a/probe-servo-run/        # A0/A1/P2/P3/P4/P8 探针：servo 0.9.0 + winit_minimal 变体 + HeadlessTileContext（无窗口）+ 实时语义树 socket 服务
crates/zenith-constellation/   # 调度中心：信任域(ScriptEventLoop)隔离 / 预热池 / 崩溃恢复 / EvictedSessionRecord
crates/zenith-render/          # 无窗口 surfman::Device / AdaptiveRenderingContext / RefreshDriver 接驳
crates/zenith-ipc/             # 双缓冲 SHM（memfd 双映射 + rkyv::access）/ UDS JSON-RPC 2.0 / Spool 写入器
crates/zenith-policy/          # Capability 鉴权 / 方法级 ACL / lease_epoch / Egress PEP / 脱敏过滤器
crates/zenith-sandbox/         # Linux seccomp-bpf + userns / macOS Seatbelt / SetTrustedInputValue 桥
bin/servo-content-worker/      # 内容子进程（入口：servo::run_content_process）
tests/gate0a/                  # 两周证伪探针（无窗口缓存驻留 + 关窗语义查询 + 重开零重载）
tests/gate0b/                  # SHM 违约子进程用例 + 0px 测量器
```

## 下一步

1. **Gate 0a（两周级）**：无窗口 `surfman::Device` + `WebRender` 上下文存活；关窗后 `semantic.get_tree` 仍能答；重开窗口恢复且纹理/字形缓存零重载。→ 逐项看 [gate0a/探针清单.md](gate0a/探针清单.md)（A0 → A1 → P1 … P8）；全部通过进 0b，任一不过走总书 6.3 退出条件。
   - **当前**：A0 ☑、A1 ☑、P1 ☑（有条件）、P2 ☑、P3 ☑（12/12，已修探针 tree_id 键碰撞）、P4 ☑（实时语义树 4.01 ms）、P8 ☑（30 min soak 29/29）；**P5 ◑（用 A1 代）、P6/P7 未做 → 要 fork**（WebView 换 RenderingContext / WebRender 计数；§8 已验证 WebRender 计数补丁在 Windows 可编）。按探针清单 §4 尚不能落最终判定。
2. 0b：SHM 违约用例 + `0px` 测量器（按契约五测量基准）。
3. 0c：沙箱（Linux x86_64 / macOS arm64） + `250ms` 预热轮换。
4. 之后：Gate 1。

> 止损：总书 6.3 —— 触发即按表执行，一次复盘（≤ 30 分钟），不追加投入。

内容由AI生成

---
AIGC:
  Label: "1"
  ContentProducer: 001191340100MA8QP9WJ5400000
  ProduceID: cca8523b-7473-4501-a25b-4e8e18ed81ff:5ab32a72-5e50-42bf-9fa5-0505b8def053
  ReservedCode1: ""
  ContentPropagator: 001191340100MA8QP9WJ5400000
  PropagateID: cca8523b-7473-4501-a25b-4e8e18ed81ff:5ab32a72-5e50-42bf-9fa5-0505b8def053
  ReservedCode2: ""
---
