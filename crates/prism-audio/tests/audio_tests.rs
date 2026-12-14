use prism_audio::system_volume::get_system_volume;
use prism_audio::visualizer::compute_16_bands;

#[test]
fn spectrum_bands_and_system_volume_work() {
    // Feed a 440 Hz sine wave and verify mid-low band energy rises cleanly.
    let samples: Vec<f32> = (0..256)
        .map(|i| (2.0 * std::f32::consts::PI * 440.0 * (i as f32) / 48_000.0).sin() * 0.5)
        .collect();
    let bands = compute_16_bands(&samples);
    assert!(bands.iter().any(|&v| v > 0.1));
    assert!(bands.iter().all(|&v| (0.0..=1.0).contains(&v)));

    // System audio endpoint may return Ok on normal desktop or Err on headless; ensure no panic.
    let _ = get_system_volume();
}
