use crate::document::{
    layers::{LayerId, Layers},
    parameters::{Scale, linear, logarithmic},
    selection::EventSelection,
    settings::Settings,
};
use autolight_analysis::{energy_detection::methods, section_detection::dsp};
use std::sync::Arc;

#[test]
fn energy_projection_preserves_inactive_drafts_across_method_switches() {
    let draft = methods::Config {
        aggregation: methods::Aggregation::Beat,
        aggregation_seconds: 7.5,
        attack_seconds: 2.4,
        release_seconds: 12.0,
        novelty_seconds: 6.0,
        band_weights: [8.0, 2.0, 4.0],
        ..Default::default()
    };
    let authored = Settings::Energy(draft);
    let expected = methods::Config {
        aggregation: methods::Aggregation::Beat,
        ..Default::default()
    };
    assert_eq!(authored.effective().unwrap(), Settings::Energy(expected));
    assert_eq!(authored, Settings::Energy(draft));

    let envelope = Settings::Energy(methods::Config {
        method: methods::Method::Envelope,
        ..draft
    });
    assert_eq!(
        envelope.effective().unwrap(),
        Settings::Energy(methods::Config {
            method: methods::Method::Envelope,
            attack_seconds: 2.4,
            release_seconds: 12.0,
            ..expected
        })
    );
}

#[test]
fn section_projection_ignores_inactive_values_and_rejects_invalid_active_values() {
    let draft = dsp::Settings {
        algorithm: dsp::Algorithm::Spectral,
        groups: 4,
        minimum_seconds: 12.0,
        sensitivity: -1.0,
        context_seconds: 99.0,
    };
    let authored = Settings::Sections(draft);
    assert_eq!(
        authored.effective().unwrap(),
        Settings::Sections(dsp::Settings {
            sensitivity: 100.0,
            context_seconds: 8.0,
            ..draft
        })
    );
    assert_eq!(authored, Settings::Sections(draft));
    assert!(
        Settings::Sections(dsp::Settings {
            groups: 13,
            ..draft
        })
        .effective()
        .is_err()
    );

    let sonara = Settings::Sections(dsp::Settings {
        algorithm: dsp::Algorithm::Sonara,
        groups: 0,
        ..draft
    });
    assert_eq!(
        sonara.effective().unwrap(),
        Settings::Sections(dsp::Settings {
            algorithm: dsp::Algorithm::Sonara,
            sensitivity: 50.0,
            minimum_seconds: 8.0,
            context_seconds: 4.0,
            groups: 8,
        })
    );
}

#[test]
fn direct_section_results_store_canonical_settings_and_reuse_scores() {
    use crate::document::results::sections::SectionAnalysis;
    use std::sync::atomic::AtomicBool;
    let profile = Arc::new(dsp::Profile {
        features: vec![[0.0; dsp::FEATURE_COUNT]; 24],
        levels_db: vec![-20.0; 24],
        sonara_boundaries: None,
        duration: 12.0,
        step_seconds: dsp::STEP_SECONDS,
    });
    let cancel = AtomicBool::new(false);
    for algorithm in [dsp::Algorithm::TimbreHarmony, dsp::Algorithm::Energy] {
        let draft = dsp::Settings {
            algorithm,
            groups: 3,
            ..Default::default()
        };
        let first = SectionAnalysis::derive(profile.clone(), draft, &cancel).unwrap();
        let changed = first
            .rederive(
                dsp::Settings {
                    groups: 12,
                    ..draft
                },
                &cancel,
            )
            .unwrap();
        assert_eq!(first.settings, dsp::Settings { groups: 8, ..draft });
        assert_eq!(first.settings, changed.settings);
        assert_eq!(first.starts, changed.starts);
        assert!(Arc::ptr_eq(&first.scores, &changed.scores));
        assert_eq!(draft.groups, 3);
    }
}

#[test]
fn document_clones_share_completed_nodes_but_keep_authored_edits_independent() {
    let mut layers = Layers::with_analysis();
    let saved = layers.clone();
    layers.selected = LayerId::Audio;
    layers.event = Some(EventSelection::single(LayerId::Events, 1, 0));
    assert!(
        layers.same_document(&saved),
        "selection stays outside authored equality"
    );
    assert!(Arc::ptr_eq(
        &layers.record(LayerId::Energy).unwrap().computation,
        &saved.record(LayerId::Energy).unwrap().computation,
    ));
    layers.curve_result_mut(&LayerId::Energy).unwrap().run = 1;
    assert!(!Arc::ptr_eq(
        &layers.record(LayerId::Energy).unwrap().computation,
        &saved.record(LayerId::Energy).unwrap().computation,
    ));
    assert_eq!(saved.curve_result(&LayerId::Energy).unwrap().run, 0);
    layers.appearance_mut(LayerId::Audio).unwrap().theme = "rgb";
    assert_eq!(saved.appearance(LayerId::Audio).unwrap().theme, "blue");
    assert!(!layers.same_document(&saved));
}

#[test]
fn borrowed_numeric_fields_preserve_display_units_rounding_and_scale() {
    let mut frequency = 20_000_u64;
    let mut field = logarithmic("min", &mut frequency, 1.0..=24_000.0, 0.001).units(1000.0);
    assert_eq!(field.get(), 20.0);
    assert_eq!(field.scale, Scale::Logarithmic);
    field.set(40.25);
    assert_eq!(frequency, 40_250);
    let mut count = 3_u8;
    let mut field = linear("groups", &mut count, 2.0..=12.0, 1.0);
    assert_eq!(field.scale, Scale::Linear);
    field.set(4.9);
    assert_eq!(count, 4, "u8 fields keep the existing conversion policy");
}

#[test]
fn authored_settings_edits_preserve_inactive_values_and_report_noops() {
    let mut layers = Layers::with_analysis();
    let saved = layers.clone();
    assert!(!layers.edit_settings(LayerId::Energy, |_| {}));
    assert!(layers.edit_settings(LayerId::Energy, |settings| {
        let Settings::Energy(c) = settings else {
            panic!("energy")
        };
        c.attack_seconds = 2.0;
    }));
    assert_eq!(layers.energy(LayerId::Energy).unwrap().attack_seconds, 2.0);
    assert_ne!(
        layers.energy(LayerId::Energy),
        saved.energy(LayerId::Energy)
    );
    assert!(layers.edit_settings(LayerId::Changes, |settings| {
        let Settings::Detector(c) = settings else {
            panic!("detector")
        };
        c.threshold = 20.0;
        c.rearm = 90.0;
    }));
    let c = layers.detector(LayerId::Changes).unwrap();
    assert_eq!(
        c.rearm,
        autolight_analysis::event_detection::CrossingSettings::maximum_rearm(c.threshold)
    );
}

#[test]
fn appearance_and_label_edits_keep_completed_identity_and_snapshot_values() {
    let mut layers = Layers::with_analysis();
    let saved = layers.clone();
    let mut appearance = *layers.appearance(LayerId::Audio).unwrap();
    assert!(!layers.set_appearance(LayerId::Audio, appearance));
    appearance.theme = "rgb";
    assert!(layers.set_appearance(LayerId::Audio, appearance));
    assert!(layers.set_label(LayerId::Energy, "  Untrimmed draft  ".into()));
    assert!(!layers.set_label(LayerId::Energy, "  Untrimmed draft  ".into()));
    assert_eq!(
        layers.record(LayerId::Energy).unwrap().label,
        "  Untrimmed draft  "
    );
    assert_eq!(saved.appearance(LayerId::Audio).unwrap().theme, "blue");
    assert!(std::sync::Arc::ptr_eq(
        &layers.record(LayerId::Energy).unwrap().computation,
        &saved.record(LayerId::Energy).unwrap().computation,
    ));
}

#[test]
fn import_offset_updates_visit_beats_in_record_order_and_keep_snapshots_independent() {
    let mut layers = Layers::with_analysis();
    for i in 0..128 {
        layers
            .add(if i % 2 == 0 {
                crate::document::layers::LayerKind::Beats
            } else {
                crate::document::layers::LayerKind::Energy
            })
            .unwrap();
    }
    let ids: Vec<_> = layers
        .records()
        .iter()
        .filter(|r| matches!(r.settings, Settings::Beat { .. }))
        .map(|r| r.id)
        .collect();
    for (i, id) in ids.iter().enumerate() {
        layers.edit_settings(*id, |s| {
            *s = Settings::Beat {
                offset_ms: if i % 2 == 0 { 500.0 } else { -500.0 },
            }
        });
    }
    let saved = layers.clone();
    let mut visited = Vec::new();
    for (id, offset_ms, result) in layers.clamp_beat_offsets(80.0, 2.0) {
        assert!(result.is_ok());
        assert_eq!(offset_ms.abs(), 80.0);
        visited.push(id);
    }
    assert_eq!(visited, ids);
    for id in &ids {
        let Settings::Beat { offset_ms } = layers.record(*id).unwrap().settings else {
            panic!("beat")
        };
        assert_eq!(offset_ms.abs(), 80.0);
        let Settings::Beat { offset_ms } = saved.record(*id).unwrap().settings else {
            panic!("beat")
        };
        assert_eq!(offset_ms.abs(), 500.0);
        assert_eq!(saved.analysis_result(id).unwrap().offset_seconds, 0.0);
    }
    assert_eq!(
        layers
            .clamp_beat_offsets(80.0, 0.01)
            .filter(|(_, _, result)| result.is_err())
            .count(),
        ids.len()
    );
}

// The same unchanged-API probe is compiled against baseline and candidate production.
#[test]
#[ignore = "frozen release settings comparison"]
fn execution_settings_comparison() {
    use std::{
        collections::hash_map::DefaultHasher,
        hash::{Hash, Hasher},
        hint::black_box,
        time::Instant,
    };
    let mut drafts = Vec::new();
    for algorithm in dsp::Algorithm::ALL {
        for groups in [0, 2, 8, 12, 13, 255] {
            for sensitivity in [-1.0, 0.0, 31.25, 100.0, 101.0, f32::NAN] {
                for minimum_seconds in [0.0, 1.0, 8.0, 120.0, f32::INFINITY] {
                    for context_seconds in [0.0, 1.0, 8.0, 30.0, 31.0, f32::NAN] {
                        drafts.push(Settings::Sections(dsp::Settings {
                            algorithm,
                            groups,
                            sensitivity,
                            minimum_seconds,
                            context_seconds,
                        }));
                    }
                }
            }
        }
    }
    for method in methods::Method::ALL {
        for band in methods::Band::ALL {
            for aggregation in methods::Aggregation::ALL {
                let base = methods::Config {
                    method,
                    band,
                    aggregation,
                    smoothing_seconds: 0.5,
                    aggregation_seconds: 2.0,
                    attack_seconds: 0.1,
                    release_seconds: 2.0,
                    novelty_seconds: 4.0,
                    band_weights: [2.0, 3.0, 5.0],
                };
                drafts.push(Settings::Energy(base));
                for invalid in [f32::NAN, f32::INFINITY, -1.0, 0.0, 50.0] {
                    for field in 0..7 {
                        let mut c = base;
                        match field {
                            0 => c.smoothing_seconds = invalid,
                            1 => c.aggregation_seconds = invalid,
                            2 => c.attack_seconds = invalid,
                            3 => c.release_seconds = invalid,
                            4 => c.novelty_seconds = invalid,
                            5 => c.band_weights = [invalid, 1.0, 2.0],
                            _ => c.band_weights = [0.0; 3],
                        }
                        drafts.push(Settings::Energy(c));
                    }
                }
            }
        }
    }
    let mut fingerprint = DefaultHasher::new();
    let mut successes = 0;
    for draft in &drafts {
        let before = format!("{draft:?}");
        let output = draft.effective();
        if output.is_ok() {
            successes += 1;
        }
        format!("{output:?}").hash(&mut fingerprint);
        assert_eq!(format!("{draft:?}"), before);
    }
    eprintln!(
        "SETTINGS_CASES total={} successes={successes} hash={:016x}",
        drafts.len(),
        fingerprint.finish()
    );
    let mut samples = [0.0_f64; 9];
    for sample in &mut samples {
        let start = Instant::now();
        for _ in 0..32 {
            for draft in &drafts {
                let _ = black_box(black_box(draft).effective());
            }
        }
        *sample = start.elapsed().as_nanos() as f64 / (32 * drafts.len()) as f64;
    }
    samples.sort_by(f64::total_cmp);
    eprintln!("SETTINGS_PROBE projection_ns={:.3}", samples[4]);
}
