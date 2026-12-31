# Agent 接入指南（`browserd-mcp` 控制面）

> 面向：想让自己的 Agent 通过 `browserd-mcp` 操作真实 Servo `WebView`、并让浏览结果落入 `browse-graph` 的开发者。
> 证据：本文所有命令与输出都来自 `gate3/servo-bridge/agent_quickstart.py` 在 WSL2 Ubuntu 24.04 的实跑（`AGENT_QUICKSTART_OK`，2026-12-31）。
> 契约细节见 [`../gate3/探针清单.md`](../gate3/探针清单.md)（B1–B18）与 [`../gate3/REPRO.md`](../gate3/REPRO.md)。

## 1. 它是什么

`browserd-mcp` 是一个 **stdio 行 JSON-RPC 2.0 服务端**（每行一个请求 / 一个响应），把「会话、租约、ACL、脱敏、Spool、真实 Servo `WebView`」包成一套方法域：

```text
Agent / Human 客户端  ──stdio JSON-RPC──▶  browserd-mcp  ──spawn + 行 JSON──▶  servo-bridge（真实 Servo 无窗口 WebView）
                                                   │
                                                   ├─▶ Spool（脱敏事件）──▶ bg-cli ingest ──▶ ledger.jsonl + CAS + FTS5
                                                   └─▶ audit.tail / spool.status / session.*
```

- 同时兼容 MCP 方法：`initialize` / `tools/list` / `tools/call`（把 `name` + `arguments` 映射回控制面方法，`notifications/*` 无响应）。
- 不配置 `BROWSERD_SERVO_BRIDGE` 时走内置占位状态机（用于单测与 ACL 验收）。

## 2. 启动与配置

```bash
export BROWSERD_SERVO_BRIDGE=/root/g3/bin/servo-bridge   # 真实 Servo 桥；不设则走占位状态机
export BROWSERD_SPOOL=/root/g3/agent-quickstart/spool    # 配置后 navigate 经出口脱敏写入 Spool
export BROWSERD_STREAM=mcp-quickstart                    # Spool stream 名（默认 mcp-a7）
export BROWSERD_EPOCH=1                                  # producer_epoch（默认 1）
export BROWSERD_HUMAN_TOKEN=human-socketpair-token       # Human 令牌（默认值，生产请改）
export BROWSERD_AGENT_TOKEN=agent-pairing-issued-token   # Agent 令牌（默认值，生产请改）
export BROWSERD_AGENT_ID=a7                              # Agent 身份（默认 a7）
export BROWSERD_WHITELIST=agent-a7-s1                    # Agent 可操作的会话白名单（逗号分隔）
/root/g3/bin/browserd-mcp                                # 从 stdin 读请求、向 stdout 写响应
```

| 环境变量 | 默认 | 作用 |
| --- | --- | --- |
| `BROWSERD_SERVO_BRIDGE` | — | 真实 Servo 桥可执行文件路径 |
| `BROWSERD_SPOOL` / `BROWSERD_STREAM` / `BROWSERD_EPOCH` | — / `mcp-a7` / `1` | 脱敏 Spool 根目录 / stream 名 / producer epoch |
| `BROWSERD_HUMAN_TOKEN` | `human-socketpair-token` | Human 角色令牌 |
| `BROWSERD_AGENT_TOKEN` | `agent-pairing-issued-token` | Agent 角色令牌 |
| `BROWSERD_AGENT_ID` | `a7` | 该 Agent 令牌对应的 `agent_id` |
| `BROWSERD_WHITELIST` | `agent-a7-s1` | Agent 允许操作的 `session_id` 列表 |
| `SERVO_BRIDGE_MULTIPROCESS` | — | `1` 时 servo 以真实内容子进程运行 |

## 3. 协议

请求（每行一条）：

```json
{"jsonrpc":"2.0","id":1,"method":"session.create","params":{"_capability_token":"<token>", "...":"..."}}
```

响应：

```json
{"jsonrpc":"2.0","id":1,"result":{...}}
{"jsonrpc":"2.0","id":1,"error":{"code":-32003,"message":"..."}}
```

- 每个请求的 `params._capability_token` 决定角色：Human / Agent（白名单会话）/ 未知令牌 `-32001`。
- **写操作**（`session.create`、`navigate`、`step_action`、`lease.*`、`handoff.release`、`policy.*` 等）必须带 `(session_id, lease_epoch, request_id)`：缺 `request_id` 或 `lease_epoch` 过期 → `-32003`；同一 `(session_id, lease_epoch, request_id)` 重放返回首次结果且不重复执行。
- Agent 调 `session.create` 时还必须带 `agent_id`（等于 `BROWSERD_AGENT_ID`），并可用 `domains: [...]` 指定该会话的域白名单。

### 方法域

| 方法 | Human | Agent（白名单会话） | 说明 |
| --- | --- | --- | --- |
| `session.create` / `close` / `list` | ✔ | `create`（带 `agent_id` + `domains`）、`list` | `list` 返回脱敏标题 |
| `navigate` | ✔ | ✔ | 真实 `WebView::load`，回填 `title`/`url`/`nodes`/`load_status`/`complete`/`timed_out`；出口脱敏写 Spool |
| `step_action` | ✔ | ✔ | `click` `type` `scroll` `evaluate` `wait` `key` `press` `back` `forward` `reload` `hover` `click_at` `wheel` `type_keys` `scroll_by` `select` |
| `semantic.get_tree` | ✔ | ✔ | AccessKit 无障碍树（`node_id`/`role`/`name`/`value`/`bounds`）+ `complete`，经 `mask_secrets` 脱敏 + SHM 校验；页面未 `Complete` 时返回空节点（不返回上一页残留树） |
| `lease.acquire` / `lease.renew` | ✔ | ✔ | 取回 `Agent-Owned` / `Human-Owned` 租约（需策略 `allow_agent_owned_lease`） |
| `lease.preempt` / `handoff.release` | ✔ | ✘ | 人类抢占 / 释放挂起接管 |
| `session.screenshot` | ✔ | ✘ | 真实渲染帧 PNG base64（`width`/`height`/`bytes`/`non_blank_pixels`） |
| `session.evict_cold` / `policy.set_session` / `policy.override` / `presentation.*` | ✔ | ✘ | 冷驱逐 / 会话策略 / 呈现面 |
| `audit.tail` / `spool.status` | ✔ | ✘ | 审计与 Spool 状态 |

### 错误码

| 码 | 含义 |
| --- | --- |
| `-32001` | 缺失或伪造能力令牌 |
| `-32003` | 越权 / 租约不匹配 / `lease_epoch` 过期 / 缺 `request_id` / `agent_id` 不匹配 |
| `-32005` | 会话处于 `Handoff-Suspended`，Agent 动作被拒 |
| `-32007` | 出口 PEP：Agent-Owned 会话导航到非 `SessionPolicy` 白名单域（同时挂起为 `Handoff-Suspended`） |
| `-32008` | `ResourceExhausted`：内存预算不足且无可冷驱逐会话 |
| `-32602` | 未知方法 / 参数缺失 |

## 4. 一次完整 Agent 流程（实跑输出）

`gate3/servo-bridge/agent_quickstart.py` 是可运行的参考客户端（起本地 HTTP 页面 → 驱动 `browserd-mcp` → `bg-cli` 闭环）：

```bash
cd servo-core/gate3/servo-bridge
SERVO_BRIDGE_BIN=/root/g3/bin/servo-bridge \
BROWSERD_MCP_BIN=/root/g3/bin/browserd-mcp \
BG_CLI_BIN=/root/g3/bin/bg-cli \
python3 agent_quickstart.py
```

1. **Agent 创建白名单会话**

```json
{"jsonrpc":"2.0","id":1,"method":"session.create","params":{"_capability_token":"<agent>","session_id":"agent-a7-s1","agent_id":"a7","domains":["127.0.0.1"],"lease_epoch":1,"request_id":"c1"}}
→ {"result":{"session_id":"agent-a7-s1","owner":"agent:a7","lease_epoch":1,"bytes":16777216,"policy":{"allow_agent_owned_lease":true,"domain_whitelist":["127.0.0.1"],...}}}
```

2. **`navigate` + `semantic.get_tree`**（真实 Servo 页面；语义树已脱敏）

```text
[navigate] → {"load_status":"Complete","navigated":true,"nodes":2,"title":"Agent Quickstart","url":"http://127.0.0.1:8793/page.html","lease_epoch":1}
semantic nodes: 17; redacted=True; leaked=False
```

> `navigate` 等待策略（2026-12-31 修复）：最多等 25s 到 `Complete`（要求本次导航出现进度事件、`webview.load_status()==Complete`、新增 ≥2 帧且 URL 变化/匹配目标）；超时返回 `complete:false, timed_out:true`（可重试状态），不会回填上一页的 `title`/正文/语义树。回归脚本：`gate3/servo-bridge/navigate_wait_e2e.py`。

3. **`step_action` click → 语义树变化**

```text
[step_action] → {"action":"click","lease_epoch":1,"ok":true,"result":"clicked"}
semantic nodes after click: 19; has clicked-by-agent=True
```

4. **越域导航触发出口 PEP → 人类接管**

```text
[navigate] → {"error":{"code":-32007,"message":"egress blocked: domain example.com not in SessionPolicy whitelist"}}
[handoff.release] → {"owner":"human","released":true,"session_id":"agent-a7-s1","was_suspended":true}
```

5. **人类侧审计 / Spool 状态 → `bg-cli` 闭环**

```text
spool.status: next_seq=2
ingest: events=1 visits=1 redacted=0 edges=0 ... → ledger_seq=1
n-mcp-000001  Agent Quickstart  —  http://127.0.0.1:8793/page.html
    Agent 接入示例 语义树与脱敏演示 password=[REDACTED] Go
(no hits for "hunter2")
nodes=1 edges=0 gaps=0 provenance=0 purged=0 ledger_seq=1
AGENT_QUICKSTART_OK
```

## 5. 人机共驾约定

- **验证码/人机挑战不自动求解**：Agent 会话导航到含挑战标记（`captcha` / `verify you are human` / `人机验证` / `验证码`）的页面时，`browserd-mcp` 自动把会话挂起为 `Handoff-Suspended`（`-32005`），等人类 `handoff.release` 接管；人类完成验证后会话为 `Human-Owned`，Agent 需 `lease.acquire` 取回。
- **越域即挂起**：Agent 只能访问 `SessionPolicy.domain_whitelist` 里的域；越域 `-32007` 且会话挂起。
- **脱敏**：语义树 / `session.list` 标题 / Spool 正文都经 `mask_secrets`（密码、Token、Bearer、`sk-`、卡号、Cookie 头）；`no-archive` 域只写 `redacted` 节点。
- **配额与背压**：`session.create` 受租约感知内存仲裁约束，预算不足且无冷驱逐对象时 `-32008`。

## 6. MCP 客户端接入

`browserd-mcp` 也接受 MCP 方法（`initialize` / `tools/list` / `tools/call`），可被任何 MCP stdio 客户端拉起：

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"my-agent","version":"0.1"}}}
{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"session.create","arguments":{"_capability_token":"<agent>","session_id":"agent-a7-s1","agent_id":"a7","domains":["127.0.0.1"],"lease_epoch":1,"request_id":"c1"}}}
```

`tools/call` 把 `name` + `arguments` 映射回控制面方法并包成 MCP `content`/`isError`；`notifications/*` 不产生响应。
