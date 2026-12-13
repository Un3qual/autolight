use crate::{
    layers::{LayerId, LayerKind, Layers},
    processing::{
        inputs::{Queries, audio::AudioSources},
        jobs::Jobs,
    },
};
use autolight_analysis::beat_grid::BeatGrid;

#[test]
fn readiness_distinguishes_displayed_output_from_processing_input() {
    let layers = Layers::with_analysis();
    let jobs = Jobs::default();
    let mut sources = AudioSources::default();
    let queries = Queries::new(&layers, &sources, &jobs, BeatGrid::default(), false);
    assert!(queries.display_ready(LayerId::Annotations));
    assert!(!queries.display_ready(LayerId::Audio));
    assert!(!queries.display_ready(LayerId::Energy));
    assert_eq!(
        queries.input_ready(LayerId::Events).unwrap_err(),
        "Analyze the parent Onset Strength layer first"
    );
    assert!(queries.input_ready(LayerId::Energy).is_err());
    let (_dir, source) = autolight_audio::test_support::pcm_fixture(2, 17);
    sources.set_original(1, std::sync::Arc::new(source));
    let queries = Queries::new(&layers, &sources, &jobs, BeatGrid::default(), false);
    assert!(queries.display_ready(LayerId::Audio));
    assert!(queries.input_ready(LayerId::Energy).is_ok());
    assert!(!queries.display_ready(LayerId::Energy));
    assert!(!queries.applied_settings_match(LayerId::Energy).unwrap());
    assert!(
        queries
            .input_ready(LayerId::new(LayerKind::Energy, 999))
            .is_err()
    );
}

#[test]
fn density_missing_events_matches_live_demand_even_when_audio_is_ready() {
    use crate::document::layers::Placement;
    let mut layers = Layers::with_analysis();
    let mut jobs = Jobs::default();
    let mut sources = AudioSources::default();
    let (_dir, source) = autolight_audio::test_support::pcm_fixture(2, 17);
    sources.set_original(1, std::sync::Arc::new(source));
    let under = |parent| Placement {
        parent: Some(parent),
        before: None,
    };
    let id = layers
        .insert(LayerKind::Density, under(LayerId::Events))
        .unwrap();
    jobs.install(id, None);
    let q = Queries::new(&layers, &sources, &jobs, BeatGrid::default(), false);
    assert!(!q.input_stale(id));
    assert!(q.input_stale(LayerId::Events));
    assert_eq!(q.input_ready(id).err(), q.live_demand(id).err());
    assert_eq!(
        q.input_ready(id).unwrap_err(),
        "Update the parent events first"
    );
    assert!(
        layers
            .insert(LayerKind::Density, under(LayerId::Audio))
            .unwrap_err()
            .contains("Events")
    );
    assert!(
        layers
            .insert(LayerKind::Changes, under(LayerId::Audio))
            .unwrap_err()
            .contains("Density")
    );
}

#[test]
fn detector_choices_depend_on_layer_and_parent_kind() {
    use crate::layers::InputBinding;
    use LayerKind as K;
    use autolight_analysis::event_detection::DetectorKind as D;

    let points = [D::Peaks, D::Crossings];
    for (kind, parent, allowed) in [
        (
            K::Events,
            LayerId::OnsetStrength,
            &[D::Peaks, D::Crossings, D::AdaptivePeaks][..],
        ),
        (K::Events, LayerId::Energy, &points),
        (K::Changes, LayerId::Energy, &[D::Changes]),
        (K::Regions, LayerId::Energy, &[D::Regions]),
        (K::BeatFilter, LayerId::Events, &[D::BeatFilter]),
        (K::RegionFilter, LayerId::Events, &[D::RegionFilter]),
    ] {
        let binding = InputBinding {
            parent: Some(parent),
            revision: 0,
        };
        for detector in [
            D::Peaks,
            D::Crossings,
            D::AdaptivePeaks,
            D::Changes,
            D::Regions,
            D::BeatFilter,
            D::RegionFilter,
        ] {
            assert_eq!(
                kind.accepts_detector(binding, detector),
                allowed.contains(&detector),
                "{kind:?} under {parent:?} with {detector:?}"
            );
        }
    }
}
