use super::analyze;
use crate::event_detection::AdaptivePeakSettings as Settings;
use std::sync::atomic::AtomicBool;
#[test]
fn cancellation_precedes_file_access_and_changed_pcm_is_rejected() {
    let source = crate::test_support::source("missing.wav");
    assert!(
        analyze(
            &source,
            &AtomicBool::new(true),
            &crate::job_progress::JobProgress::default()
        )
        .unwrap_err()
        .contains("cancelled")
    );
    let path = std::env::temp_dir().join(format!("autolight-onset-{}.wav", std::process::id()));
    let write = || {
        let mut wav = hound::WavWriter::create(
            &path,
            hound::WavSpec {
                channels: 1,
                sample_rate: 44100,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for i in 0..44100 {
            wav.write_sample(if i == 22050 { 16000_i16 } else { 0 })
                .unwrap();
        }
        wav.finalize().unwrap();
    };
    write();
    let source = autolight_audio::audio_import::load_audio(
        &path,
        &crate::job_progress::JobProgress::default(),
    )
    .unwrap();
    let curve = analyze(
        &source,
        &AtomicBool::new(false),
        &crate::job_progress::JobProgress::default(),
    )
    .unwrap();
    let events = crate::event_detection::dsp::detect(
        &curve,
        crate::event_detection::DetectorSettings::AdaptivePeaks(Settings::default()),
        &AtomicBool::new(false),
        &crate::job_progress::JobProgress::default(),
    )
    .unwrap()
    .times()
    .to_vec();
    assert_eq!(events.len(), 1);
    assert!((events[0] - 0.5).abs() < 0.03);
    std::fs::write(source.audio_path(), b"changed PCM").unwrap();
    assert!(
        analyze(
            &source,
            &AtomicBool::new(false),
            &crate::job_progress::JobProgress::default()
        )
        .unwrap_err()
        .contains("changed")
    );
    std::fs::remove_file(path).unwrap();
}
