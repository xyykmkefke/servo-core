//! zenith-arbiter — Gate 3：租约感知的 `Cold-Evicted` 内存仲裁与背压控制（总书 2.4）。
//!
//! 规则：
//! - 全局 RAM 接近预算上限时，**严禁**驱逐 `Attached-Visible`、`Handoff-Suspended`
//!   及持有活跃 `Agent-Owned` 租约的会话；
//! - 仅按 LRU 顺序冷驱逐处于 `Detached-Semantic` 或 `Frozen-Suspended` 且租约为
//!   `Unowned` 的后台会话；
//! - 若全为活跃任务，对新会话创建请求返回 `ResourceExhausted` 背压错误（且不提交任何驱逐）；
//! - 冷驱逐后保留不足 1KB 的 `EvictedSessionRecord`，供 `servo-core` 原地重建恢复。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RenderState {
    AttachedVisible,
    DetachedSemantic,
    FrozenSuspended,
    ColdEvicted,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LeaseState {
    HumanOwned,
    AgentOwned { agent_id: String },
    HandoffSuspended { reason: String },
    Unowned,
}

/// `Cold-Evicted` 归档态保留的轻量元数据（< 1KB）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EvictedSessionRecord {
    pub session_id: String,
    pub url: String,
    pub scroll_x: f64,
    pub scroll_y: f64,
    pub viewport_w: u32,
    pub viewport_h: u32,
    pub dpr: f64,
    pub page_zoom: f64,
    pub storage_partition: String,
    pub causal_parent: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SessionMem {
    pub record: EvictedSessionRecord,
    pub render: RenderState,
    pub lease: LeaseState,
    pub bytes: u64,
    pub last_used: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArbiterError {
    ResourceExhausted {
        requested: u64,
        budget: u64,
        in_use: u64,
    },
    NotFound {
        session_id: String,
    },
    AlreadyExists {
        session_id: String,
    },
}

impl std::fmt::Display for ArbiterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for ArbiterError {}

#[derive(Clone, Debug)]
pub struct MemoryArbiter {
    budget: u64,
    sessions: BTreeMap<String, SessionMem>,
    tick: u64,
    evicted: Vec<EvictedSessionRecord>,
}

impl MemoryArbiter {
    pub fn new(budget: u64) -> Self {
        Self {
            budget,
            sessions: BTreeMap::new(),
            tick: 0,
            evicted: Vec::new(),
        }
    }

    pub fn budget(&self) -> u64 {
        self.budget
    }

    pub fn in_use(&self) -> u64 {
        self.sessions.values().map(|s| s.bytes).sum()
    }

    pub fn sessions(&self) -> impl Iterator<Item = &SessionMem> {
        self.sessions.values()
    }

    pub fn get(&self, session_id: &str) -> Option<&SessionMem> {
        self.sessions.get(session_id)
    }

    pub fn evicted(&self) -> &[EvictedSessionRecord] {
        &self.evicted
    }

    pub fn is_evictable(s: &SessionMem) -> bool {
        matches!(
            s.render,
            RenderState::DetachedSemantic | RenderState::FrozenSuspended
        ) && matches!(s.lease, LeaseState::Unowned)
    }

    /// 登记一个已存在会话（不触发驱逐）。
    pub fn register(
        &mut self,
        record: EvictedSessionRecord,
        render: RenderState,
        lease: LeaseState,
        bytes: u64,
    ) -> Result<(), ArbiterError> {
        if self.sessions.contains_key(&record.session_id) {
            return Err(ArbiterError::AlreadyExists {
                session_id: record.session_id,
            });
        }
        self.tick += 1;
        let last_used = self.tick;
        self.sessions.insert(
            record.session_id.clone(),
            SessionMem {
                record,
                render,
                lease,
                bytes,
                last_used,
            },
        );
        Ok(())
    }

    /// 新会话创建请求：超预算时按 LRU 冷驱逐可驱逐会话；仍不足则返回
    /// `ResourceExhausted` 背压错误（且不提交任何驱逐）。
    pub fn request_new_session(
        &mut self,
        record: EvictedSessionRecord,
        render: RenderState,
        lease: LeaseState,
        bytes: u64,
    ) -> Result<(), ArbiterError> {
        if self.sessions.contains_key(&record.session_id) {
            return Err(ArbiterError::AlreadyExists {
                session_id: record.session_id,
            });
        }
        let in_use = self.in_use();
        if in_use + bytes <= self.budget {
            return self.register(record, render, lease, bytes);
        }
        // 计划：按 LRU 顺序挑选可驱逐会话，先模拟再提交
        let mut candidates: Vec<(u64, String)> = self
            .sessions
            .values()
            .filter(|s| Self::is_evictable(s))
            .map(|s| (s.last_used, s.record.session_id.clone()))
            .collect();
        candidates.sort_by_key(|(t, _)| *t);
        let mut freed = 0u64;
        let mut plan: Vec<String> = Vec::new();
        for (_, id) in candidates {
            if in_use - freed + bytes <= self.budget {
                break;
            }
            freed += self.sessions[&id].bytes;
            plan.push(id);
        }
        if in_use - freed + bytes > self.budget {
            return Err(ArbiterError::ResourceExhausted {
                requested: bytes,
                budget: self.budget,
                in_use,
            });
        }
        for id in plan {
            if let Some(s) = self.sessions.remove(&id) {
                self.evicted.push(s.record);
            }
        }
        self.register(record, render, lease, bytes)
    }

    /// 更新 LRU 时间戳。
    pub fn touch(&mut self, session_id: &str) -> Result<(), ArbiterError> {
        self.tick += 1;
        let tick = self.tick;
        let s = self
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| ArbiterError::NotFound {
                session_id: session_id.to_string(),
            })?;
        s.last_used = tick;
        Ok(())
    }

    pub fn set_render(
        &mut self,
        session_id: &str,
        render: RenderState,
    ) -> Result<(), ArbiterError> {
        let s = self
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| ArbiterError::NotFound {
                session_id: session_id.to_string(),
            })?;
        s.render = render;
        Ok(())
    }

    pub fn set_lease(&mut self, session_id: &str, lease: LeaseState) -> Result<(), ArbiterError> {
        let s = self
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| ArbiterError::NotFound {
                session_id: session_id.to_string(),
            })?;
        s.lease = lease;
        Ok(())
    }

    /// 显式人工接口 `session.evict_cold`（不经控制面自动仲裁）。
    pub fn evict_cold(&mut self, session_id: &str) -> Result<EvictedSessionRecord, ArbiterError> {
        let s = self
            .sessions
            .remove(session_id)
            .ok_or_else(|| ArbiterError::NotFound {
                session_id: session_id.to_string(),
            })?;
        self.evicted.push(s.record.clone());
        Ok(s.record)
    }

    /// 会话关闭：直接移除，不进入归档。
    pub fn remove(&mut self, session_id: &str) -> Result<(), ArbiterError> {
        self.sessions
            .remove(session_id)
            .ok_or_else(|| ArbiterError::NotFound {
                session_id: session_id.to_string(),
            })?;
        Ok(())
    }

    /// 从归档记录原地重建恢复（按新会话预算检查，必要时按 LRU 驱逐）。
    pub fn restore(&mut self, session_id: &str, bytes: u64) -> Result<(), ArbiterError> {
        let idx = self
            .evicted
            .iter()
            .position(|r| r.session_id == session_id)
            .ok_or_else(|| ArbiterError::NotFound {
                session_id: session_id.to_string(),
            })?;
        let record = self.evicted[idx].clone();
        self.request_new_session(
            record,
            RenderState::AttachedVisible,
            LeaseState::HumanOwned,
            bytes,
        )?;
        self.evicted.remove(idx);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: &str) -> EvictedSessionRecord {
        EvictedSessionRecord {
            session_id: id.to_string(),
            url: format!("https://docs.rs/{id}"),
            scroll_x: 0.0,
            scroll_y: 120.0,
            viewport_w: 1280,
            viewport_h: 800,
            dpr: 2.0,
            page_zoom: 1.0,
            storage_partition: "default".to_string(),
            causal_parent: Some("n-parent".to_string()),
        }
    }

    #[test]
    fn lease_aware_lru_eviction_and_backpressure() {
        let mut arb = MemoryArbiter::new(1000);
        arb.register(
            record("s1"),
            RenderState::AttachedVisible,
            LeaseState::HumanOwned,
            300,
        )
        .unwrap();
        arb.register(
            record("s2"),
            RenderState::DetachedSemantic,
            LeaseState::Unowned,
            300,
        )
        .unwrap();
        arb.register(
            record("s3"),
            RenderState::FrozenSuspended,
            LeaseState::Unowned,
            300,
        )
        .unwrap();
        arb.register(
            record("s4"),
            RenderState::DetachedSemantic,
            LeaseState::AgentOwned {
                agent_id: "a7".into(),
            },
            100,
        )
        .unwrap();
        assert_eq!(arb.in_use(), 1000);

        // 新会话 200B：按 LRU 驱逐 s2，s1/s4 不可驱逐
        arb.request_new_session(
            record("s5"),
            RenderState::AttachedVisible,
            LeaseState::HumanOwned,
            200,
        )
        .unwrap();
        assert_eq!(arb.evicted().len(), 1);
        assert_eq!(arb.evicted()[0].session_id, "s2");
        assert!(arb.get("s2").is_none());
        assert!(arb.get("s4").is_some());
        assert_eq!(arb.in_use(), 900);

        // 新会话 500B：仅剩 s3 可驱逐（300B），仍不足 → 背压错误且不提交驱逐
        let err = arb
            .request_new_session(
                record("s6"),
                RenderState::AttachedVisible,
                LeaseState::HumanOwned,
                500,
            )
            .unwrap_err();
        assert_eq!(
            err,
            ArbiterError::ResourceExhausted {
                requested: 500,
                budget: 1000,
                in_use: 900
            }
        );
        assert_eq!(arb.evicted().len(), 1);
        assert!(arb.get("s3").is_some());

        // Handoff-Suspended 即使 Unowned 也不可驱逐
        arb.set_lease(
            "s3",
            LeaseState::HandoffSuspended {
                reason: "2fa".into(),
            },
        )
        .unwrap();
        assert!(!MemoryArbiter::is_evictable(arb.get("s3").unwrap()));

        // 显式人工接口 session.evict_cold
        let rec = arb.evict_cold("s1").unwrap();
        assert_eq!(rec.session_id, "s1");
        assert_eq!(arb.in_use(), 600);
        assert_eq!(arb.evicted().len(), 2);

        // 归档记录 < 1KB
        let bytes = serde_json::to_vec(&rec).unwrap();
        assert!(bytes.len() < 1024, "record is {} bytes", bytes.len());
    }

    #[test]
    fn restore_rehydrates_from_evicted_record() {
        let mut arb = MemoryArbiter::new(1000);
        arb.register(
            record("s1"),
            RenderState::DetachedSemantic,
            LeaseState::Unowned,
            400,
        )
        .unwrap();
        arb.register(
            record("s2"),
            RenderState::AttachedVisible,
            LeaseState::HumanOwned,
            400,
        )
        .unwrap();
        // 新会话 400B：驱逐 s1 后刚好放下
        arb.request_new_session(
            record("s3"),
            RenderState::AttachedVisible,
            LeaseState::HumanOwned,
            400,
        )
        .unwrap();
        assert_eq!(arb.evicted()[0].session_id, "s1");
        // 恢复 s1：预算已满且 s3/s2 不可驱逐 → 背压
        let err = arb.restore("s1", 400).unwrap_err();
        assert!(matches!(err, ArbiterError::ResourceExhausted { .. }));
        // 释放 s3 后恢复成功
        arb.remove("s3").unwrap();
        arb.restore("s1", 400).unwrap();
        let s = arb.get("s1").unwrap();
        assert_eq!(s.render, RenderState::AttachedVisible);
        assert_eq!(s.lease, LeaseState::HumanOwned);
        assert_eq!(s.record.url, "https://docs.rs/s1");
        assert!(arb.evicted().is_empty());
    }

    #[test]
    fn lru_order_and_multi_eviction() {
        let mut arb = MemoryArbiter::new(1000);
        arb.register(
            record("s1"),
            RenderState::DetachedSemantic,
            LeaseState::Unowned,
            300,
        )
        .unwrap();
        arb.register(
            record("s2"),
            RenderState::DetachedSemantic,
            LeaseState::Unowned,
            300,
        )
        .unwrap();
        arb.register(
            record("s3"),
            RenderState::DetachedSemantic,
            LeaseState::Unowned,
            300,
        )
        .unwrap();
        arb.touch("s1").unwrap();
        arb.request_new_session(
            record("s4"),
            RenderState::AttachedVisible,
            LeaseState::HumanOwned,
            500,
        )
        .unwrap();
        let ids: Vec<&str> = arb
            .evicted()
            .iter()
            .map(|r| r.session_id.as_str())
            .collect();
        assert_eq!(ids, vec!["s2", "s3"]);
        assert!(arb.get("s1").is_some());
        assert!(arb.get("s4").is_some());
        assert_eq!(arb.in_use(), 800);
    }

    #[test]
    fn exact_budget_fit_does_not_evict() {
        let mut arb = MemoryArbiter::new(1000);
        arb.register(
            record("s1"),
            RenderState::DetachedSemantic,
            LeaseState::Unowned,
            400,
        )
        .unwrap();
        arb.request_new_session(
            record("s2"),
            RenderState::AttachedVisible,
            LeaseState::HumanOwned,
            600,
        )
        .unwrap();
        assert!(arb.evicted().is_empty());
        assert!(arb.get("s1").is_some());
        assert_eq!(arb.in_use(), 1000);
    }

    #[test]
    fn evictability_matrix() {
        let cases = [
            (RenderState::AttachedVisible, LeaseState::Unowned, false),
            (RenderState::DetachedSemantic, LeaseState::HumanOwned, false),
            (
                RenderState::FrozenSuspended,
                LeaseState::AgentOwned {
                    agent_id: "a7".into(),
                },
                false,
            ),
            (
                RenderState::DetachedSemantic,
                LeaseState::HandoffSuspended {
                    reason: "captcha".into(),
                },
                false,
            ),
            (RenderState::DetachedSemantic, LeaseState::Unowned, true),
            (RenderState::FrozenSuspended, LeaseState::Unowned, true),
        ];
        for (render, lease, expected) in cases {
            let s = SessionMem {
                record: record("x"),
                render,
                lease,
                bytes: 1,
                last_used: 1,
            };
            assert_eq!(MemoryArbiter::is_evictable(&s), expected, "{render:?}");
        }
    }

    #[test]
    fn restore_respects_budget_and_errors() {
        let mut arb = MemoryArbiter::new(1000);
        arb.register(
            record("s1"),
            RenderState::DetachedSemantic,
            LeaseState::Unowned,
            400,
        )
        .unwrap();
        arb.register(
            record("s2"),
            RenderState::AttachedVisible,
            LeaseState::HumanOwned,
            400,
        )
        .unwrap();
        arb.register(
            record("s3"),
            RenderState::DetachedSemantic,
            LeaseState::Unowned,
            200,
        )
        .unwrap();
        arb.evict_cold("s1").unwrap();
        arb.request_new_session(
            record("s4"),
            RenderState::AttachedVisible,
            LeaseState::HumanOwned,
            400,
        )
        .unwrap();
        assert_eq!(arb.in_use(), 1000);
        // s1 恢复需 400B：仅 s3(200B) 可驱逐，仍不足 → 背压且不提交驱逐
        let err = arb.restore("s1", 400).unwrap_err();
        assert!(matches!(err, ArbiterError::ResourceExhausted { .. }));
        assert!(arb.get("s3").is_some());
        assert_eq!(arb.evicted().len(), 1);
        // 释放 s4 后恢复成功
        arb.remove("s4").unwrap();
        arb.restore("s1", 400).unwrap();
        assert!(arb.get("s1").is_some());
        assert!(arb.get("s3").is_some());
        assert!(arb.evicted().is_empty());
        // 已恢复 / 不存在的归档记录
        assert_eq!(
            arb.restore("s1", 400).unwrap_err(),
            ArbiterError::NotFound {
                session_id: "s1".to_string()
            }
        );
        assert!(matches!(
            arb.restore("nope", 1).unwrap_err(),
            ArbiterError::NotFound { .. }
        ));
    }

    #[test]
    fn duplicate_and_missing_session_errors() {
        let mut arb = MemoryArbiter::new(1000);
        arb.register(
            record("s1"),
            RenderState::DetachedSemantic,
            LeaseState::Unowned,
            100,
        )
        .unwrap();
        assert_eq!(
            arb.register(
                record("s1"),
                RenderState::DetachedSemantic,
                LeaseState::Unowned,
                100
            )
            .unwrap_err(),
            ArbiterError::AlreadyExists {
                session_id: "s1".to_string()
            }
        );
        assert!(matches!(
            arb.request_new_session(
                record("s1"),
                RenderState::AttachedVisible,
                LeaseState::HumanOwned,
                100
            )
            .unwrap_err(),
            ArbiterError::AlreadyExists { .. }
        ));
        assert!(matches!(
            arb.touch("missing").unwrap_err(),
            ArbiterError::NotFound { .. }
        ));
        assert!(matches!(
            arb.set_render("missing", RenderState::AttachedVisible)
                .unwrap_err(),
            ArbiterError::NotFound { .. }
        ));
        assert!(matches!(
            arb.set_lease("missing", LeaseState::Unowned).unwrap_err(),
            ArbiterError::NotFound { .. }
        ));
        assert!(matches!(
            arb.evict_cold("missing").unwrap_err(),
            ArbiterError::NotFound { .. }
        ));
        assert!(matches!(
            arb.remove("missing").unwrap_err(),
            ArbiterError::NotFound { .. }
        ));
    }

    #[test]
    fn zero_budget_allows_only_zero_byte_sessions() {
        let mut arb = MemoryArbiter::new(0);
        arb.register(
            record("s0"),
            RenderState::AttachedVisible,
            LeaseState::HumanOwned,
            0,
        )
        .unwrap();
        assert_eq!(arb.in_use(), 0);
        let err = arb
            .request_new_session(
                record("s1"),
                RenderState::AttachedVisible,
                LeaseState::HumanOwned,
                1,
            )
            .unwrap_err();
        assert_eq!(
            err,
            ArbiterError::ResourceExhausted {
                requested: 1,
                budget: 0,
                in_use: 0
            }
        );
        assert!(arb.get("s1").is_none());
        assert!(arb.evicted().is_empty());
    }

    #[test]
    fn oversized_request_backpressures_without_evicting() {
        let mut arb = MemoryArbiter::new(500);
        for id in ["s1", "s2", "s3"] {
            arb.register(
                record(id),
                RenderState::DetachedSemantic,
                LeaseState::Unowned,
                100,
            )
            .unwrap();
        }
        let err = arb
            .request_new_session(
                record("big"),
                RenderState::AttachedVisible,
                LeaseState::HumanOwned,
                600,
            )
            .unwrap_err();
        assert_eq!(
            err,
            ArbiterError::ResourceExhausted {
                requested: 600,
                budget: 500,
                in_use: 300
            }
        );
        assert!(arb.evicted().is_empty());
        assert_eq!(arb.in_use(), 300);
        assert_eq!(arb.sessions().count(), 3);
    }

    #[test]
    fn evict_cold_restore_roundtrip_and_repeat_errors() {
        let mut arb = MemoryArbiter::new(1000);
        arb.register(
            record("s1"),
            RenderState::AttachedVisible,
            LeaseState::HumanOwned,
            200,
        )
        .unwrap();
        let evicted = arb.evict_cold("s1").unwrap();
        assert_eq!(evicted.session_id, "s1");
        assert_eq!(arb.in_use(), 0);
        assert!(matches!(
            arb.evict_cold("s1").unwrap_err(),
            ArbiterError::NotFound { .. }
        ));
        assert!(matches!(
            arb.remove("s1").unwrap_err(),
            ArbiterError::NotFound { .. }
        ));
        assert_eq!(arb.evicted().len(), 1);

        arb.restore("s1", 300).unwrap();
        assert!(arb.evicted().is_empty());
        let s = arb.get("s1").unwrap();
        assert_eq!(s.bytes, 300);
        assert!(matches!(s.render, RenderState::AttachedVisible));
        assert!(matches!(s.lease, LeaseState::HumanOwned));
        assert_eq!(arb.in_use(), 300);
    }

    #[test]
    fn restore_conflict_keeps_evicted_record() {
        let mut arb = MemoryArbiter::new(1000);
        arb.register(
            record("s1"),
            RenderState::DetachedSemantic,
            LeaseState::Unowned,
            100,
        )
        .unwrap();
        arb.evict_cold("s1").unwrap();
        arb.register(
            record("s1"),
            RenderState::AttachedVisible,
            LeaseState::HumanOwned,
            100,
        )
        .unwrap();
        assert!(matches!(
            arb.restore("s1", 100).unwrap_err(),
            ArbiterError::AlreadyExists { .. }
        ));
        assert_eq!(arb.evicted().len(), 1);
        assert_eq!(arb.evicted()[0].session_id, "s1");
        assert!(matches!(
            arb.restore("never-evicted", 100).unwrap_err(),
            ArbiterError::NotFound { .. }
        ));
    }
}
