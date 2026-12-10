use crate::hpss::{
    Component, Settings, Width,
    io::{validate_size, write_source},
    separate,
};
use autolight_audio::test_support as fixture;
use std::{
    fs,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[test]
fn separation_is_readable_aligned_stereo_and_owned() {
    let (_directory, source) = fixture::pcm_fixture(2, 1601);
    fs::remove_file(&source.path).unwrap();
    let output = separate(
        &source,
        Component::Harmonic,
        Settings {
            time: Width::Short,
            frequency: Width::Long,
        },
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    assert_eq!(
        (output.frames, output.channels, output.sample_rate),
        (1601, 2, 48000)
    );
    assert_eq!(output.path, source.path);
    let reader =
        hound::WavReader::new(std::io::BufReader::new(output.open_audio().unwrap())).unwrap();
    let values: Vec<_> = reader.into_samples::<f32>().map(Result::unwrap).collect();
    assert_eq!(values.len(), 3202);
    assert!(values.iter().any(|v| v.abs() > 0.1));
    for frame in values.chunks_exact(2) {
        assert!((frame[0] + frame[1]).abs() < 1e-6);
    }
    let path = output.audio_path().to_owned();
    let owner = Arc::clone(&output);
    drop(output);
    assert!(path.exists());
    drop(owner);
    assert!(!path.exists());
}
#[test]
fn cancellation_removes_a_partially_written_cache() {
    let (directory, source) = fixture::pcm_fixture(1, 8193);
    let cache = tempfile::NamedTempFile::new_in(directory.path()).unwrap();
    let path = cache.path().to_owned();
    let cancel = AtomicBool::new(false);
    let mut reached = 0;
    let result = write_source(
        &source,
        Component::Harmonic,
        Settings::default(),
        &cancel,
        cache,
        |frames| {
            reached = frames;
            if frames > 0 {
                cancel.store(true, Ordering::Relaxed);
            }
        },
    );
    assert!(result.is_err());
    assert!(reached > 0);
    assert!(!path.exists());
}
#[test]
fn output_size_is_checked_without_allocating_audio() {
    assert!(validate_size(0, 2).is_err());
    assert!(validate_size(1, 0).is_err());
    assert!(validate_size(u64::MAX, 2).is_err());
    assert!(validate_size(u64::from(u32::MAX) / 4, 2).is_err());
    assert!(validate_size(8193, 2).is_ok());
}
#[test]
fn pcm_snapshot_changes_are_rejected() {
    let (_directory, source) = fixture::pcm_fixture(1, 8193);
    fs::write(source.audio_path(), b"changed").unwrap();
    assert!(
        separate(
            &source,
            Component::Harmonic,
            Settings::default(),
            &AtomicBool::new(false),
            |_| {}
        )
        .is_err()
    );
}
#[test]
fn malformed_pcm_removes_the_cache() {
    for nonfinite in [false, true] {
        let (directory, mut source) = fixture::pcm_fixture(1, 8193);
        let mut bytes = fs::read(source.audio_path()).unwrap();
        if nonfinite {
            let size = bytes.len();
            bytes[size - 4..].copy_from_slice(&f32::NAN.to_le_bytes());
        } else {
            bytes.truncate(bytes.len() - 4);
        }
        fs::write(source.audio_path(), bytes).unwrap();
        fixture::restamp_pcm(&mut source);
        let cache = tempfile::NamedTempFile::new_in(directory.path()).unwrap();
        let path = cache.path().to_owned();
        assert!(
            write_source(
                &source,
                Component::Harmonic,
                Settings::default(),
                &AtomicBool::new(false),
                cache,
                |_| {}
            )
            .is_err()
        );
        assert!(!path.exists());
    }
}
#[test]
fn compressed_input_remains_readable_after_its_decode_cache_is_released() {
    let path = autolight_audio::test_support::fixture("tone.mp3");
    let source = autolight_audio::audio_import::load_audio(
        &path,
        &crate::job_progress::JobProgress::default(),
    )
    .unwrap();
    let output = separate(
        &source,
        Component::Percussive,
        Settings::default(),
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    let decoded = source.audio_path().to_owned();
    drop(source);
    assert!(!decoded.exists());
    assert!(output.open_audio().is_ok());
}
