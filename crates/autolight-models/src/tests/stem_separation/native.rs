use crate::stem_separation::{adapter::Adapter, catalog::Model, spectral::stats};
use std::path::PathBuf;

#[cfg(target_os = "macos")]
#[test]
fn coreml_output_copy_preserves_strided_values_without_per_scalar_property_access() {
    let (_dir, binary) = native_test("stem_coreml");
    let checked = std::process::Command::new(binary).output().unwrap();
    assert!(
        checked.status.success(),
        "{}",
        String::from_utf8_lossy(&checked.stderr)
    );
}

#[cfg(target_os = "macos")]
fn native_test(name: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let binary = dir.path().join(name);
    let compiled = std::process::Command::new("xcrun")
        .args([
            "clang",
            "-O2",
            "-fobjc-arc",
            "-mmacosx-version-min=13.0",
            "-framework",
            "CoreML",
            "-framework",
            "Foundation",
        ])
        .arg(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("native/tests/{name}.m")))
        .arg("-o")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    (dir, binary)
}

#[cfg(target_os = "macos")]
#[test]
fn compiled_models_survive_processes_and_recover_from_deleted_or_corrupt_cache() {
    let (dir, binary) = native_test("stem_cache");
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("native/tests/identity.mlmodel");
    let cached = dir.path().join("models/identity.mlmodelc");
    let run = |source: &std::path::Path, cache: &std::path::Path, mode: &str| {
        let checked = std::process::Command::new(&binary)
            .arg(source)
            .arg(cache)
            .arg(mode)
            .output()
            .unwrap();
        assert!(
            checked.status.success(),
            "{}",
            String::from_utf8_lossy(&checked.stderr)
        );
    };
    run(&source, &cached, "retained");
    let modified = std::fs::metadata(&cached).unwrap().modified().unwrap();
    // No source exists: a fresh process must use the retained compilation.
    run(&dir.path().join("missing.mlmodel"), &cached, "retained");
    assert_eq!(
        std::fs::metadata(&cached).unwrap().modified().unwrap(),
        modified
    );
    std::fs::remove_dir_all(&cached).unwrap();
    run(&source, &cached, "retained");
    std::fs::remove_dir_all(&cached).unwrap();
    std::fs::create_dir_all(&cached).unwrap();
    std::fs::write(cached.join("invalid"), "corrupted cache").unwrap();
    run(&source, &cached, "retained");
    std::fs::remove_dir_all(&cached).unwrap();
    std::thread::scope(|threads| {
        threads.spawn(|| run(&source, &cached, "retained"));
        threads.spawn(|| run(&source, &cached, "retained"));
    });
    run(
        &source,
        &dir.path().join("models/guarded.mlmodelc"),
        "guard",
    );
    // A file where the parent directory belongs prevents cache writes even as root.
    let blocked = dir.path().join("blocked");
    std::fs::write(&blocked, "not a directory").unwrap();
    run(&source, &blocked.join("identity.mlmodelc"), "temporary");
}

#[test]
#[ignore = "requires prepared reference music/checkpoints; no timing measurements"]
fn native_checkpoints_preserve_reference_waveforms() {
    let root = PathBuf::from(
        std::env::var_os("AUTOLIGHT_STEM_REFERENCE").expect("AUTOLIGHT_STEM_REFERENCE"),
    );
    let mut tracks = std::fs::read_dir(root.join("decoded"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect::<Vec<_>>();
    tracks.sort();
    let path = &tracks[0];
    let reader = hound::WavReader::open(path.join("mixture.wav")).unwrap();
    let input = reader
        .into_samples::<f32>()
        .map(Result::unwrap)
        .collect::<Vec<_>>();
    let frames = input.len() / 2;
    let mono = input
        .chunks_exact(2)
        .map(|f| (f[0] + f[1]) * 0.5)
        .collect::<Vec<_>>();
    let (mean, std) = stats(&mono);
    for model in models() {
        let mut adapter = Adapter::load(model, &root.join("models"), &|| Ok(()), None).unwrap();
        let mut padded = input.clone();
        padded.resize(model.chunk() * 2, 0.0);
        let mut stems = Vec::new();
        adapter
            .infer(&padded, frames, mean, std, &mut stems)
            .unwrap();
        for (definition, output) in model.stems().iter().zip(stems) {
            let reference = hound::WavReader::open(
                root.join("results")
                    .join(format!("{}-cpu", model.file()))
                    .join(path.file_name().unwrap())
                    .join(format!("{}.wav", definition.id)),
            )
            .unwrap()
            .into_samples::<f32>()
            .map(Result::unwrap)
            .collect::<Vec<_>>();
            assert_eq!(reference.len(), frames * 2);
            let actual = &output[..reference.len()];
            let max = actual
                .iter()
                .zip(&reference)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0_f32, f32::max);
            let dot = actual
                .iter()
                .zip(&reference)
                .map(|(&a, &b)| f64::from(a) * f64::from(b))
                .sum::<f64>();
            let aa = actual.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>();
            let bb = reference.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>();
            let correlation = dot / (aa * bb).sqrt();
            eprintln!(
                "{} {}: maximum error={max}, correlation={correlation}",
                model.name(),
                definition.id
            );
            assert!(
                max < 0.005 && correlation > 0.9999,
                "{} {} conversion mismatch",
                model.name(),
                definition.id
            );
        }
    }
}

#[test]
#[ignore = "requires full streaming reference waveforms and native model resources"]
fn complete_song_chunks_preserve_reference_waveforms() {
    use autolight_audio::job_progress::JobProgress;
    use std::sync::atomic::AtomicBool;
    let root = PathBuf::from(
        std::env::var_os("AUTOLIGHT_STEM_REFERENCE").expect("AUTOLIGHT_STEM_REFERENCE"),
    );
    let source = autolight_audio::audio_import::load_audio(
        &root.join("stream-input.wav"),
        &JobProgress::default(),
    )
    .unwrap();
    for model in models() {
        let output = crate::stem_separation::separate(
            &source,
            model,
            &AtomicBool::new(false),
            &JobProgress::default(),
        )
        .unwrap();
        for stem in &output.stems {
            assert_eq!(
                (
                    stem.source.frames,
                    stem.source.sample_rate,
                    stem.source.channels
                ),
                (source.frames, source.sample_rate, source.channels)
            );
            let actual =
                hound::WavReader::new(std::io::BufReader::new(stem.source.open_audio().unwrap()))
                    .unwrap()
                    .into_samples::<f32>()
                    .map(Result::unwrap)
                    .collect::<Vec<_>>();
            let native = root.join("stream-native").join(model.file());
            std::fs::create_dir_all(&native).unwrap();
            std::fs::copy(
                stem.source.audio_path(),
                native.join(format!("{}.wav", stem.id)),
            )
            .unwrap();
            let expected = hound::WavReader::open(
                root.join("stream-reference")
                    .join(model.file())
                    .join(format!("{}.wav", stem.id)),
            )
            .unwrap()
            .into_samples::<f32>()
            .map(Result::unwrap)
            .collect::<Vec<_>>();
            assert_eq!(actual.len(), expected.len());
            let max = actual
                .iter()
                .zip(&expected)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0_f32, f32::max);
            let dot = actual
                .iter()
                .zip(&expected)
                .map(|(&a, &b)| f64::from(a) * f64::from(b))
                .sum::<f64>();
            let aa = actual.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>();
            let bb = expected.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>();
            let correlation = dot / (aa * bb).sqrt();
            eprintln!(
                "stream {} {}: maximum error={max}, correlation={correlation}",
                model.name(),
                stem.id
            );
            assert!(
                max < 0.005 && correlation > 0.9999,
                "{} {} streaming mismatch",
                model.name(),
                stem.id
            );
        }
    }
}

fn models() -> Vec<Model> {
    match std::env::var("AUTOLIGHT_STEM_CHECK_MODEL") {
        Ok(name) => vec![
            Model::ALL
                .into_iter()
                .find(|m| m.file() == name)
                .expect("known validation model"),
        ],
        Err(_) => Model::ALL.to_vec(),
    }
}

#[cfg(target_os = "macos")]
#[test]
fn startup_cancellation_stops_before_loading_and_while_waiting_for_cache_lock() {
    let (dir, binary) = native_test("stem_cancel");
    let output = std::process::Command::new(binary)
        .arg(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("native/tests/identity.mlmodel"))
        .arg(dir.path().join("models/identity.mlmodelc"))
        .output()
        .unwrap();
    eprintln!("{}", String::from_utf8_lossy(&output.stderr));
    assert!(output.status.success());
}

#[test]
#[ignore = "requires installed native model resources"]
fn inference_permit_is_released_before_output_finalization() {
    use autolight_audio::job_progress::JobProgress;
    use std::{cell::Cell, sync::TryLockError};
    let (_dir, source) = autolight_audio::test_support::pcm_fixture(2, 32);
    let progress = JobProgress::default();
    let observed = Cell::new(false);
    let trace = crate::stem_separation::Trace::default();
    let output = crate::stem_separation::separate_with(
        &source,
        Model::ScnetSmall,
        || {
            if trace.snapshot().phase == "Finalization" {
                observed.set(true);
                match super::INFERENCE.try_lock() {
                    Ok(_) => (),
                    Err(TryLockError::WouldBlock) => {
                        return Err("inference permit held during finalization".into());
                    }
                    Err(e) => panic!("{e}"),
                }
            }
            Ok(())
        },
        &progress,
        Some(&trace),
    )
    .unwrap();
    assert!(observed.get());
    let timing = trace.snapshot();
    assert_eq!((timing.chunks_done, timing.chunks_total), (1, 1));
    assert_eq!(timing.phase, "Ready");
    assert!(timing.runtime.is_some());
    for stage in [
        "Model queue",
        "Resources",
        "Model setup",
        "Preparation",
        "Chunks",
        "Finalization",
    ] {
        assert!(timing.stages_ms.contains_key(stage), "missing {stage}");
    }
    assert_eq!(output.stems.len(), 4);
    assert!(output.stems.iter().all(|s| s.source.frames == 32));
}
