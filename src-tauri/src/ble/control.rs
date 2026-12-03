use crate::ble::paired::{format_mac_hex, parse_mac_hex, DiscoveredDevice};

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::process::Command;
    use std::ptr;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use windows::core::{GUID, HSTRING, Interface, Ref};
    use windows::Devices::Bluetooth::BluetoothDevice;
    use windows::Devices::Enumeration::{
        DeviceInformation, DeviceInformationCustomPairing, DeviceInformationKind,
        DeviceInformationUpdate, DevicePairingKinds, DevicePairingRequestedEventArgs,
        DevicePairingResultStatus, DeviceUnpairingResultStatus, DeviceWatcher,
    };
    use windows::Foundation::TypedEventHandler;
    use windows::Win32::Devices::Bluetooth::{
        BluetoothFindDeviceClose, BluetoothFindFirstDevice, BluetoothFindFirstRadio,
        BluetoothFindNextDevice, BluetoothFindRadioClose, BluetoothRemoveDevice,
        BLUETOOTH_ADDRESS, BLUETOOTH_ADDRESS_0, BLUETOOTH_DEVICE_INFO,
        BLUETOOTH_DEVICE_SEARCH_PARAMS, BLUETOOTH_FIND_RADIO_PARAMS,
    };
    use windows::Win32::Foundation::{CloseHandle, ERROR_NOT_FOUND, ERROR_SUCCESS, HANDLE};
    use windows::Win32::Media::Audio::{
        eRender, IDeviceTopology, IMMDeviceEnumerator, IPart, MMDeviceEnumerator, DEVICE_STATE,
        DEVICE_STATE_ACTIVE, DEVICE_STATE_UNPLUGGED,
    };
    use windows::Win32::Media::KernelStreaming::{
        IKsControl, KSIDENTIFIER, KSIDENTIFIER_0, KSIDENTIFIER_0_0, KSPROPERTY_TYPE_GET,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED,
    };
    use windows::Win32::System::IO::DeviceIoControl;

    /// `KSPROPSETID_BtAudio` = `{7FA06C40-B8F6-4C7E-8556-E8C33A12E54D}`
    const KSPROPSETID_BT_AUDIO: GUID = GUID::from_u128(0x7FA06C40_B8F6_4C7E_8556_E8C33A12E54D);
    const KSPROPERTY_ONESHOT_RECONNECT: u32 = 0;
    const KSPROPERTY_ONESHOT_DISCONNECT: u32 = 1;
    /// `IOCTL_BTH_DISCONNECT_DEVICE` (`CTL_CODE(FILE_DEVICE_BLUETOOTH, 0x03, METHOD_BUFFERED, FILE_ANY_ACCESS)`)
    const IOCTL_BTH_DISCONNECT_DEVICE: u32 = 0x0041_000C;

    fn send_btaudio_ks_property(mac: u64, property_id: u32) -> Result<bool, String> {
        let mac_upper = format_mac_hex(mac);

        unsafe {
            let hr_init = CoInitializeEx(None, COINIT_MULTITHREADED);
            let should_uninit = hr_init.is_ok();

            let outcome = (|| -> Result<bool, String> {
                let enumerator: IMMDeviceEnumerator =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                        .map_err(|e| format!("初始化音频枚举器失败: {e}"))?;

                let collection = enumerator
                    .EnumAudioEndpoints(
                        eRender,
                        DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0),
                    )
                    .map_err(|e| format!("枚举音频端点失败: {e}"))?;

                let count = collection.GetCount().unwrap_or(0);
                let mut sent_any = false;

                for idx in 0..count {
                    let Ok(endpoint) = collection.Item(idx) else {
                        continue;
                    };
                    let Ok(topology) = endpoint.Activate::<IDeviceTopology>(CLSCTX_ALL, None) else {
                        continue;
                    };
                    let Ok(connector) = topology.GetConnector(0) else {
                        continue;
                    };
                    let Ok(connected_to) = connector.GetConnectedTo() else {
                        continue;
                    };
                    let Ok(part) = connected_to.cast::<IPart>() else {
                        continue;
                    };
                    let Ok(parent_topo) = part.GetTopologyObject() else {
                        continue;
                    };
                    let Ok(dev_id_pwstr) = parent_topo.GetDeviceId() else {
                        continue;
                    };
                    let dev_id = dev_id_pwstr.to_string().unwrap_or_default();

                    if !dev_id.to_ascii_uppercase().contains(&mac_upper) {
                        CoTaskMemFree(Some(dev_id_pwstr.0 as *const c_void));
                        continue;
                    }

                    let bt_device_res = enumerator.GetDevice(dev_id_pwstr);
                    CoTaskMemFree(Some(dev_id_pwstr.0 as *const c_void));
                    let Ok(bt_device) = bt_device_res else {
                        continue;
                    };
                    let Ok(ks_control) = bt_device.Activate::<IKsControl>(CLSCTX_ALL, None) else {
                        continue;
                    };

                    let prop = KSIDENTIFIER {
                        Anonymous: KSIDENTIFIER_0 {
                            Anonymous: KSIDENTIFIER_0_0 {
                                Set: KSPROPSETID_BT_AUDIO,
                                Id: property_id,
                                Flags: KSPROPERTY_TYPE_GET,
                            },
                        },
                    };
                    let mut bytes_returned: u32 = 0;
                    if ks_control
                        .KsProperty(
                            &prop,
                            size_of::<KSIDENTIFIER>() as u32,
                            ptr::null_mut(),
                            0,
                            &mut bytes_returned,
                        )
                        .is_ok()
                    {
                        sent_any = true;
                    }
                }

                Ok(sent_any)
            })();

            if should_uninit {
                CoUninitialize();
            }

            outcome
        }
    }

    fn disconnect_baseband_ioctl(mac: u64) -> bool {
        unsafe {
            let params = BLUETOOTH_FIND_RADIO_PARAMS {
                dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32,
            };
            let mut radio_handle = HANDLE::default();
            let Ok(find_handle) = BluetoothFindFirstRadio(&params, &mut radio_handle) else {
                return false;
            };

            let mut bth_addr: u64 = mac;
            let mut bytes_returned: u32 = 0;
            let ok = DeviceIoControl(
                radio_handle,
                IOCTL_BTH_DISCONNECT_DEVICE,
                Some(&mut bth_addr as *mut u64 as *const c_void),
                size_of::<u64>() as u32,
                None,
                0,
                Some(&mut bytes_returned),
                None,
            )
            .is_ok();

            let _ = CloseHandle(radio_handle);
            let _ = BluetoothFindRadioClose(find_handle);
            ok
        }
    }

    pub fn connect_device(mac_str: &str) -> Result<(), String> {
        let mac = parse_mac_hex(mac_str).ok_or_else(|| "无效的蓝牙 MAC 地址".to_string())?;
        let sent = send_btaudio_ks_property(mac, KSPROPERTY_ONESHOT_RECONNECT)?;
        if sent {
            Ok(())
        } else {
            Err("未找到该耳机的蓝牙音频端点，请确认耳机已开盖或在附近".to_string())
        }
    }

    pub fn disconnect_device(mac_str: &str) -> Result<(), String> {
        let mac = parse_mac_hex(mac_str).ok_or_else(|| "无效的蓝牙 MAC 地址".to_string())?;
        let ks_ok = send_btaudio_ks_property(mac, KSPROPERTY_ONESHOT_DISCONNECT).unwrap_or(false);
        let ioctl_ok = disconnect_baseband_ioctl(mac);
        if ks_ok || ioctl_ok {
            Ok(())
        } else {
            Err("未能断开蓝牙连接，请确认蓝牙处于开启状态".to_string())
        }
    }

    fn format_mac_colon(mac: u64) -> String {
        let hex = format_mac_hex(mac);
        format!(
            "{}:{}:{}:{}:{}:{}",
            &hex[0..2],
            &hex[2..4],
            &hex[4..6],
            &hex[6..8],
            &hex[8..10],
            &hex[10..12]
        )
    }

    fn extract_mac_from_aep_id(id: &str) -> Option<String> {
        let tail = id.rsplit(['-', '\\', '#']).next()?;
        parse_mac_hex(tail).map(format_mac_hex)
    }

    fn is_apple_audio_name(name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        lower.contains("airpods") || lower.contains("beats") || lower.contains("powerbeats")
    }

    fn unpair_matching_aeps(mac: u64) -> bool {
        let mac_plain = format_mac_hex(mac);
        let mac_colon = format_mac_colon(mac);
        let mut any_unpaired = false;

        // Query both Classic Bluetooth and BLE paired Association Endpoints so dual-mode
        // headsets (like AirPods Pro 2 with Find My / LE endpoints) are fully unpaired.
        let aqs = HSTRING::from(
            "(System.Devices.Aep.ProtocolId:=\"{e0cbf06c-cd8b-4647-bb8a-263b43f0f974}\" OR System.Devices.Aep.ProtocolId:=\"{bb7bb05e-5972-42b5-94fc-76eaa7084d49}\") AND System.Devices.Aep.IsPaired:=System.StructuredQueryType.Boolean#True",
        );

        if let Ok(op) = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
            &aqs,
            None,
            DeviceInformationKind::AssociationEndpoint,
        ) {
            if let Ok(collection) = op.get() {
                let count = collection.Size().unwrap_or(0);
                for idx in 0..count {
                    let Ok(info) = collection.GetAt(idx) else {
                        continue;
                    };
                    let id_upper = info
                        .Id()
                        .map(|s| s.to_string().to_ascii_uppercase())
                        .unwrap_or_default();
                    if !id_upper.contains(&mac_colon) && !id_upper.contains(&mac_plain) {
                        continue;
                    }
                    if let Ok(pairing) = info.Pairing() {
                        if pairing.IsPaired().unwrap_or(false) {
                            if let Ok(res_op) = pairing.UnpairAsync() {
                                if let Ok(res) = res_op.get() {
                                    if matches!(
                                        res.Status(),
                                        Ok(DeviceUnpairingResultStatus::Unpaired)
                                            | Ok(DeviceUnpairingResultStatus::AlreadyUnpaired)
                                    ) {
                                        any_unpaired = true;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // Also attempt unpair via Classic BluetoothDevice handle as backup.
        if let Ok(op) = BluetoothDevice::FromBluetoothAddressAsync(mac) {
            if let Ok(device) = op.get() {
                if let Ok(info) = device.DeviceInformation() {
                    if let Ok(pairing) = info.Pairing() {
                        if pairing.IsPaired().unwrap_or(false) {
                            if let Ok(res_op) = pairing.UnpairAsync() {
                                if let Ok(res) = res_op.get() {
                                    if matches!(
                                        res.Status(),
                                        Ok(DeviceUnpairingResultStatus::Unpaired)
                                            | Ok(DeviceUnpairingResultStatus::AlreadyUnpaired)
                                    ) {
                                        any_unpaired = true;
                                    }
                                }
                            }
                        }
                    }
                }
                let _ = device.Close();
            }
        }

        any_unpaired
    }

    pub fn unpair_device(mac_str: &str) -> Result<(), String> {
        let mac = parse_mac_hex(mac_str).ok_or_else(|| "无效的蓝牙 MAC 地址".to_string())?;

        // 1. Disconnect active audio/baseband link first so driver handles don't block removal.
        let _ = disconnect_device(mac_str);
        std::thread::sleep(Duration::from_millis(180));

        // 2. Unpair matching WinRT Association Endpoints (Classic + BLE twin records).
        let aep_unpaired = unpair_matching_aeps(mac);

        // 3. Remove from Windows Classic Bluetooth stack & BTHPORT via Win32 BluetoothRemoveDevice.
        let bth_addr = BLUETOOTH_ADDRESS {
            Anonymous: BLUETOOTH_ADDRESS_0 { ullLong: mac },
        };
        let mut win32_err = unsafe { BluetoothRemoveDevice(&bth_addr) };
        if win32_err != ERROR_SUCCESS.0 && win32_err != ERROR_NOT_FOUND.0 {
            std::thread::sleep(Duration::from_millis(250));
            win32_err = unsafe { BluetoothRemoveDevice(&bth_addr) };
        }

        if win32_err == ERROR_SUCCESS.0 || win32_err == ERROR_NOT_FOUND.0 {
            Ok(())
        } else if aep_unpaired {
            // WinRT AEP unpair succeeded; allow caller polling to verify removal.
            Ok(())
        } else {
            Err(format!(
                "移除蓝牙设备失败 (错误码 {win32_err})，请确认蓝牙已开启或在系统蓝牙设置中移除"
            ))
        }
    }

    #[derive(Debug, Clone)]
    struct ScannedEntry {
        id: String,
        name: String,
        mac: Option<String>,
        is_aep: bool,
    }

    /// Performs an active Classic Bluetooth radio inquiry (~5.5 seconds) combining:
    /// 1. WinRT `DeviceWatcher` on Classic Bluetooth AEP (`IsPaired = False`), listening to
    ///    both `Added` and `Updated` events so device names resolve properly;
    /// 2. Win32 `BluetoothFindFirstDevice(fIssueInquiry = true)` to guarantee active HCI radio
    ///    discovery for headsets in pairing mode (e.g. AirPods Pro with blinking white LED).
    pub fn scan_pairable_devices() -> Result<Vec<DiscoveredDevice>, String> {
        let entries: Arc<Mutex<HashMap<String, ScannedEntry>>> =
            Arc::new(Mutex::new(HashMap::new()));

        // AQS filter for unpaired Classic Bluetooth BR/EDR Association Endpoints.
        let aqs = HSTRING::from(
            "System.Devices.Aep.ProtocolId:=\"{e0cbf06c-cd8b-4647-bb8a-263b43f0f974}\" AND System.Devices.Aep.IsPaired:=System.StructuredQueryType.Boolean#False",
        );

        let watcher = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(
            &aqs,
            None,
            DeviceInformationKind::AssociationEndpoint,
        )
        .map_err(|e| format!("启动蓝牙扫描监听器失败: {e}"))?;

        let entries_added = entries.clone();
        let added_handler =
            TypedEventHandler::<DeviceWatcher, DeviceInformation>::new(move |_, info| {
                if let Some(info) = info.as_ref() {
                    let can_pair = info
                        .Pairing()
                        .ok()
                        .and_then(|p| p.CanPair().ok())
                        .unwrap_or(true);
                    let is_paired = info
                        .Pairing()
                        .ok()
                        .and_then(|p| p.IsPaired().ok())
                        .unwrap_or(false);
                    if !can_pair || is_paired {
                        return Ok(());
                    }
                    let Ok(id) = info.Id().map(|s| s.to_string()) else {
                        return Ok(());
                    };
                    let name = info
                        .Name()
                        .map(|s| s.to_string())
                        .unwrap_or_default()
                        .trim()
                        .to_string();
                    let mac = extract_mac_from_aep_id(&id);
                    let key = mac.clone().unwrap_or_else(|| id.clone());
                    if let Ok(mut map) = entries_added.lock() {
                        map.entry(key)
                            .and_modify(|e| {
                                e.id = id.clone();
                                e.is_aep = true;
                                if !name.is_empty() {
                                    e.name = name.clone();
                                }
                            })
                            .or_insert(ScannedEntry {
                                id,
                                name,
                                mac,
                                is_aep: true,
                            });
                    }
                }
                Ok(())
            });

        let entries_updated = entries.clone();
        let updated_handler =
            TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, upd| {
                if let Some(upd) = upd.as_ref() {
                    let Ok(id) = upd.Id().map(|s| s.to_string()) else {
                        return Ok(());
                    };
                    let mac = extract_mac_from_aep_id(&id);
                    let key = mac.clone().unwrap_or_else(|| id.clone());
                    // Re-fetch updated name if available.
                    let resolved_name = DeviceInformation::CreateFromIdAsync(&HSTRING::from(&id))
                        .ok()
                        .and_then(|op| op.get().ok())
                        .and_then(|info| info.Name().ok())
                        .map(|s| s.to_string().trim().to_string())
                        .unwrap_or_default();
                    if !resolved_name.is_empty() {
                        if let Ok(mut map) = entries_updated.lock() {
                            map.entry(key)
                                .and_modify(|e| {
                                    e.id = id.clone();
                                    e.is_aep = true;
                                    e.name = resolved_name.clone();
                                })
                                .or_insert(ScannedEntry {
                                    id,
                                    name: resolved_name,
                                    mac,
                                    is_aep: true,
                                });
                        }
                    }
                }
                Ok(())
            });

        let added_token = watcher
            .Added(&added_handler)
            .map_err(|e| format!("注册扫描回调失败: {e}"))?;
        let updated_token = watcher
            .Updated(&updated_handler)
            .map_err(|e| format!("注册设备更新回调失败: {e}"))?;

        watcher
            .Start()
            .map_err(|e| format!("开启蓝牙主动扫描失败: {e}"))?;

        // Run a parallel Win32 HCI Classic Bluetooth Inquiry (~5.12s) to ensure discoverable
        // headsets (like AirPods Pro in white-blinking pairing mode) are actively queried.
        let entries_win32 = entries.clone();
        let inquiry_thread = std::thread::spawn(move || {
            let search = BLUETOOTH_DEVICE_SEARCH_PARAMS {
                dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
                fReturnAuthenticated: false.into(),
                fReturnRemembered: false.into(),
                fReturnUnknown: true.into(),
                fReturnConnected: false.into(),
                fIssueInquiry: true.into(),
                cTimeoutMultiplier: 4, // 4 * 1.28s ~= 5.12s radio inquiry
                hRadio: HANDLE::default(),
            };

            unsafe {
                let mut info = BLUETOOTH_DEVICE_INFO {
                    dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
                    ..Default::default()
                };
                let Ok(find_handle) = BluetoothFindFirstDevice(&search, &mut info) else {
                    return;
                };

                loop {
                    if !info.fRemembered.as_bool() && !info.fAuthenticated.as_bool() {
                        let mac_hex = format_mac_hex(info.Address.Anonymous.ullLong);
                        let name_len = info
                            .szName
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(info.szName.len());
                        let name = String::from_utf16_lossy(&info.szName[..name_len])
                            .trim()
                            .to_string();

                        if let Ok(mut map) = entries_win32.lock() {
                            map.entry(mac_hex.clone())
                                .and_modify(|e| {
                                    if e.name.is_empty() && !name.is_empty() {
                                        e.name = name.clone();
                                    }
                                })
                                .or_insert(ScannedEntry {
                                    id: format!("mac:{mac_hex}"),
                                    name,
                                    mac: Some(mac_hex),
                                    is_aep: false,
                                });
                        }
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
        });

        let _ = inquiry_thread.join();
        // Give DeviceWatcher a brief moment after HCI inquiry finishes to deliver final AEP IDs & names.
        std::thread::sleep(Duration::from_millis(800));

        let _ = watcher.Stop();
        let _ = watcher.RemoveAdded(added_token);
        let _ = watcher.RemoveUpdated(updated_token);

        let collected: Vec<ScannedEntry> = entries
            .lock()
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default();

        let mut items: Vec<DiscoveredDevice> = collected
            .into_iter()
            .filter_map(|entry| {
                let display_name = if !entry.name.is_empty() {
                    entry.name
                } else {
                    // Skip unnamed anonymous beacons unless it's a real AEP entry with MAC.
                    return None;
                };
                // Skip raw MAC-only names when we also have no better identifier? Keep if user can recognize it.
                let is_apple_audio = is_apple_audio_name(&display_name);
                let _ = (entry.mac, entry.is_aep);
                Some(DiscoveredDevice {
                    id: entry.id,
                    name: display_name,
                    is_apple_audio,
                })
            })
            .collect();

        items.sort_by(|a, b| {
            b.is_apple_audio
                .cmp(&a.is_apple_audio)
                .then_with(|| a.name.cmp(&b.name))
        });
        Ok(items)
    }

    pub fn pair_device(device_id: &str) -> Result<String, String> {
        let (info, _bt_guard) = if let Some(mac_hex) = device_id.strip_prefix("mac:") {
            let mac = parse_mac_hex(mac_hex).ok_or_else(|| "无效的蓝牙设备地址".to_string())?;
            let bt_dev = BluetoothDevice::FromBluetoothAddressAsync(mac)
                .map_err(|e| format!("定位蓝牙设备失败: {e}"))?
                .get()
                .map_err(|e| format!("获取蓝牙设备失败，请确认设备仍在配对模式: {e}"))?;
            let dev_info = bt_dev
                .DeviceInformation()
                .map_err(|e| format!("读取蓝牙设备信息失败: {e}"))?;
            (dev_info, Some(bt_dev))
        } else {
            let h_id = HSTRING::from(device_id);
            let dev_info = DeviceInformation::CreateFromIdAsync(&h_id)
                .map_err(|e| format!("查询目标设备失败: {e}"))?
                .get()
                .map_err(|e| format!("未找到目标设备，请确认设备仍在配对模式: {e}"))?;
            (dev_info, None)
        };

        let name = info
            .Name()
            .map(|s| s.to_string())
            .unwrap_or_else(|_| "蓝牙设备".into());
        let pairing = info
            .Pairing()
            .map_err(|e| format!("获取配对接口失败: {e}"))?;

        if pairing.IsPaired().unwrap_or(false) {
            return Ok(name);
        }

        let custom = pairing
            .Custom()
            .map_err(|e| format!("获取自定义配对流程失败: {e}"))?;

        let handler = TypedEventHandler::<
            DeviceInformationCustomPairing,
            DevicePairingRequestedEventArgs,
        >::new(|_, args: Ref<'_, DevicePairingRequestedEventArgs>| {
            if let Some(args) = args.as_ref() {
                if matches!(args.PairingKind(), Ok(DevicePairingKinds::ProvidePin)) {
                    let _ = args.AcceptWithPin(&HSTRING::from("0000"));
                } else {
                    let _ = args.Accept();
                }
            }
            Ok(())
        });

        let token = custom
            .PairingRequested(&handler)
            .map_err(|e| format!("注册配对确认回调失败: {e}"))?;

        let kinds = DevicePairingKinds::ConfirmOnly
            | DevicePairingKinds::ConfirmPinMatch
            | DevicePairingKinds::ProvidePin;
        let result = custom
            .PairAsync(kinds)
            .map_err(|e| format!("发起配对失败: {e}"))?
            .get();

        let _ = custom.RemovePairingRequested(token);

        let pair_res = result.map_err(|e| format!("配对过程出错: {e}"))?;
        match pair_res.Status() {
            Ok(DevicePairingResultStatus::Paired)
            | Ok(DevicePairingResultStatus::AlreadyPaired) => Ok(name),
            Ok(status) => Err(format!("配对未完成 ({status:?})，请确保耳机白灯闪烁")),
            Err(e) => Err(format!("读取配对结果失败: {e}")),
        }
    }

    pub fn open_system_bluetooth_settings() -> Result<(), String> {
        Command::new("cmd")
            .args(["/C", "start", "", "ms-settings:bluetooth"])
            .spawn()
            .map_err(|e| format!("打开系统蓝牙设置失败: {e}"))?;
        Ok(())
    }
}

#[cfg(not(target_os = "windows"))]
mod platform {
    use super::*;

    pub fn connect_device(_mac_str: &str) -> Result<(), String> {
        Err("仅支持 Windows 平台".into())
    }

    pub fn disconnect_device(_mac_str: &str) -> Result<(), String> {
        Err("仅支持 Windows 平台".into())
    }

    pub fn unpair_device(_mac_str: &str) -> Result<(), String> {
        Err("仅支持 Windows 平台".into())
    }

    pub fn scan_pairable_devices() -> Result<Vec<DiscoveredDevice>, String> {
        Ok(Vec::new())
    }

    pub fn pair_device(_device_id: &str) -> Result<String, String> {
        Err("仅支持 Windows 平台".into())
    }

    pub fn open_system_bluetooth_settings() -> Result<(), String> {
        Err("仅支持 Windows 平台".into())
    }
}

pub use platform::{
    connect_device, disconnect_device, open_system_bluetooth_settings, pair_device,
    scan_pairable_devices, unpair_device,
};
