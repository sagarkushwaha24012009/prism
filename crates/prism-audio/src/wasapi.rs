use prism_core::{log_info, log_warn, PrismError, PrismResult};
use prism_media::mf_video::ensure_mf_started;
use prism_media::wic::ensure_com_init;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use windows::core::{Interface, PCWSTR};
use windows::Win32::Media::Audio::{
    eConsole, eRender, AudioSessionStateActive, IAudioClient, IAudioRenderClient,
    IAudioSessionControl2, IAudioSessionEnumerator, IAudioSessionManager2, IMMDeviceEnumerator,
    ISimpleAudioVolume, MMDeviceEnumerator, AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, WAVEFORMATEX,
};
use windows::Win32::Media::MediaFoundation::{
    IMFMediaType, IMFSample, IMFSourceReader, MFAudioFormat_Float, MFCreateMediaType,
    MFCreateSourceReaderFromURL, MFMediaType_Audio, MF_MT_AUDIO_BITS_PER_SAMPLE,
    MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
    MF_SOURCE_READER_FIRST_AUDIO_STREAM,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoTaskMemFree, CLSCTX_ALL, CLSCTX_INPROC_SERVER,
};

fn to_wide(s: &Path) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

/// Checks if any non-PRISM, non-system-sounds audio session is currently active.
pub fn has_other_active_audio_session() -> bool {
    ensure_com_init();
    unsafe {
        let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)
        else {
            return false;
        };
        let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) else {
            return false;
        };
        let Ok(mgr): Result<IAudioSessionManager2, _> = device.Activate(CLSCTX_ALL, None) else {
            return false;
        };
        let Ok(sessions): Result<IAudioSessionEnumerator, _> = mgr.GetSessionEnumerator() else {
            return false;
        };
        let count = sessions.GetCount().unwrap_or(0);
        let my_pid = std::process::id();

        for i in 0..count {
            let Ok(ctrl) = sessions.GetSession(i) else {
                continue;
            };
            let Ok(state) = ctrl.GetState() else {
                continue;
            };
            if state != AudioSessionStateActive {
                continue;
            }
            if let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() {
                if ctrl2.IsSystemSoundsSession() == windows::Win32::Foundation::S_OK {
                    continue;
                }
                let pid = ctrl2.GetProcessId().unwrap_or(0);
                if pid != 0 && pid != my_pid {
                    return true;
                }
            }
        }
    }
    false
}

/// Background WASAPI audio playback thread for video wallpapers with device hot-switch recovery.
pub struct WallpaperAudioPlayer {
    stop_flag: Arc<AtomicBool>,
    paused_flag: Arc<AtomicBool>,
    muted_flag: Arc<AtomicBool>,
    volume_bits: Arc<AtomicU32>,
    thread: Option<JoinHandle<()>>,
}

impl WallpaperAudioPlayer {
    pub fn start(path: PathBuf, volume: f32, muted: bool) -> Self {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let paused_flag = Arc::new(AtomicBool::new(false));
        let muted_flag = Arc::new(AtomicBool::new(muted));
        let volume_bits = Arc::new(AtomicU32::new(volume.clamp(0.0, 1.0).to_bits()));

        let s = stop_flag.clone();
        let p = paused_flag.clone();
        let m = muted_flag.clone();
        let v = volume_bits.clone();

        let thread = thread::spawn(move || {
            if let Err(e) = audio_worker_loop(&path, s, p, m, v) {
                log_info!("Wallpaper audio stream stopped/absent: {e}");
            }
        });

        Self {
            stop_flag,
            paused_flag,
            muted_flag,
            volume_bits,
            thread: Some(thread),
        }
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused_flag.store(paused, Ordering::Relaxed);
    }

    pub fn set_muted(&self, muted: bool) {
        self.muted_flag.store(muted, Ordering::Relaxed);
    }

    pub fn set_volume(&self, volume: f32) {
        self.volume_bits
            .store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

impl Drop for WallpaperAudioPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn open_mf_audio_reader(
    path: &Path,
    sample_rate: u32,
    channels: u32,
) -> PrismResult<IMFSourceReader> {
    ensure_mf_started()?;
    let wpath = to_wide(path);
    unsafe {
        let reader = MFCreateSourceReaderFromURL(PCWSTR(wpath.as_ptr()), None)
            .map_err(|e| PrismError::Audio(format!("No audio reader: {e}")))?;

        let mt: IMFMediaType = MFCreateMediaType()
            .map_err(|e| PrismError::Audio(format!("MFCreateMediaType: {e}")))?;
        mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
            .map_err(|e| PrismError::Audio(format!("MajorType: {e}")))?;
        mt.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float)
            .map_err(|e| PrismError::Audio(format!("Subtype: {e}")))?;
        let _ = mt.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, channels.min(2));
        let _ = mt.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, sample_rate);
        let _ = mt.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 32);

        reader
            .SetCurrentMediaType(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32, None, &mt)
            .map_err(|e| PrismError::Audio(format!("No compatible audio stream: {e}")))?;
        Ok(reader)
    }
}

fn init_wasapi_client() -> PrismResult<(
    IAudioClient,
    IAudioRenderClient,
    ISimpleAudioVolume,
    u32,
    u32,
    u32,
)> {
    ensure_com_init();
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| PrismError::Audio(format!("MMDeviceEnumerator: {e}")))?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .map_err(|e| PrismError::Audio(format!("GetDefaultAudioEndpoint: {e}")))?;
        let client: IAudioClient = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| PrismError::Audio(format!("Activate IAudioClient: {e}")))?;

        let mix_ptr: *mut WAVEFORMATEX = client
            .GetMixFormat()
            .map_err(|e| PrismError::Audio(format!("GetMixFormat: {e}")))?;
        let sample_rate = (*mix_ptr).nSamplesPerSec;
        let channels = ((*mix_ptr).nChannels as u32).min(2).max(1);

        let mut req_fmt = WAVEFORMATEX {
            wFormatTag: 3, // WAVE_FORMAT_IEEE_FLOAT
            nChannels: channels as u16,
            nSamplesPerSec: sample_rate,
            wBitsPerSample: 32,
            nBlockAlign: (channels * 4) as u16,
            nAvgBytesPerSec: sample_rate * channels * 4,
            cbSize: 0,
        };
        CoTaskMemFree(Some(mix_ptr as *const _));

        // 100ms buffer = 1_000_000 in 100ns units; AUTOCONVERTPCM handles resampling/surround smoothly.
        let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                flags,
                1_000_000,
                0,
                &mut req_fmt as *mut _ as *const _,
                None,
            )
            .map_err(|e| PrismError::Audio(format!("IAudioClient::Initialize: {e}")))?;

        let buf_frames = client
            .GetBufferSize()
            .map_err(|e| PrismError::Audio(format!("GetBufferSize: {e}")))?;
        let render: IAudioRenderClient = client
            .GetService()
            .map_err(|e| PrismError::Audio(format!("GetService(IAudioRenderClient): {e}")))?;
        let vol: ISimpleAudioVolume = client
            .GetService()
            .map_err(|e| PrismError::Audio(format!("GetService(ISimpleAudioVolume): {e}")))?;

        client
            .Start()
            .map_err(|e| PrismError::Audio(format!("IAudioClient::Start: {e}")))?;

        Ok((client, render, vol, sample_rate, channels, buf_frames))
    }
}

fn audio_worker_loop(
    path: &Path,
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    muted: Arc<AtomicBool>,
    volume_bits: Arc<AtomicU32>,
) -> PrismResult<()> {
    let (mut client, mut render, mut vol, mut sr, mut ch, mut buf_frames) = init_wasapi_client()?;
    let mut reader = open_mf_audio_reader(path, sr, ch)?;
    let mut pending: Vec<u8> = Vec::new();
    let mut pending_offset = 0usize;

    while !stop.load(Ordering::Relaxed) {
        let is_paused = paused.load(Ordering::Relaxed);
        let is_muted = muted.load(Ordering::Relaxed);
        let vol_val = f32::from_bits(volume_bits.load(Ordering::Relaxed));

        unsafe {
            let _ = vol.SetMute(is_muted, std::ptr::null());
            let _ = vol.SetMasterVolume(vol_val, std::ptr::null());
        }

        if is_paused {
            thread::sleep(std::time::Duration::from_millis(50));
            continue;
        }

        let frame_bytes = (ch * 4) as usize;
        while pending_offset >= pending.len() && !stop.load(Ordering::Relaxed) {
            pending.clear();
            pending_offset = 0;
            let mut flags = 0u32;
            let mut sample: Option<IMFSample> = None;
            let read_res = unsafe {
                reader.ReadSample(
                    MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32,
                    0,
                    None,
                    Some(&mut flags),
                    None,
                    Some(&mut sample),
                )
            };
            if read_res.is_err() || (flags & 2) != 0 || sample.is_none() {
                // Loop audio back to start
                reader = open_mf_audio_reader(path, sr, ch)?;
                break;
            }
            if let Some(s) = sample {
                if let Ok(buf) = unsafe { s.ConvertToContiguousBuffer() } {
                    let mut ptr = std::ptr::null_mut();
                    let mut len = 0u32;
                    if unsafe { buf.Lock(&mut ptr, None, Some(&mut len)) }.is_ok() {
                        let slice = unsafe { std::slice::from_raw_parts(ptr, len as usize) };
                        pending.extend_from_slice(slice);
                        unsafe {
                            let _ = buf.Unlock();
                        }
                    }
                }
            }
        }

        if pending_offset < pending.len() {
            let pad = match unsafe { client.GetCurrentPadding() } {
                Ok(p) => p,
                Err(e) if e.code() == AUDCLNT_E_DEVICE_INVALIDATED => {
                    log_warn!("Audio device invalidated; reinitializing WASAPI endpoint");
                    if let Ok((c, r, v, new_sr, new_ch, bf)) = init_wasapi_client() {
                        client = c;
                        render = r;
                        vol = v;
                        sr = new_sr;
                        ch = new_ch;
                        buf_frames = bf;
                        if let Ok(nr) = open_mf_audio_reader(path, sr, ch) {
                            reader = nr;
                        }
                        pending.clear();
                        pending_offset = 0;
                    }
                    thread::sleep(std::time::Duration::from_millis(40));
                    continue;
                }
                Err(_) => {
                    thread::sleep(std::time::Duration::from_millis(20));
                    continue;
                }
            };

            let avail = buf_frames.saturating_sub(pad) as usize;
            let remaining_frames = (pending.len() - pending_offset) / frame_bytes;
            let write_frames = avail.min(remaining_frames);
            if write_frames > 0 {
                if let Ok(dst) = unsafe { render.GetBuffer(write_frames as u32) } {
                    let bytes_to_copy = write_frames * frame_bytes;
                    unsafe {
                        std::ptr::copy_nonoverlapping(
                            pending[pending_offset..].as_ptr(),
                            dst,
                            bytes_to_copy,
                        );
                        let _ = render.ReleaseBuffer(write_frames as u32, 0);
                    }
                    pending_offset += bytes_to_copy;
                }
            } else {
                thread::sleep(std::time::Duration::from_millis(12));
            }
        } else {
            thread::sleep(std::time::Duration::from_millis(15));
        }
    }

    unsafe {
        let _ = client.Stop();
    }
    Ok(())
}
