use prism_system::icon::{create_prism_hicon, write_prism_ico};
use prism_system::process::{
    read_lock_keys, read_power_status, sample_system_telemetry, CpuSampler,
};
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn system_icon_and_telemetry_work() {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let ico = std::env::temp_dir().join(format!("prism_test_{ts}.ico"));
    write_prism_ico(&ico).unwrap();
    assert!(std::fs::metadata(&ico).unwrap().len() > 1024);
    let _ = std::fs::remove_file(&ico);

    let hicon = create_prism_hicon(32).unwrap();
    assert!(!hicon.0.is_null());
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::DestroyIcon(hicon);
    }

    let _ = read_lock_keys();
    let _ = read_power_status();
    let mut sampler = CpuSampler::default();
    let tel = sample_system_telemetry(&mut sampler, "TestGPU", 30.0, "DXVA");
    assert!(tel.memory_total_mb > 0);
}
