use prism_core::settings::{DisplayMode, FramingMode};
use prism_monitor::{compute_framing, enumerate_monitors, resolve_display_targets, MonitorInfo};

fn mock_monitor(id: &str, left: i32, w: u32, h: u32, primary: bool) -> MonitorInfo {
    MonitorInfo {
        stable_id: id.into(),
        device_name: id.into(),
        friendly_name: id.into(),
        primary,
        left,
        top: 0,
        width: w,
        height: h,
        work_left: left,
        work_top: 0,
        work_width: w,
        work_height: h - 40,
        refresh_hz: 60,
    }
}

#[test]
fn framing_fill_and_fit_math() {
    let (src, dst) = compute_framing(1920, 1080, 1080, 1920, FramingMode::Fill);
    assert!(src[2] < 0.4);
    assert_eq!(dst, [0, 0, 1080, 1920]);

    let (src_fit, dst_fit) = compute_framing(1920, 1080, 1920, 1200, FramingMode::Fit);
    assert_eq!(src_fit, [0.0, 0.0, 1.0, 1.0]);
    assert_eq!(dst_fit, [0, 60, 1920, 1080]);
}

#[test]
fn display_topology_span_and_enumerate() {
    let mons = vec![
        mock_monitor("m1", 0, 1920, 1080, true),
        mock_monitor("m2", 1920, 1920, 1080, false),
    ];
    let per = resolve_display_targets(&mons, DisplayMode::PerMonitor);
    assert_eq!(per.len(), 2);
    let span = resolve_display_targets(&mons, DisplayMode::Span);
    assert_eq!(span.len(), 1);
    assert_eq!(span[0].rect.right - span[0].rect.left, 3840);

    // Live system enumeration should succeed (1+ monitors in desktop session or headless).
    let _ = enumerate_monitors();
}
