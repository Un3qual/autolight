//! Canonical source/currentness/resource contracts on the actual application library.
use crate::layers::{LayerId, LayerKind};
use crate::processing::inputs::audio::{AudioInput, SourceSnapshot};
use autolight_audio::eq::settings::{EqSettings, VERSION};
use std::sync::Arc;
#[test]
fn borrowed_and_captured_resolution_share_the_stored_record() {
    use crate::{
        layers::Layers,
        processing::{
            inputs::{Queries, audio::AudioSources},
            jobs::Jobs,
        },
    };
    use std::borrow::Borrow;

    let layers = Layers::default();
    let jobs = Jobs::default();
    let mut sources = AudioSources::default();
    let (_dir, source) = autolight_audio::test_support::pcm_fixture(1, 503);
    sources.set_original(1, Arc::new(source));
    let queries = Queries::new(&layers, &sources, &jobs, Default::default(), false);
    let borrowed = queries.resolve_source_ref(AudioInput::Original).unwrap();
    let captured = queries.resolve_source(AudioInput::Original).unwrap();
    assert!(
        std::ptr::eq(
            Borrow::<SourceSnapshot>::borrow(borrowed),
            Borrow::<SourceSnapshot>::borrow(&captured),
        ),
        "resolution copied the source record and its lineage"
    );
    assert_eq!(captured.provenance(), borrowed.provenance());
    let old_key = captured.key;
    let old_name = captured.name.clone();
    let (_dir, replacement) = autolight_audio::test_support::pcm_fixture(1, 503);
    sources.set_original(2, Arc::new(replacement));
    let queries = Queries::new(&layers, &sources, &jobs, Default::default(), false);
    assert!(!queries.source_is_current(&captured));
    assert_eq!(captured.key, old_key);
    assert_eq!(captured.name, old_name);
    assert!(captured.source.open_audio().is_ok());
    let unavailable = AudioInput::Layer(LayerId::new(LayerKind::Harmonic, 10));
    assert_eq!(
        queries.resolve_source_ref(unavailable).unwrap_err(),
        queries.resolve_source(unavailable).unwrap_err()
    );
}

#[test]
fn available_current_and_retained_queries_have_distinct_admission() {
    use crate::{
        layers::{Layers, Placement},
        processing::{
            inputs::{
                Queries,
                audio::{AudioSources, FilterMetadata, ProcessingMetadata},
            },
            jobs::Jobs,
        },
    };
    let mut layers = Layers::default();
    let jobs = Jobs::default();
    let mut sources = AudioSources::default();
    let (_dir, source) = autolight_audio::test_support::pcm_fixture(2, 17);
    let source = Arc::new(source);
    sources.set_original(1, source.clone());
    let id = layers
        .insert(
            LayerKind::FrequencyFilter,
            Placement {
                parent: Some(LayerId::Audio),
                before: None,
            },
        )
        .unwrap();
    let queries = Queries::new(&layers, &sources, &jobs, Default::default(), false);
    let input = queries.analysis_source(id).unwrap();
    let origin = queries.computation_origin(id).unwrap();
    // Inject completed metadata, without window setup, dispatch or real EQ rendering.
    let output = sources
        .publish(
            id,
            &input,
            source.clone(),
            ProcessingMetadata::FrequencyFilter(FilterMetadata {
                settings: EqSettings::default(),
                version: VERSION.into(),
            }),
        )
        .unwrap();
    assert_filter_lineage(&input.audio, &output);
    let node = Arc::make_mut(&mut layers.test_record_mut(id).unwrap().computation);
    let crate::document::results::ResultData::Audio(audio) = &mut node.data else {
        panic!("audio result expected")
    };
    audio.completed.output = Some(output.clone());
    node.origin = Some(origin);
    let queries = Queries::new(&layers, &sources, &jobs, Default::default(), false);
    assert!(Arc::ptr_eq(
        queries.resolve_source_ref(AudioInput::Layer(id)).unwrap(),
        &output
    ));
    assert!(Arc::ptr_eq(
        queries.analysis_source_ref(id).unwrap().1,
        &input.audio
    ));

    // Resource validation is a separate execution/publication boundary.
    std::fs::write(source.audio_path(), b"invalid PCM").unwrap();
    assert!(
        source.open_audio().is_err(),
        "the resource control must actually fail"
    );
    assert!(queries.resolve_source_ref(AudioInput::Layer(id)).is_ok());

    layers.eq_mut(id).unwrap().bands[0].frequency_millihz += 1000;
    let queries = Queries::new(&layers, &sources, &jobs, Default::default(), false);
    assert!(queries.stored_source(AudioInput::Layer(id)).is_some());
    assert!(queries.resolve_source_ref(AudioInput::Layer(id)).is_err());
    assert!(Arc::ptr_eq(queries.audio_source_ref(id).unwrap(), &output));
    assert!(queries.display_ready(id));

    Arc::make_mut(&mut layers.test_record_mut(id).unwrap().computation).available = false;
    let queries = Queries::new(&layers, &sources, &jobs, Default::default(), false);
    assert!(queries.stored_source(AudioInput::Layer(id)).is_none());
    assert!(queries.resolve_source_ref(AudioInput::Layer(id)).is_err());
    sources.take_resolve_count();
    assert!(Arc::ptr_eq(queries.audio_source_ref(id).unwrap(), &output));
    assert_eq!(sources.take_resolve_count(), 0);
    assert!(queries.display_ready(id));
}

fn assert_filter_lineage(original: &SourceSnapshot, output: &SourceSnapshot) {
    use crate::document::provenance::audio::AudioInputProvenance;
    let provenance = output.provenance();
    assert_eq!(provenance.lineage.len(), 2);
    assert_eq!(provenance.lineage[0], original.lineage[0]);
    assert_eq!(provenance.lineage[1].filter, provenance.filter);
    let mut json = serde_json::to_value(&provenance).unwrap();
    let restored: AudioInputProvenance = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(restored, provenance);

    json.as_object_mut().unwrap().remove("lineage");
    let legacy: AudioInputProvenance = serde_json::from_value(json).unwrap();
    assert!(legacy.lineage.is_empty());
    assert_eq!(
        provenance.description(),
        format!("Original → {}", legacy.description())
    );
}
