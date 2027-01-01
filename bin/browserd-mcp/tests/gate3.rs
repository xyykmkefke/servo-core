//! Gate 3 · browserd-mcp 完整适配器集成测试。

use std::fs;
use std::path::PathBuf;

use browserd_mcp::{
    default_registry, Adapter, ERR_EGRESS, ERR_FORBIDDEN, ERR_HANDOFF, ERR_INVALID_PARAMS,
    ERR_RESOURCE_EXHAUSTED, ERR_SHM_FRAME, ERR_TOKEN,
};
use serde_json::{json, Value};
use zenith_arbiter::{LeaseState, RenderState};
use zenith_ipc::CapabilityToken;
use zenith_pool::{WorkerPool, WorkerSpec};

const HUMAN: &str = "human-socketpair-token";
const AGENT: &str = "agent-pairing-issued-token";

fn adapter() -> Adapter {
    let tokens = default_registry(AGENT, HUMAN, "a7", &["agent-a7-s1".to_string()]);
    Adapter::new(tokens)
}

fn call(adapter: &mut Adapter, id: u64, method: &str, params: Value) -> Value {
    let req = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
    let line = adapter.handle_line(&req.to_string());
    serde_json::from_str(&line).unwrap()
}


#[test]
fn audit_replay_and_history_stay_bounded() {
    let mut a = adapter();
    let r = call(
        &mut a,
        1,
        "session.create",
        json!({"_capability_token": HUMAN, "session_id": "s-bound", "lease_epoch": 1, "request_id": "c0"}),
    );
    assert!(r.get("result").is_some(), "session.create failed: {r}");
    for i in 0..1500u64 {
        let r = call(
            &mut a,
            100 + i,
            "navigate",
            json!({"_capability_token": HUMAN, "session_id": "s-bound", "lease_epoch": 1,
                   "request_id": format!("n{i}"), "url": format!("https://example.com/p{i}")}),
        );
        assert!(r.get("result").is_some(), "navigate {i} failed: {r}");
    }
    assert!(
        a.audit().len() <= 1024,
        "audit grew to {}",
        a.audit().len()
    );
    assert!(a.replay_len() <= 1024, "replay grew to {}", a.replay_len());
    let hist = a.sessions()["s-bound"].history.len();
    assert!(hist <= 256, "history grew to {hist}");
    // 上限生效后仍保留最近条目（audit.tail 语义不变）
    let r = call(
        &mut a,
        9000,
        "audit.tail",
        json!({"_capability_token": HUMAN, "limit": 5}),
    );
    assert_eq!(r["result"]["entries"].as_array().map(|e| e.len()), Some(5));
    assert_eq!(a.sessions()["s-bound"].url, "https://example.com/p1499");
}

fn err_code(resp: &Value) -> i64 {
    resp["error"]["code"]
        .as_i64()
        .unwrap_or_else(|| panic!("expected error, got {resp}"))
}

#[test]
fn acl_matrix_full_adapter() {
    let mut a = adapter();
    // 注册一个 Graph 令牌（不接入控制总线，一律拒绝）
    a.tokens.issue("graph-token", CapabilityToken::Graph);

    // Human：全部方法域允许
    let r = call(
        &mut a,
        1,
        "presentation.attach",
        json!({"_capability_token": HUMAN}),
    );
    assert_eq!(r["result"]["attached"], json!(true));
    assert!(a.presentation_attached());
    let r = call(
        &mut a,
        2,
        "presentation.detach",
        json!({"_capability_token": HUMAN}),
    );
    assert_eq!(r["result"]["attached"], json!(false));
    let r = call(
        &mut a,
        3,
        "session.create",
        json!({"_capability_token": HUMAN, "session_id": "human-s1", "lease_epoch": 1, "request_id": "c1"}),
    );
    assert_eq!(r["result"]["owner"], json!("human"));
    let r = call(
        &mut a,
        4,
        "policy.set_session",
        json!({"_capability_token": HUMAN, "session_id": "human-s1", "domain_whitelist": ["docs.rs"]}),
    );
    assert_eq!(r["result"]["ok"], json!(true));
    let r = call(
        &mut a,
        5,
        "policy.override",
        json!({"_capability_token": HUMAN, "session_id": "human-s1", "field": "trusted_input_enabled", "value": false}),
    );
    assert_eq!(r["result"]["ok"], json!(true));
    let r = call(
        &mut a,
        6,
        "lease.preempt",
        json!({"_capability_token": HUMAN}),
    );
    assert_eq!(r["result"]["lease_epoch"], json!(2));
    let r = call(
        &mut a,
        7,
        "session.evict_cold",
        json!({"_capability_token": HUMAN, "session_id": "human-s1", "lease_epoch": 2, "request_id": "e1"}),
    );
    assert_eq!(r["result"]["evicted"]["session_id"], json!("human-s1"));
    let r = call(
        &mut a,
        8,
        "audit.tail",
        json!({"_capability_token": HUMAN, "limit": 50}),
    );
    assert!(r["result"]["entries"].as_array().unwrap().len() >= 7);
    let r = call(
        &mut a,
        9,
        "spool.status",
        json!({"_capability_token": HUMAN}),
    );
    assert!(r["result"]["next_seq"].is_null());
    let r = call(
        &mut a,
        10,
        "no.such.method",
        json!({"_capability_token": HUMAN}),
    );
    assert_eq!(err_code(&r), ERR_INVALID_PARAMS);

    // Agent：Human 专属方法一律拒绝
    for (i, (method, params)) in [
        ("presentation.attach", json!({})),
        ("presentation.detach", json!({})),
        ("policy.set_session", json!({"session_id": "agent-a7-s1"})),
        (
            "policy.override",
            json!({"session_id": "agent-a7-s1", "field": "trusted_input_enabled", "value": true}),
        ),
        ("lease.preempt", json!({})),
        ("handoff.release", json!({"session_id": "agent-a7-s1"})),
        ("session.evict_cold", json!({"session_id": "agent-a7-s1"})),
        ("audit.tail", json!({})),
        ("spool.status", json!({})),
    ]
    .into_iter()
    .enumerate()
    {
        let mut p = params;
        p["_capability_token"] = json!(AGENT);
        let r = call(&mut a, 100 + i as u64, method, p);
        assert_eq!(
            err_code(&r),
            ERR_FORBIDDEN,
            "agent should be denied {method}: {r}"
        );
    }

    // Graph 令牌一律拒绝
    let r = call(
        &mut a,
        200,
        "session.list",
        json!({"_capability_token": "graph-token"}),
    );
    assert_eq!(err_code(&r), ERR_FORBIDDEN);

    // 无令牌 / 伪造令牌
    let r = call(&mut a, 201, "session.list", json!({}));
    assert_eq!(err_code(&r), ERR_TOKEN);
    let r = call(
        &mut a,
        202,
        "session.list",
        json!({"_capability_token": "forged"}),
    );
    assert_eq!(err_code(&r), ERR_TOKEN);

    // 审计日志记录 allow / deny
    let audit = a.audit();
    assert!(audit
        .iter()
        .any(|e| e.actor == "human" && e.method == "presentation.attach" && e.outcome == "ok"));
    assert!(audit
        .iter()
        .any(|e| e.actor == "agent:a7" && e.method == "lease.preempt" && e.outcome == "denied"));
    assert!(audit
        .iter()
        .any(|e| e.actor == "unknown" && e.outcome == "denied"));
}

#[test]
fn agent_egress_pep_handoff_release_and_lease() {
    let mut a = adapter();
    let r = call(
        &mut a,
        1,
        "session.create",
        json!({"_capability_token": AGENT, "session_id": "agent-a7-s1", "agent_id": "a7",
               "domains": ["docs.rs"], "lease_epoch": 1, "request_id": "c1"}),
    );
    assert_eq!(r["result"]["owner"], json!("agent:a7"));
    assert_eq!(
        r["result"]["policy"]["domain_whitelist"],
        json!(["docs.rs"])
    );

    // 白名单域内导航允许
    let r = call(
        &mut a,
        2,
        "navigate",
        json!({"_capability_token": AGENT, "session_id": "agent-a7-s1", "url": "https://docs.rs/servo",
               "title": "Servo 文档", "text": "渲染管线", "lease_epoch": 1, "request_id": "n1"}),
    );
    assert_eq!(r["result"]["navigated"], json!(true));

    // 越出白名单域 → 出口 PEP 挂起为 Handoff-Suspended
    let r = call(
        &mut a,
        3,
        "navigate",
        json!({"_capability_token": AGENT, "session_id": "agent-a7-s1", "url": "https://evil.example/x",
               "lease_epoch": 1, "request_id": "n2"}),
    );
    assert_eq!(err_code(&r), ERR_EGRESS);
    assert!(a.sessions()["agent-a7-s1"].handoff_suspended.is_some());

    // 挂起期间 Agent 动作被拒
    let r = call(
        &mut a,
        4,
        "step_action",
        json!({"_capability_token": AGENT, "session_id": "agent-a7-s1", "action": "click",
               "lease_epoch": 1, "request_id": "a1"}),
    );
    assert_eq!(err_code(&r), ERR_HANDOFF);

    // 人类接管释放：恢复为 Human-Owned
    let r = call(
        &mut a,
        5,
        "handoff.release",
        json!({"_capability_token": HUMAN, "session_id": "agent-a7-s1"}),
    );
    assert_eq!(r["result"]["released"], json!(true));
    assert_eq!(r["result"]["was_suspended"], json!(true));
    assert_eq!(r["result"]["owner"], json!("human"));

    // Human-Owned 期间 Agent 动作被拒（需先 lease.acquire）
    let r = call(
        &mut a,
        6,
        "step_action",
        json!({"_capability_token": AGENT, "session_id": "agent-a7-s1", "action": "click",
               "lease_epoch": 1, "request_id": "a2"}),
    );
    assert_eq!(err_code(&r), ERR_FORBIDDEN);

    let r = call(
        &mut a,
        7,
        "lease.acquire",
        json!({"_capability_token": AGENT, "session_id": "agent-a7-s1", "lease_epoch": 1, "request_id": "l1"}),
    );
    assert_eq!(r["result"]["owner"], json!("agent:a7"));
    let r = call(
        &mut a,
        8,
        "step_action",
        json!({"_capability_token": AGENT, "session_id": "agent-a7-s1", "action": "click",
               "lease_epoch": 1, "request_id": "a3"}),
    );
    assert_eq!(r["result"]["ok"], json!(true));

    // 人类不受 Agent 域白名单限制
    let r = call(
        &mut a,
        9,
        "navigate",
        json!({"_capability_token": HUMAN, "session_id": "agent-a7-s1", "url": "https://evil.example/x",
               "lease_epoch": 1, "request_id": "h1"}),
    );
    assert_eq!(r["result"]["navigated"], json!(true));
}

#[test]
fn write_triplet_idempotency_preempt_and_retry() {
    let mut a = adapter();
    let create = json!({"_capability_token": AGENT, "session_id": "agent-a7-s1", "agent_id": "a7",
                        "domains": ["docs.rs"], "lease_epoch": 1, "request_id": "c1"});
    let r1 = call(&mut a, 1, "session.create", create.clone());
    let r2 = call(&mut a, 2, "session.create", create);
    assert_eq!(
        r1["result"], r2["result"],
        "idempotent replay must return the same result"
    );
    assert_eq!(a.sessions().len(), 1);
    assert!(a.audit().iter().any(|e| e.detail == "idempotent replay"));

    // 缺 request_id / epoch 过期 → 拒绝
    let r = call(
        &mut a,
        3,
        "navigate",
        json!({"_capability_token": AGENT, "session_id": "agent-a7-s1", "url": "https://docs.rs/a",
               "lease_epoch": 1}),
    );
    assert_eq!(err_code(&r), ERR_FORBIDDEN);
    let r = call(
        &mut a,
        4,
        "navigate",
        json!({"_capability_token": AGENT, "session_id": "agent-a7-s1", "url": "https://docs.rs/a",
               "lease_epoch": 0, "request_id": "n0"}),
    );
    assert_eq!(err_code(&r), ERR_FORBIDDEN);

    // 待执行动作队列在 lease.preempt 时被清空，epoch 递增
    let r = call(
        &mut a,
        5,
        "step_action",
        json!({"_capability_token": AGENT, "session_id": "agent-a7-s1", "action": "click",
               "lease_epoch": 1, "request_id": "a1"}),
    );
    assert_eq!(r["result"]["ok"], json!(true));
    assert_eq!(a.pending_actions().len(), 1);
    let r = call(
        &mut a,
        6,
        "lease.preempt",
        json!({"_capability_token": HUMAN}),
    );
    assert_eq!(r["result"]["lease_epoch"], json!(2));
    assert_eq!(r["result"]["cleared_actions"], json!(1));
    assert!(a.pending_actions().is_empty());

    // 旧 epoch 动作被拒，新 epoch 允许
    let r = call(
        &mut a,
        7,
        "navigate",
        json!({"_capability_token": AGENT, "session_id": "agent-a7-s1", "url": "https://docs.rs/b",
               "lease_epoch": 1, "request_id": "n1"}),
    );
    assert_eq!(err_code(&r), ERR_FORBIDDEN);
    let r = call(
        &mut a,
        8,
        "navigate",
        json!({"_capability_token": AGENT, "session_id": "agent-a7-s1", "url": "https://docs.rs/b",
               "lease_epoch": 2, "request_id": "n2"}),
    );
    assert_eq!(r["result"]["navigated"], json!(true));

    // 失败的写操作撤销幂等占位：同一 request_id 在修复后可重试成功
    let r = call(
        &mut a,
        9,
        "navigate",
        json!({"_capability_token": AGENT, "session_id": "agent-a7-s1", "url": "https://evil.example/x",
               "lease_epoch": 2, "request_id": "retry-me"}),
    );
    assert_eq!(err_code(&r), ERR_EGRESS);
    call(
        &mut a,
        10,
        "handoff.release",
        json!({"_capability_token": HUMAN, "session_id": "agent-a7-s1"}),
    );
    call(
        &mut a,
        11,
        "policy.override",
        json!({"_capability_token": HUMAN, "session_id": "agent-a7-s1", "field": "domain_whitelist",
               "value": ["docs.rs", "evil.example"]}),
    );
    call(
        &mut a,
        12,
        "lease.acquire",
        json!({"_capability_token": AGENT, "session_id": "agent-a7-s1", "lease_epoch": 2, "request_id": "l2"}),
    );
    let r = call(
        &mut a,
        13,
        "navigate",
        json!({"_capability_token": AGENT, "session_id": "agent-a7-s1", "url": "https://evil.example/x",
               "lease_epoch": 2, "request_id": "retry-me"}),
    );
    assert_eq!(
        r["result"]["navigated"],
        json!(true),
        "retry after failure should succeed: {r}"
    );
}

#[test]
fn spool_export_desensitized_and_status() {
    let dir = std::env::temp_dir().join(format!("browserd_mcp_spool_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let tokens = default_registry(AGENT, HUMAN, "a7", &["agent-a7-s1".to_string()]);
    let mut a = Adapter::new(tokens).with_spool(&dir, "mcp-a7", 1).unwrap();

    call(
        &mut a,
        1,
        "session.create",
        json!({"_capability_token": HUMAN, "session_id": "human-s1", "lease_epoch": 1, "request_id": "c1"}),
    );
    let r = call(
        &mut a,
        2,
        "navigate",
        json!({"_capability_token": HUMAN, "session_id": "human-s1", "url": "https://docs.rs/servo?utm_source=x&token=abc123",
               "title": "Servo 文档", "text": "正文 password=hunter2 与渲染管线", "lease_epoch": 1, "request_id": "n1"}),
    );
    assert_eq!(r["result"]["navigated"], json!(true));
    let r = call(
        &mut a,
        3,
        "navigate",
        json!({"_capability_token": HUMAN, "session_id": "human-s1", "url": "https://bank.example/account",
               "title": "银行账户", "text": "余额 1000", "lease_epoch": 1, "request_id": "n2"}),
    );
    assert_eq!(r["result"]["navigated"], json!(true));

    // 段 1：visit 事件（已脱敏，CRC 正确）
    let seg1 = fs::read_to_string(dir.join("mcp-a7").join("0000000001.jsonl")).unwrap();
    let env1: Value = serde_json::from_str(seg1.lines().next().unwrap()).unwrap();
    assert_eq!(env1["kind"], json!("visit"));
    let body1 = env1["body"].as_object().unwrap();
    assert_eq!(
        env1["crc32"].as_str().unwrap(),
        zenith_ipc::crc32_hex(body1)
    );
    let text1 = body1["text"].as_str().unwrap();
    assert!(!text1.contains("hunter2"), "secret leaked: {text1}");
    assert!(text1.contains("[REDACTED]"), "{text1}");
    let url1 = body1["url"].as_str().unwrap();
    assert!(!url1.contains("utm_source"), "{url1}");
    assert!(!url1.contains("abc123"), "{url1}");
    assert_eq!(body1["actor"], json!("human"));

    // 段 2：no-archive 域 → redacted 事件（无 URL / 正文）
    let seg2 = fs::read_to_string(dir.join("mcp-a7").join("0000000002.jsonl")).unwrap();
    let env2: Value = serde_json::from_str(seg2.lines().next().unwrap()).unwrap();
    assert_eq!(env2["kind"], json!("redacted"));
    let body2 = env2["body"].as_object().unwrap();
    assert!(!body2.contains_key("url"));
    assert!(!body2.contains_key("text"));
    assert_eq!(
        env2["crc32"].as_str().unwrap(),
        zenith_ipc::crc32_hex(body2)
    );

    // spool.status
    let r = call(
        &mut a,
        4,
        "spool.status",
        json!({"_capability_token": HUMAN}),
    );
    assert_eq!(r["result"]["next_seq"], json!(3));
    assert!(r["result"]["ack"].is_null());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn memory_backpressure_and_cold_eviction() {
    let tokens = default_registry(AGENT, HUMAN, "a7", &["agent-a7-s1".to_string()]);
    let mut a = Adapter::new(tokens).with_memory_budget(1000);
    let r = call(
        &mut a,
        1,
        "session.create",
        json!({"_capability_token": HUMAN, "session_id": "s1", "lease_epoch": 1, "request_id": "c1", "bytes": 400}),
    );
    assert_eq!(r["result"]["bytes"], json!(400));
    call(
        &mut a,
        2,
        "session.create",
        json!({"_capability_token": HUMAN, "session_id": "s2", "lease_epoch": 1, "request_id": "c2", "bytes": 400}),
    );
    // 全为 AttachedVisible / HumanOwned → 背压 -32008，且不提交任何驱逐
    let r = call(
        &mut a,
        3,
        "session.create",
        json!({"_capability_token": HUMAN, "session_id": "s3", "lease_epoch": 1, "request_id": "c3", "bytes": 300}),
    );
    assert_eq!(err_code(&r), ERR_RESOURCE_EXHAUSTED);
    assert_eq!(a.arbiter.in_use(), 800);
    assert!(a.arbiter.evicted().is_empty());

    // s2 变为后台空闲（Detached-Semantic + Unowned）→ 新会话按 LRU 驱逐 s2
    a.arbiter
        .set_render("s2", RenderState::DetachedSemantic)
        .unwrap();
    a.arbiter.set_lease("s2", LeaseState::Unowned).unwrap();
    let r = call(
        &mut a,
        4,
        "session.create",
        json!({"_capability_token": HUMAN, "session_id": "s3", "lease_epoch": 1, "request_id": "c4", "bytes": 300}),
    );
    assert_eq!(r["result"]["session_id"], json!("s3"));
    assert_eq!(a.arbiter.evicted().len(), 1);
    assert_eq!(a.arbiter.evicted()[0].session_id, "s2");
    assert!(a.sessions()["s2"].evicted);

    // spool.status 带内存统计
    let r = call(
        &mut a,
        5,
        "spool.status",
        json!({"_capability_token": HUMAN}),
    );
    assert_eq!(r["result"]["memory"]["budget"], json!(1000));
    assert_eq!(r["result"]["memory"]["in_use"], json!(700));
    assert_eq!(r["result"]["memory"]["evicted"], json!(1));

    // 显式 session.evict_cold 走仲裁器
    let r = call(
        &mut a,
        6,
        "session.evict_cold",
        json!({"_capability_token": HUMAN, "session_id": "s1", "lease_epoch": 1, "request_id": "e1"}),
    );
    assert_eq!(r["result"]["evicted"]["session_id"], json!("s1"));
    assert_eq!(a.arbiter.in_use(), 300);

    // session.close 释放内存
    let r = call(
        &mut a,
        7,
        "session.close",
        json!({"_capability_token": HUMAN, "session_id": "s3", "lease_epoch": 1, "request_id": "x1"}),
    );
    assert_eq!(r["result"]["closed"], json!(true));
    assert_eq!(a.arbiter.in_use(), 0);
}

#[test]
fn semantic_tree_is_desensitized() {
    let mut a = adapter();
    call(
        &mut a,
        1,
        "session.create",
        json!({"_capability_token": HUMAN, "session_id": "human-s1", "lease_epoch": 1, "request_id": "c1"}),
    );
    let r = call(
        &mut a,
        2,
        "navigate",
        json!({"_capability_token": HUMAN, "session_id": "human-s1",
               "url": "https://docs.rs/x?token=abc123", "title": "登录 password=hunter2",
               "text": "正文 token=SECRET999 与渲染管线", "lease_epoch": 1, "request_id": "n1"}),
    );
    assert_eq!(r["result"]["navigated"], json!(true));
    let r = call(
        &mut a,
        3,
        "semantic.get_tree",
        json!({"_capability_token": HUMAN, "session_id": "human-s1"}),
    );
    let s = r.to_string();
    assert!(!s.contains("hunter2"), "title secret leaked: {s}");
    assert!(!s.contains("SECRET999"), "text secret leaked: {s}");
    assert!(s.contains("[REDACTED]"), "{s}");
    // session.list 的 title 同样脱敏
    let r = call(
        &mut a,
        4,
        "session.list",
        json!({"_capability_token": HUMAN}),
    );
    let s = r.to_string();
    assert!(!s.contains("hunter2"), "session.list leaked: {s}");
}

#[test]
fn mcp_protocol_compat() {
    let mut a = adapter();
    let r = call(&mut a, 1, "initialize", json!({}));
    assert_eq!(r["result"]["protocolVersion"], json!("2024-11-05"));
    assert_eq!(r["result"]["serverInfo"]["name"], json!("browserd-mcp"));
    // MCP 通知（无 id）不产生响应行
    let line = a
        .handle_line(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}).to_string());
    assert!(line.is_empty());

    let r = call(&mut a, 2, "tools/list", json!({}));
    let names: Vec<&str> = r["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for n in [
        "session.create",
        "navigate",
        "semantic.get_tree",
        "handoff.release",
        "lease.preempt",
        "spool.status",
    ] {
        assert!(names.contains(&n), "missing tool {n}: {names:?}");
    }

    // tools/call session.create（Human）
    let r = call(
        &mut a,
        3,
        "tools/call",
        json!({"_capability_token": HUMAN, "name": "session.create",
               "arguments": {"session_id": "human-s1", "lease_epoch": 1, "request_id": "c1"}}),
    );
    assert_eq!(r["result"]["isError"], json!(false));
    let text = r["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("human-s1"), "{text}");

    // tools/call：Agent 越权导航 → isError true
    call(
        &mut a,
        4,
        "tools/call",
        json!({"_capability_token": AGENT, "name": "session.create",
               "arguments": {"session_id": "agent-a7-s1", "agent_id": "a7", "domains": ["docs.rs"],
                             "lease_epoch": 1, "request_id": "c2"}}),
    );
    let r = call(
        &mut a,
        5,
        "tools/call",
        json!({"_capability_token": AGENT, "name": "navigate",
               "arguments": {"session_id": "agent-a7-s1", "url": "https://evil.example/x",
                             "lease_epoch": 1, "request_id": "n1"}}),
    );
    assert_eq!(r["result"]["isError"], json!(true));
    assert!(r["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("egress blocked"));

    // 伪造令牌 → isError true
    let r = call(
        &mut a,
        6,
        "tools/call",
        json!({"_capability_token": "forged", "name": "session.list", "arguments": {}}),
    );
    assert_eq!(r["result"]["isError"], json!(true));
}

#[test]
fn shm_frame_validation_and_kill_rotate() {
    let exe = PathBuf::from(env!("CARGO_BIN_EXE_browserd-mcp"));
    let worker = exe
        .parent()
        .unwrap()
        .join(format!("mock-worker{}", std::env::consts::EXE_SUFFIX));
    assert!(
        worker.is_file(),
        "mock-worker not built next to browserd-mcp: {}",
        worker.display()
    );
    let spool = std::env::temp_dir().join(format!("browserd_mcp_shm_{}", std::process::id()));
    let _ = fs::remove_dir_all(&spool);
    let pool = WorkerPool::new(WorkerSpec::new(&worker), 1, &spool, "mcp-shm", 1).unwrap();
    let tokens = default_registry(AGENT, HUMAN, "a7", &["agent-a7-s1".to_string()]);
    let mut a = Adapter::new(tokens).with_worker_pool(pool);

    call(
        &mut a,
        1,
        "session.create",
        json!({"_capability_token": HUMAN, "session_id": "human-s1", "lease_epoch": 1, "request_id": "c1"}),
    );
    call(
        &mut a,
        2,
        "navigate",
        json!({"_capability_token": HUMAN, "session_id": "human-s1", "url": "https://docs.rs/x",
               "title": "T", "text": "正文", "lease_epoch": 1, "request_id": "n1"}),
    );
    let r = call(
        &mut a,
        3,
        "semantic.get_tree",
        json!({"_capability_token": HUMAN, "session_id": "human-s1"}),
    );
    assert_eq!(r["result"]["nodes"].as_array().unwrap().len(), 2);
    assert_eq!(a.shm_violations(), 0);
    let w_before = a.sessions()["human-s1"].worker_id;

    // 违约帧：丢帧 + 安全事件，不 panic
    a.inject_shm_violation();
    let r = call(
        &mut a,
        4,
        "semantic.get_tree",
        json!({"_capability_token": HUMAN, "session_id": "human-s1"}),
    );
    assert_eq!(err_code(&r), ERR_SHM_FRAME);
    assert_eq!(a.shm_violations(), 1);
    assert_eq!(a.pool.as_ref().unwrap().rotations(), 0);

    // 连续 3 次 → 强杀轮换 Worker
    a.inject_shm_violation();
    let r = call(
        &mut a,
        5,
        "semantic.get_tree",
        json!({"_capability_token": HUMAN, "session_id": "human-s1"}),
    );
    assert_eq!(err_code(&r), ERR_SHM_FRAME);
    a.inject_shm_violation();
    let r = call(
        &mut a,
        6,
        "semantic.get_tree",
        json!({"_capability_token": HUMAN, "session_id": "human-s1"}),
    );
    assert_eq!(err_code(&r), ERR_SHM_FRAME);
    assert_eq!(a.shm_violations(), 3);
    assert_eq!(a.pool.as_ref().unwrap().rotations(), 1);
    assert_eq!(a.pool.as_ref().unwrap().gaps(), &[(1, 1, 1)]);
    assert_ne!(a.sessions()["human-s1"].worker_id, w_before);

    // 轮换后正常帧恢复
    let r = call(
        &mut a,
        7,
        "semantic.get_tree",
        json!({"_capability_token": HUMAN, "session_id": "human-s1"}),
    );
    assert_eq!(r["result"]["nodes"].as_array().unwrap().len(), 2);
    let _ = fs::remove_dir_all(&spool);
}

#[test]
fn worker_pool_integration() {
    let exe = PathBuf::from(env!("CARGO_BIN_EXE_browserd-mcp"));
    let worker = exe
        .parent()
        .unwrap()
        .join(format!("mock-worker{}", std::env::consts::EXE_SUFFIX));
    assert!(
        worker.is_file(),
        "mock-worker not built next to browserd-mcp: {}",
        worker.display()
    );
    let spool = std::env::temp_dir().join(format!("browserd_mcp_pool_{}", std::process::id()));
    let _ = fs::remove_dir_all(&spool);
    let pool = WorkerPool::new(WorkerSpec::new(&worker), 1, &spool, "mcp-pool", 1).unwrap();
    let tokens = default_registry(AGENT, HUMAN, "a7", &["agent-a7-s1".to_string()]);
    let mut a = Adapter::new(tokens).with_worker_pool(pool);

    // session.create 取 Worker（预热备用池优先）
    let r = call(
        &mut a,
        1,
        "session.create",
        json!({"_capability_token": HUMAN, "session_id": "human-s1", "lease_epoch": 1, "request_id": "c1"}),
    );
    let w1 = r["result"]["worker_id"].as_u64().unwrap();
    assert_eq!(a.pool.as_ref().unwrap().active().len(), 1);
    assert_eq!(a.pool.as_ref().unwrap().spare_count(), 0);

    // session.close 关闭 Worker
    let r = call(
        &mut a,
        2,
        "session.close",
        json!({"_capability_token": HUMAN, "session_id": "human-s1", "lease_epoch": 1, "request_id": "x1"}),
    );
    assert_eq!(r["result"]["closed"], json!(true));
    assert_eq!(a.pool.as_ref().unwrap().active().len(), 0);

    // 再建会话 → 现 spawn 新 Worker
    let r = call(
        &mut a,
        3,
        "session.create",
        json!({"_capability_token": HUMAN, "session_id": "human-s2", "lease_epoch": 1, "request_id": "c2"}),
    );
    let w2 = r["result"]["worker_id"].as_u64().unwrap();
    assert_ne!(w1, w2);

    // lease.preempt → 轮换 Worker（写 GAP_MARKER、epoch 递增）
    let r = call(
        &mut a,
        4,
        "lease.preempt",
        json!({"_capability_token": HUMAN}),
    );
    assert_eq!(r["result"]["lease_epoch"], json!(2));
    let rotated = r["result"]["rotated_workers"].as_array().unwrap();
    assert_eq!(rotated.len(), 1);
    assert_eq!(rotated[0]["session_id"], json!("human-s2"));
    assert_eq!(rotated[0]["epoch"], json!(2));
    let pool = a.pool.as_ref().unwrap();
    assert_eq!(pool.rotations(), 1);
    assert_eq!(pool.gaps(), &[(1, 1, 1)]);

    // spool.status 带 workers 统计
    let r = call(
        &mut a,
        5,
        "spool.status",
        json!({"_capability_token": HUMAN}),
    );
    assert_eq!(r["result"]["workers"]["active"], json!(1));
    assert_eq!(r["result"]["workers"]["rotations"], json!(1));
    assert_eq!(r["result"]["workers"]["gaps"], json!(1));

    // evict_cold 关闭 Worker
    let r = call(
        &mut a,
        6,
        "session.evict_cold",
        json!({"_capability_token": HUMAN, "session_id": "human-s2", "lease_epoch": 2, "request_id": "e1"}),
    );
    assert_eq!(r["result"]["evicted"]["session_id"], json!("human-s2"));
    assert_eq!(a.pool.as_ref().unwrap().active().len(), 0);
    let _ = fs::remove_dir_all(&spool);
}

#[test]
fn session_list_agent_only_sees_whitelisted() {
    let mut a = adapter();
    call(
        &mut a,
        1,
        "session.create",
        json!({"_capability_token": HUMAN, "session_id": "human-s1", "lease_epoch": 1, "request_id": "c1"}),
    );
    call(
        &mut a,
        2,
        "session.create",
        json!({"_capability_token": AGENT, "session_id": "agent-a7-s1", "agent_id": "a7",
               "lease_epoch": 1, "request_id": "c2"}),
    );
    let r = call(
        &mut a,
        3,
        "session.list",
        json!({"_capability_token": AGENT}),
    );
    let list = r["result"]["sessions"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["session_id"], json!("agent-a7-s1"));
    let r = call(
        &mut a,
        4,
        "session.list",
        json!({"_capability_token": HUMAN}),
    );
    assert_eq!(r["result"]["sessions"].as_array().unwrap().len(), 2);
}
