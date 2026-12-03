use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::models::AppSettings;

/// Maximum age (24 hours) for a remembered charging-case battery reading before expiring to `--`.
pub const CASE_CACHE_TTL_MS: u64 = 24 * 60 * 60 * 1000;
/// Tolerance for slight backwards system-clock adjustments (60 seconds).
const CLOCK_SKEW_TOLERANCE_MS: u64 = 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CachedCaseBattery {
    pub level: u8,
    pub recorded_at_ms: u64,
}

impl CachedCaseBattery {
    pub fn is_valid_at(self, now_ms: u64) -> bool {
        if self.level > 100 {
            return false;
        }
        // Reject timestamps far in the future (e.g. corrupted file or major backwards clock jump).
        if self.recorded_at_ms > now_ms.saturating_add(CLOCK_SKEW_TOLERANCE_MS) {
            return false;
        }
        now_ms.saturating_sub(self.recorded_at_ms) <= CASE_CACHE_TTL_MS
    }
}

pub fn load_case_cache(path: &Path, now_ms: u64) -> HashMap<String, CachedCaseBattery> {
    let Ok(raw) = fs::read_to_string(path) else {
        return HashMap::new();
    };
    let trimmed = raw.trim_start_matches('\u{feff}');
    let Ok(parsed) = serde_json::from_str::<HashMap<String, CachedCaseBattery>>(trimmed) else {
        return HashMap::new();
    };
    parsed
        .into_iter()
        .filter(|(mac, entry)| !mac.trim().is_empty() && entry.is_valid_at(now_ms))
        .map(|(mac, entry)| (mac.to_ascii_uppercase(), entry))
        .collect()
}

pub fn save_case_cache(
    path: &Path,
    cache: &HashMap<String, CachedCaseBattery>,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("failed to create cache dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(cache)
        .map_err(|e| format!("failed to serialize case cache: {e}"))?;
    fs::write(path, json).map_err(|e| format!("failed to write case cache: {e}"))
}

pub fn load_settings(path: &Path) -> AppSettings {
    match fs::read_to_string(path) {
        Ok(raw) => {
            let trimmed = raw.trim_start_matches('\u{feff}');
            serde_json::from_str::<AppSettings>(trimmed)
                .map(AppSettings::sanitized)
                .unwrap_or_default()
        }
        Err(_) => AppSettings::default(),
    }
}

pub fn save_settings(path: &Path, settings: &AppSettings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("failed to create settings dir: {e}"))?;
    }
    let sanitized = settings.clone().sanitized();
    let json = serde_json::to_string_pretty(&sanitized)
        .map_err(|e| format!("failed to serialize settings: {e}"))?;
    fs::write(path, json).map_err(|e| format!("failed to write settings: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::PopupPosition;

    #[test]
    fn sanitizes_out_of_range_values() {
        let s = AppSettings {
            popup_position: PopupPosition::BottomRight,
            popup_duration_secs: 99,
            rssi_threshold: -120,
            cooldown_secs: 0,
            locked_model_id: Some(0x2420),
            launch_at_startup: true,
            language: crate::models::AppLanguage::En,
        }
        .sanitized();

        assert_eq!(s.popup_duration_secs, 10);
        assert_eq!(s.rssi_threshold, -85);
        assert_eq!(s.cooldown_secs, 5);
        assert_eq!(s.language, crate::models::AppLanguage::En);
    }

    #[test]
    fn round_trips_settings_file() {
        let temp_path = std::env::temp_dir().join("podspal_settings_test.json");
        let _ = fs::remove_file(&temp_path);

        let initial = AppSettings {
            popup_position: PopupPosition::BottomRight,
            popup_duration_secs: 7,
            rssi_threshold: -55,
            cooldown_secs: 15,
            locked_model_id: Some(0x2420),
            launch_at_startup: false,
            language: crate::models::AppLanguage::En,
        };

        save_settings(&temp_path, &initial).expect("save succeeds");
        let loaded = load_settings(&temp_path);
        assert_eq!(loaded, initial);

        let _ = fs::remove_file(&temp_path);
    }

    #[test]
    fn loads_settings_with_utf8_bom() {
        let temp_path = std::env::temp_dir().join("podspal_settings_bom_test.json");
        let _ = fs::remove_file(&temp_path);

        let json_with_bom = "\u{feff}{\"popupPosition\":\"bottom-right\",\"popupDurationSecs\":6,\"rssiThreshold\":-65,\"cooldownSecs\":15,\"lockedModelId\":null,\"launchAtStartup\":false}";
        fs::write(&temp_path, json_with_bom).expect("write bom file");

        let loaded = load_settings(&temp_path);
        assert_eq!(loaded.popup_position, PopupPosition::BottomRight);
        assert_eq!(loaded.popup_duration_secs, 6);

        let _ = fs::remove_file(&temp_path);
    }

    #[test]
    fn round_trips_case_cache_and_filters_expired_invalid_and_future_entries() {
        let temp_path = std::env::temp_dir().join("podspal_case_cache_test.json");
        let _ = fs::remove_file(&temp_path);

        let now = 200_000_000u64;
        let mut entries = HashMap::new();
        entries.insert(
            "40b3fa12093a".to_string(),
            CachedCaseBattery {
                level: 60,
                recorded_at_ms: now - 30_000,
            },
        );
        entries.insert(
            "EXPIRED00001".to_string(),
            CachedCaseBattery {
                level: 50,
                recorded_at_ms: now - CASE_CACHE_TTL_MS - 1_000,
            },
        );
        entries.insert(
            "OUTOFRANGE01".to_string(),
            CachedCaseBattery {
                level: 150,
                recorded_at_ms: now - 1_000,
            },
        );
        entries.insert(
            "FUTURE000001".to_string(),
            CachedCaseBattery {
                level: 70,
                recorded_at_ms: now + CLOCK_SKEW_TOLERANCE_MS + 5_000,
            },
        );

        save_case_cache(&temp_path, &entries).expect("save case cache succeeds");
        let loaded = load_case_cache(&temp_path, now);

        assert_eq!(loaded.len(), 1);
        assert_eq!(
            loaded.get("40B3FA12093A"),
            Some(&CachedCaseBattery {
                level: 60,
                recorded_at_ms: now - 30_000,
            })
        );

        let _ = fs::remove_file(&temp_path);
    }
}
