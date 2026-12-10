use super::*;
fn signal(db: f32) -> Arc<SpectrumReading> {
    Arc::new(SpectrumReading {
        generation: 1,
        sample_rate: 48000,
        frequencies_hz: vec![100.0, 1000.0, 10000.0],
        bins_dbfs: vec![db; 3],
    })
}
fn key() -> Key {
    Key {
        source: Some(crate::processing::inputs::audio::SourceKey {
            track: 1,
            provider: crate::processing::inputs::audio::AudioInput::Original,
            generation: 1,
        }),
        seek: 1,
        paired: true,
        audition: None,
        resolution: Resolution::Fast,
        window: WindowFunction::Hann,
        smoothing: 20,
    }
}
#[test]
fn pause_fade_only_lowers_bins_and_preserves_measured_peaks() {
    let mut reading = (*signal(-20.0)).clone();
    reading.bins_dbfs = vec![-20.0, -100.0, -140.0];
    let reading = Arc::new(reading);
    let mut state = Inspection {
        hold: true,
        ..Default::default()
    };
    state.refresh(key(), (Some(reading.clone()), None));
    let faded = reading.faded(0.016).unwrap();
    let (live, peaks) = state.refresh(key(), (Some(faded), None));
    let live = live.0.unwrap();
    for (actual, expected) in live.bins_dbfs.iter().zip([-21.92, -101.92, -140.0]) {
        assert!((actual - expected).abs() < 0.001, "{actual} != {expected}");
    }
    assert_eq!(peaks.0.unwrap().bins_dbfs, reading.bins_dbfs);
    assert!(live.faded(2.0).is_none());
}
#[test]
fn freeze_and_peak_hold_track_actual_readings_and_clear_on_seek() {
    let mut state = Inspection {
        hold: true,
        ..Default::default()
    };
    state.refresh(key(), (Some(signal(-20.0)), Some(signal(-30.0))));
    state.frozen = true;
    let (live, peaks) = state.refresh(key(), (Some(signal(-5.0)), Some(signal(-10.0))));
    assert_eq!(live.0.unwrap().bins_dbfs[0], -20.0);
    assert_eq!(peaks.1.unwrap().bins_dbfs[0], -30.0);
    state.frozen = false;
    state.refresh(key(), (Some(signal(-5.0)), Some(signal(-40.0))));
    let (_, peaks) = state.refresh(key(), (None, None));
    assert_eq!(peaks.0.unwrap().bins_dbfs[0], -5.0);
    assert_eq!(peaks.1.unwrap().bins_dbfs[0], -30.0);
    state.frozen = true;
    let (live, peaks) = state.refresh(Key { seek: 2, ..key() }, (None, None));
    assert!(!state.frozen);
    assert!(live.0.is_none() && peaks.0.is_none());
}
#[test]
fn display_tilt_and_range_leave_measured_db_unchanged() {
    let reading = signal(-60.0);
    let settings = Settings {
        range_db: 120,
        tilt_half_db: 6,
        ..Settings::default()
    };
    assert!((y(settings, 2000.0, -60.0) - 69.0 / 120.0).abs() < 1e-6);
    assert_eq!(db_at(&reading, 2000.0), Some(-60.0));
    let settings = Settings {
        tilt_half_db: 0,
        ..settings
    };
    assert!(y(settings, 2000.0, -120.0) > 0.99);
}

#[test]
fn audition_change_clears_frozen_and_held_normal_output() {
    let mut state = Inspection {
        frozen: false,
        hold: true,
        ..Inspection::default()
    };
    state.refresh(key(), (Some(signal(-10.0)), Some(signal(-10.0))));
    state.frozen = true;
    let mut audition = key();
    audition.audition = Some(crate::processing::eq::settings::BandId(1));
    let (live, peaks) = state.refresh(audition, (Some(signal(-40.0)), Some(signal(-40.0))));
    assert!(!state.frozen);
    assert_eq!(live.1.unwrap().bins_dbfs, vec![-40.0; 3]);
    assert_eq!(peaks.1.unwrap().bins_dbfs, vec![-40.0; 3]);
}
