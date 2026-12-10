use crate::{
    layers::{LayerId, LayerKind, Layers},
    processing::{
        inputs::{Queries, audio::AudioSources},
        jobs::Jobs,
    },
};

#[test]
fn readiness_distinguishes_displayed_output_from_processing_input() {
    let layers = Layers::default();
    let jobs = Jobs::default();
    let mut sources = AudioSources::default();
    let queries = Queries::new(&layers, &sources, &jobs, Default::default(), false);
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
    let queries = Queries::new(&layers, &sources, &jobs, Default::default(), false);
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
