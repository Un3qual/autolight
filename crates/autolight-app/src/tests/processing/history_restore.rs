//! Real model restoration and freshness checks, without mounting a window.
use crate::{
    document::{
        history::{History, Options},
        layers::{LayerId, LayerKind, Layers, Placement},
        results::curves::CurveAnalysis,
    },
    processing::{
        graph::restore::restore_model,
        inputs::{Queries, audio::AudioSources},
        jobs::Jobs,
    },
};
use autolight_analysis::signal_curve::SignalCurve;
use autolight_audio::test_support::AudioFixture;
use std::sync::{Arc, atomic::Ordering};

fn options() -> Options {
    Options {
        grid: Default::default(),
        snap_enabled: true,
        default_theme: "blue",
    }
}
fn install(layers: &Layers) -> Jobs {
    let mut jobs = Jobs::default();
    for r in layers.records() {
        jobs.install(r.id, None);
    }
    jobs
}
fn publish_strength(layers: &mut Layers, sources: &AudioSources, jobs: &Jobs) {
    let q = Queries::new(layers, sources, jobs, Default::default(), false);
    let origin = q.computation_origin(LayerId::OnsetStrength).unwrap();
    let input = q
        .analysis_source(LayerId::OnsetStrength)
        .unwrap()
        .provenance();
    layers
        .curve_result_mut(&LayerId::OnsetStrength)
        .unwrap()
        .output = Some(Arc::new(CurveAnalysis::strength(
        Some(input),
        Arc::new(SignalCurve::new(vec![0.0, 1.0], 0.5, 1.0).unwrap()),
    )));
    layers.retain_origin(LayerId::OnsetStrength, Some(origin));
}
#[test]
fn restore_keeps_compatible_newer_completion_after_retiring_a_scan() {
    let mut layers = Layers::with_analysis();
    let saved = History::default().capture(&layers, options());
    let mut jobs = install(&layers);
    let fixture = AudioFixture::new(8000, 1, 8000, |_, _| 0.0);
    let mut sources = AudioSources::default();
    sources.set_original(1, fixture.source);
    publish_strength(&mut layers, &sources, &jobs);
    let newer = layers
        .record(LayerId::OnsetStrength)
        .unwrap()
        .computation
        .clone();
    let id = LayerId::OnsetStrength;
    let origin = Queries::new(&layers, &sources, &jobs, saved.options.grid, false)
        .computation_origin(id)
        .unwrap();
    let token = jobs.begin(id, origin, 1).unwrap();
    restore_model(&mut layers, &mut jobs, &sources, false, &saved);
    assert!(token.load(Ordering::Relaxed));
    assert!(jobs.get(&LayerId::OnsetStrength).unwrap().token().is_none());
    assert!(Arc::ptr_eq(
        &layers.record(LayerId::OnsetStrength).unwrap().computation,
        &newer
    ));
    assert!(
        Queries::new(&layers, &sources, &jobs, saved.options.grid, false)
            .computation_current(LayerId::OnsetStrength)
    );
}
#[test]
fn restore_rejects_newer_completion_after_an_authored_result_edit() {
    let mut layers = Layers::with_analysis();
    let saved = History::default().capture(&layers, options());
    let mut jobs = install(&layers);
    let fixture = AudioFixture::new(8000, 1, 8000, |_, _| 0.0);
    let mut sources = AudioSources::default();
    sources.set_original(1, fixture.source);
    layers.mark_result_edited(LayerId::OnsetStrength);
    publish_strength(&mut layers, &sources, &jobs);
    restore_model(&mut layers, &mut jobs, &sources, false, &saved);
    assert!(
        layers
            .curve_result(&LayerId::OnsetStrength)
            .unwrap()
            .output
            .is_none()
    );
    assert!(Arc::ptr_eq(
        &layers.record(LayerId::OnsetStrength).unwrap().computation,
        &saved
            .layers
            .record(LayerId::OnsetStrength)
            .unwrap()
            .computation
    ));
}
#[test]
fn restore_preserves_the_occupied_eq_slot_until_its_worker_drains() {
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
    let saved = History::default().capture(&layers, options());
    let mut jobs = install(&layers);
    let mut sources = AudioSources::default();
    sources.set_original(1, AudioFixture::new(8000, 1, 64, |_, _| 0.0).source);
    let origin = Queries::new(&layers, &sources, &jobs, saved.options.grid, false)
        .computation_origin(eq)
        .unwrap();
    let token = jobs.begin(eq, origin.clone(), 1).unwrap();
    restore_model(&mut layers, &mut jobs, &sources, false, &saved);
    assert!(token.load(Ordering::Relaxed));
    assert!(jobs.get(&eq).unwrap().owns(&token));
    assert!(jobs.begin(eq, origin.clone(), 1).is_none());
    assert!(jobs.get_mut(&eq).unwrap().finish(&token, Ok(())).is_err());
    assert!(jobs.begin(eq, origin, 1).is_some());
}
#[test]
fn restore_refresh_policy_keeps_missing_events_and_density_distinct_from_scans() {
    let mut layers = Layers::with_analysis();
    let density = layers
        .insert(
            LayerKind::Density,
            Placement {
                parent: Some(LayerId::Events),
                before: None,
            },
        )
        .unwrap();
    let balance = layers
        .insert(
            LayerKind::FrequencyBalance,
            Placement {
                parent: Some(LayerId::Audio),
                before: None,
            },
        )
        .unwrap();
    let (sources, jobs) = (AudioSources::default(), Jobs::default());
    let q = Queries::new(&layers, &sources, &jobs, Default::default(), false);
    for id in [LayerId::Events, LayerId::Changes, density] {
        assert!(q.restored_needs_update(id), "{id:?}");
    }
    for id in [
        LayerId::Energy,
        LayerId::OnsetStrength,
        LayerId::Sections,
        balance,
    ] {
        assert!(!q.restored_needs_update(id), "{id:?}");
    }
}
