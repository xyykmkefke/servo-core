//! Gate 3 · chaos-suite 集成测试：4 个混沌场景全部 PASS。

use std::path::PathBuf;
use std::process::Command;

#[test]
fn chaos_suite_all_scenarios_pass() {
    let exe = PathBuf::from(env!("CARGO_BIN_EXE_chaos-suite"));
    let dir = exe.parent().unwrap().to_path_buf();
    let worker = dir.join(format!("mock-worker{}", std::env::consts::EXE_SUFFIX));
    assert!(
        worker.is_file(),
        "mock-worker binary not built next to chaos-suite: {}",
        worker.display()
    );
    let spool = std::env::temp_dir().join(format!("chaos_suite_test_{}", std::process::id()));
    let out = Command::new(&exe)
        .arg("--worker")
        .arg(&worker)
        .arg("--spool")
        .arg(&spool)
        .output()
        .expect("run chaos-suite");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "chaos-suite failed\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stdout.contains("5/5 PASS"), "stdout:\n{stdout}");
    for name in [
        "shm_violation",
        "worker_kill_rotate",
        "arbiter_high_memory_stress",
        "lease_preempt_and_idempotency",
        "spool_crc_gating",
    ] {
        assert!(
            stdout.contains(&format!("[PASS] {name}")),
            "missing PASS for {name}:\n{stdout}"
        );
    }
}
