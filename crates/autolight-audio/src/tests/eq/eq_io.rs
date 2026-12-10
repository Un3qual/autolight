use crate::{
    eq::{dsp::Processor, render::render, settings::EqSettings},
    test_support::pcm_fixture as fixture,
};
use std::sync::atomic::AtomicBool;
#[test]
fn eq_io_matches_static_processor_and_cleans_up() {
    for frames in [1, 8193] {
        let (_dir, source) = fixture(2, frames);
        let settings = EqSettings::default();
        let mut expected = hound::WavReader::new(source.open_audio().unwrap())
            .unwrap()
            .samples::<f32>()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        Processor::new(&settings.compile(48000).unwrap(), 2)
            .unwrap()
            .process_interleaved(&mut expected)
            .unwrap();
        let mut progress = Vec::new();
        let output = render(
            &source,
            &settings,
            &AtomicBool::new(false),
            |done, total| progress.push((done, total)),
        )
        .unwrap();
        assert_eq!(output.path, source.path);
        assert_eq!(output.frames, source.frames);
        assert_eq!(output.sample_rate, source.sample_rate);
        assert_eq!(output.channels, 2);
        assert_eq!(progress.last(), Some(&(frames as u64, frames as u64)));
        assert!(progress.windows(2).all(|w| w[0].0 <= w[1].0));
        std::fs::remove_file(&source.path).unwrap();
        let after_removal = render(&source, &settings, &AtomicBool::new(false), |_, _| {}).unwrap();
        assert!(after_removal.open_audio().is_ok());
        let actual = hound::WavReader::new(output.open_audio().unwrap())
            .unwrap()
            .samples::<f32>()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(actual, expected);
        let path = output.audio_path().to_path_buf();
        assert!(path.exists());
        drop(output);
        assert!(!path.exists());
        assert!(render(&source, &settings, &AtomicBool::new(true), |_, _| {}).is_err());
        let cancel = AtomicBool::new(false);
        assert!(
            render(&source, &settings, &cancel, |_, _| cancel
                .store(true, std::sync::atomic::Ordering::Relaxed))
            .is_err()
        );
    }
}

#[test]
fn eq_io_rejects_invalid_domains_and_samples() {
    for malformed in 0..4 {
        let (_dir, mut source) = fixture(2, 8193);
        if malformed < 3 {
            let mut bytes = std::fs::read(source.audio_path()).unwrap();
            let len = bytes.len();
            if malformed == 0 {
                bytes.truncate(len - 4);
            } else {
                bytes[len - 4..].copy_from_slice(&f32::NAN.to_le_bytes());
            }
            std::fs::write(source.audio_path(), bytes).unwrap();
            if malformed < 2 {
                crate::test_support::restamp_pcm(&mut source);
            }
        } else {
            source.frames = u64::MAX;
        }
        assert!(
            render(
                &source,
                &EqSettings::default(),
                &AtomicBool::new(false),
                |_, _| {}
            )
            .is_err()
        );
    }
}
