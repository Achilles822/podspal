# PodsPal Design Specification

Date: 2026-12-02  
Project: **PodsPal** (`d:\podspal`)  
Target Platform: Windows 10/11 (pure user-mode, driverless)  
Tech Stack: Tauri v2 (Rust) + React + TypeScript + Vite + Glisse (`glisse`)

---

## 1. Purpose & Scope

PodsPal is a lightweight, driverless Windows companion utility for Apple AirPods and Beats headphones.

### V1 In-Scope
1. **Passive BLE Advertisement Listening (Driverless)**: Continuously listen to Apple Continuity (`0x004C`) Proximity Pairing (`0x07`) BLE advertisements in user mode via Windows WinRT APIs.
2. **Liquid Glass Open-Case Popup (`popup` window)**: Automatically slide in a non-focus-stealing Liquid Glass card when a nearby headphone case is opened, showing model illustration, left/right earbud and case battery levels, and charging indicators.
3. **System Tray & Popover Control Panel (`panel` window)**: Reside silently in the Windows notification area (system tray) with no persistent taskbar window. Left-click toggles a Liquid Glass popover panel displaying live battery status, signal info, quick settings, and an instant Demo Popup preview.
4. **Windows Acrylic + Glisse Hybrid Rendering**: Combine native Windows DWM Acrylic + Win11 rounded corners (`window-vibrancy`) with Glisse (`glisse`) Liquid Glass components, gracefully falling back to self-contained ambient-lit Liquid Glass when system transparency is unavailable.

### Explicitly Out-of-Scope for V1
- Kernel-mode L2CAP / AAP drivers (ANC switching, Conversation Awareness, hardware button remapping).
- Automatic media pause/resume (ear detection media hooks).
- Bluetooth A2DP Sink (PC-as-speaker audio streaming).

---

## 2. Architecture & Module Boundaries

```
d:\podspal
├── docs/superpowers/specs/2026-12-02-podspal-design.md
├── package.json
├── vite.config.ts
├── tsconfig.json
├── vitest.config.ts
├── index.html
├── src/                                  # React + Glisse Frontend
│   ├── main.tsx                          # Window-label router (popup vs panel)
│   ├── styles/
│   │   └── global.css                    # Transparent root, animations, theme tokens
│   ├── types/
│   │   └── pods.ts                       # Shared TS types matching Rust serde structs
│   ├── lib/
│   │   ├── tauri.ts                      # Typed invoke/listen bridge + browser fallback
│   │   └── battery.ts                    # Pure formatting & state helpers
│   ├── components/
│   │   ├── HeadphoneArtwork.tsx          # Crisp vector illustrations (AirPods / Pro / Max / Beats)
│   │   ├── BatteryCapsule.tsx            # Glisse <Glass> battery pill with progress & charge state
│   │   └── PopupCard.tsx                 # Reusable Liquid Glass popup card
│   └── views/
│       ├── PopupView.tsx                 # Auto-hide, hover-pause, enter/exit spring motion
│       └── PanelView.tsx                 # Live status card + Glisse settings controls + demo triggers
└── src-tauri/                            # Rust Backend (Tauri v2)
    ├── Cargo.toml
    ├── tauri.conf.json
    ├── capabilities/default.json
    ├── icons/                            # App & tray icons
    └── src/
        ├── main.rs                       # Windows subsystem entry
        ├── lib.rs                        # Tauri builder, plugins, commands, wiring
        ├── models.rs                     # Shared DTOs (PodsState, Settings, AdapterStatus)
        ├── protocol/
        │   ├── mod.rs
        │   └── apple.rs                  # Pure Apple Continuity 0x004C/0x07 parser (100% unit-tested)
        ├── state/
        │   ├── mod.rs
        │   └── tracker.rs                # RSSI filter, lid edge trigger, cooldown, model lock, staleness
        ├── ble/
        │   ├── mod.rs
        │   └── watcher.rs                # WinRT BluetoothLEAdvertisementWatcher + demo injection
        ├── settings.rs                   # JSON settings persistence in app_config_dir
        └── window/
            ├── mod.rs
            └── manager.rs                # Multi-monitor positioning, Acrylic + Win11 corners, tray setup
```

---

## 3. Window & Interaction Model

### 3.1 System Tray
- Always present while running; tooltip updates dynamically with current battery summary (e.g., `PodsPal — AirPods Pro 2 · L 90% R 90% C 80%`).
- **Left Click**: Toggle `panel` window positioned cleanly above the system tray within the active monitor's `work_area`.
- **Right Click Menu**:
  - Live status header (disabled info item)
  - Open Panel
  - Preview Popup (triggers Demo AirPods Pro 2 popup)
  - Launch at Startup (checked toggle)
  - Quit

### 3.2 Popup Window (`popup`)
- Frameless (`decorations: false`), transparent (`transparent: true`), always on top (`alwaysOnTop: true`), skipped from taskbar (`skipTaskbar: true`), non-resizable, initially hidden.
- **No Focus Stealing**: Shown without activating/stealing focus from the foreground window (`WS_EX_NOACTIVATE` / non-focused show), so typing or full-screen games are never interrupted.
- **Dimensions**: `344 × 224` logical pixels.
- **Positioning**: Configurable (`bottom-center` default, or `bottom-right`), computed dynamically from primary monitor's `work_area` with a `20px` margin above the taskbar.
- **Auto-Dismiss**: Visible for `popup_duration_secs` (default `5s`, configurable `3s–10s`). Hovering pauses the timer; leaving resumes it; clicking close dismisses immediately.

### 3.3 Panel Window (`panel`)
- Frameless, transparent, always on top, skipped from taskbar, non-resizable, initially hidden.
- **Dimensions**: `344 × 436` logical pixels.
- **Behavior**: Anchored near bottom-right of primary monitor `work_area` (`12px` margin). Automatically hides on blur (`WindowEvent::Focused(false)`), with a brief debounce so clicking the tray icon cleanly toggles without reopen-flicker.

---

## 4. BLE Protocol & Anti-False-Trigger State Machine

### 4.1 Apple Continuity Proximity Pairing (`0x004C`)
Filter advertisements with `CompanyId == 0x004C`, payload length `>= 27`, `payload[0] == 0x07` (Proximity Pairing), `payload[1] == 0x19` (length 25):
- **Model ID**: `u16::from_be_bytes([payload[3], payload[4]])`:
  - `0x0220`: AirPods (1st gen)
  - `0x0F20`: AirPods (2nd gen)
  - `0x1320`: AirPods (3rd gen)
  - `0x1920`: AirPods 4
  - `0x1B20`: AirPods 4 (ANC)
  - `0x0E20`: AirPods Pro (1st gen)
  - `0x1420`: AirPods Pro 2 (Lightning)
  - `0x2420`: AirPods Pro 2 (USB-C)
  - `0x2720`: AirPods Pro 3
  - `0x0A20`: AirPods Max (Lightning)
  - `0x1F20`: AirPods Max (USB-C)
  - `0x1220`: Beats Fit Pro
  - `0x1120`: Beats Studio Buds
  - `0x1620`: Beats Studio Buds +
  - `0x0B20`: Powerbeats Pro
  - `0x1020`: Beats Flex
  - Unknown IDs fall back gracefully to `Apple Audio Device` (`AirPodsPro` silhouette).
- **Left/Right Flip Flag**: `flipped = (payload[5] & 0x20) == 0` (when bit 5 is 0, primary = Left, secondary = Right; when bit 5 is 1, primary = Right, secondary = Left).
- **Battery Nibbles**:
  - `primary_raw = (payload[6] >> 4) & 0x0F`
  - `secondary_raw = payload[6] & 0x0F`
  - `case_raw = payload[7] & 0x0F`
  - Values `0..=10` map to `Some(val * 10)` (`0%..=100%`); `0x0F` (or `> 10`) maps to `None` (disconnected / unavailable).
- **Charging Flags** (`payload[7] >> 4`):
  - bit 0 (`0x10` of `payload[7]`): primary charging
  - bit 1 (`0x20` of `payload[7]`): secondary charging
  - bit 2 (`0x40` of `payload[7]`): case charging
  - Primary/secondary charging flags follow the same `flipped` mapping as battery levels.
- **Lid State (`payload[8]`)**:
  - `lid_open = (payload[8] & 0x08) == 0` (Apple Proximity Pairing sets bit 3 to `0` when lid is open and `1` when closed; additionally track full `lid_counter = payload[8] & 0x07` and raw `payload[8]` transitions).
- **Color Byte (`payload[9]`)**: Mapped to subtle accent tint metadata for the glass glow.

### 4.2 State Tracker (`state/tracker.rs`)
1. **RSSI Filtering**: Ignore packets with `rssi < settings.rssi_threshold` (presets: Near `-55 dBm`, Standard `-65 dBm`, Far `-75 dBm`).
2. **Model Lock**: When `settings.locked_model_id` is `Some(id)`, ignore all other model IDs.
3. **Open-Case Edge Trigger + Cooldown**:
   - Trigger a popup ONLY when:
     - Case is open (`lid_open == true`) AND either:
       - No active device was tracked yet (or previously stale), OR
       - Previous state had `lid_open == false` (closed -> open edge), OR
       - `lid_counter` incremented while open,
     - AND elapsed time since last popup trigger `>= cooldown` (default `8s`).
   - Subsequent steady-state packets update battery/charging state silently without re-triggering the popup.
4. **Staleness Aging**: If no packet arrives for `30s`, mark snapshot `is_live = false` while retaining last-known battery values and `last_seen_ms`.

---

## 5. IPC Contract (Tauri v2)

### Events (Backend -> Frontend)
- `pods://state-updated` -> `PodsSnapshot`
- `pods://popup-trigger` -> `PodsSnapshot`
- `pods://adapter-status` -> `AdapterStatus` (`active` | `bluetooth_off` | `unavailable` | `error`)
- `pods://vibrancy-changed` -> `{ acrylicActive: boolean }`

### Commands (Frontend -> Backend)
- `get_snapshot() -> Option<PodsSnapshot>`
- `get_adapter_status() -> AdapterStatus`
- `get_settings() -> AppSettings`
- `update_settings(settings: AppSettings) -> AppSettings`
- `get_vibrancy_state() -> bool`
- `trigger_demo_popup(model_key: String)`
- `dismiss_popup()`
- `hide_panel()`
- `restart_ble_watcher() -> AdapterStatus`

---

## 6. Visual Design & Graceful Degradation

- **Glisse Integration**: Wrap root in Glisse `<Glass>` primitives and use Glisse controls (`Button`, `Switch`, `Slider`, `SegmentedControl`) throughout `PanelView` and `PopupView`.
- **Acrylic + Fallback**:
  - Attempt `window_vibrancy::apply_acrylic(&window, Some((255, 255, 255, 10)))` (or dark tint matching system theme) plus Win11 `DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND`.
  - If Acrylic fails or user disables `enable_acrylic`, set `acrylicActive = false` and render an internal soft radial mesh backdrop behind Glisse `<Glass>` so Liquid Glass refraction remains rich and readable on any Windows configuration.
- **Single-Instance Guard**: `tauri-plugin-single-instance` prevents duplicate tray icons and surfaces the panel when re-launched.

---

## 7. Verification & Testing Plan

1. **Rust Unit Tests (`cargo test`)**:
   - `protocol::apple`: real packet fixtures, all model IDs, flipped L/R mapping, `0xF` missing battery, charging bits, lid open/closed & counter parsing, truncated/non-Apple/wrong-type rejection.
   - `state::tracker`: RSSI cutoff, model lock, closed->open edge detection, cooldown suppression, silent heartbeat updates, 30s staleness timeout.
   - `settings`: serialization/deserialization defaults & round-trip.
2. **Frontend Tests (`pnpm test` via Vitest)**:
   - Battery formatting, low-battery threshold (`<= 20%`), missing sensor display, headphone category mapping, and popup auto-dismiss / hover-pause hook behavior.
3. **Static & Build Verification**:
   - `pnpm exec tsc --noEmit`
   - `pnpm build`
   - `cargo test` & `cargo clippy` (zero errors)
   - `pnpm tauri build --no-bundle` (produces runnable `src-tauri/target/release/podspal.exe`)
4. **Live Smoke Check**:
   - Launch the compiled app briefly on Windows to verify tray initialization, window creation, and clean exit with zero runtime panics.
