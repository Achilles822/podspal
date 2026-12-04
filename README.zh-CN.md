<p align="right">
  <a href="./README.md">English</a> · <strong>简体中文</strong>
</p>

<p align="center">
  <img src="./assets/readme/hero-zh.png" alt="PodsPal — Windows 液态玻璃蓝牙耳机伴侣" width="100%" />
</p>

<h1 align="center">PodsPal</h1>

<p align="center">
  <strong>为 Windows 打造的轻量级、免驱动液态玻璃蓝牙耳机伴侣，原生支持 AirPods、Beats 与所有主流蓝牙耳机。</strong>
</p>

<p align="center">
  <a href="https://podspal.emptyset.site/"><img src="https://img.shields.io/badge/%E5%AE%98%E7%BD%91-podspal.emptyset.site-0071E3?style=flat-square" alt="官网" /></a>
  <a href="https://github.com/Achilles822/podspal/releases/latest/download/PodsPal-Portable-x64.exe"><img src="https://img.shields.io/badge/%E4%B8%8B%E8%BD%BD-Windows%20%E6%9C%80%E6%96%B0%E7%89%88-16A34A?style=flat-square&logo=windows11&logoColor=white" alt="下载 Windows 最新版" /></a>
  <img src="https://img.shields.io/badge/Tauri-v2-FFC131?style=flat-square&logo=tauri&logoColor=1E293B" alt="Tauri v2" />
  <img src="https://img.shields.io/badge/Rust-Native%20BLE-000000?style=flat-square&logo=rust&logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/%E5%8F%8C%E8%AF%AD-%E4%B8%AD%E6%96%87%20%7C%20EN-10B981?style=flat-square" alt="中英双语" />
  <a href="./LICENSE"><img src="https://img.shields.io/badge/License-MIT-3B82F6?style=flat-square" alt="MIT 开源协议" /></a>
</p>

<br />

PodsPal 将 Apple 生态优雅的开盖弹窗体验带到 Windows 10 / 11 —— **无需安装任何额外驱动**、**约 25 MB 极低内存常驻**，采用 **Windows 11 原生 Acrylic 磨砂透明玻璃** 与 **实时系统音量滑块**，在耳机开盖或蓝牙连接瞬间丝滑展示电量与快捷音频控制。

---

## 核心特性

<p align="center">
  <img src="./assets/readme/bento-zh.png" alt="PodsPal 核心功能全景图" width="100%" />
</p>

- **Windows 11 原生 Acrylic 磨砂透明** — 基于 Windows DWM 原生实时背板模糊与圆角渲染，桌面壁纸与色彩自然透底，自动适配系统深色 / 浅色模式。
- **面板内置实时系统音量 & 一键静音** — 通过 Windows Core Audio 端点接口，在托盘面板底部直接丝滑拖控系统音量或一键静音，无需切换系统弹窗。
- **毫秒级开盖即弹（型号级 LidTracker）** — 自适应 BLE 主动 / 被动扫描（合盖待机时高敏监听，播放音频时低噪被动监听），结合跨 RPA 型号级开盖状态机与断连自动重置，真正做到开盖即弹、不漏弹、不抢焦点。
- **办公室防邻座串扰** — 锁定本机蓝牙耳机的 BLE 发射地址，结合冷启动近场 RSSI 信号优选与 10 分钟电量连续性守护，彻底告别被同事同款 AirPods 误触发弹窗。
- **充电盒电量记忆（24h TTL）** — 双耳取出佩戴且盒盖关闭后，AirPods 硬件不再广播充电盒电量。PodsPal 会自动记忆上次开盖时的有效盒电量（含 24 小时过期与时钟回拨校验），重新开盖立即刷新。
- **全品牌蓝牙耳机支持** — 不仅支持全系 AirPods 与 Beats，也通过 Windows 原生电量接口（`DEVPKEY_Bluetooth_Battery`）支持 Sony、Bose 等任意蓝牙耳机，内置 7 套精绘 3D 耳机图标。
- **内置设备配对与管理** — 面板内直接扫描配对模式耳机（WinRT AEP + Win32 主动查询双引擎）、一键连接、断开、移除配对与手动刷新电量。
- **实时中 / 英文双语切换** — 设置页内置 `中文 / English` 切换按钮，主面板、悬浮弹窗与 Windows 系统托盘菜单即时同步更新。

---

## 耳机兼容性

| 耳机类型 | 电量采集方式 | 开盖弹窗 | 电量展示 | 配对 / 连接 / 移除 |
| :--- | :--- | :---: | :--- | :---: |
| **AirPods 1 / 2 / 3 / 4 & AirPods Pro 1 / 2** | Apple Proximity BLE (WinRT) | 支持 | 左耳 · 右耳 · 充电盒（含 24h 记忆） | 支持 |
| **AirPods Max（Lightning / USB-C）** | Apple Proximity BLE (WinRT) | 支持 | 单机身精准电量与充电状态 | 支持 |
| **Beats 系列（H1 / W1 / Beats 芯片）** | Apple Proximity BLE + Win32 | 支持 | 分体三电量 / 头戴单电量 | 支持 |
| **Sony / Bose / JBL 及其他蓝牙耳机** | Windows 原生 (`DEVPKEY_Bluetooth_Battery`) | 连接弹窗 | 耳机整体电量百分比 | 支持 |

---

## 快速开始

### 环境要求

- **操作系统**：Windows 10（1903 及以上）或 Windows 11，配备蓝牙 4.0+（BLE）适配器
- **源码构建环境**：[Node.js 20+](https://nodejs.org/)、[pnpm](https://pnpm.io/)、[Rust stable](https://rustup.rs/)

### 从源码运行与构建

```bash
git clone https://github.com/Achilles822/podspal.git
cd podspal

# 安装前端依赖
pnpm install

# 启动本地开发模式（Vite + Tauri）
pnpm tauri dev

# 构建免安装单文件可执行程序（输出至 src-tauri/target/release/podspal.exe）
pnpm tauri build --no-bundle
```

### 运行测试

```bash
# 前端单元测试与组件测试（Vitest + Testing Library）
pnpm test -- --run

# Rust 后端静态检查与单元测试
cd src-tauri
cargo clippy --all-targets -- -D warnings
cargo test
```

---

## 设置与托盘控制

点击 Windows 右下角系统托盘中的 **PodsPal** 黑曜钛金属图标即可展开面板：

| 设置项 | 可选配置 |
| :--- | :--- |
| **语言 / Language** | `中文` · `English`（主面板、弹窗、托盘菜单实时同步） |
| **弹窗位置** | 底部居中 · 右下角 |
| **防误弹感应距离** | 近距离（`-55 dBm`）· 标准（`-65 dBm`）· 远距离（`-75 dBm`） |
| **自动消失时长** | `3 秒` – `10 秒`（鼠标悬停自动暂停倒计时） |
| **仅响应当前机型** | 当配对多副 Apple 耳机时自动显现 |
| **开机自动启动** | 登录后静默驻留系统托盘 |

---

## 技术栈

- **桌面端框架**：[Tauri v2](https://v2.tauri.app/)（Rust）
- **Windows 蓝牙与 WinRT**：[`windows`](https://github.com/microsoft/windows-rs)（`BluetoothLEAdvertisementWatcher`、Win32 Bluetooth API、SetupAPI）
- **前端界面**：React 19、TypeScript、Vite、[Glisse](https://www.npmjs.com/package/glisse) Liquid Glass UI、Lucide Icons

---

## 开源协议

本项目基于 [MIT License](./LICENSE) 开源 · [EmptySet Software](https://emptyset.site/) 旗下开源作品。
