# 贡献指南（CONTRIBUTING）

本项目为个人非商业项目，欢迎通过 Issue / PR 反馈问题或建议。提交前请确认：

## 开发环境

- Rust stable（CI 用 `dtolnay/rust-toolchain@stable`）
- Linux / macOS / Windows（Windows 构建用 `build.bat` 包装 vcvars64；Servo 构建见 `gate3/REPRO.md`）
- 离线依赖：`cargo test --offline --workspace`

## 提交前检查

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
```

## 提交规范

- 提交信息：`feat:` / `fix:` / `docs:` / `test:` / `ci:` / `style:` / `chore:` + 简短说明
- 不提交 `target/`、临时日志、密钥与个人凭据
- 行为变更附测试；文档变更同步更新 `CHANGELOG.md`

## 安全

发现安全问题请按 [SECURITY.md](SECURITY.md) 私下报告，不要在公开 Issue 中粘贴凭据。
