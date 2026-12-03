use std::fs;
use std::path::Path;

use crate::models::AppSettings;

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
        }
        .sanitized();

        assert_eq!(s.popup_duration_secs, 10);
        assert_eq!(s.rssi_threshold, -85);
        assert_eq!(s.cooldown_secs, 5);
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
}
