use super::methods;
use std::sync::atomic::AtomicBool;
#[test]
fn cancellation_precedes_file_access_and_common_formats_use_decoded_pcm() {
    let source = crate::test_support::source("missing.wav");
    assert!(
        methods::analyze(
            &source,
            &AtomicBool::new(true),
            &crate::job_progress::JobProgress::default()
        )
        .unwrap_err()
        .contains("cancelled")
    );
    for file in ["tone.mp3", "tone-aac.m4a", "tone.flac"] {
        let path = autolight_audio::test_support::fixture(file);
        let source = autolight_audio::audio_import::load_audio(
            &path,
            &crate::job_progress::JobProgress::default(),
        )
        .unwrap();
        let profile = methods::analyze(
            &source,
            &AtomicBool::new(false),
            &crate::job_progress::JobProgress::default(),
        )
        .unwrap();
        let curve = profile
            .derive(methods::Config::default(), None, &AtomicBool::new(false))
            .unwrap();
        assert!((curve.duration() - source.duration_seconds()).abs() < 1e-6);
        assert!(profile.powers().iter().any(|p| *p > 0.001));
    }
}
#[test]
fn replacing_an_imported_wav_keeps_snapshot_energy_valid() {
    let path = std::env::temp_dir().join(format!("autolight-energy-{}.wav", std::process::id()));
    let write = || {
        let mut wav = hound::WavWriter::create(
            &path,
            hound::WavSpec {
                channels: 1,
                sample_rate: 8000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for _ in 0..8000 {
            wav.write_sample(8000_i16).unwrap();
        }
        wav.finalize().unwrap();
    };
    write();
    let source = autolight_audio::audio_import::load_audio(
        &path,
        &crate::job_progress::JobProgress::default(),
    )
    .unwrap();
    assert!(
        methods::analyze(
            &source,
            &AtomicBool::new(false),
            &crate::job_progress::JobProgress::default()
        )
        .is_ok()
    );
    std::fs::remove_file(&path).unwrap();
    write();
    assert!(
        methods::analyze(
            &source,
            &AtomicBool::new(false),
            &crate::job_progress::JobProgress::default()
        )
        .is_ok()
    );
    std::fs::remove_file(path).unwrap();
}
