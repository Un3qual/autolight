use super::*;

#[test]
fn feature_builder_rejects_unsupported_formats_before_processing() {
    for (rate, channels) in [
        (0, 1),
        (1, 1),
        (7999, 1),
        (384001, 2),
        (48000, 0),
        (0, 0),
        (48000, 3),
        (48000, 8),
    ] {
        assert!(FeatureBuilder::new(rate, channels).is_err());
    }
    assert!(FeatureBuilder::new(8000, 1).is_ok());
}

#[test]
fn audit_empty_band_bins_are_merge_identities() {
    let empty = BandBin::default();
    let both = empty.merge(empty);
    assert_eq!(both.energy, [0.0; 3]);
    assert_eq!(both.rms, 0.0);
    let bin = BandBin {
        energy: [0.2, 0.3, 0.4],
        peaks: [0.5; 3],
        rms: 0.7,
        frames: 256,
    };
    for merged in [bin.merge(empty), empty.merge(bin)] {
        assert_eq!(merged.energy, bin.energy);
        assert_eq!(merged.peaks, bin.peaks);
        assert_eq!(merged.rms, bin.rms);
        assert_eq!(merged.frames, bin.frames);
    }
}
fn tone(rate: u32, channels: u16, frequencies: &[f64]) -> Vec<FeatureLevel> {
    let mut builder = FeatureBuilder::new(rate, channels).unwrap();
    for frame in 0..rate {
        let sample = frequencies
            .iter()
            .map(|hz| (std::f64::consts::TAU * hz * f64::from(frame) / f64::from(rate)).sin())
            .sum::<f64>() as f32
            / frequencies.len() as f32;
        for channel in 0..channels {
            builder.add(if channel % 2 == 0 { sample } else { -sample });
        }
    }
    builder.finish()
}
#[test]
fn tones_land_in_their_bands_at_supported_rates() {
    for rate in [8000, 44100, 48000, 96000] {
        for (band, hz) in [80.0, 800.0, f64::from(rate).min(16000.0) * 0.45]
            .into_iter()
            .enumerate()
        {
            let levels = tone(rate, 1, &[hz]);
            let energy = levels.last().unwrap().bins[0].energy;
            for other in 0..3 {
                if band != other {
                    assert!(
                        energy[band] > energy[other] * 8.0,
                        "{rate}/{hz}: {energy:?}"
                    );
                }
            }
        }
    }
}
#[test]
fn opposing_stereo_phase_and_mixtures_preserve_power() {
    let mono = tone(48000, 1, &[80.0, 800.0, 8000.0]);
    let stereo = tone(48000, 2, &[80.0, 800.0, 8000.0]);
    let m = mono.last().unwrap().bins[0];
    let s = stereo.last().unwrap().bins[0];
    for band in 0..3 {
        assert!(m.energy[band] > 0.04);
        assert!((m.energy[band] - s.energy[band]).abs() < 1e-6);
    }
    assert!((m.rms - s.rms).abs() < 1e-6);
}
#[test]
fn tails_weight_power_by_actual_frames() {
    let a = BandBin {
        energy: [1.0, 0.0, 0.0],
        peaks: [1.0, 0.0, 0.0],
        rms: 1.0,
        frames: 256,
    };
    let b = BandBin {
        energy: [0.0; 3],
        peaks: [0.0; 3],
        rms: 0.0,
        frames: 1,
    };
    let merged = a.merge(b);
    assert_eq!(merged.frames, 257);
    assert!((merged.energy[0] - 256.0 / 257.0).abs() < 1e-6);
    assert!((merged.rms - (256.0_f32 / 257.0).sqrt()).abs() < 1e-6);
    assert_eq!(merged.peaks, a.peaks);
    let mut builder = FeatureBuilder::new(48000, 1).unwrap();
    for _ in 0..257 {
        builder.add(0.0);
    }
    let levels = builder.finish();
    assert_eq!(
        levels[0].bins.iter().map(|b| b.frames).collect::<Vec<_>>(),
        [256, 1]
    );
    assert_eq!(levels.last().unwrap().bins[0].energy, [0.0; 3]);
}
#[test]
fn supported_sample_rates_and_extreme_finite_samples_stay_finite() {
    for rate in [8000, 44100, 48000, 96000, 384000] {
        let mut builder = FeatureBuilder::new(rate, 2).unwrap();
        for i in 0..600 {
            builder.add(if i % 2 == 0 { f32::MAX } else { -f32::MAX });
        }
        for level in builder.finish() {
            for b in level.bins {
                assert!(b.rms.is_finite());
                assert!(b.energy.into_iter().chain(b.peaks).all(f32::is_finite));
            }
        }
    }
}
