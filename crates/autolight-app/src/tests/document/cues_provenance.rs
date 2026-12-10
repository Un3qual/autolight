use crate::document::{
    layers::{LayerId, LayerKind},
    provenance::audio::{AudioInput, SeparationMetadata},
};
use autolight_analysis::hpss::{Component, Settings};
use std::sync::Arc;

#[test]
fn analysis_inputs_clipboard_preserves_sources_and_legacy_json_is_valid() {
    let legacy = r#"{"processor":"SuperFlux","source":"song.mp3","event":"Onset","detected_seconds":1.0,"analysis_run":1}"#;
    let mut cue: crate::document::cues::CueProvenance = serde_json::from_str(legacy).unwrap();
    assert!(cue.audio_input.is_none());
    cue.audio_input = Some(Arc::new(
        crate::document::provenance::audio::AudioInputProvenance {
            key: crate::document::provenance::audio::SourceKey {
                track: 1,
                provider: AudioInput::Layer(LayerId::new(LayerKind::Harmonic, 10)),
                generation: 2,
            },
            name: "Harmonic".into(),
            filter: None,
            stem: None,
            binding: None,
            lineage: Vec::new().into(),
            separation: Some(SeparationMetadata {
                component: Component::Harmonic,
                settings: Settings::default(),
                version: autolight_analysis::hpss::VERSION.into(),
            }),
        },
    ));
    assert_eq!(
        serde_json::from_str::<crate::document::cues::CueProvenance>(
            &serde_json::to_string(&cue).unwrap()
        )
        .unwrap(),
        cue
    );
    let mut cues = crate::document::cues::CueEditor::new(480000, 48000);
    cues.accept_points(&[(1.0, cue.clone())], "a", Default::default())
        .unwrap();
    Arc::make_mut(cue.audio_input.as_mut().unwrap())
        .key
        .provider = AudioInput::Original;
    assert_eq!(
        cues.accept_points(&[(1.0, cue)], "b", Default::default())
            .unwrap(),
        1
    );
    assert_eq!(cues.items().len(), 2);
}
