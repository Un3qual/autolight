//! Exercise the real graph/runtime owners without mounting a window.
use crate::{
    document::{
        layers::{LayerId, LayerKind, Layers, Placement},
        provenance::audio::{AudioInput, SourceKey, SourceSnapshot},
    },
    processing::{
        graph::invalidation::{AuditionInvalidation, Invalidation},
        inputs::{Queries, audio::AudioSources},
        jobs::Jobs,
    },
};
use autolight_analysis::beat_grid::BeatGrid;
use std::sync::{Arc, atomic::Ordering};

fn install(layers: &Layers) -> Jobs {
    let mut jobs = Jobs::default();
    for record in layers.records() {
        jobs.install(record.id, None);
    }
    jobs
}
fn apply(
    layers: &mut Layers,
    jobs: &mut Jobs,
    primary: &[LayerId],
    roots: &[LayerId],
    include_roots: bool,
    policy: AuditionInvalidation,
    (drag, audition): (Option<LayerId>, AudioInput),
) -> crate::processing::graph::invalidation::Effects {
    let sources = AudioSources::default();
    let queries = Queries::new(layers, &sources, jobs, BeatGrid::default(), false);
    let invalidation = Invalidation::new(&queries, primary, roots, include_roots, policy);
    invalidation.apply(layers, jobs, drag, audition)
}
#[test]
fn invalidation_diamond_cancels_each_layer_once_and_keeps_root_feedback() {
    let mut layers = Layers::with_analysis();
    let regions = layers
        .insert(
            LayerKind::Regions,
            Placement {
                parent: Some(LayerId::Energy),
                before: None,
            },
        )
        .unwrap();
    let first = layers
        .insert(
            LayerKind::RegionFilter,
            Placement {
                parent: Some(LayerId::Events),
                before: None,
            },
        )
        .unwrap();
    let second = layers
        .insert(
            LayerKind::RegionFilter,
            Placement {
                parent: Some(first),
                before: None,
            },
        )
        .unwrap();
    for id in [first, second] {
        layers.edit_settings(id, |s| {
            if let crate::document::settings::Settings::Detector(s) = s {
                s.region_source = Some(regions);
            }
        });
    }
    let mut jobs = install(&layers);
    let mut sources = AudioSources::default();
    sources.set_original(
        1,
        autolight_audio::test_support::AudioFixture::new(8000, 1, 64, |_, _| 0.0).source,
    );
    let tokens: Vec<_> = [regions, first, second]
        .into_iter()
        .map(|id| {
            let queries = Queries::new(&layers, &sources, &jobs, BeatGrid::default(), false);
            let input = queries.analysis_source(id).unwrap();
            let origin = queries.origin_for_input(id, &input).unwrap();
            let token = jobs.begin(id, origin, 1).unwrap();
            jobs.get_mut(&id).unwrap().message = Some("old feedback".into());
            (id, token)
        })
        .collect();
    let unrelated = layers.record(LayerId::Events).unwrap().computation.clone();
    let effects = apply(
        &mut layers,
        &mut jobs,
        &[],
        &[LayerId::Energy],
        false,
        AuditionInvalidation::RetainApplied,
        (Some(second), AudioInput::Layer(LayerId::Audio)),
    );
    for (id, token) in tokens {
        assert!(token.load(Ordering::Relaxed));
        assert_eq!(jobs.get(&id).unwrap().queue().generation, 1, "{id:?}");
    }
    assert_eq!(
        jobs.get(&first).unwrap().message.as_deref(),
        Some("old feedback")
    );
    assert!(jobs.get(&second).unwrap().message.is_none());
    assert!(effects.cancel_event_drag);
    assert!(!effects.listen_to_original);
    assert!(effects.cancelled.is_empty());
    assert!(Arc::ptr_eq(
        &unrelated,
        &layers.record(LayerId::Events).unwrap().computation
    ));
}
#[test]
fn invalidation_keeps_available_and_retained_audio_separate_without_freeing_worker() {
    for policy in [
        AuditionInvalidation::Fallback,
        AuditionInvalidation::RetainApplied,
    ] {
        let mut layers = Layers::with_analysis();
        let id = layers
            .insert(
                LayerKind::FrequencyFilter,
                Placement {
                    parent: Some(LayerId::Audio),
                    before: None,
                },
            )
            .unwrap();
        let source =
            autolight_audio::test_support::AudioFixture::new(48000, 1, 64, |_, _| 0.0).source;
        let audio = Arc::new(SourceSnapshot {
            key: SourceKey {
                track: 1,
                provider: AudioInput::Layer(id),
                generation: 1,
            },
            name: "EQ".into(),
            source,
            separation: None,
            filter: None,
            stem: None,
            lineage: Arc::from([]),
            applied_input: None,
        });
        layers.filters_result_mut(&id).unwrap().completed.output = Some(audio.clone());
        layers.computation_mut(id).unwrap().available = true;
        let mut jobs = install(&layers);
        let mut sources = AudioSources::default();
        sources.set_original(1, audio.source.clone());
        let origin = Queries::new(&layers, &sources, &jobs, BeatGrid::default(), false)
            .computation_origin(id)
            .unwrap();
        let token = jobs.begin(id, origin, 1).unwrap();
        let saved = layers.record(id).unwrap().computation.clone();
        let effects = apply(
            &mut layers,
            &mut jobs,
            &[id],
            &[],
            true,
            policy,
            (None, AudioInput::Layer(id)),
        );
        assert!(!layers.record(id).unwrap().computation.available);
        assert!(saved.available);
        let crate::document::results::ResultData::Audio(saved_audio) = &saved.data else {
            panic!("audio producer");
        };
        assert!(Arc::ptr_eq(saved_audio.output.as_ref().unwrap(), &audio));
        assert_eq!(
            layers.filters_result(&id).unwrap().output.is_some(),
            policy == AuditionInvalidation::RetainApplied
        );
        assert_eq!(
            effects.listen_to_original,
            policy == AuditionInvalidation::Fallback
        );
        assert!(token.load(Ordering::Relaxed));
        assert!(jobs.get(&id).unwrap().owns(&token));
    }
}
#[test]
fn invalidation_overlapping_primary_and_secondary_paths_visit_once() {
    let mut layers = Layers::with_analysis();
    let ids = layers.subtree_ids(LayerId::Audio);
    let mut jobs = install(&layers);
    let effects = apply(
        &mut layers,
        &mut jobs,
        &ids[1..],
        &[LayerId::Energy],
        true,
        AuditionInvalidation::RetainApplied,
        (Some(LayerId::Changes), AudioInput::Original),
    );
    for id in &ids[1..] {
        assert_eq!(jobs.get(id).unwrap().queue().generation, 1, "{id:?}");
    }
    assert!(effects.cancel_event_drag);
    assert!(!effects.listen_to_original);
}
#[test]
fn invalidation_with_no_inputs_preserves_document_and_jobs() {
    let mut layers = Layers::with_analysis();
    let saved = layers.clone();
    let mut jobs = install(&layers);
    let effects = apply(
        &mut layers,
        &mut jobs,
        &[],
        &[],
        false,
        AuditionInvalidation::Fallback,
        (Some(LayerId::Changes), AudioInput::Layer(LayerId::Audio)),
    );
    assert!(layers.same_document(&saved));
    assert!(
        layers
            .records()
            .iter()
            .all(|r| Arc::ptr_eq(&r.computation, &saved.record(r.id).unwrap().computation))
    );
    assert!(effects.cancelled.is_empty());
    assert!(!effects.cancel_event_drag && !effects.listen_to_original);
    assert!(
        layers
            .records()
            .iter()
            .all(|r| jobs.get(&r.id).unwrap().queue().generation == 0)
    );
}
