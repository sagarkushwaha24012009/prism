use prism_media::wic::{decode_static_image, save_bgra_as_png};
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn wic_png_roundtrip_and_scaling() {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!("prism_wic_test_{ts}.png"));

    let mut pixels = vec![0u8; 64 * 64 * 4];
    for px in pixels.chunks_exact_mut(4) {
        px[0] = 255; // B
        px[1] = 200; // G
        px[2] = 120; // R
        px[3] = 255; // A
    }
    save_bgra_as_png(&path, 64, 64, &pixels).unwrap();
    let decoded = decode_static_image(&path, Some((32, 32))).unwrap();
    assert_eq!(decoded.width, 32);
    assert_eq!(decoded.height, 32);
    assert_eq!(decoded.bgra.len(), 32 * 32 * 4);
    let _ = std::fs::remove_file(&path);
}
