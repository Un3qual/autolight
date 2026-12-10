use super::*;
use crate::processing::eq::settings::BandId;
use crate::processing::eq::spectrum::{Settings, SpectrumReading};

fn reading() -> Arc<SpectrumReading> {
    Arc::new(SpectrumReading {
        generation: 1,
        sample_rate: 48000,
        frequencies_hz: (0..1024)
            .map(|i| 20.0 * 1000.0_f32.powf(i as f32 / 1023.0))
            .collect(),
        bins_dbfs: (0..1024)
            .map(|i| -50.0 + 20.0 * (i as f32 * 0.13).sin())
            .collect(),
    })
}
#[test]
fn spectrum_geometry_reuses_unchanged_readings_and_invalidates_projection_inputs() {
    let mut cache = SpectrumCache::default();
    let reading = reading();
    let domain = GraphDomain::new(48000).unwrap();
    let settings = Settings::default();
    let first = cache
        .get(0, Some(&reading), domain, settings, 1000.0)
        .unwrap();
    let expected: Vec<_> = reading
        .frequencies_hz
        .iter()
        .zip(&reading.bins_dbfs)
        .map(|(&hz, &db)| {
            (
                domain.x_at(f64::from(hz)),
                crate::processing::eq::spectrum_display::y(settings, hz, db),
            )
        })
        .collect();
    assert_eq!(first.points, rounded_spectrum(&expected, 1000.0));
    for (actual, expected) in first.segments.iter().zip(smooth_segments(&first.points)) {
        assert_eq!(
            (actual.a, actual.b, actual.end),
            (expected.a, expected.b, expected.end)
        );
    }
    for _ in 0..40 {
        assert!(Arc::ptr_eq(
            &first,
            &cache
                .get(0, Some(&reading), domain, settings, 1000.0)
                .unwrap()
        ));
    }
    let neutral = Settings {
        attack_ms: 80,
        release_ms: 500,
        show_pre: false,
        ..settings
    };
    assert!(Arc::ptr_eq(
        &first,
        &cache
            .get(0, Some(&reading), domain, neutral, 1000.0)
            .unwrap()
    ));
    for (d, s, w) in [
        (domain, settings, 1200.0),
        (
            domain,
            Settings {
                range_db: 120,
                ..settings
            },
            1000.0,
        ),
        (
            domain,
            Settings {
                tilt_half_db: 6,
                ..settings
            },
            1000.0,
        ),
        (GraphDomain::new(8000).unwrap(), settings, 1000.0),
    ] {
        let changed = cache.get(0, Some(&reading), d, s, w).unwrap();
        assert!(!Arc::ptr_eq(&first, &changed));
        assert_ne!(first.points, changed.points);
    }
    let same_values = Arc::new((*reading).clone());
    let warm = cache
        .get(0, Some(&reading), domain, settings, 1000.0)
        .unwrap();
    assert!(!Arc::ptr_eq(
        &warm,
        &cache
            .get(0, Some(&same_values), domain, settings, 1000.0)
            .unwrap()
    ));
    assert!(cache.get(0, None, domain, settings, 1000.0).is_none());
    assert!(cache.0[0].is_none());
    assert!(!Arc::ptr_eq(
        &warm,
        &cache
            .get(0, Some(&reading), domain, settings, 1000.0)
            .unwrap()
    ));
    for slot in 1..4 {
        cache.get(slot, Some(&reading), domain, settings, 1000.0);
    }
    assert_eq!(cache.0.len(), 4);
}

#[test]
fn frozen_and_held_inspection_reuse_geometry_until_seek_or_audition_changes() {
    use crate::processing::eq::spectrum::Resolution;
    use crate::processing::eq::spectrum_display::Inspection;
    use crate::processing::eq::spectrum_display::Key;
    let mut inspection = Inspection::default();
    inspection.hold = true;
    let key = Key {
        source: Some(crate::processing::inputs::audio::SourceKey {
            track: 1,
            provider: crate::processing::inputs::audio::AudioInput::Original,
            generation: 1,
        }),
        seek: 1,
        paired: true,
        audition: None,
        resolution: Resolution::Fast,
        window: crate::timeline::spectrogram::WindowFunction::Hann,
        smoothing: 20,
    };
    let reading = reading();
    let mut cache = SpectrumCache::default();
    let domain = GraphDomain::new(48000).unwrap();
    let settings = Settings::default();
    let (live, peaks) = inspection.refresh(key, (Some(reading.clone()), Some(reading.clone())));
    let frozen = cache
        .get(0, live.0.as_ref(), domain, settings, 800.0)
        .unwrap();
    let held = cache
        .get(1, peaks.0.as_ref(), domain, settings, 800.0)
        .unwrap();
    inspection.frozen = true;
    let (live, peaks) = inspection.refresh(key, (Some(Arc::new((*reading).clone())), None));
    assert!(Arc::ptr_eq(
        &frozen,
        &cache
            .get(0, live.0.as_ref(), domain, settings, 800.0)
            .unwrap()
    ));
    assert!(Arc::ptr_eq(
        &held,
        &cache
            .get(1, peaks.0.as_ref(), domain, settings, 800.0)
            .unwrap()
    ));
    for changed in [
        Key { seek: 2, ..key },
        Key {
            audition: Some(BandId(2)),
            ..key
        },
        Key {
            source: Some(crate::processing::inputs::audio::SourceKey {
                track: 2,
                ..key.source.unwrap()
            }),
            ..key
        },
    ] {
        let (live, peaks) = inspection.refresh(changed, (None, None));
        assert!(
            cache
                .get(0, live.0.as_ref(), domain, settings, 800.0)
                .is_none()
        );
        assert!(
            cache
                .get(1, peaks.0.as_ref(), domain, settings, 800.0)
                .is_none()
        );
    }
}
