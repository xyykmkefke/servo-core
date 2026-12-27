# C3 真 Servo 强杀韧性 —— 实测记录（2026-12-28，WSL2）

> 探针：`c3_probe.sh`（servoshell + WebDriver）· 环境：WSL2 `Ubuntu2Test`
> 结论：**stock 0.9.0 不通过**（主进程存活 ✔，但无轮换、后续导航挂起）→ 加一个 3 文件 +72/−9 的 fork 补丁后 **通过**（C3 fork 版）。

---

## 1. 怎么测的

- `servoshell -z -M -S --webdriver=7000 --pref accessibility_enabled=true http://c3.test:8123/pageA.html`
  （`-z` headless、`-M` 多进程、`-S` 走 C1b 的 userns+seccomp content 沙箱；`c3.test` 在 `/etc/hosts` 指 127.0.0.1，`python3 -m http.server 8123` 供 `pageA.html` / `pageB.html`，标题 `C3-A` / `C3-B`）
- 走 WebDriver（`POST /session` → `POST /session/{id}/url` → `GET /session/{id}/title`）驱动导航。
  用 `http://c3.test:8123/...` 而不是 `data:`：同名 host 才复用同一个 `ScriptEventLoop`（同 content 进程），
  `data:` 每次导航都会新开 event loop，测不出「轮换」。
- 每一轮：`kill -9 <content pid>` → 看主进程是否存活 → `POST /session/{id}/url` 导航到另一页 → 标题对不对 → content pid 是否换新。

## 2. 基线（stock 0.9 + C1b 沙箱补丁，无 C3 补丁）—— **不过**

`probe_out_stock.txt`、`fu_A.txt`、`fu_B.txt`、`fu_D.txt`：

| 观察 | 结果 |
| --- | --- |
| 强杀 content 后主进程存活 | ✔ 存活（`Ssl`、39 线程、0 panic） |
| 强杀后 15 s 内自动轮换 | ✘ 没有任何新 content 进程（`fu_D.txt`） |
| 同 host 再导航 | ✘ webdriver 的 URL 命令 **挂住**（curl 29 s 超时，`http=000`）；log：`Could not spawn Pipeline in EventLoop: Broken pipe` / `Error sending message to (1,2): Broken pipe` |
| `POST /refresh` | ✘ 挂住（21.7 s 超时）；log：`Error sending message to (1,1)` ×2 + **`crash page crashed`** |
| 导航到**另一个 host**（c3b.test） | ◑ 200、72 ms、起了新 content 进程，但页面是崩溃页：`Servo crashed! / Reload / Send failed (SerializationError("... Broken pipe ..."))` |

**根因（读源码定位）**：content 进程没了，但 `BrowsingContextGroup.event_loops` 里那条 `Weak<EventLoop>` 还能 `upgrade()`
（`Rc<EventLoop>` 被管线持着），于是新管线仍往死 event loop 发 `SpawnPipeline` → `Broken pipe`；
`handle_send_error` 查的是**新** pipeline id（还不在 `self.pipelines` 里）→ 直接 return，连崩溃页都建不出来 → 导航永远不完成。

## 3. C3 fork 补丁（WSL fork 提交 `32a09231c`，`c3.patch`，3 文件 +72 / −9）

| 文件 | 改动 |
| --- | --- |
| `components/constellation/process_manager.rs` | `processes` 每项加 `Option<ScriptEventLoopId>` 标签；`add(..., event_loop_id: Option<...>)`；`event_loop_id_at(index)` |
| `components/constellation/event_loop.rs` | `spawn_in_process` 里 `process_manager.add(..., Some(id))`（`id` 即该 event loop 的 `ScriptEventLoopId`） |
| `components/constellation/constellation.rs` | ① `Request::RemoveProcess(index)` → 新 `handle_process_removed(index)`：取出 event_loop_id → `process_manager.remove(index)` → 记进 `dead_event_loops` → 把各 `BrowsingContextGroup.event_loops` 里该 id 的条目 retain 掉（下次导航就 `EventLoop::spawn` 出新进程）→ `warn!`；② `handle_send_error`：若 pipeline 的 event_loop 在 `dead_event_loops` 里 → 直接 return（别把整个 WebView 变成崩溃页）；③ SW 进程 `add(..., None)` |

> 为什么还要 ②：只做 ① 时实测仍会变崩溃页 —— 新导航成功后，旧管线被清理时向死 loop 发消息 → `Broken pipe` →
> `handle_send_error(旧 pipeline)` → `handle_panic_in_webview` → 建出「Servo crashed!」崩溃页把刚加载好的页面盖掉。

## 4. 打补丁后（`probe_out_fork_c3.txt`）—— **通过**

```text
title(after session) = C3-A
===== round 1 : content pids before = [28305 ]
  kill -9 28305 -> rc=0
  main alive after kill = yes
  nav(pageB.html) http=200 nav_wall_ms=45 title=[C3-B] expect=[C3-B] TITLE_OK
  content pids after = [28354 ] ROTATED
  main alive = yes
===== round 2 : content pids before = [28354 ]
  kill -9 28354 -> rc=0
  main alive after kill = yes
  nav(pageA.html) http=200 nav_wall_ms=43 title=[C3-A] expect=[C3-A] TITLE_OK
  content pids after = [28402 ] ROTATED
  ...
===== round 5 : content pids before = [28496 ]
  kill -9 28496 -> rc=0
  main alive after kill = yes
  nav(pageB.html) http=200 nav_wall_ms=44 title=[C3-B] expect=[C3-B] TITLE_OK
  content pids after = [28543 ] ROTATED
  main alive = yes
===== final: main alive=yes
```

| 判据 | 结果 |
| --- | --- |
| N=5 次强杀后主进程存活 | ✔ 5/5 存活（`main alive=yes` 每次 + final） |
| 0 panic | ✔ main.log 无 panic 行（只有 teardown 的 `Broken pipe` ERROR 行） |
| 每次 1 条子进程退出/轮换事件 | ✔ 5/5：content pid 每轮换新（28305→28354→28402→28449→28496→28543）；删除即 `kill -9` 成功 |
| 后续导航仍可完成 | ✔ 5/5：`POST url` HTTP 200，wall 41–47 ms，标题逐轮命中 `C3-B` / `C3-A` |
| 沿用 0b B4「不输出污染数据」口径 | N/A（servoshell 路径没有 SHM 写槽；属 0b 范围） |

## 5. 口径与限制（照实写）

1. **页面是 `http://c3.test:8123/` 本地静态页**（`/etc/hosts` 加 127.0.0.1）、单 WebView、`-z` headless、`-S` 沙箱仍生效
   （log 里每轮都有 `[gate0c-sandbox] ... Seccomp:=2 ...`）；未测跨进程 iframe / window.opener 分支。
2. **「轮换事件」的证据是进程表**：content pid 换新 + 强杀成功；补丁里那条 `warn!` 属 warn 级，默认日志级别没打印出来。
3. 导航耗时 41–47 ms 只是**本轮导航**的墙钟（WebDriver URL 命令返回到标题命中），**不是 C4 的 250ms 判据**；C4 还要预热池。
4. 补丁是最小实现：不动 `handle_panic`（ScriptThread 主动 panic 那条路），也没处理「子管线 `parent_pipeline_id` 指向死 loop」的边缘；
   旧管线留到下一次导航才被替换（下一次导航前那段时间，该 WebView 仍是死页面）。**上游质量级别的修复没做**。
5. 打补丁后日志里仍会出现 `Error sending message to (1,N): Broken pipe` —— 这是关旧管线时发的消息，属预期，无副作用。
6. 该补丁此前未存在；stock 0.9 的失败记录保存在 `probe_out_stock.txt` / `fu_A.txt` / `fu_B.txt` / `fu_D.txt`，对照用。

## 6. 文件

| 文件 | 是什么 |
| --- | --- |
| `c3_probe.sh` | C3 探针（bash：起 http.server + servoshell + WebDriver 会话，5 轮 kill→nav→title） |
| `c3.patch` | fork 提交 `32a09231c` 的 `git format-patch` |
| `probe_out_stock.txt` | 基线（stock，无 C3 补丁）：kill 后 nav 超时 29 s、无轮换 |
| `fu_A.txt` / `fu_B.txt` / `fu_D.txt` | 基线补查：A=refresh → `crash page crashed`；B=另一 host → `Servo crashed!` 页；D=空等 15 s → 无轮换 |
| `probe_out_fork_c3.txt` | 打补丁后：5 轮全过 |