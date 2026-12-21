# Xbox 360 输出与独立读回

支持 Windows 11 x64。离线测试不会启动辅助进程、访问硬件或安装驱动。已验证单机挂载、XInput 读回及异常退出后重新连接。短按、长时稳定性和不同游戏仍需继续验证。只测试蓝牙输入时可以直接关闭游戏输出。

## 管理员准备

可从「游戏输出 → 输出组件」分别确认安装，或按下表手动部署。应用内安装通过 Windows PowerShell 请求管理员权限，下载下列固定版本到 Program Files 下的临时目录，校验 SHA-256、Authenticode 状态和签名者。VIIPER 不覆盖现有文件。usbip-win2 使用官方向导，预选 compact 并禁止自动重启。管理员仍须确认安装目录、依赖 DLL 权限、许可和证书变动。请使用正式签名发行包，保留 Windows 驱动安全策略。如果需要开启测试签名、额外信任测试根证书或无法验证来源，请停止配置，继续使用蓝牙输入测试。

| 验证组件 | 固定位置与要求 |
| --- | --- |
| [VIIPER 0.10.1](https://github.com/Alia5/VIIPER/releases/tag/v0.10.1) | 可执行文件须由管理员部署至 `C:\Program Files\VIIPER\viiper.exe`。不要单独启动服务。 |
| [usbip-win2 0.9.8.1](https://github.com/vadimgrn/usbip-win2/releases/tag/v.0.9.8.1) | 驱动已正常加载，`C:\Program Files\USBip\usbip.exe` 和对应 DLL 完整安装，标准账户可使用 `port` 和 `attach`。 |

部署假定 Windows 位于 `C:\Windows`，程序目录由管理员管理，用户临时目录为本机私有目录。程序拒绝路径中的重解析点，清空子进程继承环境，使用固定工作目录和系统路径。它检查工具版本、驱动查询结果与服务端版本，不会代替管理员验证二进制签名、目录 ACL 或已加载驱动的文件版本。不要将用户可写的下载目录、PATH 工具或目录联接用于部署。

## 运行与排查

1. 启用输出后，收到有效输入才启动专属 [VIIPER 服务](https://alia5.github.io/VIIPER/stable/cli/server/)。程序关闭更新检查和自动挂载，要求本机 API 身份验证，使用会话临时目录中的新密钥，认证后删除密钥文件。系统 TCP 表中 `127.0.0.1:3241` 和 `127.0.0.1:3242` 均须由本次进程监听。端口冲突时请先检查已有程序。USB/IP 数据端口没有 API 身份验证，限可信的本机测试环境。
2. 程序使用 `usbip attach --once` 临时挂载，检查命令返回的端口及 [导入记录](https://github.com/vadimgrn/usbip-win2/blob/v.0.9.8.1/userspace/usbip/port.cpp) 中的地址、总线和设备编号。只有旧 XInput 槽位保持不变、恰好新增一个槽位且首帧提交成功才会显示已就绪。请保留一个空槽，启动期间避免插拔其他手柄。槽位增量无法排除其他设备恰好同时插入，仍需独立读回核对。
3. 启动期间只保存最新状态，挂载完成后用容量 32 的队列逐帧提交。旧帧超过 50 ms、积压、发送超时或服务退出会停止输出。纠正故障后单独重试输出，下一份有效输入触发启动。关闭、断开或退出时尽力回中，关闭专属 Windows 作业对象使连接终止，并检查导入和槽位消失。未确认释放时阻止下一次创建，避免按可能已复用的端口强制卸载其他设备。
4. 本机耗时取最近 512 次有效提交的 P95，起点为 BLE 回调入口，终点为客户端写入完成。该值不包含后续 USB/IP、XInput 轮询或游戏显示延迟。VIIPER 报告缓冲初值为 16，仍需实机比较不同深度。

## 本次下载核验

以下 x64 发布文件的 SHA-256 与发布记录一致，Windows Authenticode 状态均为 Valid。此检查仅覆盖下载文件，安装后的驱动和目录权限仍需验证。

| 文件 | 签名者 | SHA-256 |
| --- | --- | --- |
| VIIPER 0.10.1 viiper-windows-amd64.exe | Peter Repukat | `813509c17016934e0ed9349c4ff03ab1ad8ba23503aa8c3a9c1b4120f4abdd7f` |
| USBip-0.9.8.1-x64.exe | Cloudyne Systems (Scheibling Consulting AB) | `38cad6d4432b52d5bb9409d9ad03b72fdffc4ada4cd3a48fbeca1a2752a8518a` |

## 验证命令

在项目根目录运行离线测试。

```powershell
. .\dev.ps1
cargo test --offline -p ns2-output -p xinput-monitor
```

在授权的实机验收环境中，先运行 `cargo run --release -p xinput-monitor`，再连接手柄并开启输出。监视器轮询槽位 0–3，仅在连接、包号改变、断开时输出 CSV。核对按下实体 B 时默认布局是否产生 `0x1000`，切到字母布局后是否先回中再产生 `0x2000`，同时核对松开、双摇杆和扳机。关闭输出应只消失一个槽位。按 Ctrl+C 结束。

读回时间为 [XInputGetState](https://learn.microsoft.com/en-us/windows/win32/api/xinput/nf-xinput-xinputgetstate) 返回后的 QPC 计数，频率打印在标准错误。计算读回延迟需额外记录同机 BLE 回调的 QPC 值并按已知按键边沿配对。轮询和调度可能漏掉短按，监视器本身不能给出完整端到端耗时。

## 2026-12-20 本机验证

部署 VIIPER 0.10.1 和 USBip 0.9.8.1 compact。安装器在注册关机任务后发生 0xc0000005，未重启。已检查卸载项、关机 detach 任务和两个运行中的驱动，机器根证书列表无变化。重启后及卸载流程仍待验证。

VIIPER 要求 server 放在全局参数前。调整后两次挂载通过。用独立 xinput-monitor 读到新增槽位 1，确认 0x1000、扳机 127/255、摇杆 12000/-4000/-8000/15000、回中、0x2000、回中及断开。原槽位 0 保留。测试使用合成输入，未覆盖蓝牙到游戏的完整路径。

复测时关闭接收手柄输入的游戏，启动 xinput-monitor，再运行 `cargo run --release -p ns2-output --example mount_check -- --mount`。示例会实际挂载设备并发送按键。需独立检查监视器的数值和断开事件。

## 重复挂载回归验证

usbip-win2 0.9.8.1 的 `attach --once` 只限制首次挂载失败的重试。终止 VIIPER 造成传输断开后，驱动会另行排队重连，即使 `port` 一度为空。旧版单次正常退出后实测残留 1 个重连请求。

客户端在确认本次服务和设备身份后、挂载前以及释放后，使用 `attach --stop` 仅取消本次回环地址、TCP 端口和总线设备对应的请求。检查完整导入列表，拒绝同一服务重复挂载。禁止全局停止重试或分离全部设备。

用 `cargo run --release -p ns2-output --example mount_check -- --mount --neutral --hold` 可仅发送回中值，持续约 40 秒，覆盖首次延时重试。实测强制终止测试进程后端口归零，再启动持续 44.6 秒，60 次采样最多 1 个导入，正常结束后端口和待重连请求均为零。
