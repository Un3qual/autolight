use super::analyze;
use std::sync::atomic::AtomicBool;
#[test]
fn cancelled_analysis_exits_before_opening_or_loading_models() {
    let source = autolight_audio::test_support::source_stub("does-not-exist.wav");
    let result = analyze(
        &source,
        &AtomicBool::new(true),
        &autolight_audio::job_progress::JobProgress::default(),
    );
    assert!(result.unwrap_err().contains("cancelled"));
}
#[test]
#[ignore = "CPU model integration: supply AUTOLIGHT_TEST_BEAT_WAV, a 180-second 128 BPM drum fixture"]
fn embedded_full_model_tracks_long_drum_fixture() {
    let path =
        std::env::var_os("AUTOLIGHT_TEST_BEAT_WAV").expect("Supply controlled long-drums-128.wav");
    let source = autolight_audio::audio_import::load_audio(
        std::path::Path::new(&path),
        &autolight_audio::job_progress::JobProgress::default(),
    )
    .unwrap();
    let output = analyze(
        &source,
        &AtomicBool::new(false),
        &autolight_audio::job_progress::JobProgress::default(),
    )
    .unwrap();
    assert!(!output.beats.is_empty() && !output.downbeats.is_empty());
    let estimate = output.grid.unwrap();
    assert!((estimate.grid.bpm - 128.0).abs() < 0.002);
    assert!(estimate.bar_aligned);
    assert!((estimate.grid.first_beat - 0.137).abs() < 0.035);
}
#[test]
#[ignore = "CPU model regression: supply AUTOLIGHT_TEST_HALF_TIME_WAV, the reported 144 BPM remix"]
fn embedded_full_model_fits_half_time_detection_regression() {
    let path = std::env::var_os("AUTOLIGHT_TEST_HALF_TIME_WAV")
        .expect("Supply the local WAV with mixed 72/144 BPM detections");
    let source = autolight_audio::audio_import::load_audio(
        std::path::Path::new(&path),
        &autolight_audio::job_progress::JobProgress::default(),
    )
    .unwrap();
    let output = analyze(
        &source,
        &AtomicBool::new(false),
        &autolight_audio::job_progress::JobProgress::default(),
    )
    .unwrap();
    assert!(!output.beats.is_empty() && !output.downbeats.is_empty());
    let estimate = output.grid.unwrap();
    eprintln!("Half-time regression: {estimate:?}");
    assert!((estimate.grid.bpm - 144.0).abs() < 0.01);
    assert!(estimate.error_ms < 35.0);
}
