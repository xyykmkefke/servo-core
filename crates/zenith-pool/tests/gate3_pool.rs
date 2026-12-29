//! Gate 3 · 内容子进程池强杀轮换 + GAP_MARKER 集成测试。

use std::fs;
use std::path::PathBuf;

use serde_json::{json, Map, Value};
use zenith_pool::{WorkerPool, WorkerSpec};

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("zenith_pool_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn visit_body(node_id: &str, title: &str) -> Map<String, Value> {
    let mut body = Map::new();
    body.insert("node_id".into(), json!(node_id));
    body.insert("url".into(), json!(format!("https://docs.rs/{node_id}")));
    body.insert("title".into(), json!(title));
    body.insert("text".into(), json!("内容子进程池与强杀轮换"));
    body.insert("actor".into(), json!("agent:a7"));
    body.insert("lease_epoch".into(), json!(1));
    body
}

#[test]
fn kill_and_rotate_bumps_epoch_and_writes_gap_marker() {
    let base = tmp("rotate");
    let spool = base.join("spool");
    let spec = WorkerSpec::new(env!("CARGO_BIN_EXE_mock-worker"));
    let mut pool = WorkerPool::new(spec, 1, &spool, "wv-pool", 1).unwrap();
    assert_eq!(pool.spare_count(), 1);

    let (w1, e1) = pool.acquire().unwrap();
    assert_eq!(e1, 1);
    assert_eq!(pool.spare_count(), 0);
    // 备用池耗尽后再 acquire → 现 spawn
    let (w2, e2) = pool.acquire().unwrap();
    assert_eq!(e2, 1);
    assert_ne!(w1, w2);

    // epoch 1 写一条 visit（seq 1）
    let seq = pool
        .emit(w1, "visit", visit_body("n-pool-1", "池"))
        .unwrap();
    assert_eq!(seq, 1);

    // 强杀 w1 → 轮换：epoch 2，旧 epoch 未消费区间写 GAP_MARKER
    let (w3, e3) = pool.kill_and_rotate(w1).unwrap();
    assert_eq!(e3, 2);
    assert_eq!(pool.epoch(), 2);
    assert_eq!(pool.rotations(), 1);
    assert_eq!(pool.gaps(), &[(1, 2, 2)]);
    assert!(pool.active().iter().all(|w| w.id != w1));
    assert!(pool.active().iter().any(|w| w.id == w3));

    // 新 epoch 写事件（seq 1）
    let seq2 = pool
        .emit(w3, "visit", visit_body("n-pool-2", "新纪元"))
        .unwrap();
    assert_eq!(seq2, 1);

    // 读 spool 全部行：visit(epoch1,seq1)、gap_marker(epoch1,seq2)、visit(epoch2,seq1)
    let mut lines: Vec<Value> = Vec::new();
    for entry in fs::read_dir(spool.join("wv-pool")).unwrap() {
        let text = fs::read_to_string(entry.unwrap().path()).unwrap();
        for l in text.lines() {
            lines.push(serde_json::from_str(l).unwrap());
        }
    }
    assert!(lines
        .iter()
        .any(|e| e["kind"] == "visit" && e["producer_epoch"] == 1 && e["event_seq"] == 1));
    let gap = lines
        .iter()
        .find(|e| e["kind"] == "gap_marker")
        .expect("gap_marker written");
    assert_eq!(gap["producer_epoch"], 1);
    assert_eq!(gap["body"]["from_seq"], 2);
    assert_eq!(gap["body"]["to_seq"], 2);
    assert!(lines
        .iter()
        .any(|e| e["kind"] == "visit" && e["producer_epoch"] == 2 && e["event_seq"] == 1));
    // 每条 Envelope 的 CRC32 与 body 一致
    for e in &lines {
        let body = e["body"].as_object().unwrap();
        assert_eq!(e["crc32"].as_str().unwrap(), zenith_ipc::crc32_hex(body));
    }

    pool.shutdown();
    assert!(pool.active().is_empty());
    assert_eq!(pool.spare_count(), 0);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn rotate_uses_prewarmed_spare_with_new_epoch() {
    let base = tmp("spare");
    let spool = base.join("spool");
    let spec = WorkerSpec::new(env!("CARGO_BIN_EXE_mock-worker"));
    let mut pool = WorkerPool::new(spec, 2, &spool, "wv-spare", 5).unwrap();
    assert_eq!(pool.spare_count(), 2);
    let (w1, e1) = pool.acquire().unwrap();
    assert_eq!(e1, 5);
    assert_eq!(pool.spare_count(), 1);
    // 轮换直接取备用池（备用池 1 → 0），epoch 6
    let (w2, e2) = pool.kill_and_rotate(w1).unwrap();
    assert_eq!(e2, 6);
    assert_eq!(pool.spare_count(), 0);
    assert_ne!(w1, w2);
    assert_eq!(pool.gaps(), &[(5, 1, 1)]);
    pool.shutdown();
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn real_content_pool_discovers_registry_and_rotates_with_gap_marker() {
    let base = tmp("real");
    let spool = base.join("spool");
    let reg = base.join("workers.txt");
    fs::write(&reg, "12345 tok-a\n67890 tok-b\n12345 tok-a\n").unwrap();
    let mut pool = zenith_pool::RealContentPool::new(&reg, &spool, "pool-real", 1);
    assert_eq!(pool.discover().unwrap(), vec![12345, 67890]);
    let (old, new) = pool.kill_and_rotate(12345).unwrap();
    assert_eq!((old, new), (1, 2));
    assert_eq!(pool.epoch(), 2);
    assert_eq!(pool.rotations(), 1);
    assert_eq!(pool.gaps(), &[(1, 1, 1)]);
    let mut lines: Vec<Value> = Vec::new();
    for entry in fs::read_dir(spool.join("pool-real")).unwrap() {
        let text = fs::read_to_string(entry.unwrap().path()).unwrap();
        for l in text.lines() {
            lines.push(serde_json::from_str(l).unwrap());
        }
    }
    let gap = lines
        .iter()
        .find(|e| e["kind"] == "gap_marker")
        .expect("gap_marker written");
    assert_eq!(gap["producer_epoch"], 1);
    assert_eq!(gap["body"]["from_seq"], 1);
    assert_eq!(gap["body"]["to_seq"], 1);
    let missing = zenith_pool::RealContentPool::new(base.join("nope.txt"), &spool, "pool-real", 1);
    assert!(missing.discover().unwrap().is_empty());
    let _ = fs::remove_dir_all(&base);
}
