use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::models::HeadphoneCategory;
use crate::protocol::apple::{category_for_apple_model, APPLE_COMPANY_ID};

/// Bluetooth SIG Major Device Class for Audio/Video devices (bits 8..=12 of CoD).
const COD_MAJOR_AUDIO_VIDEO: u32 = 0x04;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedAppleDevice {
    /// 12-char uppercase hex Bluetooth MAC (e.g. "40B3FA12093A").
    pub mac: String,
    pub model_id: u16,
    pub name: String,
    pub connected: bool,
    pub is_apple: bool,
    pub category: HeadphoneCategory,
    /// Native Windows Bluetooth battery level (`DEVPKEY_Bluetooth_Battery`, 0..=100), if reported.
    pub battery_level: Option<u8>,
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

/// Returns true if a Bluetooth Class of Device (CoD) represents an Audio/Video peripheral
/// (headphones, earbuds, headsets, speakers), filtering out mice, keyboards, phones, etc.
pub fn is_audio_cod(cod: u32) -> bool {
    ((cod >> 8) & 0x1F) == COD_MAJOR_AUDIO_VIDEO
}

/// Infers an appropriate universal 3D silhouette for third-party Bluetooth headphones.
pub fn classify_generic_headphone(name: &str, cod: u32) -> HeadphoneCategory {
    let lower = name.to_ascii_lowercase();
    let over_ear_keywords = [
        "wh-",
        "quietcomfort",
        "qc ",
        "qc45",
        "qc35",
        "qc ultra",
        "headphone",
        "over-ear",
        "studio",
        "solo",
        "momentum",
        "major",
        "monitor",
        "space q",
        "space one",
        "hd 4",
        "hd 5",
        "hd 6",
        "xm4",
        "xm5",
        "xm6",
        "头戴",
    ];
    let earbuds_keywords = [
        "wf-",
        "buds",
        "freebuds",
        "pods",
        "tws",
        "ear(",
        "ear ",
        "linkbuds",
        "liberty",
        "air ",
        "enc",
        "入耳",
    ];

    if earbuds_keywords.iter().any(|k| lower.contains(k)) {
        return HeadphoneCategory::GenericBuds;
    }
    if over_ear_keywords.iter().any(|k| lower.contains(k)) {
        return HeadphoneCategory::GenericOverEar;
    }

    // Fallback to CoD minor class: 0x06 is Headphones (often over-ear), others default to buds.
    let minor = (cod >> 2) & 0x3F;
    if minor == 0x06 {
        HeadphoneCategory::GenericOverEar
    } else {
        HeadphoneCategory::GenericBuds
    }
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
struct LiveRememberedDevice {
    connected: bool,
    cod: u32,
    name: Option<String>,
}

/// Queries the live Windows Bluetooth driver (`BluetoothFindFirstDevice`) for currently
/// remembered/authenticated/connected Classic Bluetooth devices. This filters out stale
/// `BTHPORT\Parameters\Devices` registry remnants left behind after unpairing.
#[cfg(target_os = "windows")]
fn load_live_remembered_devices() -> HashMap<String, LiveRememberedDevice> {
    use std::mem::size_of;
    use windows::Win32::Devices::Bluetooth::{
        BluetoothFindDeviceClose, BluetoothFindFirstDevice, BluetoothFindNextDevice,
        BLUETOOTH_DEVICE_INFO, BLUETOOTH_DEVICE_SEARCH_PARAMS,
    };
    use windows::Win32::Foundation::HANDLE;

    let mut map = HashMap::new();
    let search = BLUETOOTH_DEVICE_SEARCH_PARAMS {
        dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
        fReturnAuthenticated: true.into(),
        fReturnRemembered: true.into(),
        fReturnUnknown: false.into(),
        fReturnConnected: true.into(),
        fIssueInquiry: false.into(),
        cTimeoutMultiplier: 0,
        hRadio: HANDLE::default(),
    };

    unsafe {
        let mut info = BLUETOOTH_DEVICE_INFO {
            dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
            ..Default::default()
        };
        let Ok(find_handle) = BluetoothFindFirstDevice(&search, &mut info) else {
            return map;
        };

        loop {
            if info.fRemembered.as_bool()
                || info.fAuthenticated.as_bool()
                || info.fConnected.as_bool()
            {
                let mac_u64 = info.Address.Anonymous.ullLong;
                let mac_hex = format_mac_hex(mac_u64);
                let name_len = info
                    .szName
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(info.szName.len());
                let decoded = String::from_utf16_lossy(&info.szName[..name_len])
                    .trim()
                    .to_string();
                map.insert(
                    mac_hex,
                    LiveRememberedDevice {
                        connected: info.fConnected.as_bool(),
                        cod: info.ulClassofDevice,
                        name: if decoded.is_empty() {
                            None
                        } else {
                            Some(decoded)
                        },
                    },
                );
            }

            info = BLUETOOTH_DEVICE_INFO {
                dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
                ..Default::default()
            };
            if BluetoothFindNextDevice(find_handle, &mut info).is_err() {
                break;
            }
        }

        let _ = BluetoothFindDeviceClose(find_handle);
    }

    map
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

/// Queries Windows PnP Bluetooth nodes for `DEVPKEY_Bluetooth_Battery`
/// (`{104EA319-6EE2-4701-BD47-8DDBF425BBE5}, 2`), returning a map of uppercase 12-hex MAC -> 0..=100%.
#[cfg(target_os = "windows")]
fn load_windows_bluetooth_batteries() -> HashMap<String, u8> {
    use std::mem::size_of;
    use windows::core::{GUID, PCWSTR};
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
        SetupDiGetDeviceInstanceIdW, SetupDiGetDevicePropertyW, DIGCF_ALLCLASSES, DIGCF_PRESENT,
        SP_DEVINFO_DATA,
    };
    use windows::Win32::Devices::Properties::DEVPROPTYPE;
    use windows::Win32::Foundation::DEVPROPKEY;

    const DEVPKEY_BLUETOOTH_BATTERY: DEVPROPKEY = DEVPROPKEY {
        fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5),
        pid: 2,
    };

    let mut batteries = HashMap::new();
    let enumerator: Vec<u16> = "BTHENUM\0".encode_utf16().collect();

    unsafe {
        let Ok(dev_info) = SetupDiGetClassDevsW(
            None,
            PCWSTR(enumerator.as_ptr()),
            None,
            DIGCF_PRESENT | DIGCF_ALLCLASSES,
        ) else {
            return batteries;
        };

        let mut index = 0u32;
        loop {
            let mut dev_data = SP_DEVINFO_DATA {
                cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            };
            if SetupDiEnumDeviceInfo(dev_info, index, &mut dev_data).is_err() {
                break;
            }
            index += 1;

            let mut prop_type = DEVPROPTYPE::default();
            let mut buf = [0u8; 4];
            let mut req_size = 0u32;
            if SetupDiGetDevicePropertyW(
                dev_info,
                &dev_data,
                &DEVPKEY_BLUETOOTH_BATTERY,
                &mut prop_type,
                Some(&mut buf),
                Some(&mut req_size),
                0,
            )
            .is_err()
            {
                continue;
            }

            let pct = buf[0];
            if pct > 100 {
                continue;
            }

            let mut id_buf = [0u16; 512];
            if SetupDiGetDeviceInstanceIdW(dev_info, &dev_data, Some(&mut id_buf), None).is_ok() {
                let len = id_buf.iter().position(|&c| c == 0).unwrap_or(id_buf.len());
                let instance_id = String::from_utf16_lossy(&id_buf[..len]).to_ascii_uppercase();
                if let Some(mac) = extract_mac_from_instance_id(&instance_id) {
                    batteries.insert(mac, pct);
                }
            }
        }

        let _ = SetupDiDestroyDeviceInfoList(dev_info);
    }

    batteries
}

#[cfg(any(target_os = "windows", test))]
fn extract_mac_from_instance_id(instance_id: &str) -> Option<String> {
    // Handles both `DEV_40B3FA12093A\...` and `...&40B3FA12093A_C00000000`
    for token in instance_id.split(['\\', '&', '_']) {
        if token.len() == 12 && token.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(token.to_ascii_uppercase());
        }
    }
    None
}

/// Queries Windows' paired Bluetooth device registry (`BTHPORT\Parameters\Devices`) for all
/// paired audio headphones/headsets (Apple AirPods/Beats + third-party brands), enriched with
/// live Classic Bluetooth connection status and Windows native battery levels.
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

    let remembered_map = load_live_remembered_devices();
    let native_batteries = load_windows_bluetooth_batteries();

    for subkey_name in devices_key.enum_keys().flatten() {
        let Some(mac_u64) = parse_mac_hex(&subkey_name) else {
            continue;
        };
        let mac_hex = format_mac_hex(mac_u64);
        // Only include devices actively remembered/paired in the live Windows Bluetooth stack
        // so freshly unpaired devices disappear immediately even if a registry cache key lingers.
        let Some(live_info) = remembered_map.get(&mac_hex) else {
            continue;
        };

        let Ok(dev_key) = devices_key.open_subkey(&subkey_name) else {
            continue;
        };

        let vid: u32 = dev_key.get_value("VID").unwrap_or(0);
        let pid: u32 = dev_key.get_value("PID").unwrap_or(0);
        let reg_cod: u32 = dev_key.get_value("COD").unwrap_or(0);
        let cod = if reg_cod != 0 { reg_cod } else { live_info.cod };

        let is_apple = vid == u32::from(APPLE_COMPANY_ID) && pid != 0 && pid <= u32::from(u16::MAX);
        let is_audio = is_audio_cod(cod);

        if !is_apple && !is_audio {
            continue;
        }

        let model_id = if is_apple {
            pid_to_ble_model_id(pid as u16)
        } else {
            0
        };

        let friendly = dev_key
            .get_raw_value("Name")
            .ok()
            .and_then(|val| decode_bt_name(&val.bytes))
            .or_else(|| live_info.name.clone())
            .unwrap_or_else(|| {
                if is_apple {
                    format!("Apple Audio ({model_id:#06X})")
                } else {
                    "蓝牙耳机".to_string()
                }
            });

        let category = if is_apple {
            category_for_apple_model(model_id)
        } else {
            classify_generic_headphone(&friendly, cod)
        };

        let connected = live_info.connected || query_connection_status(mac_u64);
        let battery_level = if connected {
            native_batteries.get(&mac_hex).copied()
        } else {
            None
        };

        result.push(PairedAppleDevice {
            mac: mac_hex,
            model_id,
            name: friendly,
            connected,
            is_apple,
            category,
            battery_level,
        });
    }

    result.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| b.is_apple.cmp(&a.is_apple))
            .then_with(|| a.name.cmp(&b.name))
    });
    result
}

#[cfg(not(target_os = "windows"))]
pub fn load_paired_apple_devices() -> Vec<PairedAppleDevice> {
    Vec::new()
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
    fn identifies_audio_cod_and_rejects_mouse_or_phone() {
        assert!(is_audio_cod(0x240418)); // AirPods Pro / Headphones (Major 0x04)
        assert!(!is_audio_cod(0x002580)); // Bluetooth Mouse (Major 0x05)
        assert!(!is_audio_cod(0x5A020C)); // Smartphone (Major 0x02)
    }

    #[test]
    fn classifies_third_party_headphone_silhouettes() {
        assert_eq!(
            classify_generic_headphone("WH-1000XM5", 0x240404),
            HeadphoneCategory::GenericOverEar
        );
        assert_eq!(
            classify_generic_headphone("Bose QC Ultra", 0x240404),
            HeadphoneCategory::GenericOverEar
        );
        assert_eq!(
            classify_generic_headphone("WF-1000XM5", 0x240418),
            HeadphoneCategory::GenericBuds
        );
        assert_eq!(
            classify_generic_headphone("HUAWEI FreeBuds Pro 3", 0x240418),
            HeadphoneCategory::GenericBuds
        );
    }

    #[test]
    fn extracts_mac_from_bthenum_instance_ids() {
        assert_eq!(
            extract_mac_from_instance_id(
                r"BTHENUM\{0000111E-0000-1000-8000-00805F9B34FB}_VID&0001004C_PID&2024\A&23BBD61F&0&40B3FA12093A_C00000000"
            )
            .as_deref(),
            Some("40B3FA12093A")
        );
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
