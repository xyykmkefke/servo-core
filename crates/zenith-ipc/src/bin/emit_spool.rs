//! Gate 1 · G5 实跑驱动：真实 Servo 语义树 → Rust `SpoolWriter` → `browse-graph` `bg-cli`。
//!
//! 用法：emit_spool.exe <spool_dir> [gate0b_probe.exe]
//! 完成后运行：bg-cli.exe --root <data_root> ingest <spool_dir> && ... search 语义树

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Map};
use sha2::{Digest, Sha256};
use zenith_ipc::{filter_page, DesensitizePolicy, DomField, SpoolWriter};

const DEFAULT_PROBE: &str = "C:/tmp/g0-rust/target/debug/gate0b-probe.exe";

fn fetch(probe: &str, page: &str) -> Vec<(String, String, Option<[f64; 4]>)> {
    let out = Command::new(probe)
        .args(["--capture", page, "attached"])
        .output()
        .expect("spawn gate0b-probe");
    assert!(
        out.status.success(),
        "gate0b-probe failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut nodes = Vec::new();
    let mut inside = false;
    for raw in stdout.lines() {
        let line = raw.trim();
        if line == "SNAPSHOT_BEGIN" {
            inside = true;
            continue;
        }
        if line == "SNAPSHOT_END" {
            inside = false;
            continue;
        }
        if inside {
            if let Some(rest) = line.strip_prefix("NODE|") {
                let p: Vec<&str> = rest.splitn(3, '|').collect();
                if p.len() == 3 {
                    let b = if p[2] == "none" {
                        None
                    } else {
                        let v: Vec<f64> = p[2].split(',').filter_map(|s| s.parse().ok()).collect();
                        if v.len() == 4 {
                            Some([v[0], v[1], v[2], v[3]])
                        } else {
                            None
                        }
                    };
                    nodes.push((p[0].to_string(), p[1].to_string(), b));
                }
            }
        }
    }
    assert!(
        nodes.len() >= 10,
        "semantic tree too small: {}",
        nodes.len()
    );
    nodes
}

fn semantic_hash(nodes: &[(String, String, Option<[f64; 4]>)]) -> String {
    let mut h = Sha256::new();
    for (id, role, bounds) in nodes {
        h.update(id.as_bytes());
        h.update(role.as_bytes());
        h.update(format!("{bounds:?}").as_bytes());
    }
    format!("sha256:{}", hex::encode(h.finalize()))
}

fn main() {
    let spool_dir: PathBuf = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:/tmp/g0-e2e-rust/spool"));
    let probe = std::env::args()
        .nth(2)
        .unwrap_or_else(|| DEFAULT_PROBE.to_string());

    let nodes_a = fetch(&probe, "A");
    let nodes_b = fetch(&probe, "B");
    let bounds_a = nodes_a.iter().filter(|n| n.2.is_some()).count();
    let policy = DesensitizePolicy::with_defaults();
    let mut writer = SpoolWriter::new(&spool_dir, "sv-rust", 1).expect("SpoolWriter::new");

    let note =
        "真实 Servo v0.9.0 语义树 密码 password=hunter2 token=sk-RUSTSECRET999 4111111111111111";
    let fields = [DomField {
        input_type: "password".into(),
        autocomplete: "current-password".into(),
        value: "hunter2".into(),
    }];
    let a = filter_page(
        &policy,
        "n-svr-000001",
        "https://servo.local.test/gate0b-a?utm_source=x&token=abc",
        "Gate 1 A · 真实 Servo 语义树",
        &format!(
            "{note}；{} 节点，{} 个带 CSS px 包围盒",
            nodes_a.len(),
            bounds_a
        ),
        &fields,
        Some(semantic_hash(&nodes_a)),
        None,
        "human",
        1,
    );
    let b = filter_page(
        &policy,
        "n-svr-000002",
        "https://servo.local.test/gate0b-b",
        "Gate 1 B · 真实 Servo 语义树（grid）",
        &format!(
            "真实 Servo 语义树 {} 节点；CSS grid transform table 0px 几何等价",
            nodes_b.len()
        ),
        &[],
        Some(semantic_hash(&nodes_b)),
        Some("n-svr-000001".into()),
        "human",
        1,
    );
    let seg1 = writer.append_disposition(a).expect("append A");
    let seg2 = writer.append_disposition(b).expect("append B");

    let mut prov = Map::new();
    prov.insert("node_id".into(), json!("n-svr-000001"));
    prov.insert("actor".into(), json!("human"));
    prov.insert("action".into(), json!("NAVIGATE"));
    prov.insert("lease_epoch".into(), json!(1));
    let seg3 = writer
        .append("provenance", prov)
        .expect("append provenance");
    let seg4 = writer.append_gap(3, 3).expect("append gap_marker");

    // 脱敏自检：敏感串不得落盘
    for seg in [&seg1, &seg2, &seg3, &seg4] {
        let text = std::fs::read_to_string(seg).unwrap();
        for bad in ["hunter2", "RUSTSECRET999", "4111111111111111"] {
            assert!(!text.contains(bad), "desensitization leaked {bad}");
        }
    }
    println!(
        "[G5] nodes A={} (bounds={}), B={}; wrote 4 envelopes -> {}",
        nodes_a.len(),
        bounds_a,
        nodes_b.len(),
        Path::new(&spool_dir).display()
    );
}
