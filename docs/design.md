# NS2 Pro Controller · Windows 11 蓝牙手柄工具设计

> 本文是最初的设计记录。当前功能、安装方式和限制以 [README](../README.md) 为准。

首版设计定稿 1.0　｜　Rust + Tauri 2 + Vue 3　｜　2026-12-19　｜　[打开离线交互原型](./prototype.html)

**首版只提供 Xbox 360（XInput）游戏输出。** 用 Windows 11 蓝牙接收一只原装 Switch 2 Pro 手柄的输入，按用户选择的布局映射，向游戏呈现一只虚拟 Xbox 360 手柄。默认开启游戏输出。关闭后保持蓝牙连接，可单独测试按键和摇杆。

目标平台为 Windows 11 x64，界面使用简体中文。版本号指设计版本。原型的蓝牙、虚拟设备及性能数据均为模拟，刷新后恢复演示初始值。正式应用需本地保存用户偏好，以下性能指标均待真机验收。

| 范围 | 本次决定 |
|---|---|
| 首版交付 | BLE 连接、实时输入、Xbox 360 开关与诊断、两种 ABXY 布局、GL / GR / C 映射、摇杆死区、托盘及断线恢复。 |
| 后续优先 | 虚拟有线 Switch 2 Pro，优先验证 Steam Input 对独立背键、体感与震动的处理。 |
| 后续扩展 | DualShock 4、DualSense、键盘鼠标映射。DSU 体感转发作为独立服务单独评估。 |
| 首版排除 | 其他输出插件、DSU 监听、游戏震动回传、六轴转发、多手柄、蓝牙音频、NFC、固件升级及宏。 |

**约束**　首版只创建零只或一只虚拟手柄。“仅测试”表示游戏输出已关闭。选择“按字母对应”只改变键值，游戏识别的设备仍是 Xbox 360。后续模式只在“后续计划”中说明，不提供可选项、安装入口或自动回退。

## 1. 可行性和取舍

| 已查证的依据 | 对产品的影响 |
|---|---|
| [蓝牙接口研究](https://github.com/ndeadly/switch2_controller_research/blob/master/bluetooth_interface.md)与[输入报告表](https://github.com/ndeadly/switch2_controller_research/blob/master/hid_reports.md)描述了自定义 BLE GATT 服务、广播和输入特征。标准 HID 驱动无法直接消费这条无线输入流。 | 不要求用户先在 Windows 设置中配对。应用管理发现、订阅与解析，不能照搬一代 Pro 的蓝牙 HID 流程。 |
| [Switch2BTLink 的连接代码](https://github.com/KumuIi/Switch2BTLink/blob/main/switch2pro_ble.py)展示了直接订阅通知。[NS2ProCon](https://github.com/ErenYaeger999/NS2ProCon)报告 SYNC 接入后可保留主机配对。[另一项 Windows 实现](https://github.com/jony25/switch2-pro-controller-windows)警告其主机注册流程可能覆盖原有配对。 | 首版只尝试临时会话，禁止主机注册、写入配对槽和写入固件。验证断开后能否按 HOME 回主机。下次连接可能仍需 SYNC，不承诺按任意键回连。 |
| [微软的未配对设备发现说明](https://learn.microsoft.com/en-us/uwp/api/windows.devices.bluetooth.bluetoothledevice.frombluetoothaddressasync)与[GATT 客户端指南](https://learn.microsoft.com/en-us/windows/apps/develop/devices-sensors/gatt-client)说明了扫描缓存、服务发现、通知和系统排队。 | 每次先获取新广播。拿到设备对象只能说明可访问，第一份合法输入才代表连接成功。 |
| [Windows 11 连接参数请求](https://learn.microsoft.com/en-us/uwp/api/windows.devices.bluetooth.bluetoothledevice.requestpreferredconnectionparameters)允许提出预设偏好，高吞吐会占用更多无线资源。[Switch2Connect](https://github.com/TommyWabg/Switch2Connect)分别列出系统蓝牙和外部硬件的不同回报率。 | 默认系统参数，提供可选低延迟实验档。以本机有效报告计数为准，不能把外接设备、USB 或 UI 刷新率当成原生蓝牙回报率。 |

初期验证平台为 Windows 11 x64 和 Realtek 蓝牙适配器。实测结果见[硬件记录](hardware-2026-12-19.md)。

### Xbox 360 输出后端决策

**不采用已停止维护的驱动。** 已从首版排除 [ViGEmBus 及其客户端](https://docs.nefarius.at/projects/ViGEm/End-of-Life/)。即使用户机器已有安装，也不加载、不推荐、不自动回退。

**优先验证 VIIPER + usbip-win2。** 截至 2026-12-19，核对到 [VIIPER 0.10.1](https://github.com/Alia5/VIIPER/releases/tag/v0.10.1) 于 12 月 17 日发布，[usbip-win2 0.9.8.1](https://github.com/vadimgrn/usbip-win2/releases/tag/v.0.9.8.1) 于 9 月 27 日发布。两者均有近期仓库活动。这组版本用于验证，尚未通过本机验收。发布前复核维护状态和已知问题。

| 方案 | 作用与取舍 |
|---|---|
| VIIPER + usbip-win2 | 优先验证。由 [Rust 客户端](https://alia5.github.io/VIIPER/stable/clients/rust/)提交完整 Xbox 360 报告，VIIPER 在用户态模拟设备，usbip-win2 在 Windows 提供虚拟 USB 主控制器。USB/IP 只在本机传递数据。代价是辅助进程、端口管理和额外缓冲。 |
| [HIDMaestro](https://github.com/hifihedgehog/HIDMaestro) | 备选。可模拟 Xbox 360。x64 默认 UMDF2 路径需要系统信任本地自签名证书，USB/IP 路径仍依赖 usbip-win2。首版不引入额外证书信任。 |
| [Nefarius VirtualPad](https://docs.nefarius.at/projects/VirtualPad/) | 商业合作方案，需先确认授权与分发条件。首版不假设能获得该许可。 |
| 自研驱动 | 需要自行承担驱动签名、Windows 版本兼容与持续维护。首版不采用。 |

**集成与发布条件**

1. 蓝牙输入测试仅使用 Windows 系统栈。启用游戏输出时检查 usbip-win2 驱动、挂载工具和 VIIPER 版本。仅评估正式签名的 x64 发行包，在干净测试机上检查实际签名、加载状态和安装前后证书存储区。区分[开发用测试签名与发行构建](https://github.com/vadimgrn/usbip-win2/blob/v.0.9.8.1/userspace/innosetup/setup.iss)。不要求用户关闭系统安全功能、开启测试签名或信任额外测试根证书。
2. 独立运行 VIIPER。按[服务端配置](https://alia5.github.io/VIIPER/stable/cli/server/)将 API 和 USB/IP 都绑定到 127.0.0.1，启用本机 API 身份验证。端口冲突时报告错误，避免接入未知实例。只清理应用自己创建的设备和进程。
3. 收到有效 BLE 报告且输出已开启后创建一只 Xbox 360，确认 Windows 侧已挂载。使用长连接逐帧提交完整状态。设备创建成功仍可能挂载失败，因此需检查设备枚举。通过独立 [XInputGetState](https://learn.microsoft.com/en-us/windows/win32/api/xinput/nf-xinput-xinputgetstate) 工具读回已知按键序列，不假定固定为玩家一。
4. 比较 VIIPER 报告缓冲深度对短按、排队和尾延迟的影响。分别记录 BLE 回调到客户端发送完成、到 XInput 首次读回的耗时。前者不含完整的驱动和 USB/IP 路径。验证断线、休眠、辅助进程崩溃和退出后无残留设备。
5. 正式发布需通过标准账户运行、授权安装和卸载、[系统驱动策略](https://support.microsoft.com/en-us/windows/hardware/drivers/the-windows-driver-policy)、第三方许可和实际游戏测试。若驱动不合格或宣布停更，保留输入测试，暂停受影响的 Xbox 输出发布，重新评估后端。

## 2. 产品流程和 UI

桌面默认约 1060 × 720 逻辑像素，窗口可缩放。使用系统字体、自然留白、深浅主题、高对比色焦点和明确的状态文字。原型展示深色主题。主视图突出手柄与下一步操作，统计只占一小块。

1. **连接**　检查蓝牙可用性和输出组件。点击“搜索手柄”，图示标出 USB-C 口旁的 SYNC，提示长按至指示灯循环闪烁。仅一个合格候选时直接连接，多个时根据地址尾号和信号选择。搜索可取消。
2. **测试**　按键在正面图亮起，摇杆随方向移动，背键单列。显示电量档位、实测回报率和 Xbox 输出状态。按下实体 B 时可看到“实体 B → Xbox A”。关闭输出或缺少组件时显示“映射预览”，本机转发耗时显示“—”。
3. **游戏输出**　首页提供状态摘要，详情页显示蓝牙输入、Xbox 360 及 XInput 状态。一个开关控制游戏输出，随时可关闭。缺少组件时提供诊断与重试，安装需单独确认。后续计划默认折叠。
4. **按键映射**　默认按位置对应，可按字母对应。双摇杆共用径向死区，初始 8%，范围 0–30%。GL、GR、C 可独立指定 Xbox 按键。切换配置先清空旧输出，按当前物理状态重新计算。“恢复默认”只重置映射和死区。
5. **诊断**　分段显示蓝牙、有效输入、输出组件和虚拟设备状态。区分蓝牙关闭、搜索超时、报告中断、主动关闭输出、驱动缺失、服务启动失败与设备挂载失败。日志保留在本地，导出前隐藏设备地址、用户名和路径。
6. **后台**　关闭窗口可最小化到托盘，首次给出说明。托盘允许断开、恢复窗口和完全退出。手动断开会停止重试，方便切回主机。键盘 Tab 可到达所有操作，错误和选中状态均有文字，支持减少动效及 100%～200% DPI。

### 输出状态与操作

开关表示用户偏好，状态文字表示实际结果。按下表从上到下判定。蓝牙断开和组件故障都不修改开关偏好。

| 条件 | 显示 | 操作及结果 |
|---|---|---|
| 主动关闭 | 已关闭 | 停止提交，清零并释放虚拟设备。保留 BLE 和映射预览，重连后仍关闭。 |
| 开启，无有效输入 | 等待输入 | 不创建虚拟设备，引导搜索或开启电脑蓝牙。 |
| 有输入，未检测到可用组件 | 缺少组件 | 保留测试，完成组件配置后仅重试 Xbox 输出。 |
| 正在创建、挂载或提交首帧 | 正在启动 | 只允许一个创建操作。若此时关闭，取消创建并释放迟到的设备。 |
| 已确认设备挂载并完成首次提交 | 已就绪 | 本机输出已启动，具体游戏可能需要重新枚举或重启。 |
| 创建、挂载或提交失败 | 输出异常 | 立即停止提交，尽力清零并释放。允许单独重试，禁止重复创建。 |

### 默认映射

| 实体输入 | 送往游戏的输入 |
|---|---|
| A / B / X / Y | 按位置为 B / A / Y / X。按字母为 A / B / X / Y。 |
| L / R、ZL / ZR | LB / RB、LT / RT。数字扳机只有 0 或 255，无法提供连续油门。 |
| − / +、方向键、双摇杆按下 | Back / Start、方向键、LS / RS。 |
| 左右摇杆 | 原始 12 位值按本地中心和各方向有效行程归一化，径向死区后重映射至有符号 16 位，测试向上为正。 |
| GL / GR / C、截图、HOME | 测试页可见，默认不发送。前三者可映射为已有 Xbox 键，同一目标由多个来源按下时取逻辑或。 |

以微软 [XINPUT_GAMEPAD](https://learn.microsoft.com/en-us/windows/win32/api/xinput/ns-xinput-xinput_gamepad) 为 Xbox 输出边界。GL、GR、C 的目标为 A、B、X、Y、LB、RB、LS 或 RS。游戏只能看到映射后的 Xbox 键。按键提示图标由游戏决定。

## 3. 技术选型与工程架构

**正式客户端采用 Rust + Tauri 2 + Vue 3。** Rust 负责蓝牙会话、输入解析、映射、配置和虚拟手柄输出。Vue 负责界面交互。即使窗口隐藏或前端暂时卡顿，Rust 仍能独立向游戏转发输入。现有离线原型保留为交互参照，复用 SVG 与视觉样式，演示计时器和模拟数据仅用于原型和测试。

### 首版技术栈

| 模块 | 选定技术 | 设计决定 |
|---|---|---|
| 语言与构建 | Rust stable、Edition 2024、Cargo workspace | 目标为 `x86_64-pc-windows-msvc`。核心库可独立运行测试，应用与探针共用解析器。 |
| 桌面端 | Tauri 2、[WebView2](https://v2.tauri.app/reference/webview-versions/) | Rust 管理单实例、窗口、托盘和退出清理。仅加载随包交付的本地界面。 |
| 界面 | Vue 3、TypeScript、Vite、Pinia、Tailwind CSS、SVG | 复用手柄图形。Pinia 管理视图状态，Rust 保存实际连接与生效配置。组件只更新发生变化的按键和摇杆。 |
| 蓝牙 | [windows-rs](https://microsoft.github.io/windows-docs-rs/doc/windows/Devices/Bluetooth/struct.BluetoothLEDevice.html) 的 `windows` crate | 通过 WinRT 调用 Windows BLE 广播、GATT 通知和连接参数接口。限制 Windows 相关代码的范围，注销事件后释放会话资源。 |
| 协议与映射 | Rust 字节切片、固定长度数组、显式小端读取与位运算 | 先校验长度，再解码按钮位域和 12 位摇杆。跨线程只传递拥有所有权的数据。 |
| 异步与计时 | Tokio、`mpsc`、`watch`、`std::time::Instant` | 输入按序处理。UI 读取最新状态，独立聚合回报率和耗时。复用 Tauri 异步运行时，阻塞操作移出输入处理任务。 |
| Xbox 360 输出 | [viiper-client 0.10.1](https://crates.io/crates/viiper-client/0.10.1) 启用 `async` 特性、VIIPER 0.10.1、usbip-win2 0.9.8.1 | 首轮验证组合。只在输出模块中依赖客户端，通过 `GamepadOutput` trait 隔离具体后端。 |
| 配置与诊断 | Serde、serde_json、tracing | 配置按版本存入应用本地数据目录，临时文件写完后原子替换。诊断日志脱敏，默认不记录每帧输入。 |
| 测试与分析 | cargo test、Criterion、Vitest、vue-tsc、XInput 读回工具 | Rust 验证报告与状态机，前端验证页面状态。微基准与真机测试分别记录，避免将解析耗时当作系统延迟。 |
| 发布 | pnpm、Tauri CLI、[NSIS](https://v2.tauri.app/distribute/windows-installer/) | 通过 `rust-toolchain.toml`、`Cargo.lock` 和 `pnpm-lock.yaml` 固定验证版本。应用与驱动分开交付，安装时检查 WebView2。 |

### 数据流与界面边界

```text
WinRT BLE → 有界输入队列 → Rust 解析与校准 → ControllerState
                                               │
                                        映射与死区处理
                                               ├─ 最新快照 → Tauri IPC → Vue 手柄图
                                               └─ 仅在游戏输出开启且组件就绪时
                                                  ↓
                                          viiper-client → 本机 VIIPER
                                                  ↓
                                          usbip-win2 → 虚拟 Xbox 360 → 游戏
```

- **控制命令**　前端通过 Tauri 命令发起扫描、连接、断开、修改映射和开关输出。Rust 校验参数、处理状态冲突并返回生效结果。前端无权指定任意可执行文件、端口或 GATT 写入内容。
- **输入快照**　Rust 同时保留物理输入和映射预览。前台按需通过 [Tauri Channel](https://v2.tauri.app/develop/calling-frontend/) 推送，最高 60 Hz。限制在途快照，前端忙时合并显示更新。窗口隐藏时暂停推送，恢复时先读取最新完整状态。此策略只用于显示。
- **故障隔离**　虚拟输出任务独立持有客户端和设备。发送超时、队列积压或进程退出时停止该次输出，通知界面并保留 BLE。清零与关闭信号走独立控制通道，优先于排队的旧帧。

### 计划工程结构

| 路径 | 职责 |
|---|---|
| `Cargo.toml`、`package.json` | 根目录统一管理 Rust 工作区和前端脚本。 |
| `crates/ns2-core/` | 协议解析、校准、映射、会话状态机和纯逻辑测试。无桌面框架、驱动或 Windows 依赖。 |
| `crates/ns2-ble/` | Windows BLE 枚举、GATT 生命周期、事件与错误转换。 |
| `crates/ns2-output/` | 输出管理、Xbox 360 报告转换、VIIPER 生命周期和挂载检查。 |
| `src-tauri/` | Rust 应用入口、Tauri 命令、权限、托盘、配置与模块装配。 |
| `src/` | Vue 页面、SVG 手柄组件、Pinia 状态与类型化 IPC 封装。 |
| `tools/ble-probe/`、`tools/xinput-monitor/` | 不依赖 UI 的蓝牙探针与独立 XInput 验证程序。 |
| `fixtures/` | 脱敏报告样本、时序回放和预期输出。 |

按 [Tauri Windows 开发环境要求](https://v2.tauri.app/start/prerequisites/)准备 MSVC C++ 构建工具、Windows SDK、Rust 工具链和 WebView2。前端使用 Node.js 与 pnpm。M0 可直接构建蓝牙探针，不要求安装虚拟手柄驱动或启动前端。

### 多输出扩展边界

- **保留物理语义。** `ControllerState` 保留采样时间、原始键位、独立 GL / GR / C、摇杆及电量。Xbox 布局、死区和扳机转换只作用于该输出的映射结果，不能覆盖物理状态。
- **统一生命周期。** `GamepadOutput` 封装探测、启动、提交、回中和释放。输出管理器按序处理开关、重试和断开，给每次启动分配代号，丢弃旧会话回调。关闭后丢弃积压输入，重新开启时只提交当前有效状态。上一个设备释放失败时先处理残留设备。
- **配置隔离。** 分开保存 `output.enabled`、`output.kind` 与 `profiles.xbox360`。首版唯一合法类型为 `xbox360`。遇到新版配置中的未知类型，停用输出并提示用户，保留原配置。仅持久化偏好，不持久化就绪状态、设备句柄或按键状态。
- **后续扩展。** 为新设备增加独立映射与适配器，届时再显示类型选择器。一次只启用一个游戏输出，切换前释放旧设备。DSU 将来可独立消费带时间戳的体感数据。首版不构建其他适配器，不启动体感服务。

首批验证下限为 Windows 11 Build 22621。第三方二进制记录来源、版本、签名、散列及许可。发布前复核 Rust、前端依赖和辅助进程的安全更新。

### 连接状态与恢复

| 阶段 | 实现和成功条件 | 失败处理 |
|---|---|---|
| 环境检查 → 扫描 | 检查适配器、LE Central 能力及无线电状态。用 BluetoothLEAdvertisementWatcher 获取新广播，匹配 CompanyId 0x0553、VID 0x057E、PID 0x2069（[设备标识表](https://github.com/loserkidsblink/nsogcd/blob/main/docs/PROTOCOL.md)）。注意 WinRT 已拆出 CompanyId。 | 20 秒无候选提示长按 SYNC、拔掉 USB、确认手柄未被占用。无蓝牙则给出系统设置入口。 |
| 发现 → 订阅 | 使用广播地址和地址类型创建 BluetoothLEDevice。按 UUID 做非缓存服务发现，先注册 ValueChanged 再写 CCCD Notify。 | 串行发起 GATT 操作。超时或取消后作废会话编号，丢弃迟到结果并释放资源，避免系统请求堆积。 |
| 等待首包 → 输入可用 | 校验特征、长度和布局，收到第一份有效报告再标记输入可用。仅当开关开启且组件可用时创建 Xbox 360 设备。 | 订阅后 3 秒无有效包，记录状态与长度并重新发现一次。未知格式保持中立。输出失败不拆 BLE。 |
| 输入中断 → 恢复 | 收到断连事件立即清零。无有效报告 250 ms 先清零，持续 2 秒则重建会话。数值需验证静止时仍周期上报。 | 只尝试最近选择且重新广播的手柄，按 1、2、4 秒退避，失败后提示 SYNC。休眠恢复重新枚举。主动断开、退出取消全部重试。 |

按[协议报告表](https://github.com/ndeadly/switch2_controller_research/blob/master/hid_reports.md)优先查找服务 `ab7de9be-89fe-49ad-828f-118f09df7fd0`、Pro 输入特征 `7492866c-ec3e-4619-8258-32755ffcc0f8`。BLE 负载省略 USB 报告 ID，禁止再跳过首字节。候选布局为计数器 0、电源 1、按钮 2–4、左摇杆 5–7、右摇杆 8–10。先用真机确认报告长度、静止中心、极值、充电标志和计数器回绕。电量只显示可信档位，未知显示“—”。若临时会话无法稳定收包，停在诊断页，不自动更改手柄配对。

### 延迟与可靠性设计

- 回调入口使用 `Instant::now()` 计时，用固定缓冲区复制报告并立即入队。消费端按序处理，避免每包分配、UI 调度和磁盘日志。游戏路径保留每次按下及释放。短按另存按键边沿，视觉高亮约 80 ms，游戏侧不延长。
- 输入队列起始容量 32，单消费者。BLE 回调使用 Tokio [`try_send`](https://docs.rs/tokio/latest/tokio/sync/mpsc/struct.Sender.html#method.try_send)，不阻塞等待。接收端关闭时结束旧会话。队列溢出或积压超过 50 ms 时记录故障、作废旧帧、清零输出，再从新的完整报告恢复。明确断连时优先回中并释放输出，随后注销通知、释放连接参数请求及设备对象。
- 前台手柄图最高 60 Hz，静止不重绘，统计每秒一次，隐藏窗口暂停绘图。低延迟档仅在用户启用时请求 ThroughputOptimized，读取[实际协商参数](https://learn.microsoft.com/en-us/uwp/api/windows.devices.bluetooth.bluetoothledevice.getconnectionparameters)，记录请求结果及实测变化，退出该档释放请求。与耳机、鼠标共用蓝牙时对比稳定性。

## 4. 验收及开发顺序

指标以本机 Release x64、单手柄、输出开启为基线。连续预热 1 分钟后测 10 分钟，重复 3 次，同时记录窗口可见、托盘、游戏负载三种场景。分别报告各组结果，避免平均值掩盖卡顿。

| 指标 | 初始目标与量法 |
|---|---|
| 本机转发 | BLE 回调入口至虚拟后端提交返回，含排队，P95 ≤ 1 ms，P99 ≤ 2 ms。异步后端注明确认边界，另用独立 XInput 客户端测可见时间。不能据此推算按键到画面的总延迟。 |
| 无线质量 | 每秒有效报告数、相邻通知间隔 P50/P95/P99、最长空档、计数器异常分别记录。默认和高吞吐同场对比，批量到达与计数跳变不直接判为无线丢包。 |
| 稳定性 | 连续 2 小时无应用队列溢出、无卡键、无崩溃。100/250/500 Hz 合成输入各回放 10 分钟，与预期按键边沿逐个比对。合成速率仅用于压力测试。 |
| 响应与资源 | 可连接广播出现到首包 P95 ≤ 5 秒，30 次成功至少 29 次，失败单列。托盘持续收包时 Rust 主进程、应用专属 WebView2 进程和 VIIPER 合计 CPU 平均 ≤ 全机 1%，私有工作集 ≤ 150 MiB。前台连续操作目标 60 fps。 |
| 兼容性 | Realtek 主测，再选一个 Intel 或 USB 适配器。测试静止长按、睡眠恢复、蓝牙开关、手动断开切回主机、驱动缺失、强退、Steam Input 开关和非 Steam XInput 游戏。检查重复设备、按键和残留输出。 |

| 阶段 | 交付物与通过条件 |
|---|---|
| M0 无线可行性 | 用 Rust + windows-rs 构建 BLE 探针并采集脱敏回放样本。在本机完成首次 SYNC、静止与活动各 10 分钟、断开、再次连接、回主机核验。先确定无注册会话是否可靠。 |
| M1 输入与界面 | 用 Tauri 2 + Vue 3 实现连接、实时手柄图、布局与死区、诊断和托盘。离线回放覆盖短包、重复包、回绕、断连时长按及旧会话回调。验证窗口隐藏和前端阻塞不影响 Rust 处理报告。 |
| M2 Xbox 360 游戏输出 | 验证 VIIPER 与 usbip-win2 组合。检查组件维护状态、签名、回环监听、设备挂载、独立 XInput 读回及实际游戏。覆盖多键同目标、切布局、输出重启与掉线回中。 |
| M3 首版发布 | 生成 x64 NSIS 安装包。完成性能、硬件矩阵、WebView2 环境检查、安装卸载、许可清单及中文故障指南。报告真机回报率与兼容范围。发布包只含 Xbox 360 输出实现。 |

**首版输出回归检查**

1. 开启输出后仅新增一只 Xbox 360 设备。实体 B 在两套布局下分别输出 A 和 B，切换布局不更换设备。
2. 长按按键时关闭输出，确认无卡键、无残留设备。蓝牙与映射预览继续运行，断开重连和重启应用后仍保持关闭。
3. 移除或禁用测试环境中的输出组件，输入测试仍可用。恢复组件后仅重试输出，蓝牙会话保持不变。
4. 连续切换开关 20 次，并模拟启动过程中断线、后端提交失败和应用退出。验证无重复设备或旧帧回放。
5. 首版 UI 无可操作的其他输出类型，启动时不加载这些组件，不开放 DSU 端口。

首要决策点是 M0。如果本机只能短时连接，应先复查广播类型、服务发现、订阅、手柄固件及适配器差异，再决定是否增加单独授权的注册模式。UI、报告回放与输出接口均可独立继续开发。
