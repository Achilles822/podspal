use crate::ble::paired::{format_mac_hex, parse_mac_hex, DiscoveredDevice};

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::process::Command;
    use std::ptr;

    use windows::core::{GUID, HSTRING, Interface, Ref};
    use windows::Devices::Bluetooth::BluetoothDevice;
    use windows::Devices::Enumeration::{
        DeviceInformation, DeviceInformationCustomPairing, DevicePairingKinds,
        DevicePairingRequestedEventArgs, DevicePairingResultStatus, DeviceUnpairingResultStatus,
    };
    use windows::Foundation::TypedEventHandler;
    use windows::Win32::Devices::Bluetooth::{
        BluetoothFindFirstRadio, BluetoothFindRadioClose, BLUETOOTH_FIND_RADIO_PARAMS,
    };
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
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

    pub fn unpair_device(mac_str: &str) -> Result<(), String> {
        let mac = parse_mac_hex(mac_str).ok_or_else(|| "无效的蓝牙 MAC 地址".to_string())?;
        let device = BluetoothDevice::FromBluetoothAddressAsync(mac)
            .map_err(|e| format!("定位蓝牙设备失败: {e}"))?
            .get()
            .map_err(|e| format!("获取蓝牙设备句柄失败: {e}"))?;

        let info = device
            .DeviceInformation()
            .map_err(|e| format!("读取设备信息失败: {e}"))?;
        let pairing = info
            .Pairing()
            .map_err(|e| format!("读取配对状态失败: {e}"))?;

        if !pairing.IsPaired().unwrap_or(false) {
            let _ = device.Close();
            return Ok(());
        }

        let res = pairing
            .UnpairAsync()
            .map_err(|e| format!("发起取消配对失败: {e}"))?
            .get()
            .map_err(|e| format!("取消配对异常: {e}"))?;
        let _ = device.Close();

        match res.Status() {
            Ok(DeviceUnpairingResultStatus::Unpaired)
            | Ok(DeviceUnpairingResultStatus::AlreadyUnpaired) => Ok(()),
            Ok(status) => Err(format!("取消配对失败 ({status:?})")),
            Err(e) => Err(format!("读取取消配对结果失败: {e}")),
        }
    }

    pub fn scan_pairable_devices() -> Result<Vec<DiscoveredDevice>, String> {
        let selector = BluetoothDevice::GetDeviceSelectorFromPairingState(false)
            .map_err(|e| format!("构建蓝牙扫描过滤器失败: {e}"))?;
        let collection = DeviceInformation::FindAllAsyncAqsFilter(&selector)
            .map_err(|e| format!("启动蓝牙扫描失败: {e}"))?
            .get()
            .map_err(|e| format!("扫描蓝牙设备超时或失败: {e}"))?;

        let count = collection.Size().unwrap_or(0);
        let mut items = Vec::new();
        for idx in 0..count {
            let Ok(info) = collection.GetAt(idx) else {
                continue;
            };
            let name = info.Name().map(|s| s.to_string()).unwrap_or_default();
            let trimmed = name.trim();
            if trimmed.is_empty() {
                continue;
            }
            let can_pair = info
                .Pairing()
                .ok()
                .and_then(|p| p.CanPair().ok())
                .unwrap_or(false);
            if !can_pair {
                continue;
            }
            let Ok(id) = info.Id().map(|s| s.to_string()) else {
                continue;
            };
            let lower = trimmed.to_ascii_lowercase();
            let is_apple_audio = lower.contains("airpods")
                || lower.contains("beats")
                || lower.contains("powerbeats");

            items.push(DiscoveredDevice {
                id,
                name: trimmed.to_string(),
                is_apple_audio,
            });
        }

        items.sort_by(|a, b| {
            b.is_apple_audio
                .cmp(&a.is_apple_audio)
                .then_with(|| a.name.cmp(&b.name))
        });
        Ok(items)
    }

    pub fn pair_device(device_id: &str) -> Result<String, String> {
        let h_id = HSTRING::from(device_id);
        let info = DeviceInformation::CreateFromIdAsync(&h_id)
            .map_err(|e| format!("查询目标设备失败: {e}"))?
            .get()
            .map_err(|e| format!("未找到目标设备，请确认设备仍在配对模式: {e}"))?;

        let name = info.Name().map(|s| s.to_string()).unwrap_or_else(|_| "蓝牙设备".into());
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
                let _ = args.Accept();
            }
            Ok(())
        });

        let token = custom
            .PairingRequested(&handler)
            .map_err(|e| format!("注册配对确认回调失败: {e}"))?;

        let kinds = DevicePairingKinds::ConfirmOnly | DevicePairingKinds::ConfirmPinMatch;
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
