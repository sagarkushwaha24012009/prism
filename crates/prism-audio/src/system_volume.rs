use prism_core::media::{AppAudioVolume, VolumeState};
use prism_core::{PrismError, PrismResult};
use prism_media::wic::ensure_com_init;
use std::path::Path;
use windows::core::Interface;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioSessionControl2, IAudioSessionEnumerator, IAudioSessionManager2,
    IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};

fn default_render_device() -> PrismResult<windows::Win32::Media::Audio::IMMDevice> {
    ensure_com_init();
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| PrismError::Audio(format!("MMDeviceEnumerator failed: {e}")))?;
        enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .map_err(|e| PrismError::Audio(format!("GetDefaultAudioEndpoint failed: {e}")))
    }
}

fn default_endpoint_volume() -> PrismResult<(IAudioEndpointVolume, String)> {
    let device = default_render_device()?;
    unsafe {
        let ep: IAudioEndpointVolume = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| PrismError::Audio(format!("Activate IAudioEndpointVolume failed: {e}")))?;
        Ok((ep, "Default Audio Output".to_string()))
    }
}

fn process_friendly_name(pid: u32) -> String {
    if pid == 0 {
        return "System Sounds".to_string();
    }
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return format!("App ({pid})");
        };
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        if ok.is_err() || len == 0 {
            return format!("App ({pid})");
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        Path::new(&full)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("App")
            .to_string()
    }
}

/// Enumerates per-application audio sessions for the free Volume Mixer.
pub fn list_app_audio_sessions() -> Vec<AppAudioVolume> {
    let Ok(device) = default_render_device() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    unsafe {
        let Ok(mgr): Result<IAudioSessionManager2, _> = device.Activate(CLSCTX_ALL, None) else {
            return out;
        };
        let Ok(sessions): Result<IAudioSessionEnumerator, _> = mgr.GetSessionEnumerator() else {
            return out;
        };
        let count = sessions.GetCount().unwrap_or(0);
        for i in 0..count {
            let Ok(ctrl) = sessions.GetSession(i) else {
                continue;
            };
            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                continue;
            };
            if ctrl2.IsSystemSoundsSession() == windows::Win32::Foundation::S_OK {
                continue;
            }
            let pid = ctrl2.GetProcessId().unwrap_or(0);
            if pid == 0 || out.iter().any(|a: &AppAudioVolume| a.pid == pid) {
                continue;
            }
            let Ok(vol) = ctrl.cast::<ISimpleAudioVolume>() else {
                continue;
            };
            let level = vol.GetMasterVolume().unwrap_or(1.0);
            let muted = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            out.push(AppAudioVolume {
                pid,
                app_name: process_friendly_name(pid),
                volume_percent: (level * 100.0).round().clamp(0.0, 100.0) as u8,
                muted,
            });
        }
    }
    out.truncate(8);
    out
}

pub fn set_app_audio_volume(target_pid: u32, percent: u8) -> PrismResult<()> {
    let device = default_render_device()?;
    let scalar = (percent.min(100) as f32) / 100.0;
    unsafe {
        let mgr: IAudioSessionManager2 = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| PrismError::Audio(format!("IAudioSessionManager2: {e}")))?;
        let sessions: IAudioSessionEnumerator = mgr
            .GetSessionEnumerator()
            .map_err(|e| PrismError::Audio(format!("GetSessionEnumerator: {e}")))?;
        let count = sessions.GetCount().unwrap_or(0);
        for i in 0..count {
            if let Ok(ctrl) = sessions.GetSession(i) {
                if let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() {
                    if ctrl2.GetProcessId().unwrap_or(0) == target_pid {
                        if let Ok(vol) = ctrl.cast::<ISimpleAudioVolume>() {
                            let _ = vol.SetMasterVolume(scalar, std::ptr::null());
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

pub fn toggle_app_audio_mute(target_pid: u32) -> PrismResult<()> {
    let device = default_render_device()?;
    unsafe {
        let mgr: IAudioSessionManager2 = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| PrismError::Audio(format!("IAudioSessionManager2: {e}")))?;
        let sessions: IAudioSessionEnumerator = mgr
            .GetSessionEnumerator()
            .map_err(|e| PrismError::Audio(format!("GetSessionEnumerator: {e}")))?;
        let count = sessions.GetCount().unwrap_or(0);
        for i in 0..count {
            if let Ok(ctrl) = sessions.GetSession(i) {
                if let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() {
                    if ctrl2.GetProcessId().unwrap_or(0) == target_pid {
                        if let Ok(vol) = ctrl.cast::<ISimpleAudioVolume>() {
                            let cur = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                            let _ = vol.SetMute(!cur, std::ptr::null());
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

pub fn get_system_volume() -> PrismResult<VolumeState> {
    let (ep, name) = default_endpoint_volume()?;
    unsafe {
        let scalar = ep
            .GetMasterVolumeLevelScalar()
            .map_err(|e| PrismError::Audio(format!("GetMasterVolumeLevelScalar: {e}")))?;
        let muted = ep
            .GetMute()
            .map_err(|e| PrismError::Audio(format!("GetMute: {e}")))?
            .as_bool();
        Ok(VolumeState {
            level_percent: (scalar * 100.0).round().clamp(0.0, 100.0) as u8,
            muted,
            device_name: name,
            app_volumes: list_app_audio_sessions(),
        })
    }
}

pub fn set_system_volume(percent: u8) -> PrismResult<VolumeState> {
    let (ep, name) = default_endpoint_volume()?;
    let scalar = (percent.min(100) as f32) / 100.0;
    unsafe {
        ep.SetMasterVolumeLevelScalar(scalar, std::ptr::null())
            .map_err(|e| PrismError::Audio(format!("SetMasterVolumeLevelScalar: {e}")))?;
        let muted = ep.GetMute().map(|b| b.as_bool()).unwrap_or(false);
        Ok(VolumeState {
            level_percent: percent.min(100),
            muted,
            device_name: name,
            app_volumes: list_app_audio_sessions(),
        })
    }
}

pub fn toggle_system_mute() -> PrismResult<VolumeState> {
    let (ep, name) = default_endpoint_volume()?;
    unsafe {
        let cur = ep.GetMute().map(|b| b.as_bool()).unwrap_or(false);
        ep.SetMute(!cur, std::ptr::null())
            .map_err(|e| PrismError::Audio(format!("SetMute: {e}")))?;
        let scalar = ep.GetMasterVolumeLevelScalar().unwrap_or(0.5);
        Ok(VolumeState {
            level_percent: (scalar * 100.0).round().clamp(0.0, 100.0) as u8,
            muted: !cur,
            device_name: name,
            app_volumes: list_app_audio_sessions(),
        })
    }
}
