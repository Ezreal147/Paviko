<p align="center">
  <img src="src-tauri/icons/logo.svg" alt="" width="80" height="80">
</p>

<h1 align="center">Paviko</h1>

<p align="center">在 Windows 11 上通过蓝牙连接 Switch 2 Pro 手柄，使用 Xbox 360 兼容模式玩游戏。</p>

<p align="center">
  <a href="#快速开始">快速开始</a> ·
  <a href="#游戏输出">游戏输出</a> ·
  <a href="CONTRIBUTING.md">参与开发</a> ·
  <a href="CHANGELOG.md">更新日志</a> ·
  <a href="https://github.com/Ezreal147/Paviko/issues">问题反馈</a>
</p>

![Paviko 首页，展示手柄按键、握把震动、游戏输出和连接状态](docs/images/home.png)

Paviko（帕维可，读作 Pa-vi-ko）是一款使用 Rust、Tauri 2 和 Vue 3 构建的非官方桌面应用。通过 Windows 原生 BLE 接口连接一只 Nintendo Switch 2 Pro 手柄，无需先在 Windows 设置中配对。界面截图使用示例数据。

## 快速开始

需要 Windows 11 x64、支持低功耗蓝牙的适配器和 Microsoft Edge WebView2 运行时。

1. 从 [v0.1.1 预发布页](https://github.com/Ezreal147/Paviko/releases/tag/v0.1.1) 下载安装程序，或解压便携包运行 **paviko.exe**。文件未签名，请核对 SHA256SUMS。也可以[从源码构建](#从源码构建)。应用仅运行一个实例，已最小化时可从系统托盘打开。
2. 拔掉手柄 USB 线。点击 **搜索手柄**，长按手柄顶部 USB-C 接口旁的 **SYNC**，直到指示灯循环闪烁。
3. 如果发现多只手柄，按地址尾号和信号强度选择。连接成功后，1 号玩家灯常亮，首页会显示按键、摇杆和估算电量。
4. 点击图中左右握把的波形图标，可分别感受两侧短震。此功能直接使用蓝牙，可独立于游戏输出使用。

## 游戏输出

在 **首页 → 游戏输出 → 输出组件** 中可以分别安装以下组件，不必先连接手柄。从 v0.1.0 升级时，请先右键托盘图标选择「完全退出」。已装好指定版本且输出正常的用户无需重装组件。

1. 点击 **安装 VIIPER**，确认安装并允许 Windows PowerShell 使用管理员权限。Paviko 会下载并校验指定版本，安装到默认目录。
2. 点击 **安装 usbip-win2**，确认后按官方驱动向导操作，使用默认目录。安装后请手动重启 Windows。
3. 回到游戏输出，点击 **重新检查**。已安装表示检测到了匹配版本的程序文件，驱动是否可用以连接手柄后的输出状态为准。若显示缺少组件，点击 **重试 Xbox 输出**。

![游戏输出页中的驱动安装确认界面，使用示例数据](docs/images/components.png)

若 Xbox 输出已就绪或正在启动，请先关闭游戏输出。下载和安装只在确认后进行。组件不随应用分发。若仅查看蓝牙输入或使用左右握把震动，可跳过安装。

| 组件 | 验证版本 | 安装位置 |
| --- | --- | --- |
| [VIIPER](https://github.com/Alia5/VIIPER/releases/tag/v0.10.1) | 0.10.1 x64 | `C:\Program Files\VIIPER\viiper.exe` |
| [usbip-win2](https://github.com/vadimgrn/usbip-win2/releases/tag/v.0.9.8.1) | 0.9.8.1 x64 | `C:\Program Files\USBip\usbip.exe` 及配套驱动 |

请先阅读[组件安装、签名核验与排障](crates/ns2-output/README.md)。客户端会管理专属 VIIPER 进程，无需手动启动服务。连接后在 **游戏输出** 确认 Xbox 360 显示 **已就绪**，再打开游戏。游戏中需启用手柄震动。

| 功能 | 在哪里设置 |
| --- | --- |
| 按物理位置或字母对应 ABXY | 首页 → ABXY 布局 |
| 映射 GL、GR、C 和调整摇杆死区 | 首页 → 按键映射 |
| 只使用蓝牙输入，关闭虚拟手柄 | 首页 → 游戏输出 |
| 请求蓝牙高吞吐、修改托盘偏好或导出日志 | 首页 → 连接诊断 |

## 常见问题

**搜不到手柄**　检查 USB 线是否拔下、指示灯是否循环闪烁，以及手柄是否已被主机或其他应用占用。如果收不到任何 BLE 广播，检查天线和蓝牙适配器。

**蓝牙正常但游戏无响应**　先查看连接诊断，确认组件和驱动正常。若电脑还接有其他接收器，请在游戏中选中对应的 Xbox 360 手柄。请勿为排障关闭驱动签名检查。

**如何退出或查看配置**　右键托盘图标选择「完全退出」。设置保存在 `%LOCALAPPDATA%\io.github.ezreal147.paviko\settings.json`。导出的 `diagnostics.txt` 位于同一目录。

## 从源码构建

按[贡献指南](CONTRIBUTING.md)准备 Node.js 24、pnpm 11.25.0、Rustup、MSVC 和 Windows SDK。在 PowerShell 中执行以下命令。

```powershell
git clone https://github.com/Ezreal147/Paviko.git
Set-Location Paviko
pnpm install --frozen-lockfile
cargo fetch --locked
pnpm tauri build --bundles nsis
```

桌面程序位于 `target/release/paviko.exe`，安装程序位于 `target/release/bundle/nsis/`。开发时运行 `pnpm tauri dev`。

## 已知限制

- 目前支持一只原装 Switch 2 Pro 手柄和 Xbox 360 输出。未实现多手柄、体感转发、NFC 和耳机音频。
- 采用临时连接，不写入配对槽或固件。重连可能需要再次按 SYNC。断开后通过 HOME 回连原主机仍待验证。
- 电量由 0–9 档估算。蓝牙回报率和本机转发延迟不能代表游戏端到端延迟。
- 支持 Xbox 双马达反馈和手动分区震动。游戏反馈无法完整还原 Switch 原生 HD 震动波形。不同游戏和适配器的表现可能不同。

## 开发与反馈

[开发工具](docs/development.md) · [实机验证记录](docs/hardware-2026-12-19.md) · [设计文档](docs/design.md) · [贡献指南](CONTRIBUTING.md) · [安全报告](SECURITY.md)

感谢 [switch2_controller_research](https://github.com/ndeadly/switch2_controller_research)、[Switch2BTLink](https://github.com/KumuIi/Switch2BTLink)、[Switch2Connect](https://github.com/TommyWabg/Switch2Connect)、[linux-switch2](https://github.com/novakpetya/linux-switch2)、[VIIPER](https://github.com/Alia5/VIIPER) 和 [usbip-win2](https://github.com/vadimgrn/usbip-win2) 等项目提供的公开资料与工具。

## 许可证

Paviko 使用 [MIT 许可证](LICENSE)。本项目独立开发，与 Nintendo 或 Microsoft 无官方关联。相关商标归各自所有者。第三方依赖和外部组件沿用各自的许可证。
