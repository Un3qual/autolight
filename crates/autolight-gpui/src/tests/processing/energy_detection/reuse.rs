use crate::{
    app::workspace::Workspace,
    layers::{LayerId, LayerKind},
    processing::{
        energy_detection::methods,
        job_progress::JobProgress,
        signal_descriptors::{BalanceBand, BalanceConfig, Basis, Settings},
    },
    tests::support::setup,
};
use autolight_analysis::{beat_grid::BeatGrid, signal_curve::SignalCurve};
use autolight_audio::{source::WaveformSource, test_support::AudioFixture};
use gpui_kit::{Context, TestAppContext, Window};
use std::sync::{Arc, atomic::AtomicBool};

fn audio(rate: u32, channels: u16, frames: usize) -> Arc<WaveformSource> {
    AudioFixture::new(rate, channels, frames, |frame, channel| {
        let time = frame as f32 / rate as f32;
        let level = if ((time * 4.0) as usize).is_multiple_of(3) {
            0.1
        } else {
            0.6
        };
        let sample = level
            * ((std::f32::consts::TAU * 100.0 * time).sin()
                + 0.2 * (std::f32::consts::TAU * 850.0 * time).sin()
                + 0.1 * (std::f32::consts::TAU * 2800.0 * time).sin());
        if channel == 0 { sample } else { -sample }
    })
    .source
}

fn start(v: &mut Workspace, id: LayerId, w: &mut Window, cx: &mut Context<Workspace>) {
    v.select_layer(id, w, cx);
    if id.kind() == LayerKind::Energy {
        v.analyze_energy(w, cx);
    } else {
        v.analyze_descriptor(id, cx);
    }
}

fn profile(v: &Workspace, id: LayerId) -> Arc<methods::Profile> {
    if id.kind() == LayerKind::Energy {
        v.layers
            .energy_result(&id)
            .unwrap()
            .output
            .as_ref()
            .unwrap()
            .features()
            .clone()
    } else {
        let Basis::Audio(features) = &v
            .layers
            .descriptors_result(&id)
            .unwrap()
            .output
            .as_ref()
            .unwrap()
            .basis
        else {
            panic!("expected audio features");
        };
        features.clone()
    }
}

fn curve(v: &Workspace, id: LayerId) -> Arc<SignalCurve> {
    if id.kind() == LayerKind::Energy {
        v.layers
            .energy_result(&id)
            .unwrap()
            .output
            .as_ref()
            .unwrap()
            .curve
            .clone()
    } else {
        v.layers
            .descriptors_result(&id)
            .unwrap()
            .output
            .as_ref()
            .unwrap()
            .curve
            .clone()
    }
}

fn check_reuse(cx: &mut TestAppContext, producer: LayerKind, source: Arc<WaveformSource>) {
    // A separate PCM scan is the numerical control, independent of the app's reuse lookup.
    let fresh =
        methods::analyze(&source, &AtomicBool::new(false), &JobProgress::default()).unwrap();
    let (view, cx, _) = setup(cx);
    let first = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(0, source);
            let first = if producer == LayerKind::Energy {
                LayerId::Energy
            } else {
                v.add_child_layer(producer, LayerId::Audio, w, cx).unwrap()
            };
            start(v, first, w, cx);
            first
        })
    });
    cx.run_until_parked();
    let (features, original) = view.read_with(cx, |v, _| (profile(v, first), curve(v, first)));
    for kind in [LayerKind::Energy, LayerKind::FrequencyBalance] {
        let id = cx.update(|w, cx| {
            view.update(cx, |v, cx| {
                let id = v.add_child_layer(kind, LayerId::Audio, w, cx).unwrap();
                if kind == LayerKind::Energy {
                    v.layers.energy_mut(id).unwrap().method = methods::Method::Envelope;
                    v.set_numeric_value(id, "release", 2.0, cx);
                } else {
                    *v.layers.descriptor_mut(id).unwrap() = Settings::Balance(BalanceConfig {
                        band: BalanceBand::Treble,
                        ..Default::default()
                    });
                    v.set_numeric_value(id, "window", 0.25, cx);
                }
                start(v, id, w, cx);
                id
            })
        });
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            let reused = profile(v, id);
            assert!(
                !Arc::ptr_eq(&features, &reused),
                "{producer:?} → {kind:?} shared mutable preparation"
            );
            assert!(
                std::ptr::eq(features.powers(), reused.powers()),
                "copied raw measurements"
            );
            let expected = if kind == LayerKind::Energy {
                let o = v
                    .layers
                    .energy_result(&id)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap();
                fresh
                    .derive(o.config(), o.applied_grid(), &AtomicBool::new(false))
                    .unwrap()
            } else {
                let Settings::Balance(settings) = v
                    .layers
                    .descriptors_result(&id)
                    .unwrap()
                    .output
                    .as_ref()
                    .unwrap()
                    .settings()
                else {
                    unreachable!()
                };
                fresh.balance(settings, &AtomicBool::new(false)).unwrap()
            };
            assert_eq!(curve(v, id).values(), expected.values());
            assert!(
                Arc::ptr_eq(&original, &curve(v, first)),
                "consumer replaced the producer's curve"
            );
        });
    }
    for method in methods::Method::ALL {
        for aggregation in methods::Aggregation::ALL {
            let config = methods::Config {
                method,
                aggregation,
                smoothing_seconds: 0.05,
                novelty_seconds: 0.25,
                band_weights: [0.2, 2.0, 0.4],
                ..Default::default()
            };
            let grid = Some(BeatGrid {
                bpm: 123.0,
                first_beat: 0.03,
            });
            let cancel = AtomicBool::new(false);
            assert_eq!(
                features.derive(config, grid, &cancel).unwrap().values(),
                fresh.derive(config, grid, &cancel).unwrap().values(),
                "{method:?} {aggregation:?}"
            );
        }
    }
    for band in BalanceBand::ALL {
        let config = BalanceConfig {
            band,
            smoothing_seconds: 0.25,
        };
        let cancel = AtomicBool::new(false);
        assert_eq!(
            features.balance(config, &cancel).unwrap().values(),
            fresh.balance(config, &cancel).unwrap().values()
        );
    }
}

#[gpui_kit::test]
fn energy_features_reuse_preserves_all_curves(cx: &mut TestAppContext) {
    check_reuse(cx, LayerKind::Energy, audio(48000, 2, 144017));
}

#[gpui_kit::test]
fn balance_features_reuse_preserves_all_curves(cx: &mut TestAppContext) {
    check_reuse(cx, LayerKind::FrequencyBalance, audio(8000, 1, 9617));
}

#[gpui_kit::test]
fn feature_reuse_rejects_a_new_input_generation_and_keeps_cancellation_local(
    cx: &mut TestAppContext,
) {
    let source = audio(8000, 1, 24017);
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(0, source.clone());
            start(v, LayerId::Energy, w, cx);
        })
    });
    cx.run_until_parked();
    let old = view.read_with(cx, |v, _| profile(v, LayerId::Energy));
    let balance = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            // Even identical PCM gets a different source generation after replacement.
            v.sources.set_original(1, source.clone());
            let id = v
                .add_child_layer(LayerKind::FrequencyBalance, LayerId::Audio, w, cx)
                .unwrap();
            start(v, id, w, cx);
            id
        })
    });
    cx.run_until_parked();
    let current = view.read_with(cx, |v, _| profile(v, balance));
    assert!(
        !std::ptr::eq(old.powers(), current.powers()),
        "reused features from an obsolete input"
    );
    let cancelled = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let id = v
                .add_child_layer(LayerKind::Energy, LayerId::Audio, w, cx)
                .unwrap();
            start(v, id, w, cx);
            v.cancel_energy(id, cx);
            id
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.jobs.get(&cancelled).unwrap().token().is_none());
        assert!(v.layers.energy_result(&cancelled).unwrap().output.is_none());
        assert_eq!(v.layers.energy_result(&cancelled).unwrap().run, 0);
        assert!(Arc::ptr_eq(&current, &profile(v, balance)));
    });
    let replaced = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            let id = v
                .add_child_layer(LayerKind::FrequencyBalance, LayerId::Audio, w, cx)
                .unwrap();
            start(v, id, w, cx);
            // Replace after capture, before the UI can publish this cache hit.
            v.sources.set_original(2, source);
            id
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.jobs.get(&replaced).unwrap().token().is_none());
        assert!(
            v.layers
                .descriptors_result(&replaced)
                .unwrap()
                .output
                .is_none()
        );
        assert_eq!(v.layers.descriptors_result(&replaced).unwrap().run, 0);
    });
}

#[gpui_kit::test]
fn feature_reuse_rejects_corrupted_pcm(cx: &mut TestAppContext) {
    let source = audio(8000, 1, 8017);
    let (view, cx, _) = setup(cx);
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources.set_original(0, source.clone());
            start(v, LayerId::Energy, w, cx);
        })
    });
    cx.run_until_parked();
    let id = cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            assert!(
                v.reusable_energy_features(&v.analysis_source(LayerId::Energy).unwrap())
                    .is_some()
            );
            std::fs::write(source.audio_path(), b"corrupt PCM").unwrap();
            let id = v
                .add_child_layer(LayerKind::FrequencyBalance, LayerId::Audio, w, cx)
                .unwrap();
            start(v, id, w, cx);
            id
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert!(v.layers.descriptors_result(&id).unwrap().output.is_none());
        assert_eq!(v.layers.descriptors_result(&id).unwrap().run, 0);
        assert!(v.jobs.get(&id).unwrap().message.is_some());
    });
}

#[test]
#[ignore = "release-only feature reuse timing probe"]
fn feature_reuse_timing() {
    use std::time::Instant;
    let cancel = AtomicBool::new(false);
    let progress = JobProgress::default();
    for seconds in [2, 30] {
        let source = audio(48000, 2, seconds * 48000 + 17);
        let retained = super::load(&source, None, &cancel, &progress).unwrap();
        for balance in [false, true] {
            let derive = |p: &methods::Profile| {
                if balance {
                    p.balance(BalanceConfig::default(), &cancel).unwrap()
                } else {
                    p.derive(methods::Config::default(), None, &cancel).unwrap()
                }
            };
            let mut fresh_ms = Vec::new();
            let mut reused_ms = Vec::new();
            for _ in 0..7 {
                let started = Instant::now();
                let fresh = super::load(&source, None, &cancel, &progress).unwrap();
                let expected = derive(&fresh);
                fresh_ms.push(started.elapsed().as_secs_f64() * 1000.0);
                let started = Instant::now();
                let reused =
                    super::load(&source, Some(retained.clone()), &cancel, &progress).unwrap();
                let actual = derive(&reused);
                reused_ms.push(started.elapsed().as_secs_f64() * 1000.0);
                assert!(!Arc::ptr_eq(&retained, &reused));
                assert!(std::ptr::eq(retained.powers(), reused.powers()));
                assert_eq!(actual.values(), expected.values());
            }
            fresh_ms.sort_by(f64::total_cmp);
            reused_ms.sort_by(f64::total_cmp);
            eprintln!(
                "FEATURE_REUSE seconds={seconds} balance={balance} fresh_ms={:.4} reused_ms={:.4} speedup={:.1}x",
                fresh_ms[3],
                reused_ms[3],
                fresh_ms[3] / reused_ms[3]
            );
        }
    }
}
