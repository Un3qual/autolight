use super::*;
use crate::{
    eq::settings::{BandKind, EqSettings},
    test_support::AudioFixture,
};

#[test]
fn source_spectrum_band_edits_fall_quickly_then_restore_normal_release() {
    let source = AudioFixture::new(48000, 2, 144000, |frame, _| {
        // A brief input dip during the edit checks that only output release speeds up.
        let amplitude = if (52800..60000).contains(&frame) || frame >= 72000 {
            0.025
        } else {
            0.25
        };
        (std::f32::consts::TAU * 937.5 * frame as f32 / 48000.0).sin() * amplitude
    });
    let mut eq = EqSettings {
        bands: vec![],
        next_band_id: 1,
    };
    eq.add_band(BandKind::Bell, 937.5, 48000).unwrap();
    let initial = eq.compile(48000).unwrap();
    let display = Settings {
        release_ms: 2000,
        ..Settings::default()
    };
    let mut analyzer = SourceAnalyzer::new(source.source.clone(), &initial).unwrap();
    let peak = |reading: &Option<Arc<SpectrumReading>>| {
        reading
            .as_ref()
            .unwrap()
            .bins_dbfs
            .iter()
            .copied()
            .fold(-140.0, f32::max)
    };
    let (pre, post) = analyzer
        .read_at(1.0, 1, &initial, display, Duration::from_millis(25))
        .unwrap();
    let (before_pre, before_post) = (peak(&pre), peak(&post));
    eq.bands[0].gain_millidb = -24000;
    let changed = eq.compile(48000).unwrap();
    let mut pair = (None, None);
    for tick in 1..=6 {
        pair = analyzer
            .read_at(
                1.0 + tick as f64 * 0.025,
                1,
                &changed,
                display,
                Duration::from_millis(25),
            )
            .unwrap();
    }
    let (edited_pre, edited_post) = (peak(&pair.0), peak(&pair.1));
    assert!(
        before_post - edited_post > 18.0,
        "Edited output must settle without the 2 s release: {before_post} -> {edited_post}"
    );
    assert!((edited_pre - before_pre).abs() < 0.1);
    // Repeated reads with the same target must not keep the edit response active.
    for tick in 7..=20 {
        pair = analyzer
            .read_at(
                1.0 + tick as f64 * 0.025,
                1,
                &changed,
                display,
                Duration::from_millis(25),
            )
            .unwrap();
    }
    let (steady_pre, steady_post) = (peak(&pair.0), peak(&pair.1));
    for tick in 21..=26 {
        pair = analyzer
            .read_at(
                1.0 + tick as f64 * 0.025,
                1,
                &changed,
                display,
                Duration::from_millis(25),
            )
            .unwrap();
    }
    let (natural_pre, natural_post) = (peak(&pair.0), peak(&pair.1));
    assert!((steady_pre - natural_pre).abs() < 1.0);
    assert!((steady_post - natural_post).abs() < 1.0);
}

#[test]
fn source_spectrum_measures_its_pcm_and_actual_eq_output() {
    let source = AudioFixture::new(48000, 2, 96000, |frame, channel| {
        let value = (std::f32::consts::TAU * 937.5 * frame as f32 / 48000.0).sin() * 0.25;
        if channel == 0 { value } else { -value }
    });
    let mut settings = EqSettings {
        bands: vec![],
        next_band_id: 1,
    };
    settings.add_band(BandKind::Bell, 937.5, 48000).unwrap();
    settings.bands[0].gain_millidb = -12000;
    let plan = settings.compile(48000).unwrap();
    let mut analyzer = SourceAnalyzer::new(source.source.clone(), &plan).unwrap();
    let (pre, post) = analyzer
        .read_at(
            1.0,
            1,
            &plan,
            Settings::default(),
            Duration::from_millis(17),
        )
        .unwrap();
    let (pre, post) = (pre.unwrap(), post.unwrap());
    let peak = |reading: &SpectrumReading| reading.bins_dbfs.iter().copied().fold(-140.0, f32::max);
    assert!((peak(&pre) + 12.04).abs() < 0.3);
    assert!((peak(&pre) - peak(&post) - 12.0).abs() < 0.3);
    assert_eq!(pre.generation, post.generation);
}

#[test]
fn source_spectrum_seeks_reset_history_and_reject_changed_pcm() {
    let source = AudioFixture::new(48000, 1, 96000, |frame, _| {
        if frame < 48000 {
            (std::f32::consts::TAU * 937.5 * frame as f32 / 48000.0).sin() * 0.25
        } else {
            0.0
        }
    });
    let plan = EqSettings {
        bands: vec![],
        next_band_id: 1,
    }
    .compile(48000)
    .unwrap();
    let mut analyzer = SourceAnalyzer::new(source.source.clone(), &plan).unwrap();
    let (pre, _) = analyzer
        .read_at(
            0.5,
            1,
            &plan,
            Settings::default(),
            Duration::from_millis(17),
        )
        .unwrap();
    let pre = pre.unwrap();
    assert!(pre.bins_dbfs.iter().any(|db| *db > -20.0));
    let (quiet, _) = analyzer
        .read_at(
            1.75,
            2,
            &plan,
            Settings::default(),
            Duration::from_millis(17),
        )
        .unwrap();
    let quiet = quiet.unwrap();
    assert_ne!(quiet.generation, pre.generation);
    assert!(quiet.bins_dbfs.iter().all(|db| *db <= -139.0));
    std::fs::OpenOptions::new()
        .write(true)
        .open(source.source.audio_path())
        .unwrap()
        .set_len(44)
        .unwrap();
    assert!(
        analyzer
            .read_at(
                1.8,
                2,
                &plan,
                Settings::default(),
                Duration::from_millis(17)
            )
            .is_err()
    );
}
