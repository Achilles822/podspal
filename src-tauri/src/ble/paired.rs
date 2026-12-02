use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::protocol::apple::APPLE_COMPANY_ID;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedAppleDevice {
    /// 12-char uppercase hex Bluetooth MAC (e.g. "40B3FA12093A").
    pub mac: String,
    pub model_id: u16,
    pub name: String,
    pub connected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredDevice {
    pub id: String,
    pub name: String,
    pub is_apple_audio: bool,
}

/// Converts a Windows Bluetooth PnP Product ID (e.g. `0x2024` for AirPods Pro 2 USB-C)
/// into the big-endian 2-byte Model ID emitted in Apple Continuity BLE packets (`0x2420`).
pub fn pid_to_ble_model_id(pid: u16) -> u16 {
    pid.swap_bytes()
}

pub fn parse_mac_hex(raw: &str) -> Option<u64> {
    let hex: String = raw.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if hex.len() != 12 {
        return None;
    }
    u64::from_str_radix(&hex, 16).ok()
}

pub fn format_mac_hex(mac: u64) -> String {
    format!("{mac:012X}")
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

#[cfg(target_os = "windows")]
fn query_connection_status(mac: u64) -> bool {
    use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice};

    let Ok(op) = BluetoothDevice::FromBluetoothAddressAsync(mac) else {
        return false;
    };
    let Ok(device) = op.get() else {
        return false;
    };
    let connected = matches!(
        device.ConnectionStatus(),
        Ok(BluetoothConnectionStatus::Connected)
    );
    let _ = device.Close();
    connected
}

/// Queries Windows' paired Bluetooth device registry (`BTHPORT\Parameters\Devices`) for Apple
/// devices (`VID == 0x004C`) and enriches each with live Classic Bluetooth connection status.
#[cfg(target_os = "windows")]
pub fn load_paired_apple_devices() -> Vec<PairedAppleDevice> {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;

    let mut result = Vec::new();
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let Ok(devices_key) =
        hklm.open_subkey(r"SYSTEM\CurrentControlSet\Services\BTHPORT\Parameters\Devices")
    else {
        return result;
    };

    for subkey_name in devices_key.enum_keys().flatten() {
        let Some(mac_u64) = parse_mac_hex(&subkey_name) else {
            continue;
        };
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

        let connected = query_connection_status(mac_u64);

        result.push(PairedAppleDevice {
            mac: format_mac_hex(mac_u64),
            model_id,
            name: friendly,
            connected,
        });
    }

    result.sort_by(|a, b| b.connected.cmp(&a.connected).then_with(|| a.name.cmp(&b.name)));
    result
}

#[cfg(not(target_os = "windows"))]
pub fn load_paired_apple_devices() -> Vec<PairedAppleDevice> {
    Vec::new()
}

pub fn paired_model_map(devices: &[PairedAppleDevice]) -> HashMap<u16, String> {
    devices
        .iter()
        .map(|d| (d.model_id, d.name.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_windows_pnp_pid_to_ble_model_id() {
        assert_eq!(pid_to_ble_model_id(0x2024), 0x2420);
        assert_eq!(pid_to_ble_model_id(0x2014), 0x1420);
        assert_eq!(pid_to_ble_model_id(0x200A), 0x0A20);
    }

    #[test]
    fn parses_and_formats_mac_addresses() {
        let mac = parse_mac_hex("40b3fa12093a").expect("valid mac");
        assert_eq!(mac, 0x40B3_FA12_093A);
        assert_eq!(format_mac_hex(mac), "40B3FA12093A");
        assert_eq!(parse_mac_hex("40:B3:FA:12:09:3A"), Some(0x40B3_FA12_093A));
        assert_eq!(parse_mac_hex("invalid"), None);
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
