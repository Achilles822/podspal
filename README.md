# PodsPal

轻量级、纯用户态（免驱动）Windows AirPods / Beats 伴侣工具，基于 **Tauri v2** + **React** + **Glisse** 液态玻璃组件库构建。

## 核心特性

- **零驱动 BLE 广播监听**：基于 Windows 原生 WinRT `BluetoothLEAdvertisementWatcher` 被动监听 Apple Continuity (`0x004C / 0x07`) 广播，支持 AirPods 1/2/3/4、AirPods Pro 1/2/3、AirPods Max 与主流 Beats 耳机。
- **混合液态玻璃视觉**：结合 Windows 11 原生 DWM Acrylic 透明穿透与 **Glisse** 液态玻璃组件库，自动跟随系统深浅色模式；不支持 Acrylic 时自动降级为独立环境光液态玻璃。
- **防误弹状态机**：内置 RSSI 信号距离过滤、开盖边沿检测与冷却防抖、车型锁定与 30 秒离线老化机制，弹出时不抢占当前应用焦点。
- **托盘常驻 + 极简控制浮窗**：无常驻任务栏窗口，左键托盘查看实时电量与快捷设置，内置多机型「液态玻璃弹窗预览」模式方便随时测试。

## 常用命令

```bash
# 本地开发调试
pnpm tauri dev

# 运行前端测试与类型构建
pnpm test
pnpm build

# 运行 Rust 单元测试
cd src-tauri && cargo test

# 构建发布版可执行文件
pnpm tauri build --no-bundle
```
