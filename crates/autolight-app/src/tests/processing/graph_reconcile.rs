use crate::{
    document::layers::{LayerId, LayerKind, Layers, Placement},
    processing::{
        graph::{
            Change,
            invalidation::AuditionInvalidation,
            reconcile::{CompletionRefresh, DependentWork},
        },
        inputs::{Queries, audio::AudioSources},
        jobs::Jobs,
    },
};

#[test]
fn followup_work_borrows_eq_settings_and_only_schedules_supported_dependents() {
    let mut layers = Layers::with_analysis();
    let eq = layers
        .insert(
            LayerKind::FrequencyFilter,
            Placement {
                parent: Some(LayerId::Audio),
                before: None,
            },
        )
        .unwrap();
    let (sources, jobs) = (AudioSources::default(), Jobs::default());
    let queries = Queries::new(&layers, &sources, &jobs, Default::default(), false);
    let Some(DependentWork::Eq(settings)) = queries.dependent_work(eq) else {
        panic!("EQ followup");
    };
    assert!(std::ptr::eq(settings, layers.eq(eq).unwrap()));
    assert!(matches!(
        queries.dependent_work(LayerId::Events),
        Some(DependentWork::Cached)
    ));
    assert!(queries.dependent_work(LayerId::Energy).is_none());
    assert!(queries.dependent_work(LayerId::Annotations).is_none());
}
#[test]
fn completion_staging_keeps_queue_drain_before_cached_or_dependent_refresh() {
    assert!(matches!(
        Change::Completed {
            published: false,
            queued: true
        }
        .completion_refresh(LayerKind::FrequencyFilter),
        Some(CompletionRefresh::Queue)
    ));
    assert!(matches!(
        Change::Completed {
            published: false,
            queued: false
        }
        .completion_refresh(LayerKind::Energy),
        Some(CompletionRefresh::Cached)
    ));
    assert!(
        Change::Completed {
            published: true,
            queued: false
        }
        .completion_refresh(LayerKind::OnsetStrength)
        .is_none()
    );
    assert!(Change::Requested.invalidates_signals(LayerKind::OnsetStrength));
    assert!(Change::Requested.invalidates_signals(LayerKind::Events));
    assert!(!Change::Requested.invalidates_signals(LayerKind::FrequencyFilter));
    assert!(!Change::Requested.invalidates_signals(LayerKind::Sections));
}
#[test]
fn failed_full_scan_can_refresh_retained_curve_children_only_after_processing_stops() {
    use std::sync::Arc;
    let mut layers = Layers::with_analysis();
    let curve = Arc::new(
        autolight_analysis::signal_curve::SignalCurve::new(vec![0.0, 1.0], 0.5, 1.0).unwrap(),
    );
    layers
        .curve_result_mut(&LayerId::OnsetStrength)
        .unwrap()
        .output = Some(Arc::new(
        crate::document::results::curves::CurveAnalysis::strength(None, curve),
    ));
    let (sources, jobs) = (AudioSources::default(), Jobs::default());
    let queries = Queries::new(&layers, &sources, &jobs, Default::default(), false);
    let failed = Change::Completed {
        published: false,
        queued: false,
    };
    assert!(queries.completed_dependents_ready(LayerId::OnsetStrength, failed, false));
    assert!(!queries.completed_dependents_ready(LayerId::OnsetStrength, failed, true));
    assert!(!queries.completed_dependents_ready(LayerId::Events, failed, false));
    assert!(queries.completed_dependents_ready(
        LayerId::Events,
        Change::Completed {
            published: false,
            queued: true
        },
        false
    ));
}
#[test]
fn hpss_publication_retains_listening_only_for_the_heard_processed_branch() {
    let mut layers = Layers::with_analysis();
    let harmonic = layers
        .insert(
            LayerKind::Harmonic,
            Placement {
                parent: Some(LayerId::Audio),
                before: None,
            },
        )
        .unwrap();
    let child = layers
        .insert(
            LayerKind::FrequencyFilter,
            Placement {
                parent: Some(harmonic),
                before: None,
            },
        )
        .unwrap();
    let (sources, jobs) = (AudioSources::default(), Jobs::default());
    let queries = Queries::new(&layers, &sources, &jobs, Default::default(), false);
    assert!(
        queries.audio_publication_policy(harmonic, false, Some(child))
            == AuditionInvalidation::Fallback
    );
    assert!(
        queries.audio_publication_policy(harmonic, true, Some(child))
            == AuditionInvalidation::RetainApplied
    );
    assert!(
        queries.audio_publication_policy(harmonic, true, Some(LayerId::Audio))
            == AuditionInvalidation::Fallback
    );
    assert!(
        queries.audio_publication_policy(child, false, None) == AuditionInvalidation::RetainApplied
    );
}
