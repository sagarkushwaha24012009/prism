use prism_core::{log_info, log_warn, PrismError, PrismResult};
use prism_renderer::d3d11::D3d11Engine;
use std::collections::VecDeque;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::core::{Interface, PCWSTR, PROPVARIANT};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Media::MediaFoundation::{
    IMF2DBuffer, IMFAttributes, IMFDXGIBuffer, IMFDXGIDeviceManager, IMFMediaBuffer, IMFMediaType,
    IMFSample, IMFSinkWriter, IMFSourceReader, MFCreateAttributes, MFCreateDXGIDeviceManager,
    MFCreateMediaType, MFCreateSinkWriterFromURL, MFCreateSourceReaderFromURL, MFMediaType_Video,
    MFStartup, MFVideoFormat_H264, MFVideoFormat_NV12, MFVideoFormat_RGB32, MFSTARTUP_NOSOCKET,
    MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE,
    MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE, MF_MT_VIDEO_ROTATION, MF_PD_DURATION,
    MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, MF_SOURCE_READER_D3D_MANAGER,
    MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
    MF_SOURCE_READER_MEDIASOURCE, MF_VERSION,
};

const MAX_RETAINED_FRAMES: usize = 3;

fn to_wide(s: &Path) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

pub fn ensure_mf_started() -> PrismResult<()> {
    crate::wic::ensure_com_init();
    unsafe { MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) }
        .map_err(|e| PrismError::Media(format!("MFStartup failed: {e}")))
}

#[derive(Debug, Clone)]
pub struct VideoMetadata {
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub duration_ms: u64,
    pub rotation_deg: u16,
    pub hardware_dxva: bool,
}

#[derive(Clone)]
pub struct DecodedVideoFrame {
    pub texture: ID3D11Texture2D,
    pub subresource: u32,
    pub pts_100ns: i64,
}

pub struct MfVideoDecoder {
    reader: IMFSourceReader,
    _dxgi_mgr: Option<IMFDXGIDeviceManager>,
    pub metadata: VideoMetadata,
    is_nv12: bool,
    retained: VecDeque<DecodedVideoFrame>,
    eos_reached: bool,
}

impl MfVideoDecoder {
    pub fn open(path: &Path, d3d: &D3d11Engine) -> PrismResult<Self> {
        ensure_mf_started()?;
        let wpath = to_wide(path);

        // Try hardware DXVA NV12 path first.
        if let Ok(dec) = Self::open_internal(&wpath, Some(d3d), true) {
            return Ok(dec);
        }
        log_warn!(
            "Hardware DXVA NV12 unavailable for {}; falling back to software RGB32",
            path.display()
        );
        Self::open_internal(&wpath, None, false)
    }

    fn open_internal(
        wpath: &[u16],
        d3d: Option<&D3d11Engine>,
        use_nv12: bool,
    ) -> PrismResult<Self> {
        unsafe {
            let mut attrs: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut attrs, 4)
                .map_err(|e| PrismError::Media(format!("MFCreateAttributes failed: {e}")))?;
            let attrs = attrs.ok_or_else(|| PrismError::Media("Missing MF attributes".into()))?;

            let mut dxgi_mgr_opt = None;
            if let Some(engine) = d3d {
                let mut token = 0u32;
                let mut mgr: Option<IMFDXGIDeviceManager> = None;
                MFCreateDXGIDeviceManager(&mut token, &mut mgr).map_err(|e| {
                    PrismError::Media(format!("MFCreateDXGIDeviceManager failed: {e}"))
                })?;
                if let Some(mgr) = mgr {
                    mgr.ResetDevice(&engine.device, token)
                        .map_err(|e| PrismError::Media(format!("DXGI ResetDevice failed: {e}")))?;
                    let unk: windows::core::IUnknown = mgr.cast().unwrap();
                    let _ = attrs.SetUnknown(&MF_SOURCE_READER_D3D_MANAGER, &unk);
                    let _ = attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1);
                    dxgi_mgr_opt = Some(mgr);
                }
            }
            if !use_nv12 {
                let _ = attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1);
            }

            let reader =
                MFCreateSourceReaderFromURL(PCWSTR(wpath.as_ptr()), &attrs).map_err(|e| {
                    PrismError::Media(format!("MFCreateSourceReaderFromURL failed: {e}"))
                })?;

            let out_type: IMFMediaType = MFCreateMediaType()
                .map_err(|e| PrismError::Media(format!("MFCreateMediaType failed: {e}")))?;
            out_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(|e| PrismError::Media(format!("SetGUID MajorType failed: {e}")))?;
            let sub = if use_nv12 {
                MFVideoFormat_NV12
            } else {
                MFVideoFormat_RGB32
            };
            out_type
                .SetGUID(&MF_MT_SUBTYPE, &sub)
                .map_err(|e| PrismError::Media(format!("SetGUID Subtype failed: {e}")))?;

            reader
                .SetCurrentMediaType(
                    MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                    None,
                    &out_type,
                )
                .map_err(|e| PrismError::Media(format!("SetCurrentMediaType failed: {e}")))?;

            let actual = reader
                .GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32)
                .map_err(|e| PrismError::Media(format!("GetCurrentMediaType failed: {e}")))?;

            let size_packed = actual
                .GetUINT64(&MF_MT_FRAME_SIZE)
                .unwrap_or((1920 << 32) | 1080);
            let width = (size_packed >> 32) as u32;
            let height = (size_packed & 0xFFFF_FFFF) as u32;

            let fps_packed = actual
                .GetUINT64(&MF_MT_FRAME_RATE)
                .unwrap_or((30 << 32) | 1);
            let num = (fps_packed >> 32) as u32;
            let den = ((fps_packed & 0xFFFF_FFFF) as u32).max(1);
            let fps = (num as f32 / den as f32).clamp(1.0, 240.0);

            let rot = actual.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0) as u16;
            let duration_ms = read_duration_ms(&reader).unwrap_or(0);

            log_info!(
                "Opened MF video {}x{} @ {:.2}fps (rot={}, dxva={})",
                width,
                height,
                fps,
                rot,
                use_nv12
            );

            Ok(Self {
                reader,
                _dxgi_mgr: dxgi_mgr_opt,
                metadata: VideoMetadata {
                    width: width.max(1),
                    height: height.max(1),
                    fps,
                    duration_ms,
                    rotation_deg: rot,
                    hardware_dxva: use_nv12,
                },
                is_nv12: use_nv12,
                retained: VecDeque::with_capacity(MAX_RETAINED_FRAMES),
                eos_reached: false,
            })
        }
    }

    pub fn seek_to_start(&mut self) -> PrismResult<()> {
        unsafe {
            let pv = PROPVARIANT::from(0i64);
            let res = self
                .reader
                .SetCurrentPosition(&windows::core::GUID::zeroed(), &pv);
            res.map_err(|e| PrismError::Media(format!("Seek to start failed: {e}")))?;
        }
        self.eos_reached = false;
        self.retained.clear();
        Ok(())
    }

    /// Reads the next GPU-resident frame (looping cleanly at end-of-stream).
    pub fn next_frame(&mut self, d3d: &D3d11Engine) -> PrismResult<Option<DecodedVideoFrame>> {
        if self.eos_reached {
            self.seek_to_start()?;
        }

        unsafe {
            let mut stream_idx = 0u32;
            let mut flags = 0u32;
            let mut pts = 0i64;
            let mut sample: Option<IMFSample> = None;

            self.reader
                .ReadSample(
                    MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                    0,
                    Some(&mut stream_idx),
                    Some(&mut flags),
                    Some(&mut pts),
                    Some(&mut sample),
                )
                .map_err(|e| PrismError::Media(format!("ReadSample failed: {e}")))?;

            // MF_SOURCE_READERF_ENDOFSTREAM = 2
            if (flags & 2) != 0 || sample.is_none() {
                self.eos_reached = true;
                return Ok(self.retained.back().cloned());
            }

            let sample = sample.unwrap();
            let buffer: IMFMediaBuffer = sample
                .ConvertToContiguousBuffer()
                .map_err(|e| PrismError::Media(format!("ConvertToContiguousBuffer failed: {e}")))?;

            let frame = if self.is_nv12 {
                if let Ok(dxgi_buf) = buffer.cast::<IMFDXGIBuffer>() {
                    let mut tex: Option<ID3D11Texture2D> = None;
                    dxgi_buf
                        .GetResource(&ID3D11Texture2D::IID, &mut tex as *mut _ as *mut _)
                        .map_err(|e| {
                            PrismError::Media(format!("IMFDXGIBuffer GetResource failed: {e}"))
                        })?;
                    let sub = dxgi_buf.GetSubresourceIndex().unwrap_or(0);
                    DecodedVideoFrame {
                        texture: tex
                            .ok_or_else(|| PrismError::Media("Missing DXGI texture".into()))?,
                        subresource: sub,
                        pts_100ns: pts,
                    }
                } else {
                    upload_rgb32_buffer(
                        &buffer,
                        self.metadata.width,
                        self.metadata.height,
                        pts,
                        d3d,
                    )?
                }
            } else {
                upload_rgb32_buffer(&buffer, self.metadata.width, self.metadata.height, pts, d3d)?
            };

            if self.retained.len() >= MAX_RETAINED_FRAMES {
                self.retained.pop_front();
            }
            self.retained.push_back(frame.clone());
            Ok(Some(frame))
        }
    }
}

unsafe fn upload_rgb32_buffer(
    buffer: &IMFMediaBuffer,
    width: u32,
    height: u32,
    pts: i64,
    d3d: &D3d11Engine,
) -> PrismResult<DecodedVideoFrame> {
    if let Ok(buf2d) = buffer.cast::<IMF2DBuffer>() {
        let mut ptr = std::ptr::null_mut();
        let mut pitch = 0i32;
        buf2d
            .Lock2D(&mut ptr, &mut pitch)
            .map_err(|e| PrismError::Media(format!("Lock2D failed: {e}")))?;
        let stride = pitch.unsigned_abs();
        let row_bytes = (width * 4) as usize;
        let mut tight = vec![0u8; row_bytes * height as usize];
        for r in 0..height as usize {
            let src_row = std::slice::from_raw_parts(ptr.add(r * stride as usize), row_bytes);
            tight[r * row_bytes..(r + 1) * row_bytes].copy_from_slice(src_row);
        }
        let _ = buf2d.Unlock2D();
        let tex = d3d.upload_bgra_texture(width, height, &tight)?;
        return Ok(DecodedVideoFrame {
            texture: tex,
            subresource: 0,
            pts_100ns: pts,
        });
    }

    let mut ptr = std::ptr::null_mut();
    let mut cur_len = 0u32;
    buffer
        .Lock(&mut ptr, None, Some(&mut cur_len))
        .map_err(|e| PrismError::Media(format!("Buffer Lock failed: {e}")))?;
    let expected = (width * height * 4) as usize;
    let slice = std::slice::from_raw_parts(ptr, (cur_len as usize).min(expected));
    let mut padded = vec![0u8; expected];
    padded[..slice.len()].copy_from_slice(slice);
    let _ = buffer.Unlock();
    let tex = d3d.upload_bgra_texture(width, height, &padded)?;
    Ok(DecodedVideoFrame {
        texture: tex,
        subresource: 0,
        pts_100ns: pts,
    })
}

unsafe fn read_duration_ms(reader: &IMFSourceReader) -> Option<u64> {
    if let Ok(pv) =
        reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
    {
        u64::try_from(&pv).ok().map(|hns| hns / 10_000)
    } else {
        None
    }
}

/// Probes video metadata and optionally extracts frame-0 RGB32 pixels for thumbnail creation.
pub fn probe_video_and_thumbnail(
    path: &Path,
    extract_frame: bool,
) -> PrismResult<(VideoMetadata, Option<Vec<u8>>)> {
    ensure_mf_started()?;
    let wpath = to_wide(path);
    unsafe {
        let mut attrs: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut attrs, 2)
            .map_err(|e| PrismError::Media(format!("MFCreateAttributes failed: {e}")))?;
        let attrs = attrs.unwrap();
        let _ = attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1);

        let reader = MFCreateSourceReaderFromURL(PCWSTR(wpath.as_ptr()), &attrs)
            .map_err(|e| PrismError::Media(format!("MF open failed: {e}")))?;

        let out_type = MFCreateMediaType()
            .map_err(|e| PrismError::Media(format!("MFCreateMediaType failed: {e}")))?;
        let _ = out_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video);
        let _ = out_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32);
        reader
            .SetCurrentMediaType(
                MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                None,
                &out_type,
            )
            .map_err(|e| PrismError::Media(format!("SetCurrentMediaType failed: {e}")))?;

        let actual = reader
            .GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32)
            .map_err(|e| PrismError::Media(format!("GetCurrentMediaType failed: {e}")))?;
        let size_packed = actual
            .GetUINT64(&MF_MT_FRAME_SIZE)
            .unwrap_or((1920 << 32) | 1080);
        let width = ((size_packed >> 32) as u32).max(1);
        let height = ((size_packed & 0xFFFF_FFFF) as u32).max(1);
        let fps_packed = actual
            .GetUINT64(&MF_MT_FRAME_RATE)
            .unwrap_or((30 << 32) | 1);
        let num = (fps_packed >> 32) as u32;
        let den = ((fps_packed & 0xFFFF_FFFF) as u32).max(1);
        let fps = (num as f32 / den as f32).clamp(1.0, 240.0);
        let rot = actual.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0) as u16;
        let duration_ms = read_duration_ms(&reader).unwrap_or(0);

        let meta = VideoMetadata {
            width,
            height,
            fps,
            duration_ms,
            rotation_deg: rot,
            hardware_dxva: false,
        };

        if !extract_frame {
            return Ok((meta, None));
        }

        let mut flags = 0u32;
        let mut sample: Option<IMFSample> = None;
        let _ = reader.ReadSample(
            MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
            0,
            None,
            Some(&mut flags),
            None,
            Some(&mut sample),
        );
        let pixels = if let Some(s) = sample {
            if let Ok(buf) = s.ConvertToContiguousBuffer() {
                let mut ptr = std::ptr::null_mut();
                let mut len = 0u32;
                if buf.Lock(&mut ptr, None, Some(&mut len)).is_ok() {
                    let expected = (width * height * 4) as usize;
                    let slice = std::slice::from_raw_parts(ptr, (len as usize).min(expected));
                    let mut out = vec![255u8; expected];
                    out[..slice.len()].copy_from_slice(slice);
                    // Ensure alpha channel is opaque for thumbnail rendering.
                    for px in out.chunks_exact_mut(4) {
                        px[3] = 255;
                    }
                    let _ = buf.Unlock();
                    Some(out)
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        Ok((meta, pixels))
    }
}

/// Non-destructive offline H.264 optimizer: transcodes source video to H.264 capped to target dimensions/FPS.
pub fn optimize_video_h264(
    src_path: &Path,
    dst_path: &Path,
    target_w: u32,
    target_h: u32,
    target_fps: u32,
) -> PrismResult<()> {
    ensure_mf_started()?;
    if src_path == dst_path {
        return Err(PrismError::InvalidArgument(
            "Destination must preserve original file".into(),
        ));
    }
    if let Some(parent) = dst_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let wsrc = to_wide(src_path);
    let wdst = to_wide(dst_path);

    unsafe {
        let mut attrs: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut attrs, 2)
            .map_err(|e| PrismError::Media(format!("MFCreateAttributes failed: {e}")))?;
        let attrs = attrs.unwrap();
        let _ = attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1);

        let reader = MFCreateSourceReaderFromURL(PCWSTR(wsrc.as_ptr()), &attrs)
            .map_err(|e| PrismError::Media(format!("Source open failed: {e}")))?;
        let dec_type = MFCreateMediaType().unwrap();
        let _ = dec_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video);
        let _ = dec_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12);
        reader
            .SetCurrentMediaType(
                MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                None,
                &dec_type,
            )
            .map_err(|e| PrismError::Media(format!("Set NV12 failed: {e}")))?;

        let actual = reader
            .GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32)
            .map_err(|e| PrismError::Media(format!("GetCurrentMediaType failed: {e}")))?;
        let packed = actual
            .GetUINT64(&MF_MT_FRAME_SIZE)
            .unwrap_or((1920 << 32) | 1080);
        let src_w = ((packed >> 32) as u32).max(2);
        let src_h = ((packed & 0xFFFF_FFFF) as u32).max(2);

        // Never upscale; keep even dimensions for H.264.
        let out_w = (src_w.min(target_w.max(2)) & !1).max(2);
        let out_h = (src_h.min(target_h.max(2)) & !1).max(2);
        let fps = target_fps.clamp(24, 60);

        let writer: IMFSinkWriter = MFCreateSinkWriterFromURL(PCWSTR(wdst.as_ptr()), None, None)
            .map_err(|e| PrismError::Media(format!("MFCreateSinkWriterFromURL failed: {e}")))?;

        let enc_type = MFCreateMediaType().unwrap();
        let _ = enc_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video);
        let _ = enc_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264);
        let _ = enc_type.SetUINT32(&MF_MT_AVG_BITRATE, 6_000_000);
        let _ = enc_type.SetUINT32(&MF_MT_INTERLACE_MODE, 2); // Progressive
        let _ = enc_type.SetUINT64(&MF_MT_FRAME_SIZE, ((out_w as u64) << 32) | out_h as u64);
        let _ = enc_type.SetUINT64(&MF_MT_FRAME_RATE, ((fps as u64) << 32) | 1);
        let _ = enc_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1u64 << 32) | 1);

        let stream_idx = writer
            .AddStream(&enc_type)
            .map_err(|e| PrismError::Media(format!("SinkWriter AddStream failed: {e}")))?;

        let in_type = MFCreateMediaType().unwrap();
        let _ = in_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video);
        let _ = in_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12);
        let _ = in_type.SetUINT32(&MF_MT_INTERLACE_MODE, 2);
        let _ = in_type.SetUINT64(&MF_MT_FRAME_SIZE, ((src_w as u64) << 32) | src_h as u64);
        let _ = in_type.SetUINT64(&MF_MT_FRAME_RATE, ((fps as u64) << 32) | 1);
        let _ = in_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1u64 << 32) | 1);

        writer
            .SetInputMediaType(stream_idx, &in_type, None)
            .map_err(|e| PrismError::Media(format!("SinkWriter SetInputMediaType failed: {e}")))?;
        writer
            .BeginWriting()
            .map_err(|e| PrismError::Media(format!("SinkWriter BeginWriting failed: {e}")))?;

        loop {
            let mut flags = 0u32;
            let mut sample: Option<IMFSample> = None;
            reader
                .ReadSample(
                    MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                    0,
                    None,
                    Some(&mut flags),
                    None,
                    Some(&mut sample),
                )
                .map_err(|e| {
                    PrismError::Media(format!("ReadSample during optimize failed: {e}"))
                })?;
            if (flags & 2) != 0 {
                break;
            }
            if let Some(s) = sample {
                writer
                    .WriteSample(stream_idx, &s)
                    .map_err(|e| PrismError::Media(format!("WriteSample failed: {e}")))?;
            }
        }

        writer
            .Finalize()
            .map_err(|e| PrismError::Media(format!("SinkWriter Finalize failed: {e}")))?;
    }

    Ok(())
}
