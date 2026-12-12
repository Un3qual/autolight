use super::*;
use crate::layers::LayerLayout;
#[test]
fn duplicate_layers_have_distinct_identity_and_independent_layout() {
    let mut layers = Layers::with_analysis();
    let original = LayerId::Energy;
    let copy = layers.duplicate(original).unwrap();
    assert_ne!(copy, original);
    assert_eq!(copy.kind(), original.kind());
    layers.resize(copy, 180.0);
    layers.move_before(copy, Some(LayerId::Beats));
    let rows = layers.rows(440.0);
    assert_eq!(rows[1].layer.id, copy);
    assert_eq!(rows[1].height, 180.0);
    assert_ne!(
        rows.iter().find(|r| r.layer.id == original).unwrap().height,
        180.0
    );
    layers.remove(copy);
    let replacement = layers.add(original.kind()).unwrap();
    assert_ne!(
        replacement, copy,
        "Removed IDs cannot be reused by pending jobs"
    );
    assert!(layers.records().iter().any(|l| l.id == original));
}
#[test]
fn resizing_with_audio_hidden_or_collapsed_preserves_its_expanded_height() {
    for collapsed in [false, true] {
        let mut layers = Layers::with_analysis();
        let baseline = layers.rows(440.0)[0].height;
        layers.test_records_mut()[0].header.visible = collapsed;
        layers.test_records_mut()[0].header.collapsed = collapsed;
        layers.freeze_heights(440.0);
        layers.resize(LayerId::Beats, 600.0);
        layers.test_records_mut()[0].header.visible = true;
        layers.test_records_mut()[0].header.collapsed = false;
        assert_eq!(layers.rows(440.0)[0].height, baseline);
        layers.test_records_mut()[0].header.visible = false;
        layers.resize(LayerId::Audio, 170.0);
        layers.freeze_heights(440.0);
        layers.test_records_mut()[0].header.visible = true;
        assert_eq!(layers.rows(440.0)[0].height, 170.0);
    }
}
#[test]
fn layer_order_visibility_and_collapse_do_not_change_output_or_shared_time() {
    let mut layers = Layers::with_analysis();
    layers.test_records_mut().retain(|l| {
        !l.id.is_energy() && l.id.kind() != LayerKind::Changes && l.id.kind() != LayerKind::Sections
    });
    layers.selected = LayerId::Beats;
    layers.move_selected(1);
    layers.test_records_mut()[0].header.visible = false;
    layers.test_records_mut()[1].header.collapsed = true;
    let rows = layers.rows(186.0);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].layer.id, LayerId::Annotations);
    assert!(rows.last().unwrap().top + rows.last().unwrap().height <= 186.0);
    assert!(!layers.expanded(LayerId::Audio));
    layers.reveal_annotations();
    assert!(layers.expanded(LayerId::Annotations));
}
#[test]
fn dense_events_are_bounded_by_visible_pixels_and_keep_original_indices() {
    let events: Vec<f32> = (0..100000).map(|i| i as f32 / 1000.0).collect();
    let visible: Vec<_> = visible_events(&events, 50.0, 20.0, 100.0).collect();
    assert!(visible.len() <= 26);
    assert_eq!(visible[0].0, 50000);
    assert!(visible.iter().all(|(_, x)| *x >= 0.0 && *x <= 100.0));
}
#[test]
fn small_viewports_keep_group_rows_contiguous_without_shrinking_controls() {
    for mask in 0..64 {
        let mut layers = Layers::with_analysis();
        layers.test_records_mut().retain(|l| {
            !l.id.is_energy()
                && l.id.kind() != LayerKind::Changes
                && l.id.kind() != LayerKind::Sections
        });
        for (i, l) in layers.test_records_mut().iter_mut().enumerate() {
            l.header.collapsed = mask & (1 << i) != 0;
        }
        let rows = layers.rows(186.0);
        assert!(
            rows.windows(2).all(|w| w[0].top + w[0].height == w[1].top),
            "mask={mask}"
        );
        assert!(rows.iter().all(|r| r.height >= 12.0), "mask={mask}");
        if layers.expanded(LayerId::Annotations) {
            assert!(
                rows.iter()
                    .find(|r| r.layer.id == LayerId::Annotations)
                    .unwrap()
                    .height
                    >= 72.0
            );
        }
    }
}

#[test]
fn custom_heights_survive_collapse_hide_and_reorder() {
    let mut layers = Layers::with_analysis();
    layers.freeze_heights(440.0);
    for id in [
        LayerId::Audio,
        LayerId::Beats,
        LayerId::Downbeats,
        LayerId::Annotations,
        LayerId::OnsetStrength,
        LayerId::Events,
        LayerId::Energy,
        LayerId::Changes,
        LayerId::Sections,
    ] {
        layers.resize(id, 140.0);
    }
    layers.test_records_mut()[1].header.collapsed = true;
    layers.test_records_mut()[2].header.visible = false;
    layers.move_before(LayerId::OnsetStrength, Some(LayerId::Beats));
    let rows = layers.rows(186.0);
    assert_eq!(rows[1].layer.id, LayerId::OnsetStrength);
    assert_eq!(rows[1].height, 140.0);
    assert_eq!(
        rows.iter()
            .find(|r| r.layer.id == LayerId::Beats)
            .unwrap()
            .height,
        22.0
    );
    layers
        .test_records_mut()
        .iter_mut()
        .find(|l| l.id == LayerId::Beats)
        .unwrap()
        .header
        .collapsed = false;
    layers
        .test_records_mut()
        .iter_mut()
        .find(|l| l.id == LayerId::Downbeats)
        .unwrap()
        .header
        .visible = true;
    assert!(layers.rows(186.0).iter().all(|r| r.height == 140.0));
}

#[test]
fn nine_lanes_overflow_small_viewports_without_shrinking_annotations_or_audio_away() {
    for mask in 0..512 {
        let mut layers = Layers::with_analysis();
        for (i, l) in layers.test_records_mut().iter_mut().enumerate() {
            l.header.collapsed = mask & (1 << i) != 0;
        }
        let rows = layers.rows(186.0);
        for row in &rows {
            assert!(row.height >= 12.0, "mask={mask} {:?}", row.layer.id);
            if !row.layer.collapsed && row.layer.id == LayerId::Annotations {
                assert!(row.height >= 72.0, "mask={mask}");
            }
            if !row.layer.collapsed && row.layer.id == LayerId::Audio {
                assert!(row.height >= 20.0, "mask={mask}");
            }
        }
        assert!(
            rows.windows(2)
                .all(|w| (w[0].top + w[0].height - w[1].top).abs() < 0.001)
        );
    }
}

#[test]
fn adding_audio_reserves_a_visible_row_for_every_instance() {
    let mut layers = Layers::with_analysis();
    let added = layers.add(LayerKind::Audio).unwrap();
    for height in [160.0, 500.0] {
        let rows = layers.rows(height);
        for id in [LayerId::Audio, added] {
            assert!(rows.iter().find(|r| r.layer.id == id).unwrap().height >= 20.0);
        }
    }
}
#[test]
fn reordering_after_removing_every_layer_is_inert() {
    let mut layers = Layers::with_analysis();
    for id in layers.records().iter().map(|l| l.id).collect::<Vec<_>>() {
        layers.remove(id);
    }
    layers.move_selected(-1);
    layers.move_selected(1);
    assert!(layers.records().is_empty());
}

#[test]
fn nested_layers_model_compatibility_and_atomic_moves() {
    use LayerKind::*;
    use SignalType::*;
    let table = [
        (LayerKind::Audio, None, SignalType::Audio),
        (Harmonic, Some(SignalType::Audio), SignalType::Audio),
        (Percussive, Some(SignalType::Audio), SignalType::Audio),
        (Beats, Some(SignalType::Audio), SignalType::Events),
        (Downbeats, Some(SignalType::Audio), SignalType::Events),
        (LayerKind::Events, Some(Curve), SignalType::Events),
        (
            LayerKind::BeatFilter,
            Some(SignalType::Events),
            SignalType::Events,
        ),
        (
            LayerKind::RegionFilter,
            Some(SignalType::Events),
            SignalType::Events,
        ),
        (Changes, Some(Curve), SignalType::Events),
        (OnsetStrength, Some(SignalType::Audio), Curve),
        (Energy, Some(SignalType::Audio), Curve),
        (LayerKind::Density, Some(SignalType::Events), Curve),
        (LayerKind::FrequencyBalance, Some(SignalType::Audio), Curve),
        (Sections, Some(SignalType::Audio), SignalType::Regions),
        (LayerKind::Stem, Some(SignalType::Audio), SignalType::Audio),
        (LayerKind::Regions, Some(Curve), SignalType::Regions),
        (LayerKind::Annotations, None, SignalType::Annotations),
    ];
    for (kind, input, output) in table {
        assert_eq!(kind.input_type(), input);
        assert_eq!(kind.output_type(), output);
        assert_eq!(
            kind.accepts_parent(None),
            matches!(kind, LayerKind::Audio | LayerKind::Annotations)
        );
        for parent in LayerKind::ALL {
            let allowed = if kind.is_event_filter() || kind == LayerKind::Density {
                matches!(
                    parent,
                    LayerKind::Events | LayerKind::BeatFilter | LayerKind::RegionFilter
                )
            } else if kind == Changes {
                matches!(
                    parent,
                    Energy | LayerKind::Density | LayerKind::FrequencyBalance
                )
            } else if matches!(kind, LayerKind::Events | LayerKind::Regions) {
                matches!(
                    parent,
                    Energy | OnsetStrength | LayerKind::Density | LayerKind::FrequencyBalance
                )
            } else {
                kind == LayerKind::Annotations
                    || (kind != LayerKind::Audio
                        && matches!(
                            parent,
                            LayerKind::Audio
                                | Harmonic
                                | Percussive
                                | LayerKind::FrequencyFilter
                                | LayerKind::Stem
                        ))
            };
            assert_eq!(kind.accepts_parent(Some(parent)), allowed);
            let mut layers = Layers::with_analysis();
            let parent = if parent == Changes {
                LayerId::Changes
            } else if parent.is_event_filter() || parent == LayerKind::Density {
                layers
                    .insert(
                        parent,
                        Placement {
                            parent: Some(LayerId::Events),
                            before: None,
                        },
                    )
                    .unwrap()
            } else if matches!(parent, LayerKind::Events | LayerKind::Regions) {
                layers
                    .insert(
                        parent,
                        Placement {
                            parent: Some(LayerId::Energy),
                            before: None,
                        },
                    )
                    .unwrap()
            } else {
                layers.add(parent).unwrap()
            };
            let before = layers.records().to_vec();
            let result = layers.insert(
                kind,
                Placement {
                    parent: Some(parent),
                    before: None,
                },
            );
            assert_eq!(result.is_ok(), allowed);
            if !allowed {
                assert_eq!(layers.records(), before);
            }
        }
    }
    let mut layers = Layers::with_analysis();
    let p = layers.add(Percussive).unwrap();
    let h = layers
        .insert(
            Harmonic,
            Placement {
                parent: Some(p),
                before: None,
            },
        )
        .unwrap();
    let e = layers
        .insert(
            Energy,
            Placement {
                parent: Some(h),
                before: None,
            },
        )
        .unwrap();
    let before = layers.records().to_vec();
    let missing = LayerId::new(Percussive, 9999);
    for (id, at) in [
        (
            p,
            Placement {
                parent: Some(p),
                before: None,
            },
        ),
        (
            p,
            Placement {
                parent: Some(h),
                before: None,
            },
        ),
        (
            h,
            Placement {
                parent: Some(missing),
                before: None,
            },
        ),
        (
            h,
            Placement {
                parent: Some(e),
                before: None,
            },
        ),
        (
            h,
            Placement {
                parent: Some(p),
                before: Some(LayerId::Audio),
            },
        ),
        (
            missing,
            Placement {
                parent: None,
                before: None,
            },
        ),
    ] {
        assert!(layers.move_subtree(id, at).is_err());
        assert_eq!(layers.records(), before);
    }
    assert_eq!(layers.subtree_ids(p), vec![p, h, e]);
}

#[test]
fn nested_layers_model_deep_lifecycle_and_rows() {
    std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(|| {
            let mut layers = Layers::with_analysis();
            let root = layers.add(LayerKind::Percussive).unwrap();
            let mut ids = vec![root];
            for _ in 1..2048 {
                let child = layers
                    .insert(
                        LayerKind::Harmonic,
                        Placement {
                            parent: Some(*ids.last().unwrap()),
                            before: None,
                        },
                    )
                    .unwrap();
                ids.push(child);
            }
            let leaf = *ids.last().unwrap();
            layers.resize(leaf, 157.0);
            let rows = layers.rows(440.0);
            assert_eq!(
                rows.iter().find(|r| r.layer.id == leaf).unwrap().depth,
                2048
            );
            assert!(rows.windows(2).all(|w| w[0].top + w[0].height == w[1].top));
            layers
                .test_records_mut()
                .iter_mut()
                .find(|l| l.id == root)
                .unwrap()
                .header
                .collapsed = true;
            let rows = layers.rows(440.0);
            assert_eq!(
                rows.iter().find(|r| r.layer.id == root).unwrap().height,
                22.0
            );
            assert!(!rows.iter().any(|r| r.layer.id == leaf));
            assert!(!layers.expanded(leaf));
            layers
                .test_records_mut()
                .iter_mut()
                .find(|l| l.id == root)
                .unwrap()
                .header
                .visible = false;
            assert!(!layers.rows(440.0).iter().any(|r| r.layer.id == root));
            layers.reveal(leaf);
            assert!(layers.expanded(leaf));
            assert_eq!(
                layers
                    .rows(440.0)
                    .iter()
                    .find(|r| r.layer.id == leaf)
                    .unwrap()
                    .height,
                157.0
            );
            assert!(
                !layers
                    .move_subtree(
                        root,
                        Placement {
                            parent: Some(LayerId::Audio),
                            before: Some(LayerId::Beats)
                        }
                    )
                    .unwrap()
                    .parent_changed
            );
            assert_eq!(layers.records()[1].id, root);
            assert_eq!(layers.subtree_ids(root), ids);
            let copies = layers.duplicate_subtree(root).unwrap();
            assert_eq!(copies.len(), 2048);
            for (i, &(old, new)) in copies.iter().enumerate() {
                assert_eq!(old, ids[i]);
                assert_ne!(old, new);
                let copy = layers.records().iter().find(|l| l.id == new).unwrap();
                assert_eq!(
                    copy.parent,
                    i.checked_sub(1)
                        .map(|j| copies[j].1)
                        .or(Some(LayerId::Audio))
                );
            }
            assert_eq!(layers.records()[2049].id, copies[0].1);
            assert_eq!(layers.remove_subtree(root), ids);
            assert_eq!(
                layers.subtree_ids(copies[0].1),
                copies.iter().map(|p| p.1).collect::<Vec<_>>()
            );
            assert_eq!(layers.remove_subtree(copies[0].1).len(), 2048);
            let replacement = layers.add(LayerKind::Harmonic).unwrap();
            assert!(!ids.contains(&replacement) && !copies.iter().any(|p| p.1 == replacement));
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn nested_layers_model_binding_revision() {
    let mut layers = Layers::with_analysis();
    let alias = layers.add(LayerKind::Audio).unwrap();
    let energy = LayerId::Energy;
    let initial = layers.binding(energy).unwrap();
    assert!(
        !layers
            .move_subtree(
                energy,
                Placement {
                    parent: Some(LayerId::Audio),
                    before: Some(LayerId::Beats)
                }
            )
            .unwrap()
            .parent_changed
    );
    assert_eq!(layers.binding(energy), Some(initial));
    for parent in [Some(alias), Some(LayerId::Audio), Some(alias)] {
        let old = layers.binding(energy).unwrap();
        assert!(
            layers
                .move_subtree(
                    energy,
                    Placement {
                        parent,
                        before: None
                    }
                )
                .unwrap()
                .parent_changed
        );
        let current = layers.binding(energy).unwrap();
        assert_eq!(current.parent, parent);
        assert!(current.revision > old.revision);
    }
    assert_ne!(layers.binding(energy), Some(initial));
    let nested = layers
        .insert(
            LayerKind::Annotations,
            Placement {
                parent: Some(energy),
                before: None,
            },
        )
        .unwrap();
    let clone = layers.duplicate_subtree(energy).unwrap();
    assert_eq!(clone.len(), 3);
    assert_eq!(layers.binding(clone[0].1), layers.binding(energy));
    assert_eq!(layers.binding(clone[1].1).unwrap().parent, Some(clone[0].1));
    assert_ne!(layers.binding(clone[2].1), layers.binding(nested));
}

#[test]
fn audio_processors_always_have_explicit_audio_parents() {
    let mut layers = Layers::with_analysis();
    for kind in LayerKind::ALL {
        assert_eq!(
            kind.accepts_parent(None),
            matches!(kind, LayerKind::Audio | LayerKind::Annotations)
        );
        if kind.input_type() == Some(SignalType::Audio) {
            let id = layers.add(kind).unwrap();
            assert_eq!(layers.binding(id).unwrap().parent, Some(LayerId::Audio));
            let before = layers.records().to_vec();
            assert!(
                layers
                    .move_subtree(
                        id,
                        Placement {
                            parent: None,
                            before: None
                        }
                    )
                    .is_err()
            );
            assert_eq!(layers.records(), before);
        }
    }
    for layer in layers.records() {
        if layer.id.kind().input_type() == Some(SignalType::Audio) {
            assert_eq!(layer.parent, Some(LayerId::Audio));
        }
    }
    let descendants = layers.subtree_ids(LayerId::Audio);
    assert!(descendants.contains(&LayerId::Energy));
    assert!(descendants.contains(&LayerId::Events));
    assert!(!descendants.contains(&LayerId::Annotations));
}

#[test]
fn custom_layer_names_survive_copy_and_move_without_changing_identity_or_inputs() {
    let mut layers = Layers::with_analysis();
    let binding = layers.binding(LayerId::Energy);
    layers.rename(LayerId::Energy, "  Bass movement  ").unwrap();
    assert_eq!(layers.name(LayerId::Energy), "Bass movement");
    let copy = layers.duplicate(LayerId::Energy).unwrap();
    assert_eq!(layers.name(copy), "Bass movement");
    layers.rename(copy, "Drum energy").unwrap();
    layers.move_before(copy, Some(LayerId::Beats));
    assert_eq!(layers.name(LayerId::Energy), "Bass movement");
    assert_eq!(layers.binding(LayerId::Energy), binding);
    for invalid in ["", "   ", "two\nlines"] {
        assert!(layers.rename(copy, invalid).is_err());
        assert_eq!(layers.name(copy), "Drum energy");
    }
    layers.remove(copy);
    assert_eq!(layers.name(copy), copy.label());
    layers.rename(LayerId::Energy, "Energy").unwrap();
    assert_eq!(layers.name(LayerId::Energy), "Energy");
}
