//! Gate 1 · G1/G2/G4/G5 机器可判 0/1 测试。

use std::collections::HashSet;

use serde_json::{json, Value};
use zenith_ipc::{
    canonical_url, crc32_hex, filter_page, mask_secrets, ControlPlane, DesensitizePolicy, DomField,
    SpoolDisposition, SpoolWriter, TokenRegistry,
};

fn req(method: &str, params: Value) -> zenith_ipc::RpcRequest {
    zenith_ipc::RpcRequest {
        jsonrpc: "2.0".into(),
        id: json!(1),
        method: method.into(),
        params,
    }
}

fn agent_token() -> zenith_ipc::CapabilityToken {
    zenith_ipc::CapabilityToken::Agent {
        agent_id: "a7".into(),
        whitelist_sessions: HashSet::from(["s-allowed".to_string()]),
    }
}

#[test]
fn g1_acl_matrix() {
    let mut reg = TokenRegistry::new();
    reg.issue("human-secret", zenith_ipc::CapabilityToken::Human);
    reg.issue("agent-secret", agent_token());
    reg.issue("graph-secret", zenith_ipc::CapabilityToken::Graph);
    let human = reg.resolve("human-secret").unwrap();
    let agent = reg.resolve("agent-secret").unwrap();
    let graph = reg.resolve("graph-secret").unwrap();
    let write = json!({"session_id":"s-allowed","lease_epoch":1,"request_id":"r1"});

    // Human：契约二所有方法域允许（每次使用当前 lease_epoch）
    let mut cp = ControlPlane::new();
    for m in [
        "presentation.attach",
        "lease.preempt",
        "session.create",
        "navigate",
        "step_action",
        "semantic.get_tree",
        "session.list",
        "policy.set_session",
    ] {
        let params =
            json!({"session_id":"s-allowed","lease_epoch":cp.lease_epoch,"request_id":"r1"});
        assert!(
            cp.authorize_and_record(human, &req(m, params)).is_ok(),
            "human {m}"
        );
    }
    // Agent：只读允许；白名单内写允许；白名单外写拒绝；Human 专属拒绝
    let mut cp = ControlPlane::new();
    assert!(cp
        .authorize_and_record(agent, &req("semantic.get_tree", write.clone()))
        .is_ok());
    assert!(cp
        .authorize_and_record(agent, &req("session.list", write.clone()))
        .is_ok());
    assert!(cp
        .authorize_and_record(agent, &req("navigate", write.clone()))
        .is_ok());
    for m in [
        "presentation.attach",
        "lease.preempt",
        "policy.set_session",
        "session.evict_cold",
        "policy.override",
        "handoff.release",
    ] {
        assert!(
            cp.authorize_and_record(agent, &req(m, write.clone()))
                .is_err(),
            "agent {m} must deny"
        );
    }
    let outside = json!({"session_id":"s-other","lease_epoch":1,"request_id":"r2"});
    assert!(cp
        .authorize_and_record(agent, &req("navigate", outside))
        .is_err());
    // Graph：一律拒绝
    assert!(cp
        .authorize_and_record(graph, &req("semantic.get_tree", write.clone()))
        .is_err());
    assert!(cp
        .authorize_and_record(graph, &req("session.list", write.clone()))
        .is_err());
    // 无令牌/伪造令牌：拒绝
    assert!(reg.resolve("forged").is_none());
}

#[test]
fn g2_write_triplet_lease_epoch_and_idempotency() {
    let human = zenith_ipc::CapabilityToken::Human;
    let mut cp = ControlPlane::new();
    // 缺字段 / 错 epoch 拒绝
    assert!(cp
        .authorize_and_record(&human, &req("navigate", json!({"session_id":"s1"})))
        .is_err());
    assert!(cp
        .authorize_and_record(
            &human,
            &req(
                "navigate",
                json!({"session_id":"s1","lease_epoch":99,"request_id":"r1"})
            )
        )
        .is_err());

    let w = json!({"session_id":"s1","lease_epoch":1,"request_id":"r1"});
    assert_eq!(
        cp.authorize_and_record(&human, &req("navigate", w.clone()))
            .unwrap(),
        None
    );
    // 同一三元组在滑动窗口内幂等重放（Ok(Some(..)) 不重复执行）
    assert!(cp
        .authorize_and_record(&human, &req("navigate", w.clone()))
        .unwrap()
        .is_some());
    assert_eq!(cp.action_log.len(), 1);

    // 抢占递增 epoch，旧 epoch 动作在提交边界被拒
    let new_epoch = cp.lease_preempt();
    assert_eq!(new_epoch, 2);
    assert!(cp
        .authorize_and_record(&human, &req("navigate", w))
        .is_err());
    let w2 = json!({"session_id":"s1","lease_epoch":2,"request_id":"r2"});
    assert_eq!(
        cp.authorize_and_record(&human, &req("navigate", w2))
            .unwrap(),
        None
    );
    assert_eq!(cp.action_log.last().unwrap().1, 2);
}

#[test]
fn g4_desensitization_and_privacy_domains() {
    let policy = DesensitizePolicy::with_defaults();
    assert_eq!(
        canonical_url(
            "HTTPS://Bank.Example/Path?utm_source=x&b=2&token=abc&a=1#frag",
            &policy.sensitive_query_params
        ),
        "https://bank.example/Path?a=1&b=2"
    );
    assert!(
        mask_secrets("password=hunter2 sk-TESTSECRET999 4111111111111111").contains("[REDACTED]")
    );
    let d = mask_secrets("password=hunter2 sk-TESTSECRET999 4111111111111111");
    for bad in ["hunter2", "TESTSECRET999", "4111111111111111"] {
        assert!(!d.contains(bad));
    }
    let fields = [
        DomField {
            input_type: "password".into(),
            autocomplete: "current-password".into(),
            value: "SuperSecret".into(),
        },
        DomField {
            input_type: "text".into(),
            autocomplete: "cc-number".into(),
            value: "4111111111111111".into(),
        },
    ];
    let normal = filter_page(
        &policy,
        "n1",
        "https://example.org/p?a=1",
        "安全页",
        "pwd=SuperSecret card=4111111111111111 note=ok",
        &fields,
        Some("sha256:abc".into()),
        None,
        "human",
        1,
    );
    let SpoolDisposition::Visit { text, .. } = normal else {
        panic!("expected Visit")
    };
    for bad in ["SuperSecret", "4111111111111111"] {
        assert!(!text.contains(bad), "leaked {bad}");
    }
    assert!(text.contains("note=ok"));

    let no_archive = filter_page(
        &policy,
        "n2",
        "https://bank.example/private",
        "私密",
        "正文",
        &[],
        None,
        Some("n1".into()),
        "human",
        1,
    );
    assert_eq!(
        no_archive,
        SpoolDisposition::Redacted {
            node_id: "n2".into(),
            parent: Some("n1".into())
        }
    );

    let meta = filter_page(
        &policy,
        "n3",
        "https://secret.example/doc?token=xyz&b=2&a=1",
        "标题",
        "正文",
        &[],
        None,
        Some("n1".into()),
        "human",
        1,
    );
    assert_eq!(
        meta,
        SpoolDisposition::MetadataOnly {
            node_id: "n3".into(),
            url: "https://secret.example/doc?a=1&b=2".into(),
            parent: Some("n1".into()),
        }
    );
}

#[test]
fn mask_secrets_matrix() {
    let cases = [
        ("password=hunter2", "hunter2", "password=[REDACTED]"),
        ("Password: hunter2", "hunter2", "Password: [REDACTED]"),
        ("token=abc123", "abc123", "token=[REDACTED]"),
        (
            "Authorization: Bearer eyJhbGciOi.payload.sig",
            "eyJhbGciOi",
            "Bearer [REDACTED]",
        ),
        ("key sk-TESTSECRET999 end", "TESTSECRET999", "[REDACTED]"),
        (
            "card 4111 1111 1111 1111 ok",
            "4111 1111 1111 1111",
            "[REDACTED_CARD]",
        ),
        ("password=\"hunter2\"", "hunter2", "password=[REDACTED]"),
        ("token: 'abc123'", "abc123", "token: [REDACTED]"),
        ("secret=topsecret42", "topsecret42", "secret=[REDACTED]"),
        (
            "api_key=sk-live-12345678",
            "live-12345678",
            "api_key=[REDACTED]",
        ),
        (
            "access_token=at123456789",
            "at123456789",
            "access_token=[REDACTED]",
        ),
        (
            "Authorization: Basic dXNlcjpwYXNz",
            "dXNlcjpwYXNz",
            "Basic [REDACTED]",
        ),
        (
            "jwt eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.abcdef123456",
            "eyJzdWIiOiIxMjM0NTY3ODkwIn0",
            "[REDACTED_JWT]",
        ),
        (
            "mail alice@example.com now",
            "alice@example.com",
            "[REDACTED_EMAIL]",
        ),
        ("call 13812345678 now", "13812345678", "[REDACTED_PHONE]"),
        (
            "see https://x.org/p?token=abc123&keep=1",
            "abc123",
            "token=[REDACTED]",
        ),
        (
            "https://x.org/cb?access_token=zz99token&x=1",
            "zz99token",
            "access_token=[REDACTED]",
        ),
        (
            "password=hunter2\nnext line stays",
            "hunter2",
            "password=[REDACTED]",
        ),
        (
            "bearer abc.def-ghi_123",
            "abc.def-ghi_123",
            "bearer [REDACTED]",
        ),
        (
            "备注 password=hunter2 结束",
            "hunter2",
            "password=[REDACTED]",
        ),
        (
            "refresh_token=rt123456",
            "rt123456",
            "refresh_token=[REDACTED]",
        ),
        (
            "client_secret=cs123456",
            "cs123456",
            "client_secret=[REDACTED]",
        ),
        (
            "Cookie: sessionid=abc123; theme=dark",
            "sessionid=abc123",
            "Cookie: [REDACTED]",
        ),
    ];
    for (input, secret, expected) in cases {
        let masked = mask_secrets(input);
        assert!(!masked.contains(secret), "leaked {secret} in {masked}");
        assert!(masked.contains(expected), "expected {expected} in {masked}");
    }
    let multi = mask_secrets("password=hunter2\nnext line stays");
    assert!(multi.contains("next line stays"), "over-masked: {multi}");
    assert!(multi.contains("password=[REDACTED]"), "got: {multi}");
    let plain = "hello world 你好 12345";
    assert_eq!(mask_secrets(plain), plain);
    let policy = DesensitizePolicy::with_defaults();
    assert_eq!(
        canonical_url(
            "https://example.org/p?utm_campaign=x&session=s1&keep=1#frag",
            &policy.sensitive_query_params
        ),
        "https://example.org/p?keep=1"
    );
}

#[test]
fn g3a_session_policy_downpass_and_trusted_input_sealing() {
    use zenith_ipc::{SessionPolicy, TrustedInputValue};
    let agent = SessionPolicy::agent_restricted(
        "agent-a7-s1",
        ["docs.rs".to_string(), "servo.org".to_string()],
    );
    assert!(agent.domain_allowed("DOCS.RS"));
    assert!(!agent.domain_allowed("bank.example"));
    assert!(!agent.trusted_input_enabled);
    assert!(agent.allow_agent_owned_lease);
    let human = SessionPolicy::human_default("human-s1");
    assert!(human.trusted_input_enabled && human.domain_allowed("any.example"));

    let secret = TrustedInputValue::new("SuperSecretPassword123");
    assert_eq!(format!("{secret:?}"), "[TRUSTED_INPUT]");
    assert_eq!(format!("{secret}"), "[TRUSTED_INPUT]");
    assert_eq!(secret.as_secret_bytes(), b"SuperSecretPassword123");
}

#[test]
fn g5_rust_spool_writer_crc32_and_gap() {
    let dir = std::env::temp_dir().join(format!("zenith_ipc_g5_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut w = SpoolWriter::new(&dir, "sv-gate1", 1).unwrap();
    let mut b1 = serde_json::Map::new();
    b1.insert("node_id".into(), json!("n-sv1-000001"));
    b1.insert("url".into(), json!("https://servo.local.test/a"));
    b1.insert("title".into(), json!("Gate 1 真实 Spool"));
    b1.insert("text".into(), json!("zenith-ipc Rust 写入器 CRC32 契约四"));
    b1.insert("actor".into(), json!("human"));
    b1.insert("lease_epoch".into(), json!(1));
    let seg1 = w.append("visit", b1.clone()).unwrap();
    assert!(seg1.ends_with("0000000001.jsonl"));

    w.append_gap(2, 2).unwrap(); // seq=3 写 gap_marker
    let mut b4 = serde_json::Map::new();
    b4.insert("node_id".into(), json!("n-sv1-000004"));
    b4.insert("url".into(), json!("https://servo.local.test/b"));
    b4.insert("parent".into(), json!("n-sv1-000001"));
    b4.insert("edge_type".into(), json!("LINK_CLICK"));
    let seg4 = w.append("visit", b4).unwrap();
    assert!(seg4.ends_with("0000000003.jsonl"));

    // 校验每行 Envelope 的 CRC32 与规范序列化
    for seg in [seg1, seg4, dir.join("sv-gate1/0000000002.jsonl")] {
        for line in std::fs::read_to_string(&seg).unwrap().lines() {
            let env: Value = serde_json::from_str(line).unwrap();
            let body = env["body"].as_object().unwrap();
            assert_eq!(env["crc32"].as_str().unwrap(), crc32_hex(body));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
