use prism_media::wic::ensure_com_init;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
    WAVEFORMATEX,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoTaskMemFree, CLSCTX_ALL, CLSCTX_INPROC_SERVER,
};

/// Captures 16-band audio spectrum levels via WASAPI loopback for the free taskbar & flyout visualizer.
pub struct AudioSpectrumSampler {
    bands: Arc<Mutex<[f32; 16]>>,
    stop: Arc<AtomicBool>,
    enabled: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl AudioSpectrumSampler {
    pub fn start(enabled: bool) -> Self {
        let bands = Arc::new(Mutex::new([0.0f32; 16]));
        let stop = Arc::new(AtomicBool::new(false));
        let en = Arc::new(AtomicBool::new(enabled));

        let b = bands.clone();
        let s = stop.clone();
        let e = en.clone();
        let thread = thread::spawn(move || loopback_loop(b, s, e));

        Self {
            bands,
            stop,
            enabled: en,
            thread: Some(thread),
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> [f32; 16] {
        self.bands.lock().map(|g| *g).unwrap_or([0.0; 16])
    }
}

impl Drop for AudioSpectrumSampler {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

/// Computes 16 logarithmically spaced Goertzel/energy bins from mono float samples.
pub fn compute_16_bands(samples: &[f32]) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    if samples.is_empty() {
        return out;
    }
    let n = samples.len().min(256);
    let slice = &samples[samples.len() - n..];
    // Logarithmically spaced frequencies across 60 Hz .. 8000 Hz assuming ~48 kHz sample rate.
    let freqs = [
        60.0f32, 95.0, 140.0, 210.0, 310.0, 450.0, 650.0, 920.0, 1300.0, 1800.0, 2400.0, 3200.0,
        4200.0, 5400.0, 6700.0, 8200.0,
    ];
    for (bi, &f) in freqs.iter().enumerate() {
        let omega = 2.0 * std::f32::consts::PI * f / 48_000.0;
        let coeff = 2.0 * omega.cos();
        let mut s_prev = 0.0f32;
        let mut s_prev2 = 0.0f32;
        for &x in slice {
            let s = x + coeff * s_prev - s_prev2;
            s_prev2 = s_prev;
            s_prev = s;
        }
        let power = (s_prev2 * s_prev2 + s_prev * s_prev - coeff * s_prev * s_prev2).max(0.0);
        let mag = (power.sqrt() / (n as f32 * 0.18)).clamp(0.0, 1.0);
        out[bi] = mag.powf(0.65);
    }
    out
}

fn loopback_loop(bands: Arc<Mutex<[f32; 16]>>, stop: Arc<AtomicBool>, enabled: Arc<AtomicBool>) {
    ensure_com_init();
    let mut client_opt: Option<(IAudioClient, IAudioCaptureClient, u32)> = None;

    while !stop.load(Ordering::Relaxed) {
        if !enabled.load(Ordering::Relaxed) {
            if let Ok(mut g) = bands.lock() {
                *g = [0.0; 16];
            }
            thread::sleep(std::time::Duration::from_millis(120));
            continue;
        }

        if client_opt.is_none() {
            client_opt = init_loopback().ok();
            if client_opt.is_none() {
                thread::sleep(std::time::Duration::from_millis(500));
                continue;
            }
        }

        let mut reset_client = false;
        let mut mono_buf: Vec<f32> = Vec::new();
        {
            let Some((_, ref capture, ch)) = client_opt else {
                continue;
            };

            let mut packet_len = match unsafe { capture.GetNextPacketSize() } {
                Ok(n) => n,
                Err(_) => {
                    reset_client = true;
                    0
                }
            };

            while packet_len > 0 {
                let mut ptr = std::ptr::null_mut();
                let mut frames = 0u32;
                let mut flags = 0u32;
                if unsafe { capture.GetBuffer(&mut ptr, &mut frames, &mut flags, None, None) }
                    .is_err()
                {
                    reset_client = true;
                    break;
                }
                if (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) == 0
                    && frames > 0
                    && !ptr.is_null()
                {
                    let total_floats = (frames * ch) as usize;
                    let floats =
                        unsafe { std::slice::from_raw_parts(ptr as *const f32, total_floats) };
                    for frame in floats.chunks_exact(ch.max(1) as usize) {
                        let sum: f32 = frame.iter().copied().sum();
                        mono_buf.push(sum / ch.max(1) as f32);
                    }
                }
                let _ = unsafe { capture.ReleaseBuffer(frames) };
                packet_len = unsafe { capture.GetNextPacketSize() }.unwrap_or(0);
            }
        }
        if reset_client {
            client_opt = None;
            thread::sleep(std::time::Duration::from_millis(100));
            continue;
        }

        if let Ok(mut g) = bands.lock() {
            if mono_buf.is_empty() {
                for v in g.iter_mut() {
                    *v *= 0.72;
                    if *v < 0.01 {
                        *v = 0.0;
                    }
                }
            } else {
                let measured = compute_16_bands(&mono_buf);
                for (cur, new_v) in g.iter_mut().zip(measured.iter()) {
                    *cur = if *new_v > *cur {
                        *cur * 0.35 + *new_v * 0.65
                    } else {
                        *cur * 0.78 + *new_v * 0.22
                    };
                }
            }
        }

        thread::sleep(std::time::Duration::from_millis(33));
    }
}

fn init_loopback() -> Result<(IAudioClient, IAudioCaptureClient, u32), ()> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER).map_err(|_| ())?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .map_err(|_| ())?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None).map_err(|_| ())?;
        let mix_ptr: *mut WAVEFORMATEX = client.GetMixFormat().map_err(|_| ())?;
        let ch = ((*mix_ptr).nChannels as u32).max(1);
        let res = client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            400_000,
            0,
            mix_ptr,
            None,
        );
        CoTaskMemFree(Some(mix_ptr as *const _));
        res.map_err(|_| ())?;
        let capture: IAudioCaptureClient = client.GetService().map_err(|_| ())?;
        client.Start().map_err(|_| ())?;
        Ok((client, capture, ch))
    }
}
