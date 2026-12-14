use prism_core::{PrismError, PrismResult};
use std::fs::File;
use std::io::Write;
use std::path::Path;
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS,
};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

/// Renders a luminous Crystal Glass prism glyph into a 32-bit BGRA bitmap (top-down or bottom-up).
pub fn render_prism_bgra(size: u32, bottom_up: bool) -> Vec<u8> {
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    let s = size as f32;
    let cx = s * 0.5;
    let cy = s * 0.5;

    // Rounded glass badge + crystal prism triangle.
    let radius = s * 0.44;
    let corner = s * 0.22;

    for y in 0..size {
        let py = if bottom_up { size - 1 - y } else { y } as f32 + 0.5;
        for x in 0..size {
            let px = x as f32 + 0.5;
            let dx = (px - cx).abs() - (radius - corner);
            let dy = (py - cy).abs() - (radius - corner);
            let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - corner;
            if dist > 0.75 {
                continue;
            }
            let edge_alpha = (0.75 - dist).clamp(0.0, 1.0);

            // Glass tile gradient (#101820 -> #1D3140)
            let t = (px + py) / (2.0 * s);
            let mut r = 18.0 + t * 24.0;
            let mut g = 31.0 + t * 44.0;
            let mut b = 45.0 + t * 62.0;

            // Translucent outer rim highlight
            if dist > -1.35 {
                r += 95.0;
                g += 135.0;
                b += 165.0;
            }

            // Inner crystal triangle (equilateral centered slightly down)
            let tx = (px - cx) / (s * 0.28);
            let ty = (py - cy * 1.04) / (s * 0.28);
            let in_prism = ty <= 0.68 && (tx.abs() * 1.65 - (ty + 0.78)) <= 0.0;
            if in_prism {
                let facet = if tx < 0.0 { 0.85 } else { 1.05 };
                r = (145.0 * facet + (1.0 - ty) * 60.0).min(245.0);
                g = (212.0 * facet + (1.0 - ty) * 35.0).min(250.0);
                b = 255.0;
            }

            let a = (edge_alpha * 248.0).clamp(0.0, 255.0) as u8;
            let idx = ((y * size + x) * 4) as usize;
            pixels[idx] = b.clamp(0.0, 255.0) as u8;
            pixels[idx + 1] = g.clamp(0.0, 255.0) as u8;
            pixels[idx + 2] = r.clamp(0.0, 255.0) as u8;
            pixels[idx + 3] = a;
        }
    }
    pixels
}

/// Creates a Win32 `HICON` at the requested pixel size from the procedural prism graphic.
pub fn create_prism_hicon(size: u32) -> PrismResult<HICON> {
    let pixels = render_prism_bgra(size, false);
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size as i32,
            biHeight: -(size as i32), // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    unsafe {
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let hbm_color = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            .map_err(|e| PrismError::WindowsApi(format!("CreateDIBSection failed: {e}")))?;
        if bits.is_null() {
            let _ = DeleteObject(hbm_color);
            return Err(PrismError::WindowsApi(
                "CreateDIBSection returned null bits".into(),
            ));
        }
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, pixels.len());

        let mask_bytes = vec![0u8; ((size + 7) / 8 * size) as usize];
        let hbm_mask = CreateBitmap(
            size as i32,
            size as i32,
            1,
            1,
            Some(mask_bytes.as_ptr() as *const _),
        );

        let ii = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let icon = CreateIconIndirect(&ii)
            .map_err(|e| PrismError::WindowsApi(format!("CreateIconIndirect failed: {e}")));
        let _ = DeleteObject(hbm_color);
        let _ = DeleteObject(hbm_mask);
        icon
    }
}

/// Writes a multi-resolution (16, 32, 48, 256 px) Windows `.ico` file using uncompressed 32-bit DIB entries.
pub fn write_prism_ico(path: &Path) -> PrismResult<()> {
    let sizes = [16u32, 32, 48, 256];
    let mut entries = Vec::with_capacity(sizes.len());
    for &sz in &sizes {
        let bgra = render_prism_bgra(sz, true);
        let and_stride = ((sz + 31) / 32) * 4;
        let and_mask_len = (and_stride * sz) as usize;
        let mut img = Vec::with_capacity(40 + bgra.len() + and_mask_len);
        // BITMAPINFOHEADER (40 bytes), biHeight = sz * 2 for ICO XOR+AND mask.
        img.extend_from_slice(&40u32.to_le_bytes());
        img.extend_from_slice(&(sz as i32).to_le_bytes());
        img.extend_from_slice(&((sz * 2) as i32).to_le_bytes());
        img.extend_from_slice(&1u16.to_le_bytes());
        img.extend_from_slice(&32u16.to_le_bytes());
        img.extend_from_slice(&0u32.to_le_bytes());
        img.extend_from_slice(&((bgra.len() + and_mask_len) as u32).to_le_bytes());
        img.extend_from_slice(&[0u8; 16]);
        img.extend_from_slice(&bgra);
        img.resize(img.len() + and_mask_len, 0);
        entries.push((sz, img));
    }

    let mut out = Vec::new();
    // ICONDIR
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());

    let mut offset = 6 + entries.len() * 16;
    for (sz, img) in &entries {
        let dim = if *sz >= 256 { 0u8 } else { *sz as u8 };
        out.push(dim);
        out.push(dim);
        out.push(0);
        out.push(0);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(img.len() as u32).to_le_bytes());
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += img.len();
    }
    for (_, img) in &entries {
        out.extend_from_slice(img);
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut f = File::create(path)?;
    f.write_all(&out)?;
    Ok(())
}
