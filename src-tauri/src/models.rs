use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HeadphoneCategory {
    AirPods,
    AirPodsPro,
    AirPodsMax,
    BeatsBuds,
    BeatsOverEar,
    GenericBuds,
    GenericOverEar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatteryReading {
    /// Battery percentage (0..=100 in 10% increments from BLE), or None when unavailable.
    pub level: Option<u8>,
    pub charging: bool,
}

impl BatteryReading {
    pub const UNAVAILABLE: Self = Self {
        level: None,
        charging: false,
    };
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedApplePacket {
    pub model_id: u16,
    pub model_name: String,
    pub category: HeadphoneCategory,
    pub is_single_unit: bool,
    pub left: BatteryReading,
    pub right: BatteryReading,
    pub case: BatteryReading,
    pub lid_open: bool,
    pub lid_counter: u8,
    pub color_code: u8,
    pub accent_hex: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PodsSnapshot {
    /// Optional 12-char uppercase MAC address of the matched Windows paired device.
    pub mac: Option<String>,
    pub model_id: u16,
    pub model_name: String,
    pub category: HeadphoneCategory,
    pub is_single_unit: bool,
    pub left: BatteryReading,
    pub right: BatteryReading,
    pub case: BatteryReading,
    /// True when `case` displays the last remembered reading from a prior open-lid event
    /// because both earbuds are currently out of the closed case.
    #[serde(default)]
    pub case_cached: bool,
    pub lid_open: bool,
    pub lid_counter: u8,
    pub accent_hex: String,
    pub rssi: i16,
    pub last_seen_ms: u64,
    pub is_live: bool,
}

impl PodsSnapshot {
    pub fn from_packet(
        packet: ParsedApplePacket,
        mac: Option<String>,
        rssi: i16,
        last_seen_ms: u64,
    ) -> Self {
        Self {
            mac,
            model_id: packet.model_id,
            model_name: packet.model_name,
            category: packet.category,
            is_single_unit: packet.is_single_unit,
            left: packet.left,
            right: packet.right,
            case: packet.case,
            case_cached: false,
            lid_open: packet.lid_open,
            lid_counter: packet.lid_counter,
            accent_hex: packet.accent_hex,
            rssi,
            last_seen_ms,
            is_live: true,
        }
    }

    pub fn tray_summary(&self) -> String {
        let fmt_lvl = |reading: BatteryReading, approx: bool| -> String {
            let prefix = if approx { "~" } else { "" };
            match reading.level {
                Some(pct) if reading.charging => format!("{prefix}{pct}%⚡"),
                Some(pct) => format!("{prefix}{pct}%"),
                None => "--".to_string(),
            }
        };

        if self.is_single_unit {
            format!(
                "PodsPal — {} · {}",
                self.model_name,
                fmt_lvl(self.left, false)
            )
        } else {
            format!(
                "PodsPal — {} · L {} R {} C {}",
                self.model_name,
                fmt_lvl(self.left, false),
                fmt_lvl(self.right, false),
                fmt_lvl(self.case, self.case_cached)
            )
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PopupPosition {
    BottomCenter,
    BottomRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AppLanguage {
    #[default]
    #[serde(rename = "zh-CN")]
    ZhCn,
    #[serde(rename = "en")]
    En,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub popup_position: PopupPosition,
    /// Popup auto-dismiss duration in seconds (3..=10).
    pub popup_duration_secs: u8,
    /// Minimum RSSI in dBm to accept advertisements (-85..=-40).
    pub rssi_threshold: i16,
    /// Minimum seconds between consecutive automatic popups (5..=60).
    pub cooldown_secs: u64,
    /// Optional model ID lock so nearby colleagues' headphones are ignored.
    pub locked_model_id: Option<u16>,
    /// Launch PodsPal automatically on Windows sign-in.
    pub launch_at_startup: bool,
    /// UI language ("zh-CN" or "en").
    #[serde(default)]
    pub language: AppLanguage,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            popup_position: PopupPosition::BottomCenter,
            popup_duration_secs: 5,
            rssi_threshold: -65,
            cooldown_secs: 15,
            locked_model_id: None,
            launch_at_startup: false,
            language: AppLanguage::ZhCn,
        }
    }
}

impl AppSettings {
    pub fn sanitized(mut self) -> Self {
        self.popup_duration_secs = self.popup_duration_secs.clamp(3, 10);
        self.rssi_threshold = self.rssi_threshold.clamp(-85, -40);
        self.cooldown_secs = self.cooldown_secs.clamp(5, 60);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum AdapterStatus {
    Active,
    BluetoothOff,
    Unavailable,
    Error { message: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioVolumeState {
    /// Output volume percentage (0..=100).
    pub level: u8,
    /// Whether the active Windows audio output endpoint is muted.
    pub muted: bool,
    /// Whether a Windows audio output endpoint is currently available.
    pub available: bool,
}

impl Default for AudioVolumeState {
    fn default() -> Self {
        Self {
            level: 50,
            muted: false,
            available: false,
        }
    }
}
