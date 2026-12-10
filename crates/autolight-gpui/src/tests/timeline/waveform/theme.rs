use super::*;
fn features(energy: [f32; 3]) -> WaveformFeatures {
    WaveformFeatures {
        amplitude: autolight_audio::waveform::Peak {
            min: -0.8,
            max: 0.6,
        },
        rms: 0.5,
        band_energy: energy,
        band_peaks: [0.8; 3],
    }
}
#[test]
fn rgb_tones_and_band_layout_convey_frequency() {
    let mut spans = Vec::new();
    for (i, color) in [0xff0000, 0x00ff00, 0x0000ff].into_iter().enumerate() {
        let mut energy = [0.0; 3];
        energy[i] = 1.0;
        by_id("rgb").unwrap().spans(&features(energy), &mut spans);
        assert_eq!(spans[0].color, color);
        by_id("3-band")
            .unwrap()
            .spans(&features(energy), &mut spans);
        assert!(
            spans
                .iter()
                .all(|span| span.color == [0x599dff, 0xffbd55, 0xeef1f6][i])
        );
        assert_eq!(spans.first().unwrap().from, 0.0);
        assert_eq!(spans.last().unwrap().to, 1.0);
    }
}
#[test]
fn themes_cover_the_same_envelope_without_gaps_for_mixtures_and_silence() {
    for theme in THEMES {
        for energy in [[0.0; 3], [0.1, 0.4, 0.9], [f32::MAX; 3]] {
            let mut spans = vec![];
            theme.spans(&features(energy), &mut spans);
            assert_eq!(spans.first().unwrap().from, 0.0);
            assert_eq!(spans.last().unwrap().to, 1.0);
            for pair in spans.windows(2) {
                assert_eq!(pair[0].to, pair[1].from);
            }
            assert!(
                spans
                    .iter()
                    .all(|s| s.from.is_finite() && s.to.is_finite() && s.to > s.from)
            );
        }
    }
}
#[test]
fn non_frequency_theme_uses_the_same_contract_and_arbitrary_legend() {
    fn clipping(f: &WaveformFeatures, out: &mut Vec<Span>) {
        out.push(Span {
            from: 0.0,
            to: 1.0,
            color: if f.amplitude.max >= 1.0 {
                0xff0000
            } else {
                0x888888
            },
        });
    }
    let theme = WaveformTheme {
        id: "test-clipping",
        name: "Clipping",
        description: "Peak limit",
        legend: &[LegendEntry {
            label: "At limit",
            color: 0xff0000,
        }],
        map: clipping,
    };
    let mut spans = vec![Span {
        from: 0.0,
        to: 0.5,
        color: 0,
    }];
    let mut f = features([0.0; 3]);
    f.amplitude.max = 1.0;
    theme.spans(&f, &mut spans);
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].color, 0xff0000);
    assert_eq!(theme.legend.len(), 1);
    assert_eq!(span_bounds(spans[0], 10.0, 40.0), Some((10.0, 40.0)));
}
#[test]
fn blue_intensity_and_invalid_spans_are_well_defined() {
    let mut spans = vec![];
    let mut f = features([0.0; 3]);
    f.rms = 0.0;
    THEMES[0].spans(&f, &mut spans);
    let quiet = spans[0].color;
    f.rms = 1.0;
    THEMES[0].spans(&f, &mut spans);
    assert_ne!(quiet, spans[0].color);
    assert_eq!(
        span_bounds(
            Span {
                from: f32::NAN,
                to: 1.0,
                color: 0
            },
            0.0,
            40.0
        ),
        None
    );
}
