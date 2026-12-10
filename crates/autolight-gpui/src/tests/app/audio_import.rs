use autolight_audio::{
    audio_import::load_audio,
    test_support::{FORMATS, fixture},
};
#[test]
fn common_formats_keep_original_path_channels_rate_and_waveform() {
    for name in FORMATS {
        let path = fixture(name);
        let source = load_audio(
            &path,
            &crate::processing::job_progress::JobProgress::default(),
        )
        .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(source.path, path);
        assert_eq!(source.channels, 2, "{name}");
        assert_eq!(source.sample_rate, 44100, "{name}");
        assert!((source.duration_seconds() - 1.0).abs() < 0.1, "{name}");
        assert!(source.levels[0].peaks.iter().any(|p| p.max > 0.3), "{name}");
        let tile = autolight_audio::waveform::detail::read_tile(&source, 0).unwrap();
        assert!(tile.frames > 0);
        let strength = crate::processing::onset_detection::analyze(
            &source,
            &std::sync::atomic::AtomicBool::new(false),
            &crate::processing::job_progress::JobProgress::default(),
        )
        .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!strength.values().is_empty(), "{name}");
    }
}
