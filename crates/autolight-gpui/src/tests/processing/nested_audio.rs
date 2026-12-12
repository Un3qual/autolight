use crate::{
    layers::{InputBinding, LayerId, LayerKind, Placement},
    processing::{
        hpss::{Component, Settings, separate},
        inputs::audio::{AudioInput, InputSnapshot, SeparationMetadata},
    },
    tests::support::{pair, setup},
};
use autolight_audio::source::WaveformSource;
use gpui_kit::TestAppContext;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

fn pcm(source: &WaveformSource) -> Vec<f32> {
    source.open_pcm().unwrap().map(Result::unwrap).collect()
}
fn metadata(component: Component) -> SeparationMetadata {
    SeparationMetadata {
        component,
        settings: Settings::default(),
        version: crate::processing::hpss::VERSION.into(),
    }
}

#[gpui_kit::test]
fn nested_audio_immediate_parent_and_lineage(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(2, 24001);
    let source = Arc::new(source);
    let (p, h) = pair(&view, cx, source.clone());
    view.read_with(cx, |v, _| {
        let input = v.analysis_source(h).unwrap();
        assert_eq!(input.audio.key.provider, AudioInput::Layer(p));
        let result = v.audio_source(h).unwrap();
        let direct = separate(
            &input.audio.source,
            Component::Harmonic,
            Settings::default(),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        let root = separate(
            &source,
            Component::Harmonic,
            Settings::default(),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        assert_eq!(pcm(&result.source), pcm(&direct));
        assert!(
            pcm(&result.source)
                .iter()
                .zip(pcm(&root))
                .any(|(a, b)| (a - b).abs() > 0.01)
        );
        assert_eq!(
            result.applied_input.as_ref().unwrap().binding,
            Some(input.binding)
        );
        assert_eq!(result.applied_input.as_ref().unwrap().key, input.audio.key);
        assert_eq!(
            result
                .lineage
                .iter()
                .map(|s| s.key.provider)
                .collect::<Vec<_>>(),
            vec![
                AudioInput::Original,
                AudioInput::Layer(p),
                AudioInput::Layer(h)
            ]
        );
        assert_eq!(
            (
                result.source.frames,
                result.source.channels,
                result.source.sample_rate
            ),
            (24001, 2, 48000)
        );
        assert!(v.layer_path(h).contains(&v.layers.name(p)));
    });
}
#[gpui_kit::test]
fn nested_audio_ancestor_changes_and_binding_races(cx: &mut TestAppContext) {
    let (view, cx, _) = setup(cx);
    let (_dir, source) = crate::tests::support::pcm_fixture(1, 8193);
    let source = Arc::new(source);
    let (p, h) = pair(&view, cx, source.clone());
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let old = v.audio_source(h).unwrap();
            let parent_input = v.analysis_source(p).unwrap();
            let failure = v.begin_job(p).unwrap();
            v.finish_hpss(
                p,
                &parent_input,
                &failure,
                Settings::default(),
                Err("test failure".into()),
                cx,
            );
            assert!(
                v.source_is_current(&old),
                "failed same-input rerun keeps descendants current"
            );
            let captured = v.analysis_source(h).unwrap();
            let child_job = v.begin_job(h).unwrap();
            let replacement = v.begin_job(p).unwrap();
            let output = separate(
                &source,
                Component::Percussive,
                Settings::default(),
                &AtomicBool::new(false),
                |_| {},
            )
            .unwrap();
            v.finish_hpss(
                p,
                &parent_input,
                &replacement,
                Settings::default(),
                Ok(output),
                cx,
            );
            assert!(child_job.load(Ordering::Relaxed));
            assert!(!v.input_queries().input_is_current(h, &captured));
            assert!(v.resolve_source(AudioInput::Layer(h)).is_err());
            assert!(Arc::ptr_eq(&v.audio_source(h).unwrap().source, &old.source));
            v.finish_hpss(
                h,
                &captured,
                &child_job,
                Settings::default(),
                Ok(old.source.clone()),
                cx,
            );
            assert!(v.resolve_source(AudioInput::Layer(h)).is_err());
            let current = v.analysis_source(h).unwrap();
            assert!(
                v.reparent_layer(
                    h,
                    Placement {
                        parent: None,
                        before: None,
                    },
                    cx,
                )
                .is_err()
            );
            assert!(v.input_queries().input_is_current(h, &current));
            let child_job = v.begin_job(h).unwrap();
            let output = separate(
                &current.audio.source,
                Component::Harmonic,
                Settings::default(),
                &AtomicBool::new(false),
                |_| {},
            )
            .unwrap();
            v.finish_hpss(h, &current, &child_job, Settings::default(), Ok(output), cx);
            let alias = v.add_layer(LayerKind::Audio, w, cx).unwrap();
            v.reparent_layer(
                p,
                Placement {
                    parent: Some(LayerId::Audio),
                    before: None,
                },
                cx,
            )
            .unwrap();
            let explicit = v.analysis_source(p).unwrap();
            v.reparent_layer(
                p,
                Placement {
                    parent: Some(alias),
                    before: None,
                },
                cx,
            )
            .unwrap();
            assert_eq!(v.analysis_source(p).unwrap().audio.key, explicit.audio.key);
            assert!(!v.input_queries().input_is_current(p, &explicit));
            assert!(v.analysis_source(h).is_err());
        })
    });
}
#[gpui_kit::test]
fn nested_audio_lifetime_and_errors(cx: &mut gpui_kit::TestAppContext) {
    crate::tests::support::source_graph::catalog_test(cx, |catalog| {
        let (_dir, source) = crate::tests::support::pcm_fixture(1, 8193);
        let source = Arc::new(source);
        catalog.sources.set_original(1, source.clone());
        let input = InputSnapshot {
            binding: InputBinding {
                parent: Some(LayerId::Audio),
                revision: 0,
            },
            audio: catalog.resolve_source(AudioInput::Original).unwrap(),
        };
        let p = LayerId::new(LayerKind::Percussive, 1);
        let h = LayerId::new(LayerKind::Harmonic, 2);
        let parent = separate(
            &source,
            Component::Percussive,
            Settings::default(),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        let parent_path = parent.audio_path().to_owned();
        let parent = crate::tests::support::source_graph::publish(
            catalog,
            p,
            &input,
            parent,
            metadata(Component::Percussive),
        )
        .unwrap();
        let child_input = InputSnapshot {
            binding: InputBinding {
                parent: Some(p),
                revision: 0,
            },
            audio: parent,
        };
        let output = separate(
            &child_input.audio.source,
            Component::Harmonic,
            Settings::default(),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        let path = output.audio_path().to_owned();
        let child = crate::tests::support::source_graph::publish(
            catalog,
            h,
            &child_input,
            output,
            metadata(Component::Harmonic),
        )
        .unwrap();
        let descriptor = child.provenance();
        let reader = child.source.clone();
        catalog.remove_source(h);
        catalog.layers.test_records_mut().retain(|r| r.id != h);
        drop(child);
        assert!(path.exists());
        drop(reader);
        assert!(!path.exists());
        catalog.remove_source(p);
        catalog.layers.test_records_mut().retain(|r| r.id != p);
        assert!(parent_path.exists(), "captured job still owns parent PCM");
        assert!(
            crate::tests::support::source_graph::publish(
                catalog,
                h,
                &child_input,
                source.clone(),
                metadata(Component::Harmonic)
            )
            .is_err()
        );
        drop(child_input);
        assert!(!parent_path.exists(), "lineage must not own parent PCM");
        assert_eq!(descriptor.lineage.len(), 3);
        let output = separate(
            &source,
            Component::Harmonic,
            Settings::default(),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        std::fs::write(source.audio_path(), b"changed").unwrap();
        assert!(
            crate::tests::support::source_graph::publish(
                catalog,
                h,
                &input,
                output,
                metadata(Component::Harmonic)
            )
            .is_err()
        );
    });
}

#[gpui_kit::test]
fn nested_audio_publication_checks_parent_cache_and_ancestor_generations(
    cx: &mut gpui_kit::TestAppContext,
) {
    crate::tests::support::source_graph::catalog_test(cx, |catalog| {
        let (_dir, source) = crate::tests::support::pcm_fixture(1, 8193);
        let source = Arc::new(source);
        catalog.sources.set_original(1, source.clone());
        let root = InputSnapshot {
            binding: InputBinding {
                parent: Some(LayerId::Audio),
                revision: 0,
            },
            audio: catalog.resolve_source(AudioInput::Original).unwrap(),
        };
        let p = LayerId::new(LayerKind::Percussive, 1);
        let h = LayerId::new(LayerKind::Harmonic, 2);
        let parent = separate(
            &source,
            Component::Percussive,
            Settings::default(),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        let input = InputSnapshot {
            binding: InputBinding {
                parent: Some(p),
                revision: 0,
            },
            audio: crate::tests::support::source_graph::publish(
                catalog,
                p,
                &root,
                parent,
                metadata(Component::Percussive),
            )
            .unwrap(),
        };
        let output = separate(
            &input.audio.source,
            Component::Harmonic,
            Settings::default(),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        let child = crate::tests::support::source_graph::publish(
            catalog,
            h,
            &input,
            output.clone(),
            metadata(Component::Harmonic),
        )
        .unwrap();
        std::fs::write(input.audio.source.audio_path(), b"changed parent cache").unwrap();
        assert!(
            crate::tests::support::source_graph::publish(
                catalog,
                h,
                &input,
                output.clone(),
                metadata(Component::Harmonic)
            )
            .is_err()
        );
        let replacement = separate(
            &source,
            Component::Percussive,
            Settings::default(),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        crate::tests::support::source_graph::publish(
            catalog,
            p,
            &root,
            replacement,
            metadata(Component::Percussive),
        )
        .unwrap();
        assert!(!catalog.source_is_current(&child));
        assert!(catalog.resolve_source(AudioInput::Layer(h)).is_err());
        assert_eq!(
            catalog
                .resolve_source_ref(AudioInput::Layer(h))
                .unwrap_err(),
            "Audio input changed; reprocess its parent first"
        );
        assert!(
            crate::tests::support::source_graph::publish(
                catalog,
                h,
                &input,
                output,
                metadata(Component::Harmonic)
            )
            .is_err()
        );
    });
}
