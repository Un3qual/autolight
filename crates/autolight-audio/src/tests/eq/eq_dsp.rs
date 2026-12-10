use crate::eq::{
    Rolloff,
    dsp::Processor,
    settings::{Band, BandId, BandKind, EqSettings},
};

#[test]
fn eq_dsp_rejects_more_than_stereo() {
    let plan = EqSettings::default().compile(48000).unwrap();
    for channels in [0, 3, 8, 64] {
        assert!(Processor::new(&plan, channels).is_err());
    }
}

pub fn one(kind: BandKind, gain: i32, q: u32, rolloff: Rolloff) -> EqSettings {
    EqSettings {
        bands: vec![Band {
            id: BandId(1),
            kind,
            enabled: true,
            frequency_millihz: 1_000_000,
            gain_millidb: gain,
            q_milli: q,
            rolloff,
        }],
        next_band_id: 2,
    }
}

#[test]
fn eq_dsp_cut_slopes_snap_to_whole_poles_and_end_at_96_before_brickwall() {
    for (input, expected) in [
        (6.001, 6.0),
        (17.3, 18.0),
        (20.9, 18.0),
        (21.0, 24.0),
        (95.5, 96.0),
        (96.1, 96.0),
        (102.0, 576.0),
        (f32::INFINITY, 576.0),
        (f32::NEG_INFINITY, 6.0),
        (f32::NAN, 24.0),
    ] {
        assert_eq!(Rolloff::from_control_value(input).db_per_octave(), expected);
    }
}

#[test]
fn eq_dsp_brickwall_has_narrow_transition_and_strong_stopband_rejection() {
    let slope: Rolloff = serde::Deserialize::deserialize(serde::de::value::StrDeserializer::<
        serde::de::value::Error,
    >::new("Brickwall"))
    .unwrap();
    for kind in [BandKind::HighPass, BandKind::LowPass] {
        let plan = one(kind, 0, 707, slope).compile(48000).unwrap();
        let pass = if kind == BandKind::LowPass {
            900.0
        } else {
            1100.0
        };
        let stop = if kind == BandKind::LowPass {
            1100.0
        } else {
            900.0
        };
        assert!(plan.response_db(pass).abs() < 0.02);
        assert!((plan.response_db(1000.0) + 3.0102999566).abs() < 0.01);
        assert!(
            plan.response_db(stop) < -60.0,
            "{kind:?}: {}",
            plan.response_db(stop)
        );
    }
}

#[test]
fn eq_dsp_stepped_and_brickwall_pcm_match_plotted_response() {
    for kind in [BandKind::HighPass, BandKind::LowPass] {
        for slope in [Rolloff::Db18, Rolloff::Db96, Rolloff::Brickwall] {
            let plan = one(kind, 0, 707, slope).compile(48000).unwrap();
            for hz in [500.0, 900.0, 1000.0, 1100.0, 2000.0] {
                let mut pcm: Vec<_> = (0..48000)
                    .map(|i| {
                        (0.01 * (std::f64::consts::TAU * hz * f64::from(i) / 48000.0).sin()) as f32
                    })
                    .collect();
                let mut processor = Processor::new(&plan, 1).unwrap();
                for block in pcm.chunks_mut(137) {
                    processor.process_interleaved(block).unwrap();
                }
                let rms = (pcm[24000..]
                    .iter()
                    .map(|&x| f64::from(x).powi(2))
                    .sum::<f64>()
                    / 24000.0)
                    .sqrt();
                let expected = 0.01 / 2.0_f64.sqrt() * 10.0_f64.powf(plan.response_db(hz) / 20.0);
                assert!(
                    (rms - expected).abs() < 1e-7,
                    "{kind:?} {slope:?} {hz}: {rms} vs {expected}"
                );
                assert!(!processor.failed());
            }
        }
    }
}

#[test]
fn eq_dsp_brickwall_audition_keeps_exact_cutoff() {
    for kind in [BandKind::HighPass, BandKind::LowPass] {
        let mut settings = one(kind, 0, 707, Rolloff::Brickwall);
        settings.bands[0].frequency_millihz = 23_999_989;
        let band = settings.bands[0];
        let plan = settings.compile(48000).unwrap();
        let audition = band.audition_plan(48000).unwrap();
        for hz in [23999.98, 23999.989, 23999.995] {
            assert!((plan.response_db(hz) - audition.response_db(hz)).abs() < 1e-8);
        }
    }
}

#[test]
fn eq_dsp_steep_cut_edits_preserve_passed_audio_while_incoming_state_warms() {
    for (kind, cutoff, tone, include_high_pass) in [
        (BandKind::LowPass, 250_000, 100.0, false),
        (BandKind::LowPass, 250_000, 100.0, true),
        (BandKind::LowPass, 250_000, 225.0, false),
        (BandKind::HighPass, 40_000, 100.0, false),
        (BandKind::HighPass, 40_000, 44.0, false),
    ] {
        let mut settings = one(kind, 0, 707, Rolloff::Brickwall);
        settings.bands[0].frequency_millihz = cutoff;
        if include_high_pass {
            settings.add_band(BandKind::HighPass, 40.0, 48000).unwrap();
            settings.bands[1].rolloff = Rolloff::Brickwall;
            settings.bands.swap(0, 1);
        }
        let initial = settings.compile(48000).unwrap();
        let edited_band = settings.bands.iter_mut().find(|b| b.kind == kind).unwrap();
        edited_band.frequency_millihz = cutoff + cutoff / 100;
        let alternate = settings.compile(48000).unwrap();
        let mut edited = Processor::new(&initial, 1).unwrap();
        let mut reference = Processor::new(&initial, 1).unwrap();
        let (mut actual_energy, mut reference_energy) = (0.0, 0.0);
        let input_at = |frame| {
            (0.01 * (std::f64::consts::TAU * tone * f64::from(frame) / 48000.0).sin()) as f32
        };
        for frame in 0..144000 {
            if frame >= 96000 && frame % 800 == 0 {
                // 60 target updates/second, as when dragging a nearby cutoff.
                edited.set_target(if frame % 1600 == 0 {
                    &alternate
                } else {
                    &initial
                });
            }
            let input = input_at(frame);
            let actual = edited.process_sample(input, 0);
            let expected = reference.process_sample(input, 0);
            if frame >= 120000 {
                actual_energy += f64::from(actual).powi(2);
                reference_energy += f64::from(expected).powi(2);
            }
        }
        let ratio = (actual_energy / reference_energy).sqrt();
        assert!(
            (0.85..1.15).contains(&ratio),
            "{kind:?} {tone} Hz, default two cuts={include_high_pass}, live/reference RMS={ratio}"
        );
        // Coalescing during warmup must still apply the final requested value.
        edited.set_target(&alternate);
        let mut final_reference = Processor::new(&alternate, 1).unwrap();
        let mut final_error = 0.0_f32;
        for frame in 144000..288000 {
            let input = input_at(frame);
            let actual = edited.process_sample(input, 0);
            let expected = final_reference.process_sample(input, 0);
            if frame >= 264000 {
                final_error = final_error.max((actual - expected).abs());
            }
        }
        assert!(edited.settled());
        assert!(
            final_error < 0.0001,
            "{kind:?} {tone} Hz: final target PCM difference {final_error}"
        );
        assert!(!edited.failed());
    }
}

#[test]
fn eq_dsp_maximum_cut_bank_at_96khz_keeps_live_transitions_bounded() {
    let mut settings = EqSettings {
        bands: Vec::new(),
        next_band_id: 1,
    };
    for index in 0..crate::eq::settings::MAX_BANDS {
        let kind = if index % 2 == 0 {
            BandKind::HighPass
        } else {
            BandKind::LowPass
        };
        settings
            .add_band(
                kind,
                if kind == BandKind::HighPass {
                    40.0
                } else {
                    10000.0
                },
                96000,
            )
            .unwrap();
        settings.bands[index].rolloff = Rolloff::Brickwall;
    }
    let brick = settings.compile(96000).unwrap();
    for band in &mut settings.bands {
        band.rolloff = Rolloff::Db96;
        band.frequency_millihz += 5000;
    }
    let regular = settings.compile(96000).unwrap();
    let mut processor = Processor::new(&brick, 2).unwrap();
    let mut peak = 0.0_f32;
    assert_eq!(
        crate::allocation_counter::measure(|| {
            for frame in 0..12000 {
                if frame % 320 == 0 {
                    processor.set_target(if frame % 640 == 0 { &regular } else { &brick });
                }
                let input = (0.01
                    * (std::f64::consts::TAU * 1000.0 * f64::from(frame) / 96000.0).sin())
                    as f32;
                for (channel, input) in [input, -input].into_iter().enumerate() {
                    let output = processor.process_sample(input, channel);
                    assert!(output.is_finite());
                    peak = peak.max(output.abs());
                }
            }
        }),
        0
    );
    assert!(
        peak < 0.1 && !processor.failed(),
        "peak {peak} from 0.01 input"
    );
}

#[test]
fn eq_dsp_notch_rejects_center_and_q_controls_width() {
    let kind = BandKind::Notch;
    let broad = one(kind, 0, 1000, Rolloff::Db24).compile(48000).unwrap();
    let narrow = one(kind, 0, 10000, Rolloff::Db24).compile(48000).unwrap();
    assert!(broad.response_db(1000.0) < -100.0);
    assert!(narrow.response_db(1000.0) < -100.0);
    assert!(broad.response_db(500.0) < narrow.response_db(500.0) - 1.0);
    assert!(narrow.response_db(10.0).abs() < 0.01);
    assert!(narrow.response_db(20000.0).abs() < 0.01);
}

#[test]
fn eq_dsp_band_pass_has_unity_peak_and_q_controls_width() {
    let kind = BandKind::BandPass;
    let broad = one(kind, 0, 1000, Rolloff::Db24).compile(48000).unwrap();
    let narrow = one(kind, 0, 10000, Rolloff::Db24).compile(48000).unwrap();
    assert!(broad.response_db(1000.0).abs() < 0.001);
    assert!(narrow.response_db(1000.0).abs() < 0.001);
    assert!(narrow.response_db(500.0) < broad.response_db(500.0) - 10.0);
    assert!(narrow.response_db(10.0) < -50.0);
    assert!(narrow.response_db(20000.0) < -50.0);
}

#[test]
fn eq_dsp_tilt_shelf_has_opposing_endpoints_and_unity_pivot() {
    let kind = BandKind::TiltShelf;
    for gain in [-6000, 0, 6000] {
        let plan = one(kind, gain, 707, Rolloff::Db24).compile(48000).unwrap();
        assert!((plan.response_db(1.0) + f64::from(gain) / 1000.0).abs() < 0.01);
        assert!((plan.response_db(23999.0) - f64::from(gain) / 1000.0).abs() < 0.01);
        assert!(plan.response_db(1000.0).abs() < 0.001);
    }
}

#[test]
fn eq_dsp_new_shapes_pcm_matches_response_and_bypass() {
    for kind in [BandKind::Notch, BandKind::BandPass, BandKind::TiltShelf] {
        for hz in [100.0, 1000.0, 10000.0] {
            let mut settings = one(kind, 6000, 707, Rolloff::Db24);
            let plan = settings.compile(48000).unwrap();
            let tone: Vec<_> = (0..48000)
                .map(|i| {
                    (0.01 * (std::f64::consts::TAU * hz * f64::from(i) / 48000.0).sin()) as f32
                })
                .collect();
            let mut actual = tone.clone();
            let mut processor = Processor::new(&plan, 1).unwrap();
            for block in actual.chunks_mut(137) {
                processor.process_interleaved(block).unwrap();
            }
            let rms = (actual[24000..]
                .iter()
                .map(|&x| f64::from(x).powi(2))
                .sum::<f64>()
                / 24000.0)
                .sqrt();
            let expected = 0.01 / 2.0_f64.sqrt() * 10.0_f64.powf(plan.response_db(hz) / 20.0);
            assert!(
                (rms - expected).abs() < 1e-7,
                "{kind:?} {hz}: {rms} vs {expected}"
            );
            settings.bands[0].enabled = false;
            let mut bypass = tone.clone();
            Processor::new(&settings.compile(48000).unwrap(), 1)
                .unwrap()
                .process_interleaved(&mut bypass)
                .unwrap();
            assert_eq!(bypass, tone);
        }
    }
}

#[test]
fn eq_dsp_new_shapes_extreme_parameters_and_audition_regions() {
    for kind in [BandKind::Notch, BandKind::BandPass, BandKind::TiltShelf] {
        for rate in [3, 8000, 44100, 48000, 96000] {
            for hz in [1, rate / 2 - 1] {
                for q in [100, 707, 20000] {
                    for gain in [-24000, 0, 24000] {
                        let mut settings = one(kind, gain, q, Rolloff::Db48);
                        settings.bands[0].frequency_millihz = u64::from(hz) * 1000;
                        let plan = settings.compile(rate).unwrap();
                        for probe in [
                            0.0,
                            f64::from(hz),
                            f64::from(rate) / 4.0,
                            f64::from(rate) / 2.0,
                        ] {
                            assert!(
                                plan.response_db(probe).is_finite(),
                                "{kind:?} {rate} {hz} {q} {gain}"
                            );
                        }
                    }
                }
            }
        }
        let band = one(kind, 12000, 10000, Rolloff::Db24).bands[0];
        let audition = band.audition_plan(48000).unwrap();
        assert!(audition.response_db(1000.0).abs() < 0.001);
        if kind == BandKind::TiltShelf {
            assert!(audition.response_db(10.0).abs() < 0.001);
            assert!(audition.response_db(20000.0).abs() < 0.001);
        } else {
            assert!(audition.response_db(10.0) < -50.0);
            assert!(audition.response_db(20000.0) < -50.0);
        }
    }
}

#[test]
fn eq_live_new_shapes_rapid_edits_remain_bounded_and_allocation_free() {
    for rate in [44100, 48000, 96000] {
        for kind in [BandKind::Notch, BandKind::BandPass, BandKind::TiltShelf] {
            let mut settings = one(kind, 6000, 707, Rolloff::Db24);
            let plans: Vec<_> = (0..48)
                .map(|i| {
                    settings.bands[0].frequency_millihz = if i % 2 == 0 {
                        1000
                    } else {
                        u64::from(rate / 2 - 1) * 1000
                    };
                    settings.bands[0].q_milli = if kind == BandKind::TiltShelf {
                        707
                    } else if i % 2 == 0 {
                        100
                    } else {
                        20000
                    };
                    settings.compile(rate).unwrap()
                })
                .collect();
            let mut processor = Processor::new(&plans[0], 2).unwrap();
            let mut peak = 0.0_f32;
            let allocations = crate::allocation_counter::measure(|| {
                for (revision, plan) in plans.iter().enumerate() {
                    processor.set_target(plan);
                    for i in 0..1024 {
                        let frame = revision * 1024 + i;
                        let input = 0.01
                            * (std::f32::consts::TAU * 375.0 * frame as f32 / rate as f32).sin();
                        for (ch, sample) in [input, -input].into_iter().enumerate() {
                            let output = processor.process_sample(sample, ch);
                            assert!(output.is_finite());
                            peak = peak.max(output.abs());
                        }
                    }
                }
            });
            assert_eq!(allocations, 0);
            assert!(peak < 0.1, "{kind:?} {rate}: peak {peak} from 0.01 input");
            assert!(!processor.failed());
        }
    }
}

#[test]
fn eq_dsp_shapes_and_combined_response() {
    for kind in [BandKind::HighPass, BandKind::LowPass] {
        for slope in Rolloff::ALL {
            let plan = one(kind, 0, 707, slope).compile(48000).unwrap();
            assert!((plan.response_db(1000.0) + 3.0103).abs() < 0.05);
            let pass = if kind == BandKind::LowPass {
                10.0
            } else {
                20000.0
            };
            assert!(plan.response_db(pass).abs() < 0.01);
        }
    }
    for gain in [-12000, 12000] {
        let plan = one(BandKind::Bell, gain, 1000, Rolloff::Db24)
            .compile(48000)
            .unwrap();
        assert!((plan.response_db(1000.0) - f64::from(gain) / 1000.0).abs() < 0.01);
    }
    for kind in [BandKind::LowShelf, BandKind::HighShelf] {
        let plan = one(kind, 12000, 707, Rolloff::Db24).compile(48000).unwrap();
        let boosted = if kind == BandKind::LowShelf {
            1.0
        } else {
            23999.0
        };
        let flat = if kind == BandKind::LowShelf {
            23999.0
        } else {
            1.0
        };
        assert!((plan.response_db(boosted) - 12.0).abs() < 0.01);
        assert!(plan.response_db(flat).abs() < 0.01);
    }
    let mut combined = one(BandKind::LowPass, 0, 707, Rolloff::Db24);
    let mut bell = one(BandKind::Bell, 12000, 1000, Rolloff::Db24)
        .bands
        .remove(0);
    bell.id = BandId(2);
    combined.bands.push(bell);
    combined.next_band_id = 3;
    let plan = combined.compile(48000).unwrap();
    assert!((plan.response_db(1000.0) - 8.9897).abs() < 0.05);
    assert!((plan.band_response_db(BandId(2), 1000.0).unwrap() - 12.0).abs() < 0.01);
}

#[test]
fn eq_dsp_finer_cut_slopes_match_butterworth_response() {
    for (name, order) in [
        ("Db6", 1),
        ("Db12", 2),
        ("Db18", 3),
        ("Db24", 4),
        ("Db30", 5),
        ("Db36", 6),
        ("Db42", 7),
        ("Db48", 8),
        ("Db54", 9),
        ("Db60", 10),
        ("Db66", 11),
        ("Db72", 12),
        ("Db78", 13),
        ("Db84", 14),
        ("Db90", 15),
        ("Db96", 16),
        ("Brickwall", 96),
    ] {
        let slope: Rolloff = serde::Deserialize::deserialize(serde::de::value::StrDeserializer::<
            serde::de::value::Error,
        >::new(name))
        .unwrap();
        for kind in [BandKind::HighPass, BandKind::LowPass] {
            let plan = one(kind, 0, 707, slope).compile(48000).unwrap();
            for hz in [250.0, 500.0, 1000.0, 2000.0, 4000.0] {
                let ratio = (std::f64::consts::PI * hz / 48000.0).tan()
                    / (std::f64::consts::PI * 1000.0 / 48000.0).tan();
                let ratio = if kind == BandKind::LowPass {
                    ratio
                } else {
                    1.0 / ratio
                };
                let expected = -10.0 * (1.0 + ratio.powi(2 * order)).log10();
                assert!(
                    (plan.response_db(hz) - expected).abs() < 1e-5,
                    "{kind:?} {name} {hz}: {} vs {expected}",
                    plan.response_db(hz)
                );
            }
        }
    }
}

#[test]
fn eq_dsp_cut_slope_pcm_matches_response_over_uneven_blocks() {
    for kind in [BandKind::HighPass, BandKind::LowPass] {
        for slope in Rolloff::ALL {
            let plan = one(kind, 0, 707, slope).compile(48000).unwrap();
            for hz in [500.0, 1000.0, 2000.0] {
                let mut pcm: Vec<_> = (0..24000)
                    .map(|i| {
                        (0.01 * (std::f64::consts::TAU * hz * f64::from(i) / 48000.0).sin()) as f32
                    })
                    .collect();
                let mut processor = Processor::new(&plan, 1).unwrap();
                for block in pcm.chunks_mut(137) {
                    processor.process_interleaved(block).unwrap();
                }
                let rms = (pcm[12000..]
                    .iter()
                    .map(|&x| f64::from(x).powi(2))
                    .sum::<f64>()
                    / 12000.0)
                    .sqrt();
                let expected = 0.01 / 2.0_f64.sqrt() * 10.0_f64.powf(plan.response_db(hz) / 20.0);
                assert!(
                    (rms - expected).abs() < 1e-7,
                    "{kind:?} {slope:?} {hz}: {rms} vs {expected}"
                );
            }
        }
    }
}

#[test]
fn eq_live_cut_slope_edits_remain_bounded_and_allocation_free() {
    for rate in [44100, 48000, 96000] {
        for kind in [BandKind::HighPass, BandKind::LowPass] {
            let mut settings = one(kind, 0, 707, Rolloff::Db24);
            let plans: Vec<_> = [1, 1000, rate / 2 - 1]
                .into_iter()
                .flat_map(|hz| Rolloff::ALL.into_iter().map(move |slope| (hz, slope)))
                .map(|(hz, slope)| {
                    settings.bands[0].frequency_millihz = u64::from(hz) * 1000;
                    settings.bands[0].rolloff = slope;
                    settings.compile(rate).unwrap()
                })
                .collect();
            for interval in [64, 1500, 3000] {
                let mut processor = Processor::new(&plans[0], 2).unwrap();
                let mut peak = 0.0_f32;
                let allocations = crate::allocation_counter::measure(|| {
                    for (revision, plan) in plans.iter().rev().chain(&plans).enumerate() {
                        processor.set_target(plan);
                        for i in 0..interval {
                            let frame = revision * interval + i;
                            let input = 0.01
                                * (std::f32::consts::TAU * 375.0 * frame as f32 / rate as f32)
                                    .sin();
                            for (ch, sample) in [input, -input].into_iter().enumerate() {
                                let output = processor.process_sample(sample, ch);
                                assert!(output.is_finite());
                                peak = peak.max(output.abs());
                            }
                        }
                    }
                });
                assert_eq!(allocations, 0);
                assert!(
                    peak < 0.1,
                    "{kind:?} {rate} {interval}: {peak} from 0.01 input"
                );
                assert!(!processor.failed());
            }
        }
    }
}

#[test]
fn eq_dsp_bounds_identity_and_stereo() {
    assert!(EqSettings::default().resolved(2).is_err());
    for rate in [3, 8000, 44100, 48000] {
        let mut settings = EqSettings::default();
        settings.bands[0].frequency_millihz = 0;
        settings.bands[1].frequency_millihz = u64::MAX;
        let settings = settings.resolved(rate).unwrap();
        assert!(
            settings
                .bands
                .iter()
                .all(|b| b.frequency_hz() >= 1.0 && b.frequency_hz() < rate as f32 / 2.0)
        );
        settings.compile(rate).unwrap();
    }
    let mut settings = EqSettings::default();
    settings.bands[1].id = settings.bands[0].id;
    assert!(settings.compile(48000).is_err());
    let mut settings = EqSettings {
        bands: Vec::new(),
        next_band_id: 1,
    };
    for _ in 0..16 {
        settings.add_band(BandKind::Bell, 1000.0, 48000).unwrap();
    }
    assert!(settings.add_band(BandKind::Bell, 1000.0, 48000).is_err());
    assert!(settings.add_band(BandKind::Bell, f32::NAN, 48000).is_err());
    settings.bands.iter_mut().for_each(|b| b.enabled = false);
    let mut data = vec![-0.7, 0.5, 0.25, -0.1, 0.0, 0.8];
    let original = data.clone();
    Processor::new(&settings.compile(48000).unwrap(), 2)
        .unwrap()
        .process_interleaved(&mut data)
        .unwrap();
    assert_eq!(data, original);
    let mut data: Vec<f32> = (0..96000)
        .flat_map(|i| {
            [
                0.2 * (std::f32::consts::TAU * 80.0 * i as f32 / 48000.0).sin(),
                0.2 * (std::f32::consts::TAU * 1300.0 * i as f32 / 48000.0).sin(),
            ]
        })
        .collect();
    Processor::new(&EqSettings::default().compile(48000).unwrap(), 2)
        .unwrap()
        .process_interleaved(&mut data)
        .unwrap();
    let power = |ch| {
        data[96000..]
            .chunks_exact(2)
            .map(|f| f64::from(f[ch]).powi(2))
            .sum::<f64>()
            / 48000.0
    };
    assert!(power(0).sqrt() > 0.1);
    assert!(power(1).sqrt() < 0.001);
}

#[test]
fn eq_dsp_actual_bell_gain_over_uneven_blocks() {
    let settings = one(BandKind::Bell, 12000, 1000, Rolloff::Db24);
    let mut data: Vec<f32> = (0..48000)
        .map(|i| 0.125 * (std::f32::consts::TAU * 1000.0 * i as f32 / 48000.0).sin())
        .collect();
    let mut processor = Processor::new(&settings.compile(48000).unwrap(), 1).unwrap();
    for block in data.chunks_mut(137) {
        processor.process_interleaved(block).unwrap();
    }
    let amplitude = (2.0
        * data[24000..]
            .iter()
            .map(|&v| f64::from(v).powi(2))
            .sum::<f64>()
        / 24000.0)
        .sqrt();
    assert!((amplitude - 0.49763396).abs() < 0.001, "{amplitude}");
}

#[test]
fn eq_live_transitions_are_stable_and_allocation_free() {
    let mut settings = EqSettings {
        bands: Vec::new(),
        next_band_id: 1,
    };
    for _ in 0..16 {
        settings.add_band(BandKind::Bell, 1000.0, 48000).unwrap();
    }
    let mut plans = Vec::new();
    for (kind, gain, q, hz, enabled) in [
        (BandKind::Bell, 24000, 20000, 1000, true),
        (BandKind::LowShelf, -24000, 100, 1, true),
        (BandKind::HighPass, 0, 707, 23999000, true),
        (BandKind::LowPass, 0, 707, 100000, false),
        (BandKind::HighShelf, 12000, 1000, 2000000, true),
    ] {
        for band in &mut settings.bands {
            band.kind = kind;
            band.gain_millidb = gain;
            band.q_milli = q;
            band.frequency_millihz = hz;
            band.enabled = enabled;
            band.rolloff = Rolloff::Db48;
        }
        plans.push(settings.compile(48000).unwrap());
    }
    let mut processor = Processor::new(&EqSettings::default().compile(48000).unwrap(), 2).unwrap();
    let mut finite = true;
    let allocations = crate::allocation_counter::measure(|| {
        for plan in plans.iter().cycle().take(30) {
            processor.set_target(plan);
            for i in 0..2048 {
                let sample = 0.01 * (i as f32 * 0.13).sin();
                finite &= processor.process_sample(sample, 0).is_finite();
                finite &= processor.process_sample(-sample, 1).is_finite();
                finite &= processor.stable() && !processor.failed();
            }
        }
    });
    assert!(finite);
    assert_eq!(allocations, 0);
}

#[test]
fn eq_live_topology_transition_settles_in_twenty_milliseconds() {
    let mut settings = one(BandKind::Bell, 6000, 1000, Rolloff::Db24);
    let mut processor = Processor::new(&settings.compile(48000).unwrap(), 1).unwrap();
    settings.bands[0].kind = BandKind::LowShelf;
    processor.set_target(&settings.compile(48000).unwrap());
    for _ in 0..960 {
        processor.process_sample(0.01, 0);
    }
    assert!(processor.settled());
    assert!(!processor.failed());
}

#[test]
fn eq_live_cutoff_changes_do_not_amplify_quiet_audio_into_loud_spikes() {
    for rate in [44100, 48000, 96000] {
        for kind in [BandKind::LowPass, BandKind::HighPass] {
            for rolloff in Rolloff::ALL {
                for interval in [64, 256, 480, 960, 1500, 3000] {
                    let mut settings = one(kind, 0, 707, rolloff);
                    let mut processor =
                        Processor::new(&settings.compile(rate).unwrap(), 2).unwrap();
                    let mut peak = 0.0_f32;
                    for frame in 0..rate * 2 {
                        if frame % interval == 0 {
                            let hz = if (frame / interval) % 2 == 0 {
                                1
                            } else {
                                rate / 2 - 1
                            };
                            settings.bands[0].frequency_millihz = u64::from(hz) * 1000;
                            processor.set_target(&settings.compile(rate).unwrap());
                        }
                        let sample = 0.01
                            * (std::f32::consts::TAU * 375.0 * frame as f32 / rate as f32).sin();
                        for (channel, input) in [sample, -sample].into_iter().enumerate() {
                            let value = processor.process_sample(input, channel);
                            assert!(value.is_finite(), "{kind:?} {rolloff:?} frame {frame}");
                            peak = peak.max(value.abs());
                        }
                    }
                    // A unity-gain cut may ring briefly, but cannot justify 10x input peaks.
                    assert!(
                        peak < 0.1,
                        "{kind:?} {rolloff:?} rate {rate} interval {interval} peak {peak} from 0.01 input"
                    );
                    assert!(!processor.failed());
                }
            }
        }
    }
}

#[test]
fn eq_live_gain_bands_remain_bounded_during_full_range_frequency_updates() {
    for rate in [44100, 96000] {
        for kind in [BandKind::Bell, BandKind::LowShelf, BandKind::HighShelf] {
            let mut settings = one(kind, 12000, 707, Rolloff::Db24);
            let mut processor = Processor::new(&settings.compile(rate).unwrap(), 2).unwrap();
            let mut peak = 0.0_f32;
            for frame in 0..rate {
                if frame % (rate / 32) == 0 {
                    let hz = if (frame / (rate / 32)) % 2 == 0 {
                        1
                    } else {
                        rate / 2 - 1
                    };
                    settings.bands[0].frequency_millihz = u64::from(hz) * 1000;
                    processor.set_target(&settings.compile(rate).unwrap());
                }
                let sample =
                    0.01 * (std::f32::consts::TAU * 375.0 * frame as f32 / rate as f32).sin();
                for (channel, input) in [sample, -sample].into_iter().enumerate() {
                    let value = processor.process_sample(input, channel);
                    assert!(value.is_finite());
                    peak = peak.max(value.abs());
                }
            }
            // +12 dB is approximately 4x; leave headroom for filter transients.
            assert!(
                peak < 0.1,
                "{kind:?} rate {rate} peak {peak} from 0.01 input"
            );
            assert!(!processor.failed());
        }
    }
}

#[test]
fn eq_live_retargeting_applies_latest_plan_without_restarting_the_fade() {
    let mut settings = one(BandKind::LowPass, 0, 707, Rolloff::Db48);
    let mut processor = Processor::new(&settings.compile(48000).unwrap(), 2).unwrap();
    settings.bands[0].frequency_millihz = 20000;
    processor.set_target(&settings.compile(48000).unwrap());
    for _ in 0..64 {
        processor.process_sample(0.01, 0);
        processor.process_sample(-0.01, 1);
    }
    for hz in [200, 100, 4000, 20000] {
        settings.bands[0].frequency_millihz = hz * 1000;
        processor.set_target(&settings.compile(48000).unwrap());
    }
    settings.bands.clear();
    processor.set_target(&settings.compile(48000).unwrap());
    for _ in 0..1920 {
        processor.process_sample(0.01, 0);
        processor.process_sample(-0.01, 1);
    }
    assert!(processor.settled());
    assert_eq!(processor.process_sample(0.01, 0), 0.01);
    assert_eq!(processor.process_sample(-0.01, 1), -0.01);
}

#[test]
fn eq_live_processing_fault_stays_silent_until_session_replacement() {
    let mut processor = Processor::new(&EqSettings::default().compile(48000).unwrap(), 1).unwrap();
    assert_eq!(processor.process_sample(f32::NAN, 0), 0.0);
    assert!(processor.failed());
    for _ in 0..2000 {
        assert_eq!(processor.process_sample(0.01, 0), 0.0);
    }
}

#[test]
fn eq_live_edits_preserve_unchanged_upstream_resonant_audio() {
    let mut settings = one(BandKind::Bell, 24000, 20000, Rolloff::Db24);
    settings.bands[0].frequency_millihz = 100000;
    settings.add_band(BandKind::LowPass, 1000.0, 48000).unwrap();
    let plan = settings.compile(48000).unwrap();
    let mut edited = Processor::new(&plan, 1).unwrap();
    let mut reference = Processor::new(&plan, 1).unwrap();
    let tone =
        |frame| (0.01 * (std::f64::consts::TAU * 100.0 * f64::from(frame) / 48000.0).sin()) as f32;
    for frame in 0..192000 {
        edited.process_sample(tone(frame), 0);
        reference.process_sample(tone(frame), 0);
    }
    let mut edited_power = 0.0;
    let mut reference_power = 0.0;
    for frame in 192000..288000 {
        if frame % 960 == 0 {
            settings.bands[1].frequency_millihz = if (frame / 960) % 2 == 0 {
                1000000
            } else {
                2000000
            };
            edited.set_target(&settings.compile(48000).unwrap());
        }
        edited_power += f64::from(edited.process_sample(tone(frame), 0)).powi(2);
        reference_power += f64::from(reference.process_sample(tone(frame), 0)).powi(2);
    }
    let edited_rms = (edited_power / 96000.0).sqrt();
    let reference_rms = (reference_power / 96000.0).sqrt();
    // The changed 1/2 kHz cut passes this bass tone; the earlier boost must survive.
    assert!(reference_rms > 0.10);
    assert!(
        edited_rms > reference_rms * 0.9,
        "edited {edited_rms} reference {reference_rms}"
    );
}

#[test]
fn eq_dsp_cut_q_changes_resonance_and_audition_preserves_it() {
    for kind in [BandKind::HighPass, BandKind::LowPass] {
        for slope in Rolloff::ALL.into_iter().skip(1).chain([Rolloff::Brickwall]) {
            let neutral = one(kind, 0, 707, slope).compile(48000).unwrap();
            let settings = one(kind, 0, 2000, slope);
            let resonant = settings.compile(48000).unwrap();
            let damped = one(kind, 0, 100, slope).compile(48000).unwrap();
            assert!(
                resonant.response_db(1000.0) > neutral.response_db(1000.0) + 8.0,
                "{kind:?} {slope:?}: Q must change the actual response"
            );
            assert!(damped.response_db(1000.0) < neutral.response_db(1000.0) - 15.0);
            let audition = settings.bands[0].audition_plan(48000).unwrap();
            for hz in [20.0, 500.0, 1000.0, 2000.0, 20000.0] {
                assert!((audition.response_db(hz) - resonant.response_db(hz)).abs() < 1e-8);
            }
        }
        // A single real pole has no independently adjustable resonance.
        let neutral = one(kind, 0, 707, Rolloff::Db6).compile(48000).unwrap();
        let changed = one(kind, 0, 20000, Rolloff::Db6).compile(48000).unwrap();
        for hz in [20.0, 500.0, 1000.0, 2000.0, 20000.0] {
            assert_eq!(changed.response_db(hz), neutral.response_db(hz));
        }
    }
}

#[test]
fn eq_dsp_cut_q_pcm_matches_the_plotted_response() {
    for kind in [BandKind::HighPass, BandKind::LowPass] {
        for slope in [
            Rolloff::Db12,
            Rolloff::Db18,
            Rolloff::Db96,
            Rolloff::Brickwall,
        ] {
            let plan = one(kind, 0, 2000, slope).compile(48000).unwrap();
            let mut pcm: Vec<_> = (0..48000)
                .map(|i| {
                    (0.005 * (std::f64::consts::TAU * 1000.0 * f64::from(i) / 48000.0).sin()) as f32
                })
                .collect();
            let mut processor = Processor::new(&plan, 1).unwrap();
            for block in pcm.chunks_mut(137) {
                processor.process_interleaved(block).unwrap();
            }
            let rms = (pcm[36000..]
                .iter()
                .map(|&s| f64::from(s).powi(2))
                .sum::<f64>()
                / 12000.0)
                .sqrt();
            let expected = 0.005 / 2.0_f64.sqrt() * 10.0_f64.powf(plan.response_db(1000.0) / 20.0);
            assert!(
                (rms - expected).abs() < 1e-7,
                "{kind:?} {slope:?}: {rms} vs {expected}"
            );
            assert!(!processor.failed());
        }
    }
}

#[test]
fn eq_live_cut_q_edits_remain_bounded_and_allocation_free() {
    for rate in [44100, 48000, 96000] {
        for kind in [BandKind::HighPass, BandKind::LowPass] {
            for slope in [Rolloff::Db12, Rolloff::Db96, Rolloff::Brickwall] {
                let initial = one(kind, 0, 20000, slope).compile(rate).unwrap();
                let plans: Vec<_> = [100, 707, 2000, 20000]
                    .into_iter()
                    .flat_map(|q| {
                        [1, 40, 1000, rate / 2 - 1].into_iter().map(move |hz| {
                            let mut settings = one(kind, 0, q, slope);
                            settings.bands[0].frequency_millihz = u64::from(hz) * 1000;
                            settings.compile(rate).unwrap()
                        })
                    })
                    .collect();
                let mut processor = Processor::new(&initial, 2).unwrap();
                let mut peak = 0.0_f32;
                let mut finite = true;
                let mut frame = 0;
                let allocations = crate::allocation_counter::measure(|| {
                    for plan in plans.iter().cycle().take(400) {
                        processor.set_target(plan);
                        for _ in 0..64 {
                            let sample = 0.005
                                * (std::f32::consts::TAU * 1000.0 * frame as f32 / rate as f32)
                                    .sin();
                            frame += 1;
                            for ch in 0..2 {
                                let output = processor
                                    .process_sample(if ch == 0 { sample } else { -sample }, ch);
                                finite &= output.is_finite();
                                peak = peak.max(output.abs());
                            }
                        }
                    }
                });
                assert!(
                    finite && processor.stable() && !processor.failed(),
                    "{kind:?} {slope:?} {rate}"
                );
                assert!(
                    peak < 0.3,
                    "Resonance must not compound across sections: {kind:?} {slope:?} {rate}: {peak}"
                );
                assert_eq!(allocations, 0);
            }
        }
    }
}
