//! chaos-suite — Gate 3 第 2 项：系统级自动化混沌回归套件（本机可验证部分）。
//!
//! 场景：
//! 1. `shm_violation`：违约子进程在 `SlotReady` 后改写共享页 → 丢帧 + 安全事件 + 连续 N 次强杀信号；
//! 2. `worker_kill_rotate`：真实 `mock-worker` 子进程强杀轮换 → `producer_epoch` 递增 + `GAP_MARKER`；
//! 3. `arbiter_high_memory_stress`：高内存并发请求 → 租约感知 LRU 冷驱逐 + `ResourceExhausted` 背压；
//! 4. `lease_preempt_and_idempotency`：`lease.preempt` 递增 epoch、旧 epoch 拒绝、写操作幂等重放。
//!
//! 用法：`chaos-suite [--worker <mock-worker 路径>] [--spool <临时目录>]`

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{json, Map, Value};
use zenith_arbiter::{ArbiterError, EvictedSessionRecord, LeaseState, MemoryArbiter, RenderState};
use zenith_ipc::{AclError, CapabilityToken, ControlPlane, RpcRequest, SpoolWriter, TokenRegistry};
use zenith_pool::{WorkerPool, WorkerSpec};
use zenith_shm::{FrameError, FrameValidator, SecurityEvent, SharedSlots, Slot};

fn main() -> ExitCode {
    let mut worker: Option<PathBuf> = None;
    let mut spool: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--worker" => worker = args.next().map(PathBuf::from),
            "--spool" => spool = args.next().map(PathBuf::from),
            other => {
                eprintln!("chaos-suite: unknown argument: {other}");
                return ExitCode::from(2);
            }
        }
    }
    let worker = worker.unwrap_or_else(default_worker_path);
    let spool = spool.unwrap_or_else(|| {
        std::env::temp_dir().join(format!("chaos-suite-spool-{}", std::process::id()))
    });

    let scenarios: Vec<(&str, Result<String, String>)> = vec![
        ("shm_violation", scenario_shm_violation()),
        (
            "worker_kill_rotate",
            scenario_worker_kill_rotate(&worker, &spool),
        ),
        ("arbiter_high_memory_stress", scenario_arbiter_stress()),
        ("lease_preempt_and_idempotency", scenario_lease_preempt()),
        ("spool_crc_gating", scenario_spool_crc_gating(&spool)),
    ];
    let total = scenarios.len();
    let mut passed = 0usize;
    println!(
        "chaos-suite: {total} scenarios (worker={})",
        worker.display()
    );
    for (name, result) in &scenarios {
        match result {
            Ok(detail) => {
                passed += 1;
                println!("[PASS] {name}: {detail}");
            }
            Err(err) => println!("[FAIL] {name}: {err}"),
        }
    }
    let _ = std::fs::remove_dir_all(&spool);
    println!("chaos-suite: {passed}/{total} PASS");
    if passed == total {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn default_worker_path() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("chaos-suite"));
    let dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    dir.join(format!("mock-worker{}", std::env::consts::EXE_SUFFIX))
}

fn scenario_shm_violation() -> Result<String, String> {
    let mut slots = SharedSlots::new();
    let mut v = FrameValidator::new(0x5eed, 3);
    slots
        .write_slot(Slot::A, b"frame-1", 0x5eed)
        .map_err(|e| format!("{e:?}"))?;
    slots.tamper_slot(Slot::A, 0, b'X');
    match v.accept(&mut slots, Slot::A) {
        Err(FrameError::CrcMismatch { .. }) => {}
        other => return Err(format!("expected CrcMismatch, got {other:?}")),
    }
    // 正常帧清零连续失败计数
    slots
        .write_slot(Slot::A, b"good", 0x5eed)
        .map_err(|e| format!("{e:?}"))?;
    v.accept(&mut slots, Slot::A)
        .map_err(|e| format!("{e:?}"))?;
    if v.consecutive_failures() != 0 {
        return Err("good frame did not reset consecutive failures".into());
    }
    // 连续 3 次违约 → 强杀信号
    for _ in 0..3 {
        slots
            .write_slot(Slot::A, b"frame", 0x5eed)
            .map_err(|e| format!("{e:?}"))?;
        slots.tamper_slot(Slot::A, 0, b'!');
        let _ = v.accept(&mut slots, Slot::A);
    }
    if !v.take_kill_signal() {
        return Err("kill signal not raised after 3 consecutive violations".into());
    }
    let dropped = v
        .events()
        .iter()
        .filter(|e| matches!(e, SecurityEvent::FrameDropped { .. }))
        .count();
    Ok(format!(
        "tamper-after-ready dropped without panic; {dropped} FrameDropped events; kill signal raised after 3 consecutive failures"
    ))
}

fn scenario_worker_kill_rotate(worker: &Path, spool: &Path) -> Result<String, String> {
    let _ = std::fs::remove_dir_all(spool);
    let spec = WorkerSpec::new(worker);
    let mut pool = WorkerPool::new(spec, 1, spool, "chaos-stream", 1).map_err(|e| e.to_string())?;
    let (w1, e1) = pool.acquire().map_err(|e| e.to_string())?;
    if e1 != 1 {
        return Err(format!("expected epoch 1, got {e1}"));
    }
    pool.emit(w1, "visit", visit_body("n-chaos-1", "混沌", 1))
        .map_err(|e| e.to_string())?;
    let (w2, e2) = pool.kill_and_rotate(w1).map_err(|e| e.to_string())?;
    if e2 != 2 {
        return Err(format!("expected epoch 2 after rotate, got {e2}"));
    }
    pool.emit(w2, "visit", visit_body("n-chaos-2", "新纪元", 2))
        .map_err(|e| e.to_string())?;

    let mut kinds: Vec<String> = Vec::new();
    let mut gap_ok = false;
    for entry in std::fs::read_dir(spool.join("chaos-stream")).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        for line in text.lines() {
            let env: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
            let body = env["body"].as_object().ok_or("body is not an object")?;
            if env["crc32"].as_str() != Some(zenith_ipc::crc32_hex(body).as_str()) {
                return Err("crc mismatch in spool".into());
            }
            if env["kind"] == "gap_marker" {
                gap_ok = env["producer_epoch"] == 1
                    && env["body"]["from_seq"] == 2
                    && env["body"]["to_seq"] == 2;
            }
            kinds.push(format!(
                "{}:e{}:s{}",
                env["kind"].as_str().unwrap_or(""),
                env["producer_epoch"],
                env["event_seq"]
            ));
        }
    }
    if !gap_ok {
        return Err(format!("gap_marker missing or wrong: {kinds:?}"));
    }
    if pool.gaps() != [(1, 2, 2)] {
        return Err(format!("gaps={:?}", pool.gaps()));
    }
    pool.shutdown();
    Ok(format!(
        "epoch 1→2, gaps={:?}, spool events={kinds:?}",
        pool.gaps()
    ))
}

fn visit_body(node_id: &str, title: &str, lease_epoch: u64) -> Map<String, Value> {
    let mut body = Map::new();
    body.insert("node_id".into(), json!(node_id));
    body.insert("url".into(), json!(format!("https://docs.rs/{node_id}")));
    body.insert("title".into(), json!(title));
    body.insert("text".into(), json!("内容子进程池强杀轮换与 GAP_MARKER"));
    body.insert("actor".into(), json!("agent:a7"));
    body.insert("lease_epoch".into(), json!(lease_epoch));
    body
}

fn scenario_arbiter_stress() -> Result<String, String> {
    let budget = 10_000u64;
    let mut arb = MemoryArbiter::new(budget);
    let mut state = 12345u64;
    let mut next = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) as usize
    };
    let mut backpressure = 0usize;
    let mut evictions = 0usize;
    let mut created = 0usize;
    for i in 0..500 {
        let bytes = 100 + (next() % 400) as u64;
        let record = EvictedSessionRecord {
            session_id: format!("s{i}"),
            url: format!("https://docs.rs/s{i}"),
            scroll_x: 0.0,
            scroll_y: 0.0,
            viewport_w: 1280,
            viewport_h: 800,
            dpr: 2.0,
            page_zoom: 1.0,
            storage_partition: "p".into(),
            causal_parent: None,
        };
        let render = match next() % 4 {
            0 => RenderState::AttachedVisible,
            1 => RenderState::DetachedSemantic,
            2 => RenderState::FrozenSuspended,
            _ => RenderState::DetachedSemantic,
        };
        let lease = match next() % 4 {
            0 => LeaseState::HumanOwned,
            1 => LeaseState::AgentOwned {
                agent_id: "a7".into(),
            },
            2 => LeaseState::HandoffSuspended {
                reason: "egress".into(),
            },
            _ => LeaseState::Unowned,
        };
        let evicted_before = arb.evicted().len();
        match arb.request_new_session(record, render, lease, bytes) {
            Ok(()) => {
                created += 1;
                evictions += arb.evicted().len() - evicted_before;
            }
            Err(ArbiterError::ResourceExhausted { .. }) => backpressure += 1,
            Err(e) => return Err(format!("unexpected error: {e:?}")),
        }
        if arb.in_use() > budget {
            return Err(format!("in_use {} > budget {budget}", arb.in_use()));
        }
        let ids: Vec<String> = arb
            .sessions()
            .map(|s| s.record.session_id.clone())
            .collect();
        if !ids.is_empty() {
            let id = ids[next() % ids.len()].clone();
            let _ = arb.touch(&id);
            if next() % 5 == 0 {
                let _ = arb.set_render(&id, RenderState::DetachedSemantic);
                let _ = arb.set_lease(&id, LeaseState::Unowned);
            }
        }
    }
    if backpressure == 0 {
        return Err("expected some backpressure under stress".into());
    }
    if evictions == 0 {
        return Err("expected some LRU evictions under stress".into());
    }
    Ok(format!(
        "500 requests: created={created} evicted={evictions} backpressure={backpressure} in_use={}/{}",
        arb.in_use(),
        budget
    ))
}

fn scenario_spool_crc_gating(spool: &Path) -> Result<String, String> {
    let root = spool.join("spool-crc");
    let _ = std::fs::remove_dir_all(&root);
    let mut writer = SpoolWriter::new(&root, "chaos-spool", 1).map_err(|e| e.to_string())?;
    let mut body = Map::new();
    body.insert("node_id".into(), json!("n-spool-1"));
    body.insert("url".into(), json!("https://docs.rs/spool"));
    body.insert("title".into(), json!("Spool 校验"));
    body.insert("text".into(), json!("CRC 与 ack 水位"));
    body.insert("actor".into(), json!("human"));
    body.insert("lease_epoch".into(), json!(1));
    writer
        .append("visit", body.clone())
        .map_err(|e| e.to_string())?;
    let mut body2 = body.clone();
    body2.insert("node_id".into(), json!("n-spool-2"));
    writer.append("visit", body2).map_err(|e| e.to_string())?;

    // 读回段文件并校验 CRC
    let mut lines: Vec<Value> = Vec::new();
    for entry in std::fs::read_dir(root.join("chaos-spool")).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        for l in text.lines() {
            lines.push(serde_json::from_str(l).map_err(|e| e.to_string())?);
        }
    }
    if lines.len() != 2 {
        return Err(format!("expected 2 envelopes, got {}", lines.len()));
    }
    for env in &lines {
        let b = env["body"].as_object().ok_or("body is not an object")?;
        if env["crc32"].as_str() != Some(zenith_ipc::crc32_hex(b).as_str()) {
            return Err("crc mismatch in spool".into());
        }
    }
    // 模拟消费侧检测到被篡改的 body（CRC 不匹配）
    let mut tampered = lines[0]["body"].as_object().unwrap().clone();
    tampered.insert("text".into(), json!("被篡改的正文"));
    if lines[0]["crc32"].as_str() == Some(zenith_ipc::crc32_hex(&tampered).as_str()) {
        return Err("tampered body should not match original crc".into());
    }
    // 写 ack 水位并读回
    let ack_dir = root.join("ack");
    std::fs::create_dir_all(&ack_dir).map_err(|e| e.to_string())?;
    std::fs::write(
        ack_dir.join("chaos-spool.ack"),
        r#"{"stream_id":"chaos-spool","producer_epoch":1,"event_seq":2}"#,
    )
    .map_err(|e| e.to_string())?;
    let ack = SpoolWriter::read_ack(&root, "chaos-spool");
    if ack != Some((1, 2)) {
        return Err(format!("ack mismatch: {ack:?}"));
    }
    Ok(format!(
        "2 envelopes CRC ok; tampered body detected; ack watermark={ack:?}"
    ))
}

fn scenario_lease_preempt() -> Result<String, String> {
    let mut reg = TokenRegistry::new();
    reg.issue("human", CapabilityToken::Human);
    reg.issue(
        "agent",
        CapabilityToken::Agent {
            agent_id: "a7".into(),
            whitelist_sessions: HashSet::from(["s1".to_string()]),
        },
    );
    let human = reg.resolve("human").unwrap().clone();
    let agent = reg.resolve("agent").unwrap().clone();
    let mut cp = ControlPlane::new();
    let req = |method: &str, params: Value| RpcRequest {
        jsonrpc: "2.0".into(),
        id: json!(1),
        method: method.into(),
        params,
    };
    let w = json!({"session_id":"s1","lease_epoch":1,"request_id":"r1"});
    cp.authorize_and_record(&agent, &req("navigate", w.clone()))
        .map_err(|e| format!("{e:?}"))?;
    let replay = cp
        .authorize_and_record(&agent, &req("navigate", w.clone()))
        .map_err(|e| format!("{e:?}"))?;
    if replay.is_none() {
        return Err("expected idempotent replay".into());
    }
    cp.authorize_and_record(&human, &req("lease.preempt", json!({})))
        .map_err(|e| format!("{e:?}"))?;
    if cp.lease_epoch != 2 {
        return Err(format!("expected epoch 2, got {}", cp.lease_epoch));
    }
    let stale = cp.authorize_and_record(&agent, &req("navigate", w));
    if !matches!(stale, Err(AclError::StaleLeaseEpoch { .. })) {
        return Err(format!("expected StaleLeaseEpoch, got {stale:?}"));
    }
    let w2 = json!({"session_id":"s1","lease_epoch":2,"request_id":"r2"});
    cp.authorize_and_record(&agent, &req("navigate", w2))
        .map_err(|e| format!("{e:?}"))?;
    Ok(format!(
        "idempotent replay ok; lease.preempt → epoch 2; stale epoch rejected; new epoch accepted; action_log={}",
        cp.action_log.len()
    ))
}
