//! Gate 1 · G3：Per-Pipeline `SessionPolicy` 下传与 `SetTrustedInputValue` 受保护凭据抽象。
//!
//! 原生 `SetTrustedInputValue`（不进可见输入历史、不进 Spool）需在 Servo fork 的
//! `ScriptThread` 加入口；本模块先冻结跨进程下传的数据结构与不泄露值的封装。

use std::collections::HashSet;
use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// Per-Pipeline 会话策略（由主进程 PEP 下传，Agent 不可修改自身策略）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionPolicy {
    pub session_id: String,
    pub domain_whitelist: HashSet<String>,
    pub allow_agent_owned_lease: bool,
    pub trusted_input_enabled: bool,
    pub interrupt_watchdog_enabled: bool,
    pub no_archive_domains: HashSet<String>,
    pub metadata_only_domains: HashSet<String>,
}

impl SessionPolicy {
    pub fn human_default(session_id: impl Into<String>) -> Self {
        Self {
            session_id: session_id.into(),
            domain_whitelist: HashSet::new(), // 空 = 不限制
            allow_agent_owned_lease: true,
            trusted_input_enabled: true,
            interrupt_watchdog_enabled: true,
            no_archive_domains: HashSet::new(),
            metadata_only_domains: HashSet::new(),
        }
    }

    pub fn agent_restricted(
        session_id: impl Into<String>,
        domains: impl IntoIterator<Item = String>,
    ) -> Self {
        Self {
            session_id: session_id.into(),
            domain_whitelist: domains.into_iter().collect(),
            allow_agent_owned_lease: true,
            trusted_input_enabled: false,
            interrupt_watchdog_enabled: true,
            no_archive_domains: HashSet::new(),
            metadata_only_domains: HashSet::new(),
        }
    }

    pub fn domain_allowed(&self, host: &str) -> bool {
        self.domain_whitelist.is_empty()
            || self.domain_whitelist.contains(&host.to_ascii_lowercase())
    }
}

/// 受保护凭据值：禁止 Debug/Display 打印原文，只能进入原生注入桥接。
pub struct TrustedInputValue(Arc<str>);

impl TrustedInputValue {
    pub fn new(value: impl AsRef<str>) -> Self {
        Self(Arc::from(value.as_ref()))
    }

    /// 仅供原生 `SetTrustedInputValue` 桥接读取（不返回给 Rust 日志/Spool）。
    pub fn as_secret_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }

    pub fn redacted_label() -> &'static str {
        "[TRUSTED_INPUT]"
    }
}

impl fmt::Debug for TrustedInputValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(Self::redacted_label())
    }
}

impl fmt::Display for TrustedInputValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(Self::redacted_label())
    }
}
