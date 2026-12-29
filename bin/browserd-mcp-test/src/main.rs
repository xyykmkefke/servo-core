//! Gate 1 · G1 最小 `browserd-mcp` 测试驱动（stdio JSON-RPC 2.0）。
//!
//! 仅实现 `session.create` / `navigate` / `semantic.get_tree` 的 Agent 受限路径，
//! 用于验收契约二 ACL；完整适配器归 Gate 3。令牌由环境变量注入（正式实现由
//! `human-shell` 经一次性配对码 + 显式确认签发，不落盘、不允许自报 agent_id）。

use std::collections::HashSet;
use std::io::{self, BufRead, Write};

use serde_json::{json, Value};
use zenith_ipc::{CapabilityToken, ControlPlane, RpcRequest, TokenRegistry};

const AGENT_TOKEN: &str = "agent-pairing-issued-token";

fn main() {
    let mut reg = TokenRegistry::new();
    reg.issue(
        AGENT_TOKEN,
        CapabilityToken::Agent {
            agent_id: "a7".into(),
            whitelist_sessions: HashSet::from(["agent-a7-s1".to_string()]),
        },
    );
    let mut cp = ControlPlane::new();
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();

    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let (id, response) = match serde_json::from_str::<RpcRequest>(&line) {
            Err(e) => (
                Value::Null,
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":e.to_string()}}),
            ),
            Ok(req) => {
                let id = req.id.clone();
                let token_str = req
                    .params
                    .get("_capability_token")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let cap = reg.resolve(token_str);
                let resp = match cap {
                    None => {
                        json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"missing or invalid capability token"}})
                    }
                    Some(c) => match cp.authorize_and_record(c, &req) {
                        Err(e) => {
                            json!({"jsonrpc":"2.0","id":id,"error":{"code":-32003,"message":format!("{e:?}")}})
                        }
                        Ok(_) => {
                            let result = match req.method.as_str() {
                                "session.create" => {
                                    json!({"session_id": req.param_str("session_id"), "lease_epoch": cp.lease_epoch})
                                }
                                "navigate" => {
                                    json!({"navigated": true, "lease_epoch": cp.lease_epoch})
                                }
                                "semantic.get_tree" => {
                                    json!({"method":"semantic.get_tree","nodes":[{"node_id":"#10","role":"RootWebArea"}]})
                                }
                                _ => json!({"ok": true}),
                            };
                            json!({"jsonrpc":"2.0","id":id,"result":result})
                        }
                    },
                };
                (id, resp)
            }
        };
        let _ = id;
        let _ = writeln!(out, "{}", serde_json::to_string(&response).unwrap());
        let _ = out.flush();
    }
}
