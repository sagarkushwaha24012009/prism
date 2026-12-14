use prism_core::{PrismError, PrismResult};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::core::{Interface, PCWSTR, PROPVARIANT};
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    IWICBitmapDecoder, IWICBitmapFrameDecode, IWICBitmapScaler, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeMedianCut,
    WICDecodeMetadataCacheOnLoad,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};

fn to_wide(s: &Path) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn to_wide_str(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

#[derive(Debug, Clone)]
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct GifFrame {
    pub delay_ms: u32,
    pub bgra: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct DecodedGif {
    pub width: u32,
    pub height: u32,
    pub frames: Vec<GifFrame>,
}

pub fn ensure_com_init() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

fn create_wic_factory() -> PrismResult<IWICImagingFactory> {
    ensure_com_init();
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
        .map_err(|e| PrismError::Media(format!("Create WICImagingFactory failed: {e}")))
}

fn convert_frame_to_bgra(
    factory: &IWICImagingFactory,
    frame: &IWICBitmapFrameDecode,
    max_dim: Option<(u32, u32)>,
) -> PrismResult<DecodedImage> {
    unsafe {
        let (mut w, mut h) = (0u32, 0u32);
        frame
            .GetSize(&mut w, &mut h)
            .map_err(|e| PrismError::Media(format!("WIC GetSize failed: {e}")))?;

        let converter = factory
            .CreateFormatConverter()
            .map_err(|e| PrismError::Media(format!("CreateFormatConverter failed: {e}")))?;
        converter
            .Initialize(
                frame,
                &GUID_WICPixelFormat32bppBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )
            .map_err(|e| {
                PrismError::Media(format!("WIC FormatConverter Initialize failed: {e}"))
            })?;

        let (out_w, out_h, source): (
            u32,
            u32,
            windows::Win32::Graphics::Imaging::IWICBitmapSource,
        ) = if let Some((mw, mh)) = max_dim {
            if w > mw || h > mh {
                let scale = (mw as f32 / w.max(1) as f32).min(mh as f32 / h.max(1) as f32);
                let tw = ((w as f32 * scale).round() as u32).max(1);
                let th = ((h as f32 * scale).round() as u32).max(1);
                let scaler: IWICBitmapScaler = factory
                    .CreateBitmapScaler()
                    .map_err(|e| PrismError::Media(format!("CreateBitmapScaler failed: {e}")))?;
                scaler
                    .Initialize(&converter, tw, th, WICBitmapInterpolationModeFant)
                    .map_err(|e| PrismError::Media(format!("Scaler Initialize failed: {e}")))?;
                (tw, th, scaler.cast().unwrap())
            } else {
                (w, h, converter.cast().unwrap())
            }
        } else {
            (w, h, converter.cast().unwrap())
        };

        let stride = out_w * 4;
        let mut buf = vec![0u8; (stride * out_h) as usize];
        source
            .CopyPixels(std::ptr::null(), stride, &mut buf)
            .map_err(|e| PrismError::Media(format!("WIC CopyPixels failed: {e}")))?;

        Ok(DecodedImage {
            width: out_w,
            height: out_h,
            bgra: buf,
        })
    }
}

/// Decodes a static image (PNG, JPG, BMP, WEBP) up to 8K into BGRA8 pixels.
pub fn decode_static_image(path: &Path, max_dim: Option<(u32, u32)>) -> PrismResult<DecodedImage> {
    let factory = create_wic_factory()?;
    let wpath = to_wide(path);
    unsafe {
        let decoder: IWICBitmapDecoder = factory
            .CreateDecoderFromFilename(
                PCWSTR(wpath.as_ptr()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnLoad,
            )
            .map_err(|e| {
                PrismError::Media(format!("WIC failed to open {}: {e}", path.display()))
            })?;

        let frame = decoder
            .GetFrame(0)
            .map_err(|e| PrismError::Media(format!("WIC GetFrame(0) failed: {e}")))?;

        convert_frame_to_bgra(&factory, &frame, max_dim)
    }
}

/// Decodes an animated GIF into composed full-canvas BGRA8 frames with per-frame durations.
/// Caps retained frames at 240 or 256 MiB total to stay safe on low-RAM hardware.
pub fn decode_animated_gif(path: &Path) -> PrismResult<DecodedGif> {
    let factory = create_wic_factory()?;
    let wpath = to_wide(path);
    unsafe {
        let decoder: IWICBitmapDecoder = factory
            .CreateDecoderFromFilename(
                PCWSTR(wpath.as_ptr()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnLoad,
            )
            .map_err(|e| PrismError::Media(format!("WIC GIF open failed: {e}")))?;

        let count = decoder
            .GetFrameCount()
            .map_err(|e| PrismError::Media(format!("WIC GetFrameCount failed: {e}")))?;
        if count == 0 {
            return Err(PrismError::Media("GIF contains 0 frames".into()));
        }

        let first = decoder
            .GetFrame(0)
            .map_err(|e| PrismError::Media(format!("WIC GetFrame(0) failed: {e}")))?;
        let mut cw = 0u32;
        let mut ch = 0u32;
        first
            .GetSize(&mut cw, &mut ch)
            .map_err(|e| PrismError::Media(format!("WIC GetSize failed: {e}")))?;

        // Read container logical screen width/height if available.
        if let Ok(meta) = decoder.GetMetadataQueryReader() {
            cw = read_meta_u16(&meta, "/logscrdesc/Width")
                .map(u32::from)
                .unwrap_or(cw)
                .max(1);
            ch = read_meta_u16(&meta, "/logscrdesc/Height")
                .map(u32::from)
                .unwrap_or(ch)
                .max(1);
        }

        let frame_bytes = (cw * ch * 4) as usize;
        let max_frames = ((192 * 1024 * 1024) / frame_bytes.max(1)).clamp(1, 240);
        let target_count = (count as usize).min(max_frames);

        let mut canvas = vec![0u8; frame_bytes];
        let mut frames = Vec::with_capacity(target_count);

        for i in 0..target_count {
            let frame = decoder
                .GetFrame(i as u32)
                .map_err(|e| PrismError::Media(format!("WIC GetFrame({i}) failed: {e}")))?;

            let mut delay_ms = 100u32;
            let mut left = 0u32;
            let mut top = 0u32;
            let mut disposal = 0u8;
            if let Ok(meta) = frame.GetMetadataQueryReader() {
                if let Some(d) = read_meta_u16(&meta, "/grctlext/Delay") {
                    delay_ms = (u32::from(d) * 10).max(20);
                }
                left = read_meta_u16(&meta, "/imgdesc/Left")
                    .map(u32::from)
                    .unwrap_or(0);
                top = read_meta_u16(&meta, "/imgdesc/Top")
                    .map(u32::from)
                    .unwrap_or(0);
                disposal = read_meta_u8(&meta, "/grctlext/Disposal").unwrap_or(0);
            }

            let decoded = convert_frame_to_bgra(&factory, &frame, None)?;
            let prev_canvas = if disposal == 3 {
                Some(canvas.clone())
            } else {
                None
            };

            // Alpha-composite sub-frame onto canvas.
            for row in 0..decoded.height {
                let dy = top + row;
                if dy >= ch {
                    break;
                }
                for col in 0..decoded.width {
                    let dx = left + col;
                    if dx >= cw {
                        break;
                    }
                    let si = ((row * decoded.width + col) * 4) as usize;
                    let di = ((dy * cw + dx) * 4) as usize;
                    let sa = decoded.bgra[si + 3];
                    if sa == 255 {
                        canvas[di..di + 4].copy_from_slice(&decoded.bgra[si..si + 4]);
                    } else if sa > 0 {
                        let a = sa as u32;
                        let inv = 255 - a;
                        canvas[di] =
                            ((decoded.bgra[si] as u32 * a + canvas[di] as u32 * inv) / 255) as u8;
                        canvas[di + 1] = ((decoded.bgra[si + 1] as u32 * a
                            + canvas[di + 1] as u32 * inv)
                            / 255) as u8;
                        canvas[di + 2] = ((decoded.bgra[si + 2] as u32 * a
                            + canvas[di + 2] as u32 * inv)
                            / 255) as u8;
                        canvas[di + 3] = 255;
                    }
                }
            }

            frames.push(GifFrame {
                delay_ms,
                bgra: canvas.clone(),
            });

            if disposal == 2 {
                // Restore to background (transparent/black)
                for row in 0..decoded.height {
                    let dy = top + row;
                    if dy >= ch {
                        break;
                    }
                    for col in 0..decoded.width {
                        let dx = left + col;
                        if dx >= cw {
                            break;
                        }
                        let di = ((dy * cw + dx) * 4) as usize;
                        canvas[di..di + 4].fill(0);
                    }
                }
            } else if let Some(prev) = prev_canvas {
                canvas = prev;
            }
        }

        Ok(DecodedGif {
            width: cw,
            height: ch,
            frames,
        })
    }
}

/// Generates and saves a PNG thumbnail scaled inside `(max_w, max_h)`.
pub fn save_bgra_as_png(path: &Path, width: u32, height: u32, bgra: &[u8]) -> PrismResult<()> {
    let factory = create_wic_factory()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let wpath = to_wide(path);
    unsafe {
        let stream = factory
            .CreateStream()
            .map_err(|e| PrismError::Media(format!("WIC CreateStream failed: {e}")))?;
        stream
            .InitializeFromFilename(PCWSTR(wpath.as_ptr()), GENERIC_READ.0 | 0x40000000) // GENERIC_WRITE
            .map_err(|e| PrismError::Media(format!("WIC stream open failed: {e}")))?;

        let encoder = factory
            .CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())
            .map_err(|e| PrismError::Media(format!("WIC CreateEncoder failed: {e}")))?;
        encoder
            .Initialize(
                &stream,
                windows::Win32::Graphics::Imaging::WICBitmapEncoderNoCache,
            )
            .map_err(|e| PrismError::Media(format!("WIC Encoder Initialize failed: {e}")))?;

        let mut frame = None;
        encoder
            .CreateNewFrame(&mut frame, std::ptr::null_mut())
            .map_err(|e| PrismError::Media(format!("WIC CreateNewFrame failed: {e}")))?;
        let frame = frame.ok_or_else(|| PrismError::Media("Missing WIC encoder frame".into()))?;
        frame
            .Initialize(None)
            .map_err(|e| PrismError::Media(format!("WIC Frame Initialize failed: {e}")))?;
        frame
            .SetSize(width, height)
            .map_err(|e| PrismError::Media(format!("WIC SetSize failed: {e}")))?;
        let mut fmt = GUID_WICPixelFormat32bppBGRA;
        frame
            .SetPixelFormat(&mut fmt)
            .map_err(|e| PrismError::Media(format!("WIC SetPixelFormat failed: {e}")))?;
        frame
            .WritePixels(height, width * 4, bgra)
            .map_err(|e| PrismError::Media(format!("WIC WritePixels failed: {e}")))?;
        frame
            .Commit()
            .map_err(|e| PrismError::Media(format!("WIC Frame Commit failed: {e}")))?;
        encoder
            .Commit()
            .map_err(|e| PrismError::Media(format!("WIC Encoder Commit failed: {e}")))?;
    }
    Ok(())
}

unsafe fn read_meta_u16(
    meta: &windows::Win32::Graphics::Imaging::IWICMetadataQueryReader,
    query: &str,
) -> Option<u16> {
    let wq = to_wide_str(query);
    let mut pv = PROPVARIANT::default();
    if meta.GetMetadataByName(PCWSTR(wq.as_ptr()), &mut pv).is_ok() {
        u16::try_from(&pv).ok()
    } else {
        None
    }
}

unsafe fn read_meta_u8(
    meta: &windows::Win32::Graphics::Imaging::IWICMetadataQueryReader,
    query: &str,
) -> Option<u8> {
    let wq = to_wide_str(query);
    let mut pv = PROPVARIANT::default();
    if meta.GetMetadataByName(PCWSTR(wq.as_ptr()), &mut pv).is_ok() {
        u16::try_from(&pv).ok().map(|v| v as u8)
    } else {
        None
    }
}
