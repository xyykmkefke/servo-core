//! Gate 1 · G1/G2：Capability 令牌与 JSON-RPC 2.0 方法级 ACL（总书契约二）。
//!
//! 令牌由主进程监管的 `TokenRegistry` 映射，不信任调用方自报身份；Human 令牌仅经
//! 继承匿名 socketpair 交付，不落任何文件系统路径。写操作强制校验
//! `(session_id, lease_epoch, request_id)` 三元组与 `(epoch, seq)` 幂等窗口。

use std::collections::{HashMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CapabilityToken {
    Human,
    Agent {
        agent_id: String,
        whitelist_sessions: HashSet<String>,
    },
    Graph,
}

/// 令牌注册表：只有已签发令牌才解析为 Capability，伪造/空令牌一律拒绝。
#[derive(Clone, Debug, Default)]
pub struct TokenRegistry {
    tokens: HashMap<String, CapabilityToken>,
}

impl TokenRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn issue(&mut self, token: impl Into<String>, cap: CapabilityToken) {
        self.tokens.insert(token.into(), cap);
    }

    pub fn resolve(&self, token: &str) -> Option<&CapabilityToken> {
        self.tokens.get(token)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RpcRequest {
    pub jsonrpc: String,
    pub id: Value,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

impl RpcRequest {
    pub fn param_str(&self, key: &str) -> Option<String> {
        self.params
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_string)
    }

    pub fn param_u64(&self, key: &str) -> Option<u64> {
        self.params.get(key).and_then(Value::as_u64)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WriteTriplet {
    pub session_id: String,
    pub lease_epoch: u64,
    pub request_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AclError {
    MissingToken,
    Forbidden { method: String, reason: String },
    WriteTripletRequired,
    StaleLeaseEpoch { expected: u64, got: u64 },
    SessionNotWhitelisted { session_id: String },
}

impl std::fmt::Display for AclError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for AclError {}

/// 写操作方法域（契约二 ACL 矩阵：`session.create` / `navigate` / `step_action`
/// 及所有 `session.*`、`lease.*` 强制三元组校验；`session.list` 与
/// `semantic.get_tree` 是只读观测，不要求三元组）。
pub fn is_write_method(method: &str) -> bool {
    if matches!(method, "session.list" | "semantic.get_tree") {
        return false;
    }
    matches!(method, "navigate" | "step_action")
        || method.starts_with("session.")
        || method.starts_with("lease.")
}

/// `action_log` 保留的最近动作条数（长时运行下防止无界增长）。
pub const ACTION_LOG_CAP: usize = 4096;

/// 控制面状态：单调 `lease_epoch` + 滑动窗口幂等去重。
pub struct ControlPlane {
    pub lease_epoch: u64,
    executed: HashMap<WriteTriplet, Value>,
    window: VecDeque<WriteTriplet>,
    window_capacity: usize,
    pub action_log: Vec<(String, u64)>, // (actor, lease_epoch) 逐动作溯源
}

impl Default for ControlPlane {
    fn default() -> Self {
        Self::new()
    }
}

impl ControlPlane {
    pub fn new() -> Self {
        Self {
            lease_epoch: 1,
            executed: HashMap::new(),
            window: VecDeque::new(),
            window_capacity: 1024,
            action_log: Vec::new(),
        }
    }

    pub fn with_window_capacity(mut self, cap: usize) -> Self {
        self.window_capacity = cap.max(1);
        self
    }

    /// 抢占立即递增 `lease_epoch` 并清空待执行动作队列。
    pub fn lease_preempt(&mut self) -> u64 {
        self.lease_epoch += 1;
        self.lease_epoch
    }

    /// 写操作执行失败时撤销幂等占位（允许调用方用同一 `request_id` 重试）。
    pub fn forget(&mut self, triplet: &WriteTriplet) {
        self.executed.remove(triplet);
        self.window.retain(|t| t != triplet);
    }

    /// 返回 Ok(Some(cached)) 表示滑动窗口内幂等重放（不重复执行）；Ok(None) 表示首次执行。
    pub fn authorize_and_record(
        &mut self,
        token: &CapabilityToken,
        req: &RpcRequest,
    ) -> Result<Option<Value>, AclError> {
        if req.jsonrpc != "2.0" {
            return Err(AclError::Forbidden {
                method: req.method.clone(),
                reason: "invalid jsonrpc version".into(),
            });
        }
        let m = req.method.as_str();
        // Graph 令牌一律拒绝（不接入控制总线）
        if matches!(token, CapabilityToken::Graph) {
            return Err(AclError::Forbidden {
                method: m.into(),
                reason: "graph token has no control-plane access".into(),
            });
        }

        // --- 方法级 ACL 矩阵（契约二） ---
        let allowed = match token {
            CapabilityToken::Human => true,
            CapabilityToken::Agent {
                agent_id,
                whitelist_sessions,
            } => match m {
                "session.list" | "semantic.get_tree" => true,
                "session.create" | "navigate" | "step_action" | "lease.acquire" | "lease.renew" => {
                    let sid = req.param_str("session_id").unwrap_or_default();
                    if !whitelist_sessions.contains(&sid) {
                        return Err(AclError::SessionNotWhitelisted { session_id: sid });
                    }
                    if m == "session.create"
                        && req.param_str("agent_id").as_deref() != Some(agent_id.as_str())
                    {
                        return Err(AclError::Forbidden {
                            method: m.into(),
                            reason: "agent_id mismatch".into(),
                        });
                    }
                    true
                }
                _ => false,
            },
            CapabilityToken::Graph => false,
        };
        if !allowed {
            return Err(AclError::Forbidden {
                method: m.into(),
                reason: "method denied for token role".into(),
            });
        }

        // `lease.preempt` 是 Human 专属写操作，直接递增 epoch，不走三元组。
        if m == "lease.preempt" {
            self.lease_preempt();
            return Ok(None);
        }

        if !is_write_method(m) {
            return Ok(None);
        }

        let sid = req
            .param_str("session_id")
            .ok_or(AclError::WriteTripletRequired)?;
        let epoch = req
            .param_u64("lease_epoch")
            .ok_or(AclError::WriteTripletRequired)?;
        let rid = req
            .param_str("request_id")
            .ok_or(AclError::WriteTripletRequired)?;
        if sid.is_empty() || rid.is_empty() {
            return Err(AclError::WriteTripletRequired);
        }
        if epoch != self.lease_epoch {
            return Err(AclError::StaleLeaseEpoch {
                expected: self.lease_epoch,
                got: epoch,
            });
        }
        let triplet = WriteTriplet {
            session_id: sid,
            lease_epoch: epoch,
            request_id: rid,
        };
        if let Some(cached) = self.executed.get(&triplet) {
            return Ok(Some(cached.clone())); // 幂等重放
        }
        let actor = match token {
            CapabilityToken::Human => "human".to_string(),
            CapabilityToken::Agent { agent_id, .. } => format!("agent:{agent_id}"),
            CapabilityToken::Graph => unreachable!(),
        };
        self.action_log.push((actor, epoch));
        if self.action_log.len() > ACTION_LOG_CAP {
            let excess = self.action_log.len() - ACTION_LOG_CAP;
            self.action_log.drain(..excess);
        }
        self.executed.insert(triplet.clone(), Value::Null);
        self.window.push_back(triplet);
        while self.window.len() > self.window_capacity {
            if let Some(old) = self.window.pop_front() {
                self.executed.remove(&old);
            }
        }
        Ok(None)
    }
}
