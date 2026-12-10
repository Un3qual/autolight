use super::*;

#[test]
#[ignore = "paired release PCM resampling probe"]
fn pcm_resample_timing() {
    use std::hash::{DefaultHasher, Hash, Hasher};
    for rate in [48000, 22051] {
        let frames = rate as usize * 8 + 7;
        let samples = (0..frames)
            .flat_map(|i| [tone(i as f64 / f64::from(rate), 211.0), 0.25])
            .collect::<Vec<_>>();
        let convert = || {
            let cancel = AtomicBool::new(false);
            let mut stream = Stream::new(rate, 2, frames as f64 / f64::from(rate)).unwrap();
            for chunk in samples.chunks(1703) {
                stream.push(chunk, &cancel).unwrap();
            }
            stream.finish_pcm(&cancel).unwrap()
        };
        let output = convert();
        let mut digest = DefaultHasher::new();
        output.iter().for_each(|s| s.to_bits().hash(&mut digest));
        let started = std::time::Instant::now();
        for _ in 0..20 {
            std::hint::black_box(convert());
        }
        eprintln!(
            "PCM_PROBE sonara-{rate} ns={} length={} hash={:016x}",
            started.elapsed().as_nanos() / 20,
            output.len(),
            digest.finish()
        );
    }
}

fn collect(rate: u32, channels: u16, seconds: f64, sample: impl Fn(f64, u16) -> f32) -> Stream {
    let mut stream = Stream::new(rate, channels, seconds).unwrap();
    let cancel = AtomicBool::new(false);
    let mut chunk = Vec::with_capacity(1024);
    for frame in 0..(seconds * f64::from(rate)).round() as usize {
        for channel in 0..channels {
            chunk.push(sample(frame as f64 / f64::from(rate), channel));
            // Split within channel frames to exercise arbitrary decoder chunk boundaries.
            if chunk.len() == 1023 {
                stream.push(&chunk, &cancel).unwrap();
                chunk.clear();
            }
        }
    }
    stream.push(&chunk, &cancel).unwrap();
    stream
}

fn tone(time: f64, frequency: f64) -> f32 {
    (std::f64::consts::TAU * frequency * time).sin() as f32
}

fn impulse_pcm(rate: u32, frames: usize, impulse: usize, chunk_size: usize) -> Vec<f32> {
    let mut stream = Stream::new(rate, 1, frames as f64 / f64::from(rate)).unwrap();
    let cancel = AtomicBool::new(false);
    let samples: Vec<_> = (0..frames)
        .map(|frame| if frame == impulse { 1.0 } else { 0.0 })
        .collect();
    for chunk in samples.chunks(chunk_size) {
        stream.push(chunk, &cancel).unwrap();
    }
    stream.finish_pcm(&cancel).unwrap()
}

fn assert_impulse_time(pcm: &[f32], rate: u32, frames: usize, impulse: usize) {
    assert_eq!(
        pcm.len(),
        (frames as f64 * f64::from(RATE) / f64::from(rate)).round() as usize,
        "rate={rate}, frames={frames}"
    );
    let (peak, amplitude) = pcm
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a.abs().total_cmp(&b.abs()))
        .unwrap();
    let source_time = impulse as f64 / f64::from(rate);
    let peak_time = peak as f64 / f64::from(RATE);
    assert!(
        (peak_time - source_time).abs() <= 1.0 / f64::from(RATE) + 1e-12,
        "rate={rate}, source={source_time}, peak={peak_time}, amplitude={amplitude}"
    );
    assert!(
        amplitude.abs() > 0.01 * (RATE as f32 / rate as f32).min(1.0),
        "rate={rate}, missing impulse at {source_time}: amplitude={amplitude}"
    );
}

#[test]
fn pcm_first_impulse_keeps_its_source_time_at_native_standard_and_coprime_rates() {
    for rate in [
        8000, 16000, 22050, 44100, 48000, 96000, 384000, 22051, 383999,
    ] {
        let frames = rate as usize * 16 + rate as usize * 6 / 10 + 7;
        let pcm = impulse_pcm(rate, frames, 0, 733);
        assert_impulse_time(&pcm, rate, frames, 0);
    }
}

#[test]
fn pcm_odd_44100_frame_count_rounds_half_a_target_frame_up() {
    assert_eq!(impulse_pcm(44100, 732067, 0, 733).len(), 366034);
}

#[test]
fn pcm_near_eof_impulse_survives_at_native_standard_and_coprime_rates() {
    for rate in [
        8000, 16000, 22050, 44100, 48000, 96000, 384000, 22051, 383999,
    ] {
        let frames = rate as usize * 16 + rate as usize * 9 / 10 + 7;
        let impulse = frames - 1 - rate as usize / 500;
        let pcm = impulse_pcm(rate, frames, impulse, 733);
        assert_impulse_time(&pcm, rate, frames, impulse);
    }
}

#[test]
fn pcm_coprime_flush_covers_odd_durations_after_delay_compensation() {
    for rate in [22051, 383999] {
        let frames = rate as usize * 16 + rate as usize * 6 / 10 + 7;
        let impulse = frames - 1 - rate as usize / 500;
        let pcm = impulse_pcm(rate, frames, impulse, 1024);
        assert_impulse_time(&pcm, rate, frames, impulse);
    }
}

#[test]
fn pcm_chunk_splits_within_stereo_frames_do_not_change_the_signal() {
    let cancel = AtomicBool::new(false);
    let samples: Vec<_> = (0..6001)
        .flat_map(|frame| [tone(frame as f64 / 48000.0, 200.0), 0.0])
        .collect();
    let pcm = |chunk_size| {
        let mut stream = Stream::new(48000, 2, 6001.0 / 48000.0).unwrap();
        for chunk in samples.chunks(chunk_size) {
            stream.push(chunk, &cancel).unwrap();
        }
        stream.finish_pcm(&cancel).unwrap()
    };
    assert_eq!(pcm(733), pcm(2048));
}

#[test]
fn pcm_empty_single_frame_and_exact_block_eof_are_collected() {
    for (rate, single_frame_length) in [(8000, 3), (22050, 1), (48000, 0), (22051, 1)] {
        assert!(impulse_pcm(rate, 0, 0, 733).is_empty());
        let single_frame = impulse_pcm(rate, 1, 0, 733);
        assert_eq!(single_frame.len(), single_frame_length);
        if single_frame_length != 0 {
            assert_impulse_time(&single_frame, rate, 1, 0);
        }
        for frames in [1024, 1025] {
            let pcm = impulse_pcm(rate, frames, frames - 1, 733);
            assert_impulse_time(&pcm, rate, frames, frames - 1);
        }
    }
}

#[test]
fn pcm_cancellation_precedes_eof_resampling() {
    let stream = collect(22051, 1, 1.0, |_, _| 0.0);
    assert!(
        stream
            .finish_pcm(&AtomicBool::new(true))
            .unwrap_err()
            .contains("cancelled")
    );
}

#[test]
fn native_sonara_recovers_controlled_changes() {
    let stream = collect(22050, 1, 120.0, |time, _| {
        if (30.0..90.0).contains(&time) {
            0.5 * (tone(time, 200.0) + tone(time, 1500.0) + tone(time, 4000.0))
        } else {
            0.04 * tone(time, 200.0)
        }
    });
    let boundaries = stream.finish(&AtomicBool::new(false)).unwrap();
    for target in [30.0, 90.0] {
        assert!(
            boundaries.iter().any(|time| (time - target).abs() < 4.0),
            "expected native boundary near {target}, got {boundaries:?}"
        );
    }
    assert!(boundaries.len() <= 11);
    assert!(boundaries.iter().all(|time| (8.0..=112.0).contains(time)));
    assert!(boundaries.windows(2).all(|pair| pair[1] - pair[0] >= 8.0));
}

#[test]
fn native_silence_and_short_audio_have_no_interior_boundaries() {
    for seconds in [4.0, 24.0] {
        let stream = collect(22050, 1, seconds, |_, _| 0.0);
        assert!(stream.finish(&AtomicBool::new(false)).unwrap().is_empty());
    }
}

#[test]
fn cancellation_precedes_push_and_native_analysis() {
    let cancel = AtomicBool::new(true);
    let mut stream = Stream::new(22050, 1, 1.0).unwrap();
    assert!(
        stream
            .push(&[0.0], &cancel)
            .unwrap_err()
            .contains("cancelled")
    );
    assert!(stream.finish(&cancel).unwrap_err().contains("cancelled"));
}

#[test]
fn stream_metadata_and_duration_limit_are_validated_before_allocation() {
    for (rate, channels, duration) in [
        (0, 1, 1.0),
        (7999, 1, 1.0),
        (384001, 1, 1.0),
        (22050, 0, 1.0),
        (22050, 3, 1.0),
        (22050, 1, -1.0),
        (22050, 1, f64::NAN),
        (22050, 1, f64::INFINITY),
        (22050, 1, 600.0001),
    ] {
        assert!(Stream::new(rate, channels, duration).is_err());
    }
    assert!(Stream::new(22050, 1, 600.0).is_ok());
}

#[test]
fn nonfinite_samples_in_every_channel_and_incomplete_audio_are_rejected() {
    let cancel = AtomicBool::new(false);
    for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut stream = Stream::new(22050, 2, 1.0).unwrap();
        assert!(stream.push(&[0.0, invalid], &cancel).is_err());
    }
    let mut incomplete_frame = Stream::new(22050, 2, 1.0).unwrap();
    incomplete_frame.push(&[0.0], &cancel).unwrap();
    assert!(incomplete_frame.finish(&cancel).is_err());
    assert!(Stream::new(22050, 1, 1.0).unwrap().finish(&cancel).is_err());
    let mut longer_than_metadata = Stream::new(8000, 1, 1.0 / 8000.0).unwrap();
    assert!(longer_than_metadata.push(&[0.0, 0.0], &cancel).is_err());
}

#[test]
fn resampling_covers_the_source_without_publishing_padding() {
    for rate in [8000, 16000, 44100, 48000, 384000, 22051] {
        let stream = collect(rate, 2, 16.0001, |_, _| 0.0);
        assert!(
            stream.finish(&AtomicBool::new(false)).unwrap().is_empty(),
            "silent {rate} Hz source must not gain a boundary"
        );
    }
}

#[test]
fn shared_stereo_pcm_is_mean_downmixed_like_native_sonara() {
    let mut stream = collect(22050, 2, 1.0, |time, channel| {
        if channel == 0 {
            0.5 * tone(time, 200.0)
        } else {
            0.1 * tone(time, 200.0)
        }
    });
    stream.process_pending(&AtomicBool::new(false)).unwrap();
    assert_eq!(stream.mono.len(), 22050);
    for (frame, sample) in stream.mono.iter().enumerate() {
        let expected = 0.3 * tone(frame as f64 / 22050.0, 200.0);
        assert!((sample - expected).abs() < 1e-7);
    }
    let opposite_phase = collect(22050, 2, 24.0, |time, channel| {
        let value = tone(time, 200.0);
        if channel == 0 { value } else { -value }
    });
    assert!(
        opposite_phase
            .finish(&AtomicBool::new(false))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn resampled_native_sonara_recovers_controlled_changes() {
    let stream = collect(48000, 2, 60.0, |time, _| {
        if (20.0..40.0).contains(&time) {
            0.3 * (tone(time, 200.0) + tone(time, 1500.0) + tone(time, 4000.0))
        } else {
            0.04 * tone(time, 200.0)
        }
    });
    let boundaries = stream.finish(&AtomicBool::new(false)).unwrap();
    for target in [20.0, 40.0] {
        assert!(
            boundaries.iter().any(|time| (time - target).abs() < 4.0),
            "expected resampled native boundary near {target}, got {boundaries:?}"
        );
    }
}
