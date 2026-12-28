//! `zenith-ipc`：Capability 令牌控制面 ACL、Spool 入口脱敏与正式 Spool 写入器。
//! 对应总书 3.1 与 Gate 1 第 1/2 项。

pub mod acl;
pub mod desensitize;
pub mod policy;
pub mod spool;

pub use acl::{
    is_write_method, AclError, CapabilityToken, ControlPlane, RpcRequest, TokenRegistry,
    WriteTriplet,
};
pub use desensitize::{
    canonical_url, filter_page, mask_secrets, DesensitizePolicy, DomField, SpoolDisposition,
};
pub use policy::{SessionPolicy, TrustedInputValue};
pub use spool::{canonical_body, crc32_hex, visit_body_from_semantic, SpoolWriter};
