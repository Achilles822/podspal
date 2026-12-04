<p align="right">
  <strong>English</strong> · <a href="./README.zh-CN.md">简体中文</a>
</p>

<p align="center">
  <img src="./assets/readme/hero-en.png" alt="PodsPal — Liquid Glass Bluetooth Headphone Companion for Windows" width="100%" />
</p>

<h1 align="center">PodsPal</h1>

<p align="center">
  <strong>A lightweight, driverless Liquid Glass companion for AirPods, Beats, and all Bluetooth headphones on Windows.</strong>
</p>

<p align="center">
  <a href="https://podspal.emptyset.site/"><img src="https://img.shields.io/badge/Website-podspal.emptyset.site-0071E3?style=flat-square" alt="Website" /></a>
  <a href="https://github.com/Achilles822/podspal/releases/latest/download/PodsPal-Portable-x64.exe"><img src="https://img.shields.io/badge/Download-Windows%20x64-16A34A?style=flat-square&logo=windows11&logoColor=white" alt="Download Latest Windows Build" /></a>
  <img src="https://img.shields.io/badge/Tauri-v2-FFC131?style=flat-square&logo=tauri&logoColor=1E293B" alt="Tauri v2" />
  <img src="https://img.shields.io/badge/Rust-Native%20BLE-000000?style=flat-square&logo=rust&logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/i18n-EN%20%7C%20%E4%B8%AD%E6%96%87-10B981?style=flat-square" alt="Bilingual EN / 中文" />
  <a href="./LICENSE"><img src="https://img.shields.io/badge/License-MIT-3B82F6?style=flat-square" alt="MIT License" /></a>
</p>

<br />

PodsPal brings the effortless iOS/macOS open-case experience to Windows 10/11 — **zero kernel drivers**, **~25 MB memory footprint**, native **Windows 11 Acrylic frosted glass**, and a built-in **real-time system volume slider** that floats when you open your charging case or connect any Bluetooth headset.

---

## Feature Highlights

<p align="center">
  <img src="./assets/readme/bento-en.png" alt="PodsPal Core Capabilities Bento Overview" width="100%" />
</p>

- **Native Windows 11 Acrylic Frosted Glass** — Live Windows DWM backdrop blur and native rounded corners let your desktop wallpaper glow cleanly through dark and light themes without clouding.
- **Built-In Live Volume Slider & Mute** — Connects directly to the Windows Core Audio endpoint so you can adjust system volume or mute right inside the tray panel.
- **Reliable Instant Open-Case Popups** — Adaptive Active/Passive WinRT BLE scanning (high-responsiveness Active scan while idle, interference-free Passive scan while streaming audio) paired with an RPA-proof model-level LidTracker and topmost no-focus popups.
- **Anti-Crosstalk BLE Lock** — Designed for offices and cafes: locks onto your headphone's BLE transmitter address with proximity-weighted cold-start election and a 10-minute battery continuity guard so nearby same-model AirPods never hijack your screen.
- **24-Hour Charging Case Memory** — AirPods stop broadcasting case battery once both earbuds are removed and the lid is closed. PodsPal remembers the last valid lid-open case percentage (with 24h TTL and clock-skew protection) and refreshes it the instant you reopen the case.
- **Universal Bluetooth Audio Support** — Works with AirPods, Beats, Sony, Bose, Sennheiser, and any standard Bluetooth headphone using Windows native battery telemetry (`DEVPKEY_Bluetooth_Battery`) and 7 studio-crafted 3D headphone silhouettes.
- **Built-In Bluetooth Manager** — Pair new headphones in pairing mode (dual WinRT AEP + Win32 inquiry scan), connect, disconnect, unpair, or refresh battery directly from the system tray panel.
- **Live Bilingual UI (`English` / `中文`)** — Switch languages on the fly in **Settings**; the main panel, floating popup, and Windows system tray menu update immediately.

---

## Headphone Compatibility

| Device Family | Telemetry Source | Open-Case Popup | Battery Breakdown | Pair / Connect / Unpair |
| :--- | :--- | :---: | :--- | :---: |
| **AirPods 1 / 2 / 3 / 4 & AirPods Pro 1 / 2** | Apple Proximity BLE (WinRT) | Yes | Left · Right · Case (+ 24h Memory) | Yes |
| **AirPods Max (Lightning / USB-C)** | Apple Proximity BLE (WinRT) | Yes | Single-unit battery + charging | Yes |
| **Beats (H1 / W1 / Beats Chip)** | Apple Proximity BLE + Win32 | Yes | Left · Right · Case or Single-unit | Yes |
| **Sony, Bose, JBL & All Bluetooth Audio** | Windows Native (`DEVPKEY_Bluetooth_Battery`) | On Connect | Headset battery percentage | Yes |

---

## Quick Start

### Prerequisites

- **OS**: Windows 10 (1903+) or Windows 11 with Bluetooth 4.0+ (BLE)
- **Toolchain** (to build from source): [Node.js 20+](https://nodejs.org/), [pnpm](https://pnpm.io/), and [Rust stable](https://rustup.rs/)

### Build & Run from Source

```bash
git clone https://github.com/Achilles822/podspal.git
cd podspal

# Install frontend dependencies
pnpm install

# Start in development mode (Vite + Tauri)
pnpm tauri dev

# Build standalone portable executable (src-tauri/target/release/podspal.exe)
pnpm tauri build --no-bundle
```

### Run Tests

```bash
# Frontend unit & component tests (Vitest + Testing Library)
pnpm test -- --run

# Rust backend tests & Clippy lints
cd src-tauri
cargo clippy --all-targets -- -D warnings
cargo test
```

---

## Settings & Tray Controls

Click the **PodsPal** Obsidian Titanium icon in the Windows system tray to open the panel:

| Setting | Options |
| :--- | :--- |
| **Language / 语言** | `中文` · `English` (live sync across panel, popup, and tray) |
| **Popup Position** | Bottom Center · Bottom Right |
| **Proximity Range** | Close (`-55 dBm`) · Balanced (`-65 dBm`) · Far (`-75 dBm`) |
| **Auto-Dismiss** | `3s` – `10s` (pauses automatically while hovering) |
| **Lock to Current Model** | Shown when multiple Apple headphones are paired |
| **Launch at Startup** | Silent start into the Windows system tray |

---

## Tech Stack

- **Desktop Runtime**: [Tauri v2](https://v2.tauri.app/) (Rust)
- **Windows Bluetooth & WinRT**: [`windows`](https://github.com/microsoft/windows-rs) (`BluetoothLEAdvertisementWatcher`, Win32 Bluetooth & SetupAPI)
- **Frontend**: React 19, TypeScript, Vite, [Glisse](https://www.npmjs.com/package/glisse) Liquid Glass UI, Lucide Icons

---

## License

Released under the [MIT License](./LICENSE) · Part of [EmptySet Software](https://emptyset.site/).
