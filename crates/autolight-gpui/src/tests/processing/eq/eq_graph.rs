use crate::processing::eq::{
    graph::{Curves, GraphDomain, gain_at, y_at},
    settings::EqSettings,
};
#[test]
fn eq_graph_log_domain_and_response_geometry() {
    for rate in [3, 8000, 44100, 48000] {
        let domain = GraphDomain::new(rate).unwrap();
        assert_eq!(
            domain.frequency_at(0.0),
            if rate >= 40 { 20.0 } else { 1.0 }
        );
        assert!(domain.frequency_at(1.0) < f64::from(rate) / 2.0);
        for x in [0.0, 0.1, 0.5, 0.9, 1.0] {
            assert!((domain.x_at(domain.frequency_at(x)) - x).abs() < 1e-6);
        }
        let settings = EqSettings::default().resolved(rate).unwrap();
        let plan = settings.compile(rate).unwrap();
        let curves = Curves::new(&settings, rate).unwrap();
        for &(x, y) in &curves.combined {
            let expected = plan.response_db(domain.frequency_at(x)).clamp(-24.0, 24.0) as f32;
            assert!((gain_at(y) - expected).abs() < 0.001);
        }
    }
    assert_eq!(gain_at(0.0), 24.0);
    assert_eq!(gain_at(1.0), -24.0);
    assert_eq!(y_at(0.0), 0.5);
    assert!(GraphDomain::new(2).is_err());
}

#[test]
fn eq_graph_smooth_interpolation_keeps_measured_peaks_without_overshoot() {
    let points = [(0.0, 0.8), (0.15, 0.2), (0.3, 0.6), (0.8, 0.1), (1.0, 0.7)];
    let segments = crate::processing::eq::graph::smooth_segments(&points);
    assert_eq!(segments.len(), points.len() - 1);
    for (segment, pair) in segments.iter().zip(points.windows(2)) {
        assert_eq!(segment.end, pair[1]);
        for t in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
            let u = 1.0 - t;
            let y = u.powi(3) * pair[0].1
                + 3.0 * u * u * t * segment.a.1
                + 3.0 * u * t * t * segment.b.1
                + t.powi(3) * segment.end.1;
            assert!(y >= pair[0].1.min(pair[1].1) - 1e-6 && y <= pair[0].1.max(pair[1].1) + 1e-6);
        }
    }
}

#[test]
fn eq_graph_narrow_notch_and_pass_peak_stay_visible_between_plot_samples() {
    use crate::processing::eq::settings::BandKind;
    let domain = GraphDomain::new(48000).unwrap();
    for kind in [BandKind::Notch, BandKind::BandPass] {
        for hz in [1000.0, domain.frequency_at(255.5 / 511.0) as f32] {
            let mut settings = EqSettings {
                bands: vec![],
                next_band_id: 1,
            };
            settings.add_band(kind, hz, 48000).unwrap();
            settings.bands[0].q_milli = 20000;
            let curves = Curves::new(&settings, 48000).unwrap();
            let center = domain.x_at(f64::from(settings.bands[0].frequency_hz()));
            for curve in [&curves.combined, &curves.bands[0].1] {
                let nearest = curve
                    .iter()
                    .min_by(|a, b| (a.0 - center).abs().total_cmp(&(b.0 - center).abs()))
                    .unwrap();
                assert!((nearest.0 - center).abs() < 1e-6);
                let expected_y = if kind == BandKind::Notch { 1.0 } else { 0.5 };
                assert!(
                    (nearest.1 - expected_y).abs() < 1e-5,
                    "{kind:?} {hz}: {nearest:?}"
                );
            }
        }
    }
}

#[test]
fn eq_graph_audible_range_gives_sub_bass_less_than_a_quarter_of_the_plot() {
    let domain = GraphDomain::new(48000).unwrap();
    assert!(domain.x_at(100.0) < 0.24);
    assert!(domain.frequency_at(1.0) <= 20000.0);
    let settings = EqSettings::default().resolved(48000).unwrap();
    assert!(
        settings
            .compile(48000)
            .unwrap()
            .response_db(10.0)
            .is_finite()
    );
}

#[test]
fn eq_graph_cut_handles_follow_cutoff_response() {
    use crate::processing::eq::Rolloff;
    use crate::processing::eq::graph::band_y;
    use crate::processing::eq::settings::BandKind;
    for kind in [BandKind::LowPass, BandKind::HighPass] {
        for slope in Rolloff::ALL.into_iter().chain([Rolloff::Brickwall]) {
            let mut settings = EqSettings {
                bands: vec![],
                next_band_id: 1,
            };
            settings.add_band(kind, 1000.0, 48000).unwrap();
            settings.bands[0].rolloff = slope;
            for q in [100, 707, 1000, 2000, 20000] {
                settings.bands[0].q_milli = q;
                let band = settings.bands[0];
                let response = settings.compile(48000).unwrap().response_db(1000.0) as f32;
                assert!(
                    (band_y(band) - y_at(response)).abs() < 1e-5,
                    "{kind:?} {slope:?} Q={q}: handle must lie on its cutoff response"
                );
            }
        }
    }
    for kind in [BandKind::Notch, BandKind::BandPass] {
        let mut settings = EqSettings {
            bands: vec![],
            next_band_id: 1,
        };
        settings.add_band(kind, 1000.0, 48000).unwrap();
        for q in [100, 1000, 20000] {
            settings.bands[0].q_milli = q;
            assert_eq!(band_y(settings.bands[0]), 0.5);
        }
    }
}

#[test]
fn eq_popup_avoids_handle_and_curve_with_four_sides() {
    use crate::processing::eq::popup::position;
    let popup_size = gpui_kit::size(gpui_kit::px(216.0), gpui_kit::px(114.0));
    let (popup_width, popup_height) = (216.0, 114.0);
    for (w, h) in [(686.0, 120.0), (1066.0, 242.0)] {
        for (x, y) in [(0.02, 0.5), (0.5, 0.5), (0.98, 0.5), (0.5, 0.0), (0.5, 1.0)] {
            let (left, top, _) = position(
                (x, y),
                (w, h),
                popup_size,
                None,
                &[],
                gpui_kit::Bounds::new(
                    gpui_kit::point(gpui_kit::px(2.0), gpui_kit::px(2.0)),
                    gpui_kit::size(gpui_kit::px(w - 4.0), gpui_kit::px(h - 4.0)),
                ),
            );
            assert!(
                left >= 0.0 && left + popup_width <= w && top >= 0.0 && top + popup_height <= h
            );
            assert!(
                x * w < left
                    || x * w > left + popup_width
                    || y * h < top
                    || y * h > top + popup_height
            );
        }
    }
    // A response below the handle leaves the space above it clear.
    let curve: Vec<_> = (0..512).map(|i| (i as f32 / 511.0, 0.6)).collect();
    let (_, top, _) = position(
        (0.5, 0.5),
        (1066.0, 300.0),
        popup_size,
        Some(&Curves {
            combined: curve,
            bands: vec![],
        }),
        &[],
        gpui_kit::Bounds::new(
            gpui_kit::point(gpui_kit::px(2.0), gpui_kit::px(2.0)),
            gpui_kit::size(gpui_kit::px(1062.0), gpui_kit::px(296.0)),
        ),
    );
    assert!(top + popup_height < 150.0);
}

#[test]
fn eq_spectrum_rounding_has_a_pixel_radius_and_stays_inside_measurements() {
    use crate::processing::eq::graph::rounded_spectrum;
    let points: Vec<_> = (0..1025)
        .map(|i| {
            let x = i as f32 / 1024.0;
            (x, 0.2 + ((x - 0.5).abs() * 16.0).min(0.6))
        })
        .collect();
    let compact = rounded_spectrum(&points, 512.0);
    let wide = rounded_spectrum(&points, 2048.0);
    assert!(
        compact[512].1 > 0.2,
        "Display rounding must soften the measured corner"
    );
    assert!(
        compact[512].1 > wide[512].1,
        "Rounding radius should be pixels, not frequency bins"
    );
    for (original, rounded) in points.iter().zip(&compact) {
        assert_eq!(original.0, rounded.0);
        assert!((0.2..=0.8).contains(&rounded.1));
    }
    assert!(
        compact[450..575]
            .windows(2)
            .take(62)
            .all(|p| p[0].1 >= p[1].1)
    );
    let flat = [(0.0, 0.4), (0.25, 0.4), (0.5, 0.4), (1.0, 0.4)];
    assert_eq!(rounded_spectrum(&flat, 512.0), flat);
    assert!(rounded_spectrum(&[], 512.0).is_empty());
}

#[test]
fn combined_eq_geometry_matches_compiled_response_before_clipping_individual_bands() {
    use crate::processing::eq::Rolloff;
    use crate::processing::eq::settings::BandKind;
    let mut settings = EqSettings {
        bands: vec![],
        next_band_id: 1,
    };
    for kind in BandKind::ALL {
        settings.add_band(kind, 1000.0, 48000).unwrap();
        let gain = if settings.bands.len().is_multiple_of(2) {
            -18000
        } else {
            18000
        };
        let band = settings.bands.last_mut().unwrap();
        band.gain_millidb = gain;
    }
    for slope in Rolloff::ALL.into_iter().chain([Rolloff::Brickwall]) {
        for band in &mut settings.bands {
            band.rolloff = slope;
            band.q_milli = 20000;
        }
        let plan = settings.compile(48000).unwrap();
        let domain = GraphDomain::new(48000).unwrap();
        let curves = Curves::new(&settings, 48000).unwrap();
        for &(x, y) in &curves.combined {
            assert_eq!(y, y_at(plan.response_db(domain.frequency_at(x)) as f32));
        }
        for (id, curve) in &curves.bands {
            for &(x, y) in curve {
                assert_eq!(
                    y,
                    y_at(plan.band_response_db(*id, domain.frequency_at(x)).unwrap() as f32)
                );
            }
        }
    }
    for band in &mut settings.bands {
        band.enabled = false;
    }
    for settings in [
        settings,
        EqSettings {
            bands: vec![],
            next_band_id: 1,
        },
    ] {
        let curves = Curves::new(&settings, 48000).unwrap();
        assert!(curves.bands.is_empty());
        assert!(curves.combined.iter().all(|p| p.1 == 0.5));
    }
}
