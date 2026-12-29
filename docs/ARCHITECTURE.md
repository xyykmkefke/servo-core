# servo-core 架构（ARCHITECTURE）

> 项目一 · 多进程浏览器内核与控制总线（Servo v0.9.0 fork）· 契约 1–5 的控制面 owner

## 组件图

```mermaid
flowchart TB
  subgraph Clients["控制面客户端"]
    MCPC["MCP 客户端 / Agent"]
    HUMAN["Human 令牌"]
  end

  subgraph Browserd["bin/browserd-mcp"]
    ACL["ACL 矩阵<br/>Human / Agent / Graph 三域"]
    WRITE["写三元组 / 幂等 / lease_epoch 抢占"]
    PEP["出口 PEP<br/>域外 → Handoff-Suspended (-32007)"]
    CHAL["挑战检测<br/>captcha → -32005"]
    MASK["mask_secrets 脱敏"]
    AUDIT["审计日志"]
    SB["ServoBridge 客户端<br/>stdio 行 JSON"]
  end

  subgraph Core["内核 crates"]
    ARB["zenith-arbiter<br/>租约感知 Cold-Evicted + -32008 背压"]
    SHM["zenith-shm<br/>双缓冲 SHM：CRC + rkyv 校验<br/>违约丢帧 / 强杀信号"]
    IPC["zenith-ipc<br/>UDS JSON-RPC · SpoolWriter · 脱敏策略"]
    POOL["zenith-pool<br/>RealContentPool：discover / kill_and_rotate<br/>GAP_MARKER + producer_epoch"]
  end

  subgraph Bridge["gate3/servo-bridge"]
    WEBV["无窗口 WebView<br/>HeadlessTileContext（surfman + WebRender）"]
    ACC["AccessKit 无障碍树<br/>semantic.get_tree"]
    INP["输入注入<br/>Keyboard / Mouse / Wheel / Scroll / EmbedderControl"]
    SHOT["take_screenshot → PNG"]
    CP["--content-process 内容子进程"]
  end

  subgraph PoolTools["bin"]
    PCTL["pool-ctl discover / rotate"]
    CHAOS["chaos-suite（5 场景）"]
  end

  subgraph Spool["Spool（契约三/四）"]
    SP["spool/<stream>.jsonl + ack/<stream>.ack"]
    BG["browse-graph bg-cli"]
  end

  MCPC --> ACL --> WRITE --> PEP --> SB
  HUMAN --> ACL
  SB -->|navigate / step_action / semantic.get_tree / screenshot| WEBV
  PEP --> CHAL
  MASK --> IPC --> SP
  SP --> BG
  IPC --> SHM
  ARB --> POOL
  POOL -->|SERVO_BRIDGE_MULTIPROCESS| CP
  PCTL --> POOL
  CHAOS --> SHM
  CHAOS --> ARB
  CHAOS --> POOL
  WEBV --> ACC
  WEBV --> INP
  WEBV --> SHOT
```

## 数据流（一次 `step_action`）

```mermaid
sequenceDiagram
  participant C as MCP 客户端
  participant B as browserd-mcp
  participant S as servo-bridge
  participant W as Servo WebView
  participant P as Spool
  participant G as bg-cli
  C->>B: tools/call step_action {action, target, text, lease_epoch}
  B->>B: ACL / 写三元组 / 幂等 / lease_epoch 校验
  B->>S: {"method":"type","text":"abc"}（或 mouse/key/scroll/select/...）
  S->>W: notify_input_event / notify_scroll_event / EmbedderControl
  W-->>S: 事件处理 + 帧
  S-->>B: {"ok":true,...}
  B->>P: 脱敏事件（SpoolWriter + CRC32）
  P->>G: ingest / search / stats
```

## 关键设计点

- **无窗口真实 WebView**：`HeadlessTileContext` 用 surfman Generic 设备 + WebRender，不创建原生窗口；`gate3/servo-bridge` 经 stdio 行 JSON 协议暴露 `navigate`/`evaluate`/`semantic.get_tree`/`wait`/`key`/`screenshot`/`mouse`/`history`/`type`/`scroll`/`select`。
- **多进程内容进程**：`SERVO_BRIDGE_MULTIPROCESS=1` 时以 `--content-process` 重新拉起自身作为内容子进程；`RealContentPool` 经 `ZENITH_POOL_REGISTRY` 发现并强杀轮换，写 `GAP_MARKER` + 递增 `producer_epoch`。
- **SHM 契约**：`zenith-shm` 双缓冲槽 + CRC/rkyv 校验；连续违约触发 `WorkerKilled`；Linux 用真实 `memfd` 双映射。
- **脱敏出口**：`mask_secrets` 在 `browserd-mcp` 出口统一执行，语义树/Spool/审计均不落明文；真实站点测试 `login_flow_site2.py` 断言 `password_leaked_in_spool: False`。
- **验证入口**：`gate3/探针清单.md`（B1–B18 证据）、`gate3/REPRO.md`（复现命令）、`gate3/wpt-results.md`（WPT 汇总）、`gate3/servo-bridge/README.md`（桥协议）。
