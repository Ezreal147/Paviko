# 开发工具与硬件验证

先按 [贡献指南](../CONTRIBUTING.md) 安装工具链。在项目根目录构建命令行工具。

```powershell
cargo build --release --locked -p ble-probe -p xinput-monitor
```

## 本机快速验证

以下两条命令均不需要连接手柄。

```powershell
.\target\release\ble-probe.exe check
.\target\release\ble-probe.exe replay .\fixtures\synthetic.txt
```

`check` 只检查默认适配器、BLE Central 和无线电状态。`replay` 完全离线。样例故意包含一个短包，预期 valid=4、invalid=1、repeats=1、jumps=1、presses=1。第 270000 微秒回中。physical 表示原始按键位，xbox 是以十六进制显示的映射预览，1000 代表 Xbox A。

## 代码结构

- `crates/ns2-core` 负责广播识别、输入解码、校准、Xbox 映射和超时状态机。
- `crates/ns2-ble` 使用 WinRT 非缓存服务发现。桌面端收到首份有效输入后，向[命令特征](https://eimu.vante.systems/docs/devices/joycon2/)发送一次 [1 号玩家灯常亮指令](https://github.com/KumuIi/Switch2BTLink/blob/main/switch2pro_core.py)。诊断页显示发送结果，灯效以实物为准。断开时由手柄自行恢复灯效。探针只订阅输入，不发灯控指令。两者均不写配对槽或固件。
- `tools/ble-probe` 提供采集、原始输入预览、计数与间隔统计。100、250、500 Hz 测试使用虚拟时钟，各模拟 600 秒，不能据此推断系统吞吐或无线质量。

## 蓝牙采集

1. 确认手柄可用 HOME 连接原主机，然后让主机休眠。拔掉手柄 USB，无需在 Windows 设置里配对。
2. 一次运行一条 capture 命令，每次提示搜索时长按顶部 SYNC 至灯循环闪烁。多个候选时按尾号和信号选择。先静置，再操作所有按键、双摇杆至四向极值及长按。Ctrl+C 提前结束，文件只会新建，不覆盖已有数据。
3. 每次采样结束后观察手柄是否断开。验证再次 SYNC、断开后 HOME 回主机。可在协调好其他蓝牙外设后另测 --fast，记录协商结果与通知间隔。

```powershell
New-Item -ItemType Directory -Force captures
.\target\release\ble-probe.exe capture 600 captures\idle.txt
.\target\release\ble-probe.exe capture 600 captures\active.txt
.\target\release\ble-probe.exe capture 600 captures\fast.txt --fast
.\target\release\ble-probe.exe replay captures\active.txt
```

文件格式为相对微秒数、空格、无 USB ID 的十六进制通知或 tick、reset、disconnect 事件。只在首个有效包后创建文件。体感尾部清零，不存蓝牙地址。文件仍包含按键及操作时序，默认留在本机。repeats 和 jumps 表示计数器重复和跳变，不能直接当成无线丢包。

20 秒找不到手柄时检查 USB、SYNC 和设备占用。3 秒无有效首包会尝试重新发现同一手柄一次。记录报告长度和状态，不要为排障改配对。有效包中断 250 ms 后回中，持续 2 秒终止采样。诊断探针不会把中断前后的采样拼成连续记录。

## 握把分区震动

连接后，点击首页手柄图左右握把上的波形按钮，可分别触发该侧的 HD 震动。每次持续约 0.36 秒，期间暂时代替游戏震动。此功能仅需蓝牙连接，无需开启 Xbox 输出。左右各使用高频轻触和低频渐弱的双段效果，连续点击以最后一次为准。

## 游戏震动

客户端自动转发 Xbox 双马达反馈。游戏需要启用震动并选中对应的 Xbox 设备；其他接收器可能占用第一个 XInput 槽位。

VIIPER 反馈按左右两个字节读取，桌面端以 20 毫秒间隔取最新值，分别生成低频和高频振动。每侧强度限制在 360/1023，单次指令 5 秒没有刷新就停止，短于采样间隔的脉冲可能被合并。不复现原生 HD 震动波形。参考 [Pro 输出报告](https://github.com/ndeadly/switch2_controller_research/blob/master/hid_reports.md#output-report-0x02)、[蓝牙编码](https://github.com/novakpetya/linux-switch2/blob/main/PROTOCOL.md#44-rumble--haptics) 和 [Pro 双侧数据布局](https://github.com/TommyWabg/Switch2Connect/blob/main/src/controller.py)。
