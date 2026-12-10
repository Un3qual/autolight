use crate::{
    layers::{InputBinding, LayerId, LayerKind},
    processing::{
        hpss::{Component, Settings, separate},
        inputs::audio::{AudioInput, InputSnapshot, SeparationMetadata, SourceSnapshot},
    },
    tests::support::pcm_fixture,
};
use std::sync::{Arc, atomic::AtomicBool};

use crate::tests::support::source_graph::{catalog_test, publish};

fn input(audio: &Arc<SourceSnapshot>) -> InputSnapshot {
    InputSnapshot {
        binding: InputBinding {
            parent: match audio.key.provider {
                AudioInput::Original => Some(LayerId::Audio),
                AudioInput::Layer(id) => Some(id),
            },
            revision: 0,
        },
        audio: audio.clone(),
    }
}
fn metadata() -> SeparationMetadata {
    SeparationMetadata {
        component: Component::Harmonic,
        settings: Settings::default(),
        version: "median-hpss-1".into(),
    }
}
#[gpui_kit::test]
fn replacement_removal_and_late_publication_use_immutable_identity(
    cx: &mut gpui_kit::TestAppContext,
) {
    catalog_test(cx, |catalog| {
        let (_dir, source) = pcm_fixture(1, 503);
        let source = Arc::new(source);

        catalog.sources.set_original(1, Arc::clone(&source));
        let original = catalog.resolve_source(AudioInput::Original).unwrap();
        let id = LayerId::new(LayerKind::Harmonic, 10);
        let old = publish(
            catalog,
            id,
            &input(&original),
            Arc::clone(&source),
            metadata(),
        )
        .unwrap();
        let new = publish(
            catalog,
            id,
            &input(&original),
            Arc::clone(&source),
            metadata(),
        )
        .unwrap();
        assert!(!catalog.source_is_current(&old));
        assert!(catalog.source_is_current(&new));
        assert_ne!(old.key, new.key);
        catalog.remove_source(id);
        assert!(!catalog.source_is_current(&new));
        assert!(catalog.resolve_source(AudioInput::Layer(id)).is_err());
        let again = publish(
            catalog,
            id,
            &input(&original),
            Arc::clone(&source),
            metadata(),
        )
        .unwrap();
        assert_ne!(again.key, new.key);
        catalog.sources.set_original(2, Arc::clone(&source));
        assert!(!catalog.source_is_current(&original));
        assert!(!catalog.source_is_current(&again));
        assert!(publish(catalog, id, &input(&original), source, metadata()).is_err());
    });
}
#[gpui_kit::test]
fn provider_identity_does_not_alias_a_shared_file_and_provenance_does_not_own_pcm(
    cx: &mut gpui_kit::TestAppContext,
) {
    catalog_test(cx, |catalog| {
        let (_dir, source) = pcm_fixture(2, 1601);
        let source = Arc::new(source);
        let output = separate(
            &source,
            Component::Harmonic,
            Settings::default(),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        let path = output.audio_path().to_owned();

        catalog.sources.set_original(1, source);
        let original = catalog.resolve_source(AudioInput::Original).unwrap();
        let a = LayerId::new(LayerKind::Harmonic, 10);
        let b = LayerId::new(LayerKind::Harmonic, 11);
        let first = publish(
            catalog,
            a,
            &input(&original),
            Arc::clone(&output),
            metadata(),
        )
        .unwrap();
        let second = publish(catalog, b, &input(&original), output, metadata()).unwrap();
        assert_ne!(first.key, second.key);
        let descriptor = first.provenance();
        let _: () = catalog.remove_source(a);

        let _: () = catalog.remove_source(b);

        catalog
            .layers
            .test_records_mut()
            .retain(|r| r.id != a && r.id != b);
        drop(second);
        assert!(first.source.open_audio().is_ok());
        assert!(path.exists());
        drop(first);
        assert!(!path.exists());
        assert_eq!(descriptor.key.provider, AudioInput::Layer(a));
    });
}
#[gpui_kit::test]
fn publication_rejects_wrong_frame_rate_channel_and_original_domain(
    cx: &mut gpui_kit::TestAppContext,
) {
    catalog_test(cx, |catalog| {
        let (_dir, source) = pcm_fixture(1, 503);
        let source = Arc::new(source);

        catalog.sources.set_original(1, source);
        let root = catalog.resolve_source(AudioInput::Original).unwrap();
        for variant in 0..4 {
            let (_other, mut wrong) = pcm_fixture(1, 503);
            match variant {
                0 => wrong.frames += 1,
                1 => wrong.sample_rate += 1,
                2 => wrong.channels += 1,
                _ => {}
            }
            assert!(
                publish(
                    catalog,
                    LayerId::new(LayerKind::Harmonic, 10),
                    &input(&root),
                    Arc::new(wrong),
                    metadata()
                )
                .is_err()
            );
        }
    });
}
#[gpui_kit::test]
fn publication_survives_original_replacement_after_processing(cx: &mut gpui_kit::TestAppContext) {
    catalog_test(cx, |catalog| {
        let (_dir, source) = pcm_fixture(1, 503);
        let source = Arc::new(source);

        catalog.sources.set_original(1, source.clone());
        let root = catalog.resolve_source(AudioInput::Original).unwrap();
        let output = separate(
            &source,
            Component::Harmonic,
            Settings::default(),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        std::fs::write(&source.path, b"changed after separation completed").unwrap();
        assert!(
            publish(
                catalog,
                LayerId::new(LayerKind::Harmonic, 10),
                &input(&root),
                output,
                metadata()
            )
            .is_ok()
        );
    });
}

#[gpui_kit::test]
fn published_audio_and_retained_layer_share_one_snapshot(cx: &mut gpui_kit::TestAppContext) {
    catalog_test(cx, |catalog| {
        let (_dir, source) = pcm_fixture(1, 503);
        let source = Arc::new(source);
        let separated = separate(
            &source,
            Component::Harmonic,
            Settings::default(),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        let path = separated.audio_path().to_owned();

        catalog.sources.set_original(1, source);
        let root = catalog.resolve_source(AudioInput::Original).unwrap();
        let id = LayerId::new(LayerKind::Harmonic, 10);
        let published = publish(catalog, id, &input(&root), separated, metadata()).unwrap();
        assert!(Arc::ptr_eq(
            catalog.resolve_source_ref(AudioInput::Layer(id)).unwrap(),
            catalog
                .layers
                .hpss_result(&id)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
        ));
        drop(published);
        let history = catalog.layers.record(id).unwrap().computation.clone();
        catalog.remove_source(id);
        assert!(catalog.resolve_source(AudioInput::Layer(id)).is_err());
        assert!(
            catalog
                .layers
                .hpss_result(&id)
                .unwrap()
                .output
                .as_ref()
                .unwrap()
                .source
                .open_audio()
                .is_ok()
        );
        catalog
            .layers
            .hpss_result_mut(&id)
            .unwrap()
            .completed
            .output = None;
        assert!(path.exists());
        drop(history);
        assert!(!path.exists());
    });
}

#[gpui_kit::test]
fn validation_checks_ancestor_pcm_even_when_the_endpoint_is_readable(
    cx: &mut gpui_kit::TestAppContext,
) {
    catalog_test(cx, |catalog| {
        let (_dir, source) = pcm_fixture(1, 503);
        let source = Arc::new(source);
        let separated = separate(
            &source,
            Component::Harmonic,
            Settings::default(),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();

        catalog.sources.set_original(1, source.clone());
        let root = catalog.resolve_source(AudioInput::Original).unwrap();
        let child = publish(
            catalog,
            LayerId::new(LayerKind::Harmonic, 10),
            &input(&root),
            separated,
            metadata(),
        )
        .unwrap();
        assert!(catalog.validate_audio_input(&child).is_ok());
        std::fs::write(source.audio_path(), b"corrupt ancestor PCM").unwrap();
        assert!(child.source.open_audio().is_ok());
        assert!(catalog.validate_audio_input(&child).is_err());
    });
}
