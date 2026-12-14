use prism_core::settings::{FramingMode, VisualAdjustments};
use prism_core::{log_info, log_warn, PrismError, PrismResult};
use prism_monitor::compute_framing;
use windows::core::Interface;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL, D3D_FEATURE_LEVEL_10_0,
    D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D,
    ID3D11VideoContext, ID3D11VideoDevice, ID3D11VideoProcessor, ID3D11VideoProcessorEnumerator,
    ID3D11VideoProcessorInputView, ID3D11VideoProcessorOutputView,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION,
    D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, D3D11_VIDEO_PROCESSOR_COLOR_SPACE,
    D3D11_VIDEO_PROCESSOR_CONTENT_DESC, D3D11_VIDEO_PROCESSOR_FILTER_BRIGHTNESS,
    D3D11_VIDEO_PROCESSOR_FILTER_CONTRAST, D3D11_VIDEO_PROCESSOR_FILTER_HUE,
    D3D11_VIDEO_PROCESSOR_FILTER_SATURATION, D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC,
    D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC, D3D11_VIDEO_PROCESSOR_ROTATION,
    D3D11_VIDEO_PROCESSOR_ROTATION_180, D3D11_VIDEO_PROCESSOR_ROTATION_270,
    D3D11_VIDEO_PROCESSOR_ROTATION_90, D3D11_VIDEO_PROCESSOR_ROTATION_IDENTITY,
    D3D11_VIDEO_PROCESSOR_STREAM, D3D11_VIDEO_USAGE_OPTIMAL_SPEED, D3D11_VPIV_DIMENSION_TEXTURE2D,
    D3D11_VPOV_DIMENSION_TEXTURE2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_NV12, DXGI_RATIONAL, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIOutput, IDXGISwapChain1, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET,
    DXGI_PRESENT, DXGI_PRESENT_TEST, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_DISCARD, DXGI_SWAP_EFFECT_FLIP_DISCARD,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};

const DXGI_STATUS_OCCLUDED_HR: windows::core::HRESULT =
    windows::core::HRESULT(0x087A_0001u32 as i32);

#[derive(Debug, Clone)]
pub struct AdapterCapabilities {
    pub adapter_name: String,
    pub is_warp: bool,
    pub feature_level: String,
    pub video_processor_supported: bool,
}

pub struct D3d11Engine {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    pub video_device: Option<ID3D11VideoDevice>,
    pub video_context: Option<ID3D11VideoContext>,
    pub caps: AdapterCapabilities,
}

impl D3d11Engine {
    pub fn new() -> PrismResult<Self> {
        let levels = [
            D3D_FEATURE_LEVEL_11_1,
            D3D_FEATURE_LEVEL_11_0,
            D3D_FEATURE_LEVEL_10_1,
            D3D_FEATURE_LEVEL_10_0,
        ];

        let mut device = None;
        let mut context = None;
        let mut fl = D3D_FEATURE_LEVEL(0);
        let mut is_warp = false;

        let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
        let hw_res = unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                None,
                flags,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&mut device),
                Some(&mut fl),
                Some(&mut context),
            )
        };

        if hw_res.is_err() {
            // Retry hardware without VIDEO_SUPPORT, then WARP fallback.
            let hw_basic = unsafe {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_HARDWARE,
                    None,
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    Some(&levels),
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    Some(&mut fl),
                    Some(&mut context),
                )
            };
            if hw_basic.is_err() {
                is_warp = true;
                unsafe {
                    D3D11CreateDevice(
                        None,
                        D3D_DRIVER_TYPE_WARP,
                        None,
                        D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                        Some(&levels),
                        D3D11_SDK_VERSION,
                        Some(&mut device),
                        Some(&mut fl),
                        Some(&mut context),
                    )
                }
                .map_err(|e| {
                    PrismError::Graphics(format!("D3D11CreateDevice (WARP) failed: {e}"))
                })?;
            }
        }

        let device = device.ok_or_else(|| PrismError::Graphics("Missing D3D11 device".into()))?;
        let context =
            context.ok_or_else(|| PrismError::Graphics("Missing D3D11 context".into()))?;

        if let Ok(mt) = device.cast::<ID3D11Multithread>() {
            unsafe {
                let _ = mt.SetMultithreadProtected(true);
            }
        }

        let adapter_name = query_adapter_name(&device);
        let video_device = device.cast::<ID3D11VideoDevice>().ok();
        let video_context = context.cast::<ID3D11VideoContext>().ok();
        let video_processor_supported = video_device.is_some() && video_context.is_some();

        let fl_str = match fl {
            D3D_FEATURE_LEVEL_11_1 => "11.1",
            D3D_FEATURE_LEVEL_11_0 => "11.0",
            D3D_FEATURE_LEVEL_10_1 => "10.1",
            _ => "10.0",
        }
        .to_string();

        log_info!(
            "Initialized D3D11 on '{}' (FL {}, warp={}, video_proc={})",
            adapter_name,
            fl_str,
            is_warp,
            video_processor_supported
        );

        Ok(Self {
            device,
            context,
            video_device,
            video_context,
            caps: AdapterCapabilities {
                adapter_name,
                is_warp,
                feature_level: fl_str,
                video_processor_supported,
            },
        })
    }

    pub fn is_device_lost(&self) -> bool {
        unsafe { self.device.GetDeviceRemovedReason().is_err() }
    }

    /// Uploads a BGRA8 image/GIF frame into a GPU-resident `D3D11_USAGE_DEFAULT` texture.
    pub fn upload_bgra_texture(
        &self,
        width: u32,
        height: u32,
        bgra: &[u8],
    ) -> PrismResult<ID3D11Texture2D> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: 0,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let init = D3D11_SUBRESOURCE_DATA {
            pSysMem: bgra.as_ptr() as *const _,
            SysMemPitch: width * 4,
            SysMemSlicePitch: 0,
        };
        let mut tex = None;
        unsafe {
            self.device
                .CreateTexture2D(&desc, Some(&init), Some(&mut tex))
                .map_err(|e| PrismError::Graphics(format!("CreateTexture2D BGRA failed: {e}")))?;
        }
        tex.ok_or_else(|| PrismError::Graphics("CreateTexture2D returned None".into()))
    }
}

fn query_adapter_name(device: &ID3D11Device) -> String {
    let Ok(dxgi_dev) = device.cast::<IDXGIDevice>() else {
        return "Unknown GPU".into();
    };
    let Ok(adapter) = (unsafe { dxgi_dev.GetAdapter() }) else {
        return "Unknown GPU".into();
    };
    let Ok(desc) = (unsafe { adapter.GetDesc() }) else {
        return "Unknown GPU".into();
    };
    let end = desc
        .Description
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(desc.Description.len());
    String::from_utf16_lossy(&desc.Description[..end])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresentResult {
    Presented,
    Occluded,
    DeviceLost,
}

pub struct SwapChainPresenter {
    swap_chain: IDXGISwapChain1,
    width: u32,
    height: u32,
    vp_enum: Option<ID3D11VideoProcessorEnumerator>,
    vp: Option<ID3D11VideoProcessor>,
    vp_src_w: u32,
    vp_src_h: u32,
}

impl SwapChainPresenter {
    pub fn new(engine: &D3d11Engine, hwnd: HWND, width: u32, height: u32) -> PrismResult<Self> {
        let dxgi_dev: IDXGIDevice = engine
            .device
            .cast()
            .map_err(|e| PrismError::Graphics(format!("IDXGIDevice cast failed: {e}")))?;
        let adapter = unsafe { dxgi_dev.GetAdapter() }
            .map_err(|e| PrismError::Graphics(format!("GetAdapter failed: {e}")))?;
        let factory: windows::Win32::Graphics::Dxgi::IDXGIFactory2 = unsafe { adapter.GetParent() }
            .map_err(|e| PrismError::Graphics(format!("GetParent(IDXGIFactory2) failed: {e}")))?;

        let mut desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: width.max(1),
            Height: height.max(1),
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode: Default::default(),
            Flags: 0,
        };

        let sc = match unsafe {
            factory.CreateSwapChainForHwnd(&engine.device, hwnd, &desc, None, None)
        } {
            Ok(sc) => sc,
            Err(_) => {
                desc.SwapEffect = DXGI_SWAP_EFFECT_DISCARD;
                desc.BufferCount = 1;
                unsafe { factory.CreateSwapChainForHwnd(&engine.device, hwnd, &desc, None, None) }
                    .map_err(|e| PrismError::Graphics(format!("CreateSwapChainForHwnd failed: {e}")))?
            }
        };

        Ok(Self {
            swap_chain: sc,
            width: width.max(1),
            height: height.max(1),
            vp_enum: None,
            vp: None,
            vp_src_w: 0,
            vp_src_h: 0,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) -> PrismResult<()> {
        let w = width.max(1);
        let h = height.max(1);
        if w == self.width && h == self.height {
            return Ok(());
        }
        unsafe {
            self.swap_chain
                .ResizeBuffers(0, w, h, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SWAP_CHAIN_FLAG(0))
                .map_err(|e| PrismError::Graphics(format!("ResizeBuffers failed: {e}")))?;
        }
        self.width = w;
        self.height = h;
        self.vp = None;
        self.vp_enum = None;
        Ok(())
    }

    /// Probes whether the desktop swapchain is currently visible or occluded (`DXGI_STATUS_OCCLUDED`).
    pub fn is_occluded(&self) -> bool {
        let hr = unsafe { self.swap_chain.Present(0, DXGI_PRESENT_TEST) };
        hr == DXGI_STATUS_OCCLUDED_HR
    }

    fn ensure_video_processor(
        &mut self,
        engine: &D3d11Engine,
        src_w: u32,
        src_h: u32,
    ) -> Option<(
        ID3D11VideoDevice,
        ID3D11VideoContext,
        ID3D11VideoProcessorEnumerator,
        ID3D11VideoProcessor,
    )> {
        let vdev = engine.video_device.as_ref()?.clone();
        let vctx = engine.video_context.as_ref()?.clone();

        if self.vp.is_none() || self.vp_src_w != src_w || self.vp_src_h != src_h {
            let content_desc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                InputFrameRate: DXGI_RATIONAL {
                    Numerator: 60,
                    Denominator: 1,
                },
                InputWidth: src_w.max(1),
                InputHeight: src_h.max(1),
                OutputFrameRate: DXGI_RATIONAL {
                    Numerator: 60,
                    Denominator: 1,
                },
                OutputWidth: self.width,
                OutputHeight: self.height,
                Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED,
            };
            let Ok(enumerator) = (unsafe { vdev.CreateVideoProcessorEnumerator(&content_desc) })
            else {
                return None;
            };
            let Ok(processor) = (unsafe { vdev.CreateVideoProcessor(&enumerator, 0) }) else {
                return None;
            };
            self.vp_enum = Some(enumerator);
            self.vp = Some(processor);
            self.vp_src_w = src_w;
            self.vp_src_h = src_h;
        }

        Some((
            vdev,
            vctx,
            self.vp_enum.as_ref()?.clone(),
            self.vp.as_ref()?.clone(),
        ))
    }

    /// Presents a GPU-resident NV12 or BGRA8 texture directly onto the swapchain backbuffer.
    pub fn present_texture(
        &mut self,
        engine: &D3d11Engine,
        src_tex: &ID3D11Texture2D,
        src_subresource: u32,
        framing: FramingMode,
        adjustments: &VisualAdjustments,
        rotation_deg: u16,
    ) -> PrismResult<PresentResult> {
        let mut src_desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { src_tex.GetDesc(&mut src_desc) };

        let back_buf: ID3D11Texture2D = unsafe { self.swap_chain.GetBuffer(0) }
            .map_err(|e| PrismError::Graphics(format!("SwapChain GetBuffer failed: {e}")))?;

        let (eff_w, eff_h) = if rotation_deg == 90 || rotation_deg == 270 {
            (src_desc.Height, src_desc.Width)
        } else {
            (src_desc.Width, src_desc.Height)
        };
        let (src_norm, dst_px) = compute_framing(eff_w, eff_h, self.width, self.height, framing);

        let mut used_vp = false;
        let out_w = self.width;
        let out_h = self.height;

        if let Some((vdev, vctx, vp_enum, vp)) =
            self.ensure_video_processor(engine, src_desc.Width, src_desc.Height)
        {
            let in_view_desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                FourCC: 0,
                ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                Anonymous:
                    windows::Win32::Graphics::Direct3D11::D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
                        Texture2D: windows::Win32::Graphics::Direct3D11::D3D11_TEX2D_VPIV {
                            MipSlice: 0,
                            ArraySlice: src_subresource,
                        },
                    },
            };
            let out_view_desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                Anonymous:
                    windows::Win32::Graphics::Direct3D11::D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 {
                        Texture2D: windows::Win32::Graphics::Direct3D11::D3D11_TEX2D_VPOV {
                            MipSlice: 0,
                        },
                    },
            };

            let mut in_view: Option<ID3D11VideoProcessorInputView> = None;
            let mut out_view: Option<ID3D11VideoProcessorOutputView> = None;
            unsafe {
                let ok_in = vdev.CreateVideoProcessorInputView(
                    src_tex,
                    &vp_enum,
                    &in_view_desc,
                    Some(&mut in_view),
                );
                let ok_out = vdev.CreateVideoProcessorOutputView(
                    &back_buf,
                    &vp_enum,
                    &out_view_desc,
                    Some(&mut out_view),
                );
                if ok_in.is_ok() && ok_out.is_ok() {
                    if let (Some(iv), Some(ov)) = (in_view, out_view) {
                        let sx = (src_norm[0] * src_desc.Width as f32).round() as i32;
                        let sy = (src_norm[1] * src_desc.Height as f32).round() as i32;
                        let sw = (src_norm[2] * src_desc.Width as f32).round().max(1.0) as i32;
                        let sh = (src_norm[3] * src_desc.Height as f32).round().max(1.0) as i32;
                        let src_rect = RECT {
                            left: sx,
                            top: sy,
                            right: sx + sw,
                            bottom: sy + sh,
                        };
                        let dst_rect = RECT {
                            left: dst_px[0].max(0),
                            top: dst_px[1].max(0),
                            right: (dst_px[0] + dst_px[2]).min(out_w as i32),
                            bottom: (dst_px[1] + dst_px[3]).min(out_h as i32),
                        };
                        let target_rect = RECT {
                            left: 0,
                            top: 0,
                            right: out_w as i32,
                            bottom: out_h as i32,
                        };
                        vctx.VideoProcessorSetStreamSourceRect(&vp, 0, true, Some(&src_rect));
                        vctx.VideoProcessorSetStreamDestRect(&vp, 0, true, Some(&dst_rect));
                        vctx.VideoProcessorSetOutputTargetRect(&vp, true, Some(&target_rect));

                        let rot = match rotation_deg {
                            90 => D3D11_VIDEO_PROCESSOR_ROTATION_90,
                            180 => D3D11_VIDEO_PROCESSOR_ROTATION_180,
                            270 => D3D11_VIDEO_PROCESSOR_ROTATION_270,
                            _ => D3D11_VIDEO_PROCESSOR_ROTATION_IDENTITY,
                        };
                        let _ = std::mem::size_of::<D3D11_VIDEO_PROCESSOR_ROTATION>();
                        vctx.VideoProcessorSetStreamRotation(
                            &vp,
                            0,
                            rot != D3D11_VIDEO_PROCESSOR_ROTATION_IDENTITY,
                            rot,
                        );

                        let is_nv12 = src_desc.Format == DXGI_FORMAT_NV12;
                        let in_cs = D3D11_VIDEO_PROCESSOR_COLOR_SPACE {
                            _bitfield: if is_nv12 { 0 } else { 1 }, // RGB full-range for BGRA, YCbCr for NV12
                        };
                        vctx.VideoProcessorSetStreamColorSpace(&vp, 0, &in_cs);
                        let out_cs = D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 1 };
                        vctx.VideoProcessorSetOutputColorSpace(&vp, &out_cs);

                        apply_vp_filters(&vctx, &vp_enum, &vp, adjustments);

                        let mut streams = [D3D11_VIDEO_PROCESSOR_STREAM {
                            Enable: true.into(),
                            pInputSurface: std::mem::ManuallyDrop::new(Some(iv)),
                            ..Default::default()
                        }];
                        if vctx.VideoProcessorBlt(&vp, &ov, 0, &streams).is_ok() {
                            used_vp = true;
                        }
                        // Drop manual ref safely.
                        let _ = std::mem::ManuallyDrop::drop(&mut streams[0].pInputSurface);
                    }
                }
            }
        }

        if !used_vp {
            // Software/fallback copy if BGRA formats match dimensions, or clear black when unsupported.
            if src_desc.Format == DXGI_FORMAT_B8G8R8A8_UNORM
                && src_desc.Width == self.width
                && src_desc.Height == self.height
            {
                unsafe {
                    engine.context.CopySubresourceRegion(
                        &back_buf,
                        0,
                        0,
                        0,
                        0,
                        src_tex,
                        src_subresource,
                        None,
                    );
                }
            } else {
                // Render-target clear fallback so swapchain remains valid without crash.
                let mut rtv = None;
                unsafe {
                    if engine
                        .device
                        .CreateRenderTargetView(&back_buf, None, Some(&mut rtv))
                        .is_ok()
                    {
                        if let Some(view) = rtv {
                            engine
                                .context
                                .ClearRenderTargetView(&view, &[0.06, 0.09, 0.12, 1.0]);
                        }
                    }
                }
                log_warn!(
                    "VideoProcessorBlt unavailable for format {:?}; used fallback clear",
                    DXGI_FORMAT(src_desc.Format.0)
                );
            }
        }

        let hr = unsafe { self.swap_chain.Present(1, DXGI_PRESENT(0)) };
        if hr == DXGI_STATUS_OCCLUDED_HR {
            return Ok(PresentResult::Occluded);
        }
        if hr == DXGI_ERROR_DEVICE_REMOVED || hr == DXGI_ERROR_DEVICE_RESET {
            return Ok(PresentResult::DeviceLost);
        }
        Ok(PresentResult::Presented)
    }

    pub fn clear_and_present(
        &self,
        engine: &D3d11Engine,
        rgba: [f32; 4],
    ) -> PrismResult<PresentResult> {
        let back_buf: ID3D11Texture2D = unsafe { self.swap_chain.GetBuffer(0) }
            .map_err(|e| PrismError::Graphics(format!("GetBuffer failed: {e}")))?;
        let mut rtv = None;
        unsafe {
            engine
                .device
                .CreateRenderTargetView(&back_buf, None, Some(&mut rtv))
                .map_err(|e| PrismError::Graphics(format!("CreateRTV failed: {e}")))?;
            if let Some(view) = rtv {
                engine.context.ClearRenderTargetView(&view, &rgba);
            }
        }
        let hr = unsafe { self.swap_chain.Present(1, DXGI_PRESENT(0)) };
        if hr == DXGI_STATUS_OCCLUDED_HR {
            Ok(PresentResult::Occluded)
        } else if hr == DXGI_ERROR_DEVICE_REMOVED || hr == DXGI_ERROR_DEVICE_RESET {
            Ok(PresentResult::DeviceLost)
        } else {
            Ok(PresentResult::Presented)
        }
    }

    pub fn check_output_hdr(&self) -> bool {
        let Ok(out): Result<IDXGIOutput, _> = (unsafe { self.swap_chain.GetContainingOutput() })
        else {
            return false;
        };
        let _ = out;
        false
    }
}

unsafe fn apply_vp_filters(
    vctx: &ID3D11VideoContext,
    vp_enum: &ID3D11VideoProcessorEnumerator,
    vp: &ID3D11VideoProcessor,
    adj: &VisualAdjustments,
) {
    let filters = [
        (D3D11_VIDEO_PROCESSOR_FILTER_BRIGHTNESS, adj.brightness),
        (D3D11_VIDEO_PROCESSOR_FILTER_CONTRAST, adj.contrast),
        (D3D11_VIDEO_PROCESSOR_FILTER_SATURATION, adj.saturation),
        (D3D11_VIDEO_PROCESSOR_FILTER_HUE, adj.hue),
    ];

    for (filter, val) in filters {
        if let Ok(range) = vp_enum.GetVideoProcessorFilterRange(filter) {
            let mapped = if val >= 0.0 {
                range.Default as f32 + val * (range.Maximum - range.Default) as f32
            } else {
                range.Default as f32 + val * (range.Default - range.Minimum) as f32
            };
            let enable = val.abs() > 0.001;
            vctx.VideoProcessorSetStreamFilter(vp, 0, filter, enable, mapped.round() as i32);
        }
    }
}
