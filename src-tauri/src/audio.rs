use crate::models::AudioVolumeState;

pub fn scalar_to_percent(scalar: f32) -> u8 {
    if !scalar.is_finite() {
        return 0;
    }
    (scalar.clamp(0.0, 1.0) * 100.0).round() as u8
}

pub fn percent_to_scalar(level: u8) -> f32 {
    f32::from(level.min(100)) / 100.0
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use std::ptr;

    use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    fn with_default_endpoint_volume<T, F>(f: F) -> Result<T, String>
    where
        F: FnOnce(&IAudioEndpointVolume) -> Result<T, String>,
    {
        unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            let should_uninit = hr.is_ok();
            if hr.is_err() && hr != RPC_E_CHANGED_MODE {
                return Err(format!("初始化音频 COM 失败: {hr}"));
            }

            let outcome = (|| -> Result<T, String> {
                let enumerator: IMMDeviceEnumerator =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                        .map_err(|e| format!("初始化音频枚举器失败: {e}"))?;
                let device = enumerator
                    .GetDefaultAudioEndpoint(eRender, eMultimedia)
                    .map_err(|e| format!("未找到默认音频输出设备: {e}"))?;
                let endpoint_volume: IAudioEndpointVolume = device
                    .Activate(CLSCTX_ALL, None)
                    .map_err(|e| format!("激活音量控制接口失败: {e}"))?;
                f(&endpoint_volume)
            })();

            if should_uninit {
                CoUninitialize();
            }

            outcome
        }
    }

    fn read_endpoint_state(vol: &IAudioEndpointVolume) -> Result<AudioVolumeState, String> {
        unsafe {
            let scalar = vol
                .GetMasterVolumeLevelScalar()
                .map_err(|e| format!("读取系统音量失败: {e}"))?;
            let muted = vol
                .GetMute()
                .map_err(|e| format!("读取静音状态失败: {e}"))?
                .as_bool();
            Ok(AudioVolumeState {
                level: scalar_to_percent(scalar),
                muted,
                available: true,
            })
        }
    }

    pub fn get_system_volume() -> AudioVolumeState {
        with_default_endpoint_volume(read_endpoint_state).unwrap_or_default()
    }

    pub fn set_system_volume(level: u8) -> Result<AudioVolumeState, String> {
        let clamped = level.min(100);
        with_default_endpoint_volume(|vol| unsafe {
            vol.SetMasterVolumeLevelScalar(percent_to_scalar(clamped), ptr::null())
                .map_err(|e| format!("设置系统音量失败: {e}"))?;
            if clamped > 0 {
                let _ = vol.SetMute(false, ptr::null());
            }
            read_endpoint_state(vol)
        })
    }

    pub fn set_system_mute(muted: bool) -> Result<AudioVolumeState, String> {
        with_default_endpoint_volume(|vol| unsafe {
            vol.SetMute(muted, ptr::null())
                .map_err(|e| format!("切换静音状态失败: {e}"))?;
            read_endpoint_state(vol)
        })
    }
}

#[cfg(not(target_os = "windows"))]
mod platform {
    use super::*;

    pub fn get_system_volume() -> AudioVolumeState {
        AudioVolumeState::default()
    }

    pub fn set_system_volume(_level: u8) -> Result<AudioVolumeState, String> {
        Err("仅支持 Windows 平台".into())
    }

    pub fn set_system_mute(_muted: bool) -> Result<AudioVolumeState, String> {
        Err("仅支持 Windows 平台".into())
    }
}

pub use platform::{get_system_volume, set_system_mute, set_system_volume};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_scalar_to_clamped_percent() {
        assert_eq!(scalar_to_percent(0.0), 0);
        assert_eq!(scalar_to_percent(0.5), 50);
        assert_eq!(scalar_to_percent(0.654), 65);
        assert_eq!(scalar_to_percent(0.656), 66);
        assert_eq!(scalar_to_percent(1.0), 100);
        assert_eq!(scalar_to_percent(-0.2), 0);
        assert_eq!(scalar_to_percent(1.5), 100);
        assert_eq!(scalar_to_percent(f32::NAN), 0);
    }

    #[test]
    fn converts_percent_to_clamped_scalar() {
        assert!((percent_to_scalar(0) - 0.0).abs() < f32::EPSILON);
        assert!((percent_to_scalar(50) - 0.5).abs() < f32::EPSILON);
        assert!((percent_to_scalar(100) - 1.0).abs() < f32::EPSILON);
        assert!((percent_to_scalar(150) - 1.0).abs() < f32::EPSILON);
    }
}
