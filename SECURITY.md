# 安全策略（SECURITY）

- 本项目为本地优先的个人非商业项目：数据留在本机（`0700` 目录），控制面只通过本机 stdio / socketpair / SHM 通信，不提供公网服务。
- 不自动求解验证码；挑战页按人机共驾协议转人工接管（`Handoff-Suspended`）。
- 敏感字段在出口经 `mask_secrets` 脱敏，Spool 不落明文密码（测试见 `mask_secrets_matrix`、`login_flow_site2.py`）。

## 报告

请通过 GitHub 私密漏洞报告（Security → Report a vulnerability）或直接联系仓库 owner；不要在公开 Issue 中粘贴凭据、令牌或可利用细节。
