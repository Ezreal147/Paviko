# 参与 NS2 Pro

欢迎提交可复现的问题、设备兼容性反馈、文档修正和代码变更。大范围的协议、驱动或交互改动建议先开 Issue 讨论。

## 准备环境

使用 Windows 11 x64、PowerShell 7、Git、Node.js 24、pnpm 11.25.0、Rustup 和 WebView2。通过 Microsoft C++ Build Tools 安装 MSVC x64 工具和 Windows SDK 即可。Rustup 在项目目录按 rust-toolchain.toml 选择工具链。无需手柄或虚拟驱动即可开发界面和运行软件测试。

从自己的 fork 克隆，在仓库根目录执行以下命令。

```powershell
git switch -c fix/short-description
pnpm install --frozen-lockfile
cargo fetch --locked
pnpm tauri dev
```

可选的 `dev.ps1` 只供已在 `.local` 中准备便携工具链的开发者使用。它不会下载工具。常规环境不需要执行这个脚本。

## 提交前检查

```powershell
pnpm test
pnpm build
cargo fmt --all -- --check
cargo clippy --workspace --release --all-targets --locked --offline -- -D warnings
cargo test --workspace --release --locked --offline --features tauri/custom-protocol -- --include-ignored
git diff --check
```

先构建前端再运行集成测试。隐藏的 WebView2 窗口使用临时配置，验证订阅、回放和断开。测试期间不要安装驱动或操作真实手柄。某些 CI 环境没有交互式桌面，可先运行不带 `-- --include-ignored` 的测试，再在本机执行完整检查。

## 实机验证

请阅读 [硬件验证记录](docs/hardware-2026-12-19.md) 和 [Xbox 输出说明](crates/ns2-output/README.md)。仅在需要时使用[开发工具](docs/development.md)。在 PR 中写清设备型号、Windows 版本、步骤、实际结果和未覆盖项目。不要上传原始按键记录、设备地址、密钥、用户名或完整系统日志。

## 提交 Pull Request

- 每个 PR 聚焦一个变更，说明原因和用户可见的行为。修复缺陷时提供回归测试。
- UI 变更附脱敏截图，兼顾深浅主题、缩放和键盘操作。协议变更附公开资料来源和合成样例。
- 更新相关文档。依赖发生变化时一并更新对应的锁文件。
- 请确保有权按仓库许可证贡献所有代码及资源。安全问题请参阅 [SECURITY.md](SECURITY.md)。
