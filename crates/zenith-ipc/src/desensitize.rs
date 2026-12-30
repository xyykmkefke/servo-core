//! Gate 1 · G4：主进程 Spool 入口前置脱敏与隐私域名过滤（总书契约三、3.5）。

use std::collections::HashSet;

use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug)]
pub struct DomField {
    pub input_type: String,
    pub autocomplete: String,
    pub value: String,
}

impl DomField {
    /// 契约三：`<input type="password">` 与 `autocomplete="cc-*"` 必须掩码。
    pub fn is_sensitive(&self) -> bool {
        self.input_type.eq_ignore_ascii_case("password")
            || self.autocomplete.to_ascii_lowercase().starts_with("cc-")
    }
}

#[derive(Clone, Debug, Default)]
pub struct DesensitizePolicy {
    pub no_archive_domains: HashSet<String>,
    pub metadata_only_domains: HashSet<String>,
    pub sensitive_query_params: HashSet<String>,
}

impl DesensitizePolicy {
    pub fn with_defaults() -> Self {
        Self {
            no_archive_domains: ["bank.example", "private.example"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            metadata_only_domains: ["secret.example"].iter().map(|s| s.to_string()).collect(),
            sensitive_query_params: ["token", "key", "password", "auth", "session", "code"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
        }
    }
}

/// 规范化 URL：去 `#`、scheme/host 小写、去 `utm_*` 与敏感查询参数、剩余 query 排序。
pub fn canonical_url(raw: &str, sensitive_params: &HashSet<String>) -> String {
    let no_frag = raw.split('#').next().unwrap_or(raw);
    let Some((scheme, rest)) = no_frag.split_once("://") else {
        return no_frag.to_string();
    };
    let scheme = scheme.to_ascii_lowercase();
    let (authority_plus_path, query) = match rest.split_once('?') {
        Some((a, q)) => (a, Some(q)),
        None => (rest, None),
    };
    let (host_port, path) = match authority_plus_path.find('/') {
        Some(i) => (&authority_plus_path[..i], &authority_plus_path[i..]),
        None => (authority_plus_path, ""),
    };
    let host_port = host_port.to_ascii_lowercase();
    let mut pairs: Vec<(String, String)> = Vec::new();
    if let Some(q) = query {
        for kv in q.split('&').filter(|s| !s.is_empty()) {
            let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
            let kl = k.to_ascii_lowercase();
            if kl.starts_with("utm_") || sensitive_params.contains(&kl) {
                continue;
            }
            pairs.push((k.to_string(), v.to_string()));
        }
    }
    pairs.sort();
    let mut out = format!("{scheme}://{host_port}{path}");
    if !pairs.is_empty() {
        out.push('?');
        out.push_str(
            &pairs
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join("&"),
        );
    }
    out
}

fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let authority = rest.split('/').next().unwrap_or(rest);
    authority
        .split('@')
        .next_back()
        .unwrap_or(authority)
        .split(':')
        .next()
        .unwrap_or(authority)
        .to_ascii_lowercase()
}

/// 正则二次脱敏：密码/Token/Bearer/Cookie 头/`sk-`/JWT/邮箱/手机号/银行卡号。
pub fn mask_secrets(s: &str) -> String {
    let patterns = [
        (r"(?i)((?:^|[;\s])cookie\s*:\s*)[^\r\n]+", "$1[REDACTED]"),
        (
            r#"(?i)((?:password|passwd|pwd)\s*[:=]\s*)("[^"]*"|'[^']*'|[^\s,;"']+)"#,
            "$1[REDACTED]",
        ),
        (
            r#"(?i)((?:token|secret|api[_-]?key|apikey|access[_-]?token|refresh[_-]?token|client[_-]?secret)\s*[:=]\s*)("[^"]*"|'[^']*'|[^\s,;"']+)"#,
            "$1[REDACTED]",
        ),
        (r"(?i)(bearer\s+)[A-Za-z0-9._\-]+", "$1[REDACTED]"),
        (r"(?i)(basic\s+)[A-Za-z0-9+/=]{8,}", "$1[REDACTED]"),
        (r"\bsk-[A-Za-z0-9_\-]{8,}", "[REDACTED]"),
        (
            r"\beyJ[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,}\b",
            "[REDACTED_JWT]",
        ),
        (
            r"\b[A-Za-z0-9._%+\-]+@[A-Za-z0-9.\-]+\.[A-Za-z]{2,}\b",
            "[REDACTED_EMAIL]",
        ),
        (r"\b1[3-9]\d{9}\b", "[REDACTED_PHONE]"),
        (r"\b(?:\d[ -]*?){13,19}\b", "[REDACTED_CARD]"),
    ];
    let mut out = s.to_string();
    for (pat, repl) in patterns {
        if let Ok(re) = Regex::new(pat) {
            out = re.replace_all(&out, repl).into_owned();
        }
    }
    out
}

/// 写入 Spool 前的最终处置结果。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpoolDisposition {
    /// 正常事件：已脱敏的 url / title / text。
    Visit {
        node_id: String,
        url: String,
        title: String,
        text: String,
        semantic_hash: Option<String>,
        parent: Option<String>,
        edge_type: String,
        actor: String,
        lease_epoch: u64,
    },
    /// 命中 `no-archive`：无 URL / 标题 / 正文，仅保留拓扑连通。
    Redacted {
        node_id: String,
        parent: Option<String>,
    },
    /// 命中 `metadata-only`：仅规范化 URL 与拓扑边。
    MetadataOnly {
        node_id: String,
        url: String,
        parent: Option<String>,
    },
}

/// 主进程入口过滤：先按域名级策略分流，再对 DOM 字段与文本做脱敏。
#[allow(clippy::too_many_arguments)]
pub fn filter_page(
    policy: &DesensitizePolicy,
    node_id: &str,
    raw_url: &str,
    title: &str,
    text: &str,
    dom_fields: &[DomField],
    semantic_hash: Option<String>,
    parent: Option<String>,
    actor: &str,
    lease_epoch: u64,
) -> SpoolDisposition {
    let host = host_of(raw_url);
    if policy.no_archive_domains.contains(&host) {
        return SpoolDisposition::Redacted {
            node_id: node_id.to_string(),
            parent,
        };
    }
    let url = canonical_url(raw_url, &policy.sensitive_query_params);
    if policy.metadata_only_domains.contains(&host) {
        return SpoolDisposition::MetadataOnly {
            node_id: node_id.to_string(),
            url,
            parent,
        };
    }
    let mut masked_text = text.to_string();
    for f in dom_fields {
        if f.is_sensitive() && !f.value.is_empty() {
            masked_text = masked_text.replace(&f.value, "[REDACTED]");
        }
    }
    SpoolDisposition::Visit {
        node_id: node_id.to_string(),
        url: mask_secrets(&url),
        title: mask_secrets(title),
        text: mask_secrets(&masked_text),
        semantic_hash,
        parent,
        edge_type: "LINK_CLICK".to_string(),
        actor: actor.to_string(),
        lease_epoch,
    }
}
