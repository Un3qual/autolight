use crate::{
    document::results::curves::CurveAnalysis,
    layers::{InputBinding, LayerId, LayerKind, Layers, Placement},
    processing::{
        branches::{duplicate_branch, install_layer},
        inputs::{
            Queries,
            audio::{AudioSources, FilterMetadata, ProcessingMetadata},
        },
        jobs::Jobs,
    },
};
use std::sync::Arc;

#[test]
fn copied_audio_branch_republishes_provider_and_rebinds_current_child_without_pcm_copy() {
    let mut layers = Layers::with_analysis();
    let mut jobs = Jobs::default();
    let mut sources = AudioSources::default();
    let (_dir, source) = autolight_audio::test_support::pcm_fixture(2, 17);
    let source = Arc::new(source);
    sources.set_original(1, source.clone());
    let eq = layers
        .insert(
            LayerKind::FrequencyFilter,
            Placement {
                parent: Some(LayerId::Audio),
                before: None,
            },
        )
        .unwrap();
    let strength = layers
        .insert(
            LayerKind::OnsetStrength,
            Placement {
                parent: Some(eq),
                before: None,
            },
        )
        .unwrap();
    let grid = Default::default();
    for id in [eq, strength] {
        install_layer(&mut layers, &mut jobs, &mut sources, id, None, grid, false);
    }
    let queries = Queries::new(&layers, &sources, &jobs, grid, false);
    let input = queries.analysis_source(eq).unwrap();
    let origin = queries.computation_origin(eq).unwrap();
    let output = sources
        .publish(
            eq,
            &input,
            source.clone(),
            ProcessingMetadata::FrequencyFilter(FilterMetadata {
                settings: layers.eq(eq).unwrap().clone(),
                version: autolight_audio::eq::settings::VERSION.into(),
            }),
        )
        .unwrap();
    layers.filters_result_mut(&eq).unwrap().completed.output = Some(output);
    layers.retain_origin(eq, Some(origin));
    let queries = Queries::new(&layers, &sources, &jobs, grid, false);
    let input = queries.analysis_source(strength).unwrap();
    let origin = queries.computation_origin(strength).unwrap();
    let curve = Arc::new(
        autolight_analysis::signal_curve::SignalCurve::new(
            vec![0.1, 0.9],
            0.0001,
            source.duration_seconds(),
        )
        .unwrap(),
    );
    layers.onset_strength_result_mut(&strength).unwrap().output = Some(Arc::new(
        CurveAnalysis::strength(Some(input.provenance()), curve.clone()),
    ));
    layers.retain_origin(strength, Some(origin));
    let pairs = duplicate_branch(&mut layers, &mut jobs, &mut sources, eq, grid, false).unwrap();
    assert_eq!(pairs.len(), 2);
    let copy = pairs[0].1;
    let child = pairs[1].1;
    assert_eq!(layers.binding(child).unwrap().parent, Some(copy));
    let queries = Queries::new(&layers, &sources, &jobs, grid, false);
    let copied = queries.audio_source_ref(copy).unwrap();
    assert_eq!(
        copied.key.provider,
        crate::document::provenance::audio::AudioInput::Layer(copy)
    );
    assert!(Arc::ptr_eq(&copied.source, &source));
    assert!(queries.computation_current(copy));
    assert!(queries.computation_current(child));
    assert!(Arc::ptr_eq(
        &queries
            .curve_snapshot(InputBinding {
                parent: Some(child),
                revision: 0
            })
            .unwrap()
            .curve,
        &curve
    ));
    assert_eq!(queries.applied_input(child).unwrap().key, copied.key);
    assert!(jobs.get(&copy).unwrap().token().is_none());
    assert!(jobs.get(&child).unwrap().token().is_none());
    assert!(
        queries
            .validate_layer_move(
                child,
                Placement {
                    parent: Some(LayerId::Audio),
                    before: None
                }
            )
            .is_err()
    );
}

#[test]
fn branch_placement_keeps_detector_constraints_without_a_window() {
    let layers = Layers::with_analysis();
    let jobs = Jobs::default();
    let sources = AudioSources::default();
    let queries = Queries::new(&layers, &sources, &jobs, Default::default(), false);
    assert!(queries.can_add_child(LayerKind::Energy, LayerId::Audio));
    assert!(!queries.can_add_child(LayerKind::Energy, LayerId::Annotations));
    assert_eq!(
        queries
            .validate_layer_move(
                LayerId::Events,
                Placement {
                    parent: Some(LayerId::Energy),
                    before: None
                }
            )
            .unwrap_err(),
        "Adaptive Peaks requires an Onset Strength parent"
    );
}
