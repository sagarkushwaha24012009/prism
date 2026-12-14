use prism_core::settings::{AppSettings, FlyoutPosition};
use prism_flyouts::compute_flyout_origin;
use prism_monitor::MonitorInfo;

#[test]
fn flyout_positioning_avoids_taskbar() {
    let mon = MonitorInfo {
        stable_id: "m1".into(),
        device_name: "DISPLAY1".into(),
        friendly_name: "Primary".into(),
        primary: true,
        left: 0,
        top: 0,
        width: 1920,
        height: 1080,
        work_left: 0,
        work_top: 0,
        work_width: 1920,
        work_height: 1032,
        refresh_hz: 60,
    };
    let mut s = AppSettings::default();
    s.flyout_position = FlyoutPosition::BottomRight;
    let (x, y) = compute_flyout_origin(&s, &[mon.clone()], 380, 152);
    assert_eq!(x, 1920 - 380 - 16);
    assert_eq!(y, 1032 - 152 - 16);

    s.flyout_position = FlyoutPosition::TopCenter;
    let (cx, cy) = compute_flyout_origin(&s, &[mon], 380, 152);
    assert_eq!(cx, (1920 - 380) / 2);
    assert_eq!(cy, 16);
}
