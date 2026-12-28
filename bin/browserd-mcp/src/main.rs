//! browserd-mcp — stdio JSON-RPC 2.0 适配器入口。
//!
//! 环境变量：
//! - `BROWSERD_AGENT_TOKEN`（默认 `agent-pairing-issued-token`）
//! - `BROWSERD_HUMAN_TOKEN`（默认 `human-socketpair-token`）
//! - `BROWSERD_AGENT_ID`（默认 `a7`）
//! - `BROWSERD_WHITELIST`（逗号分隔，默认 `agent-a7-s1`）
//! - `BROWSERD_SPOOL`（可选：Spool 根目录；配置后 `navigate` 经出口脱敏写入 Spool）
//! - `BROWSERD_STREAM`（默认 `mcp-a7`）
//! - `BROWSERD_EPOCH`（默认 `1`）

use std::io::{self, BufRead, Write};

use browserd_mcp::{default_registry, Adapter};

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}

fn main() {
    let agent_token = env_or("BROWSERD_AGENT_TOKEN", "agent-pairing-issued-token");
    let human_token = env_or("BROWSERD_HUMAN_TOKEN", "human-socketpair-token");
    let agent_id = env_or("BROWSERD_AGENT_ID", "a7");
    let whitelist: Vec<String> = env_or("BROWSERD_WHITELIST", "agent-a7-s1")
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let tokens = default_registry(&agent_token, &human_token, &agent_id, &whitelist);
    let mut adapter = Adapter::new(tokens);
    if let Ok(spool) = std::env::var("BROWSERD_SPOOL") {
        if !spool.is_empty() {
            let stream = env_or("BROWSERD_STREAM", "mcp-a7");
            let epoch: u64 = env_or("BROWSERD_EPOCH", "1").parse().unwrap_or(1);
            adapter = match adapter.with_spool(&spool, &stream, epoch) {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("browserd-mcp: spool init failed: {e}");
                    std::process::exit(1);
                },
            };
        }
    }

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let resp = adapter.handle_line(&line);
        let _ = writeln!(out, "{resp}");
        let _ = out.flush();
    }
}
