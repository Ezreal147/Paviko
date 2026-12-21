# 更新日志

## [Paviko v0.1.1](https://github.com/Ezreal147/Paviko/releases/tag/v0.1.1)（预发布）

- 游戏输出页可检查和安装 VIIPER 与 usbip-win2。安装前校验 SHA-256 和发布者签名，驱动使用官方向导。
- 无需连接手柄即可安装。每次只能安装一个组件，游戏输出正在运行时需先关闭输出。
- 支持取消确认、查看失败原因和重新检查组件版本。安装结束后不会自动重启电脑。

## [Paviko v0.1.0](https://github.com/Ezreal147/Paviko/releases/tag/v0.1.0)（预发布）

首个 Windows 11 x64 版本，支持单只 Nintendo Switch 2 Pro 手柄。Paviko 使用独立配置目录，首次启动采用默认设置。

- 通过蓝牙搜索和连接手柄，显示玩家灯、电量、按键、摇杆和连接状态。
- 支持左右握把分区震动，以及 Xbox 游戏双马达震动回传。
- 通过 VIIPER 和 usbip-win2 提供可选的 Xbox 360 游戏输出。
- 支持按位置或字母映射 ABXY、自定义 GL / GR / C、调整摇杆死区。
- 支持高吞吐模式、托盘运行、异常断开恢复及诊断日志导出。
- 挂载前与断开后清理对应设备的重连请求，避免累积虚拟手柄。

已知限制见 [README](README.md#已知限制)。
