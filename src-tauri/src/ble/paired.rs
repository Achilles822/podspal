use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::protocol::apple::APPLE_COMPANY_ID;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedAppleDevice {
    pub model_id: u16,
    pub name: String,
}

/// Converts a Windows Bluetooth PnP Product ID (e.g. `0x2024` for AirPods Pro 2 USB-C)
/// into the big-endian 2-byte Model ID emitted in Apple Continuity BLE packets (`0x2420`).
pub fn pid_to_ble_model_id(pid: u16) -> u16 {
    pid.swap_bytes()
}

/// Decodes a null-terminated UTF-8 device name stored as `REG_BINARY` in BTHPORT.
pub fn decode_bt_name(raw: &[u8]) -> Option<String> {
    let trimmed = raw
        .iter()
        .copied()
        .take_while(|&b| b != 0)
        .collect::<Vec<u8>>();
    let s = String::from_utf8_lossy(&trimmed).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// Queries Windows' paired Bluetooth device registry (`BTHPORT\Parameters\Devices`) for Apple
/// devices (`VID == 0x004C`) and returns a map of BLE `model_id -> friendly device name`.
#[cfg(target_os = "windows")]
pub fn load_paired_apple_devices() -> HashMap<u16, String> {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;

    let mut result = HashMap::new();
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let Ok(devices_key) =
        hklm.open_subkey(r"SYSTEM\CurrentControlSet\Services\BTHPORT\Parameters\Devices")
    else {
        return result;
    };

    for subkey_name in devices_key.enum_keys().flatten() {
        let Ok(dev_key) = devices_key.open_subkey(&subkey_name) else {
            continue;
        };
        let vid: u32 = dev_key.get_value("VID").unwrap_or(0);
        let pid: u32 = dev_key.get_value("PID").unwrap_or(0);
        if vid != u32::from(APPLE_COMPANY_ID) || pid == 0 || pid > u32::from(u16::MAX) {
            continue;
        }

        let model_id = pid_to_ble_model_id(pid as u16);
        let friendly = dev_key
            .get_raw_value("Name")
            .ok()
            .and_then(|val| decode_bt_name(&val.bytes))
            .unwrap_or_else(|| format!("Apple Audio ({model_id:#06X})"));

        result.insert(model_id, friendly);
    }

    result
}

#[cfg(not(target_os = "windows"))]
pub fn load_paired_apple_devices() -> HashMap<u16, String> {
    HashMap::new()
}

pub fn paired_devices_list(map: &HashMap<u16, String>) -> Vec<PairedAppleDevice> {
    let mut items: Vec<PairedAppleDevice> = map
        .iter()
        .map(|(&model_id, name)| PairedAppleDevice {
            model_id,
            name: name.clone(),
        })
        .collect();
    items.sort_by(|a, b| a.name.cmp(&b.name));
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_windows_pnp_pid_to_ble_model_id() {
        assert_eq!(pid_to_ble_model_id(0x2024), 0x2420); // AirPods Pro 2 USB-C
        assert_eq!(pid_to_ble_model_id(0x2014), 0x1420); // AirPods Pro 2 Lightning
        assert_eq!(pid_to_ble_model_id(0x200A), 0x0A20); // AirPods Max
    }

    #[test]
    fn decodes_utf8_and_strips_null_terminator() {
        let mut bytes = "洋的AirPods Pro".as_bytes().to_vec();
        bytes.push(0);
        bytes.push(0);
        assert_eq!(decode_bt_name(&bytes).as_deref(), Some("洋的AirPods Pro"));
        assert_eq!(decode_bt_name(&[0, 0]), None);
    }
}
