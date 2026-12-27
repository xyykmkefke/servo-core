# C4 真 Servo 热轮换（预热备用池，< 250ms）—— 实测记录（2026-12-28，WSL2）

> 探针：`c4_probe.sh`（servoshell + WebDriver，20 轮）· 补丁：`c4.patch`（WSL fork `e87edf145`）· 环境：WSL2 `Ubuntu2Test`
> 结论：**通过（fork 版）** —— 20/20 轮：备用 EventLoop 被取用（took=20）、标题命中 20/20、`nav_ms` p50=50 / **p95=80** / max=92（< 250），主进程 0 panic。

---

## 1. 机制（fork 补丁 `e87edf145`，`constellation.rs` 1 文件 +85 行）

| 部件 | 做法 |
| --- | --- |
| **预热备用池** | `Constellation.standby_event_loops: Vec<Rc<EventLoop>>`（池大小 1） |
| **预热** | `maybe_prewarm_standby_event_loop(webview_id, viewport_details)`：`EventLoop::spawn` 起一个备用 content 进程 + 向它 `Pipeline::spawn` 一个 **`about:blank`** pipeline（用新 `BrowsingContextId`，不进 session history）→ 入池 |
| **何时补池** | `new_pipeline()` 末尾（一次导航的管线建好之后）→ 池空就预热 1 个（**保持 ≥1**） |
| **开关** | 环境变量 `GATE0C_C4_STANDBY`（不设不生效） |
| **取用** | `get_or_create_event_loop_for_new_pipeline()`：该 host 没有可用 EventLoop 时（C3 补丁已把死 loop 忘掉），**先 `pop()` 池里的备用 loop → `set_event_loop(host, webview)` → 直接给这次导航用**；池空才 `EventLoop::spawn` |
| **可观测** | eprintln：`[c4] pre-warmed a standby EventLoop (about:blank pipeline …)` / `[c4] took a standby EventLoop …` |

**注意依赖**：这一步建立在 C3 补丁（`32a09231c`）之上 —— 死 EventLoop 得先被忘掉，导航才会走到「取备用」这条分支。

## 2. 探针 `c4_probe.sh`（怎么测）

```text
servoshell -z -M -S --webdriver=7000 --pref accessibility_enabled=true http://c4.test:8124/page0.html
   （GATE0C_C4_STANDBY=1  GATE0C_SEMANTIC_DUMP=<dir>/sem.txt）
```

- `c4.test` → `/etc/hosts` 127.0.0.1；`python3 -m http.server 8124` 供 `page0..page20.html`（标题 `C4-i`，每页多 50 字节的 `<p>`，字节数 148 → 1100）。
- 起完 12 s：应看到 **2 个 content 子进程**（一个 active 载着 page0、一个 standby，log 有 1 条 `pre-warmed`）。
- WebDriver `POST /session` → 之后 **20 轮**：
  1. `: > sem.txt`（清 dump）
  2. `kill -9 <active content pid>`（**只杀 active，不碰 standby**）
  3. `t0` → `POST /session/{id}/url` → `page{i}.html`（**独立 GET 导航**；新页与旧页不共享状态）
  4. 轮询 `GET /session/{id}/title` 直到 `= C4-{i}` → `t1`（**切换耗时 = t1 − t0**）
  5. 等池补回（子进程回到 2 个）→ 下一轮的 active = 本轮之前的 standby

## 3. 结果（`c4_probe_out_20.txt` / `c4_table.csv`）

```text
MAIN=31200 alive=yes kids=[31244 31245]
prewarm lines: 1  took lines: 0        （起完：池里 1 个）
init ACTIVE=31244 STBY=31245
round 1: killed=31244 stby_was=31245 rc=0 http=200 ms=52 title_ok=1 kids=[31245 31307] sem=20 bytes=148 main=1
round 2: killed=31245 stby_was=31307 rc=0 http=200 ms=44 title_ok=1 kids=[31307 31350] sem=11 bytes=198 main=1
...
round 20: killed=32022 stby_was=32064 rc=0 http=200 ms=80 title_ok=1 kids=[32064 32106] sem=20 bytes=1100 main=1
--- summary:
c4 lines: prewarmed=21 took=20
final main alive=yes
--- ms:
n=20 min=43 p50=50 p95=80 max=92
--- title_ok: 20 × 1
panic count: 0 ；ERROR count: 36（全是 teardown 的 Broken pipe）
```

| 判据 | 结果 |
| --- | --- |
| 预热池保持 ≥ 1 个备用 content 进程 | ✔ 起完 `kids=2`；每轮后 `kids=[active, 新 standby]`；`prewarmed=21` |
| 每次切换取用的是备用 worker | ✔ `took=20`（20 轮全走的备用分支，不是冷 spawn） |
| 独立 GET 导航边界 | ✔ 每轮 `POST /session/{id}/url` → 新的 `page{i}.html`（静态页，不依赖旧页状态） |
| `p95 < 250ms`（预热不计入） | ✔ **p50=50、p95=80、min=43、max=92** ms（N=20） |
| N 次中主进程 0 panic | ✔ 20 轮 `main=1`；`main.log` panic 行 0 |
| 语义树可查 | ✔ 每轮 `GATE0C_SEMANTIC_DUMP` 都有 `NODE` 行：11–20 个（见口径） |
| 每轮记录 切换耗时 / 页面字节数 / 语义树节点数 | ✔ `c4_table.csv`（`nav_ms` / `page_bytes` / `sem_nodes` 三列 + `children_after` 等） |
| 旧 worker 无残留写 SHM | N/A（servoshell 路径没有 SHM 槽，0b 的范围） |

## 4. 口径（照实写）

1. **「语义树可查」走的是 `GATE0C_SEMANTIC_DUMP`**（C1b 的 a11y `TreeUpdate` dump 钩子，`accessibility_enabled=true`），不是 0a 的 UDS `semantic.get_tree`；
   `sem_nodes` = dump 里 `NODE ` 行数，**11 或 20 两个值**（dump 里同时有本次页面与备用 about:blank 文档的更新，节点数随 TreeUpdate 组合而变）。只要「有节点、>0」成立。
2. **切换耗时的量法**：`kill -9` 发出 → WebDriver `url` 命令返回且 `title` 命中为止，含 HTTP/轮询开销（轮询间隔 20 ms）。
   **预热（spawn + about:blank）发生在上一轮导航之后**，不计入。20 轮同机同负载。
3. **预热备用池大小 1**，取用后由下一次 `new_pipeline` 补回；备用 EventLoop 的「空白页」是一个 `about:blank` pipeline（**新 `BrowsingContextId`、不进 session history**）。
4. 页面是本地 `http://c4.test:8124` 静态页、单 WebView、`-z` headless、`-S` 沙箱照常生效（每轮 `[gate0c-sandbox] … Seccomp:=2`）。
5. **补丁是最小实现**：env 开关；只在「该 host 无可用 EventLoop」时取备用（正常同 host 导航不走池）；没做按 host 的预热策略，也没把备用池接进 `AdaptiveRenderingContext`/策略层；未测 iframe / opener 分支。
6. `main.log` 里的 36 条 `Broken pipe` ERROR 是每轮清旧管线的 teardown 消息（预期无害，与 C3 一致）。
7. 对照（无池、C3 版）：C3 轮次里 kill→nav→title 是 41–47 ms —— 同一个量级（本地静态页 + 沙箱进程 spawn 本身就很快）。
   所以这 20 轮的数字**证明的是「池能工作、被取用、p95 80ms」**，不是「比 cold spawn 快多少」；差值应在更大页面 / 更多轮次上再测。

## 5. 文件

| 文件 | 是什么 |
| --- | --- |
| `c4_probe.sh` | C4 探针（20 轮：kill active → webdriver nav → 计时 → 等补池） |
| `c4.patch` | fork 提交 `e87edf145` 的 `git format-patch`（`constellation.rs` +85 行） |
| `c4_probe_out_20.txt` | 20 轮原始输出 + 汇总（ms / title_ok / 计数） |
| `c4_table.csv` | 每轮原始值：`round,active_killed,standby_pid,kill_rc,nav_http,nav_ms,title_ok,children_after,sem_nodes,page_bytes,main_alive` |
| `main.log` | servoshell 的 log（`[c4] …` 标记、sandbox 行、Broken pipe） |
| `sem_sample.txt` | a11y dump 样例（`TREE_UPDATE` / `NODE …`） |