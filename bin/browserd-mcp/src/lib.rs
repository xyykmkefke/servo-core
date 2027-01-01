//! browserd-mcp — Gate 3 完整控制面适配器（stdio JSON-RPC 2.0）。
//!
//! 在 Gate 1 最小测试驱动（`browserd-mcp-test`）之上补齐契约二 ACL 矩阵的全部方法域：
//! `presentation.attach/detach`、`lease.preempt/handoff.release`、`lease.acquire/renew`、
//! `session.evict_cold/policy.override`、`policy.set_session`、`session.create/close/list`、
//! `navigate`、`step_action`、`semantic.get_tree`、`audit.tail`、`spool.status`。
//!
//! 令牌由环境变量注入（不落盘、不允许自报 `agent_id`）；所有允许/拒绝请求写入审计日志；
//! 写操作强制 `(session_id, lease_epoch, request_id)` 三元组与滑动窗口幂等去重；
//! Agent-Owned 会话向非 `SessionPolicy` 白名单域导航时触发出口 PEP：挂起为
//! `Handoff-Suspended` 并拒绝，等待人类 `handoff.release` 或外部逃生舱。

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;

use serde_json::{json, Value};

/// 内存中保留的最近审计条数（`audit.tail` 上限；长时运行下防止无界增长）。
const AUDIT_CAP: usize = 1024;
/// 幂等重放缓存条数（FIFO 淘汰；超出后同三元组会重新执行）。
const REPLAY_CAP: usize = 1024;
/// 每会话保留的最近导航历史条数。
const HISTORY_CAP: usize = 256;
use zenith_arbiter::{ArbiterError, EvictedSessionRecord, LeaseState, MemoryArbiter, RenderState};
use zenith_ipc::{
    filter_page, mask_secrets, CapabilityToken, ControlPlane, DesensitizePolicy, DomField,
    RpcRequest, SessionPolicy, SpoolWriter, TokenRegistry, WriteTriplet,
};
use zenith_pool::WorkerPool;
use zenith_shm::{FrameValidator, SharedSlots, Slot};

mod servo_bridge;
pub use servo_bridge::ServoBridge;

pub const ERR_PARSE: i64 = -32700;
pub const ERR_INVALID_PARAMS: i64 = -32602;
pub const ERR_TOKEN: i64 = -32001;
pub const ERR_FORBIDDEN: i64 = -32003;
pub const ERR_DOMAIN: i64 = -32004;
pub const ERR_HANDOFF: i64 = -32005;
pub const ERR_NOT_FOUND: i64 = -32006;
pub const ERR_EGRESS: i64 = -32007;
pub const ERR_RESOURCE_EXHAUSTED: i64 = -32008;
pub const ERR_SHM_FRAME: i64 = -32009;
pub const ERR_SERVO_BRIDGE: i64 = -32010;

/// 默认全局内存预算（1 GiB）与单会话默认占用（16 MiB）。
pub const DEFAULT_MEMORY_BUDGET: u64 = 1 << 30;
pub const DEFAULT_SESSION_BYTES: u64 = 16 << 20;

/// 语义树帧的 schema 标识（SHM 校验用）。
pub const SEMANTIC_SCHEMA: u64 = 0x5eed_0001;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Owner {
    Human,
    Agent(String),
    Unowned,
}

impl Owner {
    pub fn label(&self) -> String {
        match self {
            Owner::Human => "human".to_string(),
            Owner::Agent(a) => format!("agent:{a}"),
            Owner::Unowned => "unowned".to_string(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Session {
    pub session_id: String,
    pub owner: Owner,
    pub lease_epoch: u64,
    pub url: String,
    pub title: String,
    pub policy: SessionPolicy,
    pub history: Vec<String>,
    pub semantic_nodes: Vec<Value>,
    pub handoff_suspended: Option<String>,
    pub evicted: bool,
    pub scroll_y: f64,
    pub viewport: (u32, u32),
    pub dpr: f64,
    pub page_zoom: f64,
    pub storage_partition: String,
    pub causal_parent: Option<String>,
    pub worker_id: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditEntry {
    pub actor: String,
    pub method: String,
    pub session_id: String,
    pub outcome: String,
    pub detail: String,
}

pub struct Adapter {
    pub tokens: TokenRegistry,
    pub cp: ControlPlane,
    pub arbiter: MemoryArbiter,
    pub pool: Option<WorkerPool>,
    pub shm: SharedSlots,
    pub frame_validator: FrameValidator,
    pub servo_bridge: Option<ServoBridge>,
    shm_violations: u32,
    inject_violation: bool,
    sessions: BTreeMap<String, Session>,
    audit: Vec<AuditEntry>,
    replay: HashMap<WriteTriplet, Value>,
    replay_order: VecDeque<WriteTriplet>,
    pending_actions: Vec<Value>,
    presentation_attached: bool,
    spool: Option<SpoolWriter>,
    spool_root: Option<PathBuf>,
    spool_stream: String,
    evicted: Vec<Value>,
    node_counter: u64,
}

impl Adapter {
    pub fn new(tokens: TokenRegistry) -> Self {
        Self {
            tokens,
            cp: ControlPlane::new(),
            arbiter: MemoryArbiter::new(DEFAULT_MEMORY_BUDGET),
            pool: None,
            shm: SharedSlots::new(),
            frame_validator: FrameValidator::new(SEMANTIC_SCHEMA, 3),
            servo_bridge: None,
            shm_violations: 0,
            inject_violation: false,
            sessions: BTreeMap::new(),
            audit: Vec::new(),
            replay: HashMap::new(),
            replay_order: VecDeque::new(),
            pending_actions: Vec::new(),
            presentation_attached: false,
            spool: None,
            spool_root: None,
            spool_stream: "mcp".to_string(),
            evicted: Vec::new(),
            node_counter: 0,
        }
    }

    pub fn with_memory_budget(mut self, budget: u64) -> Self {
        self.arbiter = MemoryArbiter::new(budget);
        self
    }

    /// 接入可轮换内容子进程池：`session.create` 取 Worker，`session.close`/`evict_cold` 关闭，
    /// `lease.preempt` 强杀轮换（写 `GAP_MARKER` 并递增 `producer_epoch`）。
    pub fn with_worker_pool(mut self, pool: WorkerPool) -> Self {
        self.pool = Some(pool);
        self
    }

    /// 接入真实 Servo 无窗口 WebView 桥（gate3/servo-bridge）：navigate 与
    /// semantic.get_tree 改由真实 WebView 执行并回填结果。
    pub fn with_servo_bridge(mut self, bridge: ServoBridge) -> Self {
        self.servo_bridge = Some(bridge);
        self
    }

    pub fn servo_bridge_active(&self) -> bool {
        self.servo_bridge.is_some()
    }

    pub fn with_spool(
        mut self,
        root: impl Into<PathBuf>,
        stream_id: &str,
        epoch: u64,
    ) -> std::io::Result<Self> {
        let root = root.into();
        self.spool = Some(SpoolWriter::new(&root, stream_id, epoch)?);
        self.spool_root = Some(root);
        self.spool_stream = stream_id.to_string();
        Ok(self)
    }

    pub fn audit(&self) -> &[AuditEntry] {
        &self.audit
    }

    pub fn replay_len(&self) -> usize {
        self.replay.len()
    }

    pub fn sessions(&self) -> &BTreeMap<String, Session> {
        &self.sessions
    }

    pub fn evicted(&self) -> &[Value] {
        &self.evicted
    }

    pub fn presentation_attached(&self) -> bool {
        self.presentation_attached
    }

    pub fn pending_actions(&self) -> &[Value] {
        &self.pending_actions
    }

    pub fn shm_violations(&self) -> u32 {
        self.shm_violations
    }

    /// 测试钩子：让下一次 `semantic.get_tree` 的 SHM 帧在 `SlotReady` 后被篡改（模拟违约子进程）。
    pub fn inject_shm_violation(&mut self) {
        self.inject_violation = true;
    }

    fn record_audit(
        &mut self,
        actor: &str,
        method: &str,
        session_id: &str,
        outcome: &str,
        detail: &str,
    ) {
        self.audit.push(AuditEntry {
            actor: actor.to_string(),
            method: method.to_string(),
            session_id: session_id.to_string(),
            outcome: outcome.to_string(),
            detail: detail.to_string(),
        });
        if self.audit.len() > AUDIT_CAP {
            let excess = self.audit.len() - AUDIT_CAP;
            self.audit.drain(..excess);
        }
    }

    /// 记住写三元组的幂等结果，只保留最近 `REPLAY_CAP` 条（FIFO 淘汰）。
    fn remember_replay(&mut self, triplet: WriteTriplet, result: Value) {
        if self.replay.insert(triplet.clone(), result).is_none() {
            self.replay_order.push_back(triplet);
        }
        while self.replay_order.len() > REPLAY_CAP {
            if let Some(old) = self.replay_order.pop_front() {
                self.replay.remove(&old);
            }
        }
    }

    /// 处理一行 JSON-RPC 请求，返回一行响应（空行与 MCP 通知返回空串）。
    pub fn handle_line(&mut self, line: &str) -> String {
        let line = line.trim();
        if line.is_empty() {
            return String::new();
        }
        // MCP 通知（无 id）不需要响应
        if let Ok(v) = serde_json::from_str::<Value>(line) {
            if v.get("method")
                .and_then(Value::as_str)
                .map(|m| m.starts_with("notifications/"))
                .unwrap_or(false)
            {
                return String::new();
            }
        }
        let resp = match serde_json::from_str::<RpcRequest>(line) {
            Err(e) => {
                json!({"jsonrpc":"2.0","id":null,"error":{"code":ERR_PARSE,"message":e.to_string()}})
            }
            Ok(req) => self.handle(req),
        };
        serde_json::to_string(&resp).expect("serialize response")
    }

    pub fn handle(&mut self, req: RpcRequest) -> Value {
        let id = req.id.clone();
        // MCP 协议兼容层（stdio）：initialize / tools/list / tools/call
        match req.method.as_str() {
            "initialize" => {
                return ok(
                    id,
                    json!({
                        "protocolVersion": "2024-11-05",
                        "capabilities": {"tools": {}},
                        "serverInfo": {"name": "browserd-mcp", "version": env!("CARGO_PKG_VERSION")},
                    }),
                );
            }
            "tools/list" => return ok(id, json!({"tools": mcp_tools()})),
            "tools/call" => return self.handle_tools_call(id, &req),
            _ => {}
        }
        let token_str = req
            .params
            .get("_capability_token")
            .and_then(Value::as_str)
            .unwrap_or("");
        let Some(cap) = self.tokens.resolve(token_str).cloned() else {
            let sid = req.param_str("session_id").unwrap_or_default();
            self.record_audit(
                "unknown",
                &req.method,
                &sid,
                "denied",
                "missing or invalid capability token",
            );
            return error(id, ERR_TOKEN, "missing or invalid capability token");
        };
        let actor = actor_of(&cap);
        let sid = req.param_str("session_id").unwrap_or_default();
        let triplet = triplet_of(&req);
        match self.cp.authorize_and_record(&cap, &req) {
            Err(e) => {
                self.record_audit(&actor, &req.method, &sid, "denied", &format!("{e:?}"));
                error(id, ERR_FORBIDDEN, format!("{e:?}"))
            }
            Ok(Some(_)) => {
                // 幂等重放：返回首次执行结果
                let result = triplet
                    .and_then(|t| self.replay.get(&t).cloned())
                    .unwrap_or(Value::Null);
                self.record_audit(&actor, &req.method, &sid, "ok", "idempotent replay");
                ok(id, result)
            }
            Ok(None) => match self.dispatch(&cap, &actor, &req) {
                Ok(result) => {
                    if let Some(t) = triplet {
                        self.remember_replay(t, result.clone());
                    }
                    self.record_audit(&actor, &req.method, &sid, "ok", "");
                    ok(id, result)
                }
                Err((code, msg)) => {
                    if let Some(t) = triplet {
                        self.cp.forget(&t);
                    }
                    self.record_audit(&actor, &req.method, &sid, "error", &msg);
                    error(id, code, msg)
                }
            },
        }
    }

    /// MCP `tools/call`：把 `name` + `arguments` 映射回控制面方法，结果包成 MCP content。
    fn handle_tools_call(&mut self, id: Value, req: &RpcRequest) -> Value {
        let name = req.param_str("name").unwrap_or_default();
        if matches!(name.as_str(), "initialize" | "tools/list" | "tools/call") || name.is_empty() {
            return ok(
                id,
                json!({"content": [{"type": "text", "text": format!("invalid tool name: {name}")}], "isError": true}),
            );
        }
        let mut params = match req
            .params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}))
        {
            Value::Object(m) => Value::Object(m),
            _ => json!({}),
        };
        if let Some(tok) = req.params.get("_capability_token") {
            if let Value::Object(m) = &mut params {
                m.insert("_capability_token".into(), tok.clone());
            }
        }
        let inner = RpcRequest {
            jsonrpc: "2.0".into(),
            id: json!(1),
            method: name,
            params,
        };
        let resp = self.handle(inner);
        if let Some(result) = resp.get("result") {
            let text = serde_json::to_string(result).unwrap_or_default();
            ok(
                id,
                json!({"content": [{"type": "text", "text": text}], "isError": false}),
            )
        } else {
            let msg = resp["error"]["message"]
                .as_str()
                .unwrap_or("error")
                .to_string();
            ok(
                id,
                json!({"content": [{"type": "text", "text": msg}], "isError": true}),
            )
        }
    }

    fn dispatch(
        &mut self,
        cap: &CapabilityToken,
        actor: &str,
        req: &RpcRequest,
    ) -> Result<Value, (i64, String)> {
        match req.method.as_str() {
            "session.create" => self.session_create(cap, req),
            "session.list" => self.session_list(cap),
            "session.close" => self.session_close(req),
            "navigate" => self.navigate(cap, actor, req),
            "step_action" => self.step_action(cap, req),
            "semantic.get_tree" => self.semantic_get_tree(req),
            "session.screenshot" => self.session_screenshot(req),
            "lease.acquire" | "lease.renew" => self.lease_acquire(cap, req),
            "lease.preempt" => {
                // `authorize_and_record` 已递增 lease_epoch；这里清空待执行动作队列并轮换 Worker
                let cleared = self.pending_actions.len();
                self.pending_actions.clear();
                let mut rotated = Vec::new();
                if let Some(pool) = self.pool.as_mut() {
                    let ids: Vec<(String, u64)> = self
                        .sessions
                        .iter()
                        .filter_map(|(sid, s)| s.worker_id.map(|w| (sid.clone(), w)))
                        .collect();
                    for (sid, wid) in ids {
                        if let Ok((new_wid, new_epoch)) = pool.kill_and_rotate(wid) {
                            if let Some(s) = self.sessions.get_mut(&sid) {
                                s.worker_id = Some(new_wid);
                            }
                            rotated.push(json!({"session_id": sid, "worker_id": new_wid, "epoch": new_epoch}));
                        }
                    }
                }
                Ok(json!({
                    "lease_epoch": self.cp.lease_epoch,
                    "cleared_actions": cleared,
                    "rotated_workers": rotated,
                }))
            }
            "handoff.release" => self.handoff_release(req),
            "session.evict_cold" => self.session_evict_cold(req),
            "policy.set_session" => self.policy_set_session(req),
            "policy.override" => self.policy_override(req),
            "presentation.attach" => {
                self.presentation_attached = true;
                Ok(json!({"attached": true}))
            }
            "presentation.detach" => {
                self.presentation_attached = false;
                Ok(json!({"attached": false}))
            }
            "audit.tail" => {
                let limit = req.param_u64("limit").unwrap_or(20) as usize;
                let start = self.audit.len().saturating_sub(limit);
                let entries: Vec<Value> = self.audit[start..]
                    .iter()
                    .map(|a| {
                        json!({
                            "actor": a.actor, "method": a.method, "session_id": a.session_id,
                            "outcome": a.outcome, "detail": a.detail
                        })
                    })
                    .collect();
                Ok(json!({"entries": entries}))
            }
            "spool.status" => {
                let next_seq = self.spool.as_ref().map(|s| s.next_seq());
                let ack = self
                    .spool_root
                    .as_ref()
                    .and_then(|root| SpoolWriter::read_ack(root, &self.spool_stream))
                    .map(|(e, s)| json!({"producer_epoch": e, "event_seq": s}));
                let memory = json!({
                    "budget": self.arbiter.budget(),
                    "in_use": self.arbiter.in_use(),
                    "sessions": self.arbiter.sessions().count(),
                    "evicted": self.arbiter.evicted().len(),
                });
                let workers = self.pool.as_ref().map(|p| {
                    json!({
                        "active": p.active().len(),
                        "spares": p.spare_count(),
                        "epoch": p.epoch(),
                        "rotations": p.rotations(),
                        "gaps": p.gaps().len(),
                    })
                });
                Ok(json!({"next_seq": next_seq, "ack": ack, "memory": memory, "workers": workers}))
            }
            other => Err((ERR_INVALID_PARAMS, format!("unknown method: {other}"))),
        }
    }

    fn session_create(
        &mut self,
        cap: &CapabilityToken,
        req: &RpcRequest,
    ) -> Result<Value, (i64, String)> {
        let sid = req
            .param_str("session_id")
            .ok_or((ERR_INVALID_PARAMS, "session_id required".to_string()))?;
        if self.sessions.contains_key(&sid) {
            return Err((ERR_INVALID_PARAMS, format!("session already exists: {sid}")));
        }
        let (owner, policy) = match cap {
            CapabilityToken::Agent { agent_id, .. } => {
                let domains: Vec<String> = req
                    .params
                    .get("domains")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                (
                    Owner::Agent(agent_id.clone()),
                    SessionPolicy::agent_restricted(&sid, domains),
                )
            }
            _ => (Owner::Human, SessionPolicy::human_default(&sid)),
        };
        let epoch = self.cp.lease_epoch;
        let url = req.param_str("url").unwrap_or_default();
        let mut session = Session {
            session_id: sid.clone(),
            owner: owner.clone(),
            lease_epoch: epoch,
            url: url.clone(),
            title: String::new(),
            policy: policy.clone(),
            history: if url.is_empty() {
                Vec::new()
            } else {
                vec![url]
            },
            semantic_nodes: Vec::new(),
            handoff_suspended: None,
            evicted: false,
            scroll_y: 0.0,
            viewport: (1280, 800),
            dpr: 2.0,
            page_zoom: 1.0,
            storage_partition: format!("partition-{sid}"),
            causal_parent: None,
            worker_id: None,
        };
        let bytes = req.param_u64("bytes").unwrap_or(DEFAULT_SESSION_BYTES);
        let render = if matches!(owner, Owner::Human) {
            RenderState::AttachedVisible
        } else {
            RenderState::DetachedSemantic
        };
        let lease = match &owner {
            Owner::Human => LeaseState::HumanOwned,
            Owner::Agent(a) => LeaseState::AgentOwned {
                agent_id: a.clone(),
            },
            Owner::Unowned => LeaseState::Unowned,
        };
        let evicted_before = self.arbiter.evicted().len();
        self.arbiter
            .request_new_session(record_of(&session), render, lease, bytes)
            .map_err(|e| match e {
                ArbiterError::ResourceExhausted {
                    requested,
                    budget,
                    in_use,
                } => (
                    ERR_RESOURCE_EXHAUSTED,
                    format!(
                        "ResourceExhausted: requested={requested} budget={budget} in_use={in_use}"
                    ),
                ),
                other => (ERR_INVALID_PARAMS, format!("{other:?}")),
            })?;
        // 仲裁器自动冷驱逐的会话在适配器侧同步标记为 Cold-Evicted
        let newly_evicted: Vec<String> = self.arbiter.evicted()[evicted_before..]
            .iter()
            .map(|r| r.session_id.clone())
            .collect();
        for id in newly_evicted {
            if let Some(s) = self.sessions.get_mut(&id) {
                s.evicted = true;
            }
        }
        // 接入子进程池时为新会话取一个 Worker（预热备用池优先）
        if let Some(pool) = self.pool.as_mut() {
            let (worker_id, worker_epoch) = pool
                .acquire()
                .map_err(|e| (ERR_INVALID_PARAMS, format!("worker acquire failed: {e}")))?;
            session.worker_id = Some(worker_id);
            let _ = worker_epoch;
        }
        let worker_id = session.worker_id;
        self.sessions.insert(sid.clone(), session);
        Ok(json!({
            "session_id": sid,
            "lease_epoch": epoch,
            "owner": owner.label(),
            "policy": policy_json(&policy),
            "bytes": bytes,
            "worker_id": worker_id,
        }))
    }

    fn session_list(&mut self, cap: &CapabilityToken) -> Result<Value, (i64, String)> {
        let whitelist: Option<&HashSet<String>> = match cap {
            CapabilityToken::Agent {
                whitelist_sessions, ..
            } => Some(whitelist_sessions),
            _ => None,
        };
        let sessions: Vec<Value> = self
            .sessions
            .values()
            .filter(|s| whitelist.map(|w| w.contains(&s.session_id)).unwrap_or(true))
            .map(|s| {
                json!({
                    "session_id": s.session_id,
                    "url": s.url,
                    "title": s.title,
                    "owner": s.owner.label(),
                    "lease_epoch": s.lease_epoch,
                    "handoff_suspended": s.handoff_suspended,
                    "evicted": s.evicted,
                })
            })
            .collect();
        Ok(json!({"sessions": sessions}))
    }

    fn session_close(&mut self, req: &RpcRequest) -> Result<Value, (i64, String)> {
        let sid = req
            .param_str("session_id")
            .ok_or((ERR_INVALID_PARAMS, "session_id required".to_string()))?;
        let Some(session) = self.sessions.remove(&sid) else {
            return Err((ERR_NOT_FOUND, format!("session not found: {sid}")));
        };
        let _ = self.arbiter.remove(&sid);
        if let (Some(pool), Some(wid)) = (self.pool.as_mut(), session.worker_id) {
            let _ = pool.close(wid);
        }
        Ok(json!({"closed": true, "session_id": sid}))
    }

    fn navigate(
        &mut self,
        cap: &CapabilityToken,
        actor: &str,
        req: &RpcRequest,
    ) -> Result<Value, (i64, String)> {
        let sid = req
            .param_str("session_id")
            .ok_or((ERR_INVALID_PARAMS, "session_id required".to_string()))?;
        let url = req
            .param_str("url")
            .ok_or((ERR_INVALID_PARAMS, "url required".to_string()))?;
        let mut title = req.param_str("title").unwrap_or_default().to_string();
        let mut text = req.param_str("text").unwrap_or_default().to_string();
        let mut effective_url = url.clone();
        let mut bridge_load_status: Option<String> = None;
        let mut bridge_complete: Option<bool> = None;
        let mut bridge_timed_out: Option<bool> = None;
        let is_agent = matches!(cap, CapabilityToken::Agent { .. });
        let host = host_of(&url);
        let mut suspended_reason: Option<String> = None;
        let owner_is_human: bool;
        {
            let session = self
                .sessions
                .get_mut(&sid)
                .ok_or((ERR_NOT_FOUND, format!("session not found: {sid}")))?;
            if let Some(reason) = &session.handoff_suspended {
                return Err((ERR_HANDOFF, format!("session Handoff-Suspended: {reason}")));
            }
            if session.evicted {
                return Err((
                    ERR_HANDOFF,
                    "session is Cold-Evicted; restore required".to_string(),
                ));
            }
            if is_agent && matches!(session.owner, Owner::Human) {
                return Err((
                    ERR_FORBIDDEN,
                    "session is Human-Owned; acquire lease first".to_string(),
                ));
            }
            if is_agent && !session.policy.domain_allowed(&host) {
                // 出口 PEP：Agent-Owned 会话越出 SessionPolicy 域白名单 → 挂起为 Handoff-Suspended
                let reason =
                    format!("egress blocked: domain {host} not in SessionPolicy whitelist");
                session.handoff_suspended = Some(reason.clone());
                suspended_reason = Some(reason);
            }
        }
        if let Some(reason) = suspended_reason {
            let _ = self.arbiter.set_lease(
                &sid,
                LeaseState::HandoffSuspended {
                    reason: reason.clone(),
                },
            );
            return Err((ERR_EGRESS, reason));
        }
        // 真实 Servo 桥（可选）：navigate 由真实 WebView 执行并回填 title/text/url
        if let Some(bridge) = self.servo_bridge.as_mut() {
            let resp = bridge.navigate(&url).map_err(|e| {
                (
                    ERR_SERVO_BRIDGE,
                    format!("servo bridge navigate failed: {e}"),
                )
            })?;
            if let Some(t) = resp.get("title").and_then(Value::as_str) {
                if !t.is_empty() {
                    title = t.to_string();
                }
            }
            if let Some(t) = resp.get("text").and_then(Value::as_str) {
                if !t.is_empty() {
                    text = t.to_string();
                }
            }
            if let Some(u) = resp.get("url").and_then(Value::as_str) {
                if !u.is_empty() {
                    effective_url = u.to_string();
                }
            }
            bridge_load_status = resp
                .get("load_status")
                .and_then(Value::as_str)
                .map(|s| s.to_string());
            bridge_complete = resp.get("complete").and_then(Value::as_bool);
            bridge_timed_out = resp.get("timed_out").and_then(Value::as_bool);
        }
        // 挑战/验证码检测：Agent-Owned 会话遇到人机验证页 → 挂起为 Handoff-Suspended，等待人类接管
        if is_agent {
            let haystack = format!("{title}\n{text}").to_lowercase();
            let markers = [
                "captcha",
                "verify you are human",
                "i'm not a robot",
                "i am not a robot",
                "人机验证",
                "验证码",
                "security check",
                "challenge required",
            ];
            if let Some(marker) = markers.iter().find(|m| haystack.contains(*m)) {
                let reason = format!("challenge detected ({marker}): human takeover required");
                if let Some(session) = self.sessions.get_mut(&sid) {
                    session.handoff_suspended = Some(reason.clone());
                }
                let _ = self.arbiter.set_lease(
                    &sid,
                    LeaseState::HandoffSuspended {
                        reason: reason.clone(),
                    },
                );
                return Err((ERR_HANDOFF, format!("session Handoff-Suspended: {reason}")));
            }
        }
        {
            let session = self.sessions.get_mut(&sid).expect("session checked above");
            session.url = effective_url.clone();
            session.title = mask_secrets(&title);
            session.history.push(effective_url.clone());
            if session.history.len() > HISTORY_CAP {
                let excess = session.history.len() - HISTORY_CAP;
                session.history.drain(..excess);
            }
            owner_is_human = matches!(session.owner, Owner::Human);
        }
        let _ = self.arbiter.set_render(
            &sid,
            if owner_is_human {
                RenderState::AttachedVisible
            } else {
                RenderState::DetachedSemantic
            },
        );
        let _ = self.arbiter.touch(&sid);
        self.node_counter += 1;
        let root_id = format!("#{}", self.node_counter);
        // 契约三：返回给 Agent 的语义树同样脱敏（密钥/Token/密码/卡号）
        let nodes = vec![
            json!({"node_id": root_id, "role": "RootWebArea", "name": mask_secrets(&title), "url": mask_secrets(&effective_url)}),
            json!({"node_id": format!("{root_id}-t"), "role": "StaticText", "name": mask_secrets(&text)}),
        ];
        let (epoch, policy, parent) = {
            let s = self.sessions.get_mut(&sid).expect("session checked above");
            s.semantic_nodes = nodes;
            (s.lease_epoch, s.policy.clone(), s.causal_parent.clone())
        };
        // 主进程出口脱敏后写入 Spool（若配置了 Spool）
        if let Some(writer) = self.spool.as_mut() {
            let mut dpolicy = DesensitizePolicy::with_defaults();
            dpolicy
                .no_archive_domains
                .extend(policy.no_archive_domains.iter().cloned());
            dpolicy
                .metadata_only_domains
                .extend(policy.metadata_only_domains.iter().cloned());
            let node_id = format!("n-mcp-{:06}", self.node_counter);
            let dom_fields: Vec<DomField> = Vec::new();
            let disp = filter_page(
                &dpolicy,
                &node_id,
                &effective_url,
                &title,
                &text,
                &dom_fields,
                None,
                parent,
                actor,
                epoch,
            );
            writer
                .append_disposition(disp)
                .map_err(|e| (ERR_INVALID_PARAMS, format!("spool write failed: {e}")))?;
        }
        let mut result = json!({
            "navigated": true,
            "url": effective_url,
            "title": title,
            "lease_epoch": self.cp.lease_epoch,
            "nodes": self.sessions.get(&sid).map(|s| s.semantic_nodes.len()).unwrap_or(0),
        });
        if let Some(status) = bridge_load_status {
            result["load_status"] = json!(status);
        }
        if let Some(complete) = bridge_complete {
            result["complete"] = json!(complete);
        }
        if let Some(timed_out) = bridge_timed_out {
            result["timed_out"] = json!(timed_out);
        }
        Ok(result)
    }

    fn step_action(
        &mut self,
        cap: &CapabilityToken,
        req: &RpcRequest,
    ) -> Result<Value, (i64, String)> {
        let sid = req
            .param_str("session_id")
            .ok_or((ERR_INVALID_PARAMS, "session_id required".to_string()))?;
        let action = req
            .param_str("action")
            .ok_or((ERR_INVALID_PARAMS, "action required".to_string()))?;
        let is_agent = matches!(cap, CapabilityToken::Agent { .. });
        let session = self
            .sessions
            .get(&sid)
            .ok_or((ERR_NOT_FOUND, format!("session not found: {sid}")))?;
        if let Some(reason) = &session.handoff_suspended {
            return Err((ERR_HANDOFF, format!("session Handoff-Suspended: {reason}")));
        }
        if session.evicted {
            return Err((
                ERR_HANDOFF,
                "session is Cold-Evicted; restore required".to_string(),
            ));
        }
        if is_agent && matches!(session.owner, Owner::Human) {
            return Err((
                ERR_FORBIDDEN,
                "session is Human-Owned; acquire lease first".to_string(),
            ));
        }
        let target = req.param_str("target");
        let text = req.param_str("text");
        let script = req.param_str("script");
        let entry = json!({
            "session_id": sid,
            "action": action,
            "target": target,
            "lease_epoch": self.cp.lease_epoch,
        });
        self.pending_actions.push(entry);
        // 真实 Servo 桥（可选）：把动作翻译成 JS 在真实 WebView 中执行
        if let Some(bridge) = self.servo_bridge.as_mut() {
            if action == "wait" {
                let ms = text
                    .as_deref()
                    .or(target.as_deref())
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(1000);
                let resp = bridge
                    .wait(ms)
                    .map_err(|e| (ERR_SERVO_BRIDGE, format!("servo bridge wait failed: {e}")))?;
                return Ok(json!({
                    "ok": true,
                    "action": action,
                    "lease_epoch": self.cp.lease_epoch,
                    "result": resp.get("waited_ms").cloned().unwrap_or(Value::Null),
                }));
            }
            if matches!(action.as_str(), "key" | "press") {
                let key_name = target.as_deref().unwrap_or("");
                let modifiers = text.as_deref().unwrap_or("");
                let resp = bridge
                    .key(key_name, modifiers)
                    .map_err(|e| (ERR_SERVO_BRIDGE, format!("servo bridge key failed: {e}")))?;
                return Ok(json!({
                    "ok": true,
                    "action": action,
                    "lease_epoch": self.cp.lease_epoch,
                    "result": resp.get("key").cloned().unwrap_or(Value::Null),
                }));
            }
            if matches!(action.as_str(), "back" | "forward" | "reload") {
                let resp = bridge.history(&action, 1).map_err(|e| {
                    (
                        ERR_SERVO_BRIDGE,
                        format!("servo bridge history failed: {e}"),
                    )
                })?;
                return Ok(json!({
                    "ok": true,
                    "action": action,
                    "lease_epoch": self.cp.lease_epoch,
                    "result": resp.get("url").cloned().unwrap_or(Value::Null),
                    "title": resp.get("title").cloned().unwrap_or(Value::Null),
                    "load_status": resp.get("load_status").cloned().unwrap_or(Value::Null),
                }));
            }
            if matches!(action.as_str(), "hover" | "click_at" | "wheel") {
                let (x, y) = parse_coords(target.as_deref().unwrap_or("0,0"));
                let kind = match action.as_str() {
                    "hover" => "move",
                    "click_at" => "click",
                    _ => "wheel",
                };
                let mut params = json!({ "kind": kind, "x": x, "y": y });
                if action == "click_at" {
                    if let Some(b) = text.as_deref() {
                        params["button"] = json!(b);
                    }
                }
                if action == "wheel" {
                    if let Some(t) = text.as_deref() {
                        if let Ok(dy) = t.parse::<f64>() {
                            params["delta_y"] = json!(dy);
                        }
                    }
                }
                let resp = bridge
                    .mouse(params)
                    .map_err(|e| (ERR_SERVO_BRIDGE, format!("servo bridge mouse failed: {e}")))?;
                return Ok(json!({
                    "ok": true,
                    "action": action,
                    "lease_epoch": self.cp.lease_epoch,
                    "result": resp.get("kind").cloned().unwrap_or(Value::Null),
                }));
            }
            if action == "type_keys" {
                if let Some(sel) = target.as_deref() {
                    let js = format!(
                        "(() => {{ const el = document.querySelector({}); if (!el) return 'not-found'; el.focus(); return 'focused'; }})()",
                        serde_json::to_string(sel).unwrap_or_else(|_| "\"\"".to_string())
                    );
                    bridge.evaluate(&js).map_err(|e| {
                        (ERR_SERVO_BRIDGE, format!("servo bridge focus failed: {e}"))
                    })?;
                }
                let resp = bridge
                    .type_text(text.as_deref().unwrap_or(""))
                    .map_err(|e| (ERR_SERVO_BRIDGE, format!("servo bridge type failed: {e}")))?;
                return Ok(json!({
                    "ok": true,
                    "action": action,
                    "lease_epoch": self.cp.lease_epoch,
                    "result": resp.get("typed").cloned().unwrap_or(Value::Null),
                }));
            }
            if action == "scroll_by" {
                let dy = text
                    .as_deref()
                    .and_then(|s| s.parse::<f64>().ok())
                    .unwrap_or(400.0);
                let (x, y) = parse_coords(target.as_deref().unwrap_or("400,300"));
                let resp = bridge
                    .scroll(0.0, dy, x, y)
                    .map_err(|e| (ERR_SERVO_BRIDGE, format!("servo bridge scroll failed: {e}")))?;
                return Ok(json!({
                    "ok": true,
                    "action": action,
                    "lease_epoch": self.cp.lease_epoch,
                    "result": resp.get("dy").cloned().unwrap_or(Value::Null),
                }));
            }
            if action == "select" {
                let index = target.as_deref().and_then(|s| s.parse::<u64>().ok());
                let label = text.as_deref();
                let resp = bridge
                    .select(index, label)
                    .map_err(|e| (ERR_SERVO_BRIDGE, format!("servo bridge select failed: {e}")))?;
                return Ok(json!({
                    "ok": true,
                    "action": action,
                    "lease_epoch": self.cp.lease_epoch,
                    "result": resp.get("selected").cloned().unwrap_or(Value::Null),
                    "options": resp.get("options").cloned().unwrap_or(Value::Null),
                }));
            }
            let js = action_script(
                &action,
                target.as_deref(),
                text.as_deref(),
                script.as_deref(),
            );
            let resp = bridge.evaluate(&js).map_err(|e| {
                (
                    ERR_SERVO_BRIDGE,
                    format!("servo bridge step_action failed: {e}"),
                )
            })?;
            let result = resp.get("result").cloned().unwrap_or(Value::Null);
            return Ok(json!({
                "ok": true,
                "action": action,
                "lease_epoch": self.cp.lease_epoch,
                "result": result,
            }));
        }
        Ok(json!({"ok": true, "action": action, "lease_epoch": self.cp.lease_epoch}))
    }

    fn semantic_get_tree(&mut self, req: &RpcRequest) -> Result<Value, (i64, String)> {
        let sid = req
            .param_str("session_id")
            .ok_or((ERR_INVALID_PARAMS, "session_id required".to_string()))?;
        // 真实 Servo 桥（可选）：从真实 WebView 无障碍树取语义树并回填会话
        let mut bridge_complete: Option<bool> = None;
        if let Some(bridge) = self.servo_bridge.as_mut() {
            let resp = bridge.semantic_tree().map_err(|e| {
                (
                    ERR_SERVO_BRIDGE,
                    format!("servo bridge semantic.get_tree failed: {e}"),
                )
            })?;
            bridge_complete = resp.get("complete").and_then(Value::as_bool);
            let url = {
                let session = self
                    .sessions
                    .get(&sid)
                    .ok_or((ERR_NOT_FOUND, format!("session not found: {sid}")))?;
                session.url.clone()
            };
            let root_id = format!("#{}", self.node_counter);
            let bridge_nodes = resp
                .get("nodes")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let mut nodes: Vec<Value> = Vec::with_capacity(bridge_nodes.len());
            for (i, n) in bridge_nodes.iter().enumerate() {
                let role = n.get("role").and_then(Value::as_str).unwrap_or("Unknown");
                let name = n.get("name").and_then(Value::as_str).unwrap_or("");
                let value = n.get("value").and_then(Value::as_str).unwrap_or("");
                let label = if !name.is_empty() { name } else { value };
                let mut node = json!({
                    "node_id": format!("{root_id}-{i}"),
                    "role": role,
                    "name": mask_secrets(label),
                });
                if i == 0 || role == "RootWebArea" {
                    node["url"] = json!(mask_secrets(&url));
                }
                if let Some(b) = n.get("bounds") {
                    if !b.is_null() {
                        node["bounds"] = b.clone();
                    }
                }
                nodes.push(node);
            }
            if let Some(s) = self.sessions.get_mut(&sid) {
                s.semantic_nodes = nodes;
            }
        }
        let (url, title, nodes) = {
            let session = self
                .sessions
                .get(&sid)
                .ok_or((ERR_NOT_FOUND, format!("session not found: {sid}")))?;
            (
                session.url.clone(),
                session.title.clone(),
                session.semantic_nodes.clone(),
            )
        };
        // 契约三：语义树帧经双缓冲 SHM 槽 + 主进程侧校验（长度/CRC/schema）
        let payload = serde_json::to_vec(&json!({
            "session_id": sid, "url": url, "title": title, "nodes": nodes,
        }))
        .map_err(|e| (ERR_INVALID_PARAMS, format!("serialize frame failed: {e}")))?;
        self.shm
            .write_slot(Slot::A, &payload, SEMANTIC_SCHEMA)
            .map_err(|e| (ERR_SHM_FRAME, format!("shm slot busy: {e:?}")))?;
        if self.inject_violation {
            self.shm.tamper_slot(Slot::A, 0, b'X');
            self.inject_violation = false;
        }
        match self.frame_validator.accept(&mut self.shm, Slot::A) {
            Ok(frame) => {
                let mut value: Value = serde_json::from_slice(&frame)
                    .map_err(|e| (ERR_INVALID_PARAMS, format!("decode frame failed: {e}")))?;
                if let Some(complete) = bridge_complete {
                    value["complete"] = json!(complete);
                }
                Ok(value)
            }
            Err(e) => {
                self.shm_violations += 1;
                let kill = self.frame_validator.take_kill_signal();
                if kill {
                    // 同一 Worker 连续 N 次校验失败 → 强杀并轮换
                    let wid = self.sessions.get(&sid).and_then(|s| s.worker_id);
                    if let (Some(pool), Some(wid)) = (self.pool.as_mut(), wid) {
                        if let Ok((new_wid, _epoch)) = pool.kill_and_rotate(wid) {
                            if let Some(s) = self.sessions.get_mut(&sid) {
                                s.worker_id = Some(new_wid);
                            }
                        }
                    }
                }
                Err((ERR_SHM_FRAME, format!("semantic frame dropped: {e:?}")))
            }
        }
    }

    fn session_screenshot(&mut self, req: &RpcRequest) -> Result<Value, (i64, String)> {
        let sid = req
            .param_str("session_id")
            .ok_or((ERR_INVALID_PARAMS, "session_id required".to_string()))?;
        let session = self
            .sessions
            .get(&sid)
            .ok_or((ERR_NOT_FOUND, format!("session not found: {sid}")))?;
        if let Some(reason) = &session.handoff_suspended {
            return Err((ERR_HANDOFF, format!("session Handoff-Suspended: {reason}")));
        }
        if session.evicted {
            return Err((
                ERR_HANDOFF,
                "session is Cold-Evicted; restore required".to_string(),
            ));
        }
        let Some(bridge) = self.servo_bridge.as_mut() else {
            return Err((ERR_SERVO_BRIDGE, "servo bridge not configured".to_string()));
        };
        let resp = bridge.screenshot().map_err(|e| {
            (
                ERR_SERVO_BRIDGE,
                format!("servo bridge screenshot failed: {e}"),
            )
        })?;
        Ok(json!({
            "session_id": sid,
            "width": resp.get("width").cloned().unwrap_or(Value::Null),
            "height": resp.get("height").cloned().unwrap_or(Value::Null),
            "bytes": resp.get("bytes").cloned().unwrap_or(Value::Null),
            "non_blank_pixels": resp.get("non_blank_pixels").cloned().unwrap_or(Value::Null),
            "total_pixels": resp.get("total_pixels").cloned().unwrap_or(Value::Null),
            "png_base64": resp.get("png_base64").cloned().unwrap_or(Value::Null),
        }))
    }

    fn lease_acquire(
        &mut self,
        cap: &CapabilityToken,
        req: &RpcRequest,
    ) -> Result<Value, (i64, String)> {
        let sid = req
            .param_str("session_id")
            .ok_or((ERR_INVALID_PARAMS, "session_id required".to_string()))?;
        let epoch = self.cp.lease_epoch;
        let owner = match cap {
            CapabilityToken::Agent { agent_id, .. } => Owner::Agent(agent_id.clone()),
            _ => Owner::Human,
        };
        let session = self
            .sessions
            .get_mut(&sid)
            .ok_or((ERR_NOT_FOUND, format!("session not found: {sid}")))?;
        if matches!(cap, CapabilityToken::Agent { .. }) && !session.policy.allow_agent_owned_lease {
            return Err((
                ERR_FORBIDDEN,
                "SessionPolicy denies Agent-Owned lease".to_string(),
            ));
        }
        if session.evicted {
            return Err((
                ERR_HANDOFF,
                "session is Cold-Evicted; restore required".to_string(),
            ));
        }
        session.owner = owner.clone();
        session.lease_epoch = epoch;
        let lease = match &owner {
            Owner::Agent(a) => LeaseState::AgentOwned {
                agent_id: a.clone(),
            },
            _ => LeaseState::HumanOwned,
        };
        let render = if matches!(owner, Owner::Human) {
            RenderState::AttachedVisible
        } else {
            RenderState::DetachedSemantic
        };
        let _ = self.arbiter.set_lease(&sid, lease);
        let _ = self.arbiter.set_render(&sid, render);
        let _ = self.arbiter.touch(&sid);
        Ok(json!({"session_id": sid, "owner": owner.label(), "lease_epoch": epoch}))
    }

    fn handoff_release(&mut self, req: &RpcRequest) -> Result<Value, (i64, String)> {
        let sid = req
            .param_str("session_id")
            .ok_or((ERR_INVALID_PARAMS, "session_id required".to_string()))?;
        let epoch = self.cp.lease_epoch;
        let session = self
            .sessions
            .get_mut(&sid)
            .ok_or((ERR_NOT_FOUND, format!("session not found: {sid}")))?;
        let was_suspended = session.handoff_suspended.take().is_some();
        session.owner = Owner::Human;
        session.lease_epoch = epoch;
        let _ = self.arbiter.set_lease(&sid, LeaseState::HumanOwned);
        let _ = self.arbiter.set_render(&sid, RenderState::AttachedVisible);
        let _ = self.arbiter.touch(&sid);
        Ok(
            json!({"released": true, "session_id": sid, "was_suspended": was_suspended, "owner": "human"}),
        )
    }

    fn session_evict_cold(&mut self, req: &RpcRequest) -> Result<Value, (i64, String)> {
        let sid = req
            .param_str("session_id")
            .ok_or((ERR_INVALID_PARAMS, "session_id required".to_string()))?;
        if !self.sessions.contains_key(&sid) {
            return Err((ERR_NOT_FOUND, format!("session not found: {sid}")));
        }
        let record = match self.arbiter.evict_cold(&sid) {
            Ok(r) => r,
            Err(ArbiterError::NotFound { .. }) => {
                return Err((ERR_NOT_FOUND, format!("session not found: {sid}")));
            }
            Err(e) => return Err((ERR_INVALID_PARAMS, format!("{e:?}"))),
        };
        let mut worker_id = None;
        if let Some(s) = self.sessions.get_mut(&sid) {
            s.evicted = true;
            worker_id = s.worker_id.take();
        }
        if let (Some(pool), Some(wid)) = (self.pool.as_mut(), worker_id) {
            let _ = pool.close(wid);
        }
        let value = serde_json::to_value(&record).unwrap_or(Value::Null);
        self.evicted.push(value.clone());
        Ok(json!({"evicted": value}))
    }

    fn policy_set_session(&mut self, req: &RpcRequest) -> Result<Value, (i64, String)> {
        let sid = req
            .param_str("session_id")
            .ok_or((ERR_INVALID_PARAMS, "session_id required".to_string()))?;
        let session = self
            .sessions
            .get_mut(&sid)
            .ok_or((ERR_NOT_FOUND, format!("session not found: {sid}")))?;
        let p = &mut session.policy;
        if let Some(arr) = req.params.get("domain_whitelist").and_then(Value::as_array) {
            p.domain_whitelist = arr
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
        }
        if let Some(v) = req
            .params
            .get("allow_agent_owned_lease")
            .and_then(Value::as_bool)
        {
            p.allow_agent_owned_lease = v;
        }
        if let Some(v) = req
            .params
            .get("trusted_input_enabled")
            .and_then(Value::as_bool)
        {
            p.trusted_input_enabled = v;
        }
        if let Some(v) = req
            .params
            .get("interrupt_watchdog_enabled")
            .and_then(Value::as_bool)
        {
            p.interrupt_watchdog_enabled = v;
        }
        if let Some(arr) = req
            .params
            .get("no_archive_domains")
            .and_then(Value::as_array)
        {
            p.no_archive_domains = arr
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
        }
        if let Some(arr) = req
            .params
            .get("metadata_only_domains")
            .and_then(Value::as_array)
        {
            p.metadata_only_domains = arr
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
        }
        let out = policy_json(p);
        Ok(json!({"ok": true, "session_id": sid, "policy": out}))
    }

    fn policy_override(&mut self, req: &RpcRequest) -> Result<Value, (i64, String)> {
        let sid = req
            .param_str("session_id")
            .ok_or((ERR_INVALID_PARAMS, "session_id required".to_string()))?;
        let field = req
            .param_str("field")
            .ok_or((ERR_INVALID_PARAMS, "field required".to_string()))?;
        let value = req
            .params
            .get("value")
            .cloned()
            .ok_or((ERR_INVALID_PARAMS, "value required".to_string()))?;
        let session = self
            .sessions
            .get_mut(&sid)
            .ok_or((ERR_NOT_FOUND, format!("session not found: {sid}")))?;
        let p = &mut session.policy;
        match field.as_str() {
            "allow_agent_owned_lease" => {
                p.allow_agent_owned_lease = value.as_bool().unwrap_or(false);
            }
            "trusted_input_enabled" => {
                p.trusted_input_enabled = value.as_bool().unwrap_or(false);
            }
            "interrupt_watchdog_enabled" => {
                p.interrupt_watchdog_enabled = value.as_bool().unwrap_or(false);
            }
            "domain_whitelist" => {
                p.domain_whitelist = value
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
            }
            "no_archive_domains" => {
                p.no_archive_domains = value
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
            }
            "metadata_only_domains" => {
                p.metadata_only_domains = value
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
            }
            other => return Err((ERR_INVALID_PARAMS, format!("unknown policy field: {other}"))),
        }
        Ok(json!({"ok": true, "session_id": sid, "field": field, "value": value}))
    }
}

/// 解析 `"x,y"` 坐标字符串（用于 `hover` / `click_at` / `wheel` 动作）。
fn parse_coords(s: &str) -> (f64, f64) {
    let mut parts = s.split(',');
    let x = parts
        .next()
        .and_then(|v| v.trim().parse::<f64>().ok())
        .unwrap_or(0.0);
    let y = parts
        .next()
        .and_then(|v| v.trim().parse::<f64>().ok())
        .unwrap_or(0.0);
    (x, y)
}

/// MCP `tools/list` 暴露的控制面工具（与 ACL 方法域一一对应）。
/// 把控制面 step_action 翻译为在真实 WebView 中执行的 JS。
fn action_script(
    action: &str,
    target: Option<&str>,
    text: Option<&str>,
    script: Option<&str>,
) -> String {
    if let Some(s) = script {
        return s.to_string();
    }
    let lit = |s: &str| serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string());
    match action {
        "scroll" => {
            let y = target.and_then(|t| t.parse::<f64>().ok()).unwrap_or(400.0);
            format!("window.scrollTo(0, {y}); 'scrolled:' + String(window.scrollY)")
        }
        "click" => match target {
            Some(sel) => format!(
                "(() => {{ const el = document.querySelector({}); if (!el) return 'not-found'; el.click(); return 'clicked'; }})()",
                lit(sel)
            ),
            None => "(() => { const el = document.activeElement; if (el && el.click) { el.click(); return 'clicked-active'; } return 'no-target'; })()".to_string(),
        },
        "type" => match target {
            Some(sel) => format!(
                "(() => {{ const el = document.querySelector({}); if (!el) return 'not-found'; el.focus(); el.value = {}; el.dispatchEvent(new Event('input', {{ bubbles: true }})); return 'typed'; }})()",
                lit(sel),
                lit(text.unwrap_or(""))
            ),
            None => "'no-target'".to_string(),
        },
        _ => "document.title".to_string(),
    }
}

fn mcp_tools() -> Vec<Value> {
    let write_props = json!({
        "session_id": {"type": "string"},
        "lease_epoch": {"type": "integer"},
        "request_id": {"type": "string"},
    });
    vec![
        json!({"name": "session.create", "description": "Create a session (Human or whitelisted Agent)",
               "inputSchema": {"type": "object", "properties": {
                   "session_id": {"type": "string"}, "agent_id": {"type": "string"},
                   "domains": {"type": "array", "items": {"type": "string"}},
                   "url": {"type": "string"}, "bytes": {"type": "integer"},
                   "lease_epoch": {"type": "integer"}, "request_id": {"type": "string"}},
                   "required": ["session_id", "lease_epoch", "request_id"]}}),
        json!({"name": "session.list", "description": "List sessions visible to the token",
               "inputSchema": {"type": "object", "properties": {}}}),
        json!({"name": "session.close", "description": "Close a session",
               "inputSchema": {"type": "object", "properties": write_props, "required": ["session_id", "lease_epoch", "request_id"]}}),
        json!({"name": "navigate", "description": "Navigate a session (Agent restricted by SessionPolicy domains)",
               "inputSchema": {"type": "object", "properties": {
                   "session_id": {"type": "string"}, "url": {"type": "string"},
                   "title": {"type": "string"}, "text": {"type": "string"},
                   "lease_epoch": {"type": "integer"}, "request_id": {"type": "string"}},
                   "required": ["session_id", "url", "lease_epoch", "request_id"]}}),
        json!({"name": "step_action", "description": "Submit an action (click/type/scroll/wait/key/press/back/forward/reload/hover/click_at/wheel/type_keys/scroll_by/select/evaluate)",
               "inputSchema": {"type": "object", "properties": {
                   "session_id": {"type": "string"}, "action": {"type": "string"},
                   "target": {"type": "string"}, "text": {"type": "string"},
                   "lease_epoch": {"type": "integer"}, "request_id": {"type": "string"}},
                   "required": ["session_id", "action", "lease_epoch", "request_id"]}}),
        json!({"name": "semantic.get_tree", "description": "Read the desensitized semantic tree",
               "inputSchema": {"type": "object", "properties": {"session_id": {"type": "string"}}, "required": ["session_id"]}}),
        json!({"name": "session.screenshot", "description": "Human-only: capture a PNG screenshot of the real WebView",
               "inputSchema": {"type": "object", "properties": write_props, "required": ["session_id", "lease_epoch", "request_id"]}}),
        json!({"name": "lease.acquire", "description": "Acquire an Agent-Owned or Human-Owned lease",
               "inputSchema": {"type": "object", "properties": write_props, "required": ["session_id", "lease_epoch", "request_id"]}}),
        json!({"name": "lease.renew", "description": "Renew the lease",
               "inputSchema": {"type": "object", "properties": write_props, "required": ["session_id", "lease_epoch", "request_id"]}}),
        json!({"name": "lease.preempt", "description": "Human-only preemption: bump lease_epoch, clear pending actions, rotate workers",
               "inputSchema": {"type": "object", "properties": {}}}),
        json!({"name": "handoff.release", "description": "Human-only: release a Handoff-Suspended session",
               "inputSchema": {"type": "object", "properties": {"session_id": {"type": "string"}}, "required": ["session_id"]}}),
        json!({"name": "session.evict_cold", "description": "Human-only: cold-evict a session",
               "inputSchema": {"type": "object", "properties": write_props, "required": ["session_id", "lease_epoch", "request_id"]}}),
        json!({"name": "policy.set_session", "description": "Human-only: set SessionPolicy for a session",
               "inputSchema": {"type": "object", "properties": {"session_id": {"type": "string"}}, "required": ["session_id"]}}),
        json!({"name": "policy.override", "description": "Human-only: override one SessionPolicy field",
               "inputSchema": {"type": "object", "properties": {"session_id": {"type": "string"}, "field": {"type": "string"}, "value": {}}, "required": ["session_id", "field", "value"]}}),
        json!({"name": "presentation.attach", "description": "Human-only: attach presentation",
               "inputSchema": {"type": "object", "properties": {}}}),
        json!({"name": "presentation.detach", "description": "Human-only: detach presentation",
               "inputSchema": {"type": "object", "properties": {}}}),
        json!({"name": "audit.tail", "description": "Human-only: read recent audit entries",
               "inputSchema": {"type": "object", "properties": {"limit": {"type": "integer"}}}}),
        json!({"name": "spool.status", "description": "Human-only: spool/memory/worker status",
               "inputSchema": {"type": "object", "properties": {}}}),
    ]
}

fn actor_of(cap: &CapabilityToken) -> String {
    match cap {
        CapabilityToken::Human => "human".to_string(),
        CapabilityToken::Agent { agent_id, .. } => format!("agent:{agent_id}"),
        CapabilityToken::Graph => "graph".to_string(),
    }
}

fn triplet_of(req: &RpcRequest) -> Option<WriteTriplet> {
    if req.method == "lease.preempt" || !zenith_ipc::is_write_method(&req.method) {
        return None;
    }
    Some(WriteTriplet {
        session_id: req.param_str("session_id")?,
        lease_epoch: req.param_u64("lease_epoch")?,
        request_id: req.param_str("request_id")?,
    })
}

fn policy_json(p: &SessionPolicy) -> Value {
    let mut domains: Vec<&String> = p.domain_whitelist.iter().collect();
    domains.sort();
    json!({
        "session_id": p.session_id,
        "domain_whitelist": domains,
        "allow_agent_owned_lease": p.allow_agent_owned_lease,
        "trusted_input_enabled": p.trusted_input_enabled,
        "interrupt_watchdog_enabled": p.interrupt_watchdog_enabled,
    })
}

fn record_of(s: &Session) -> EvictedSessionRecord {
    EvictedSessionRecord {
        session_id: s.session_id.clone(),
        url: s.url.clone(),
        scroll_x: 0.0,
        scroll_y: s.scroll_y,
        viewport_w: s.viewport.0,
        viewport_h: s.viewport.1,
        dpr: s.dpr,
        page_zoom: s.page_zoom,
        storage_partition: s.storage_partition.clone(),
        causal_parent: s.causal_parent.clone(),
    }
}

fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = host_port.split(':').next().unwrap_or(host_port);
    host.to_ascii_lowercase()
}

fn ok(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn error(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message.into()}})
}

/// 默认令牌注册表（测试与 `main` 共用）：Human 令牌 + 一个 Agent 令牌（白名单会话）。
pub fn default_registry(
    agent_token: &str,
    human_token: &str,
    agent_id: &str,
    whitelist: &[String],
) -> TokenRegistry {
    let mut reg = TokenRegistry::new();
    reg.issue(human_token, CapabilityToken::Human);
    reg.issue(
        agent_token,
        CapabilityToken::Agent {
            agent_id: agent_id.to_string(),
            whitelist_sessions: whitelist.iter().cloned().collect(),
        },
    );
    reg
}
