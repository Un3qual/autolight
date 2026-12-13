use crate::document::layers::{LayerId, LayerKind, Layers, Placement};

#[test]
fn onset_parent_contract() {
    let mut layers = Layers::with_analysis();
    assert!(
        layers
            .insert(
                LayerKind::Events,
                Placement {
                    parent: None,
                    before: None
                }
            )
            .is_err()
    );
    for parent in [LayerKind::Audio, LayerKind::Events, LayerKind::Annotations] {
        assert!(!LayerKind::Events.accepts_parent(Some(parent)));
    }
    assert!(LayerKind::Events.accepts_parent(Some(LayerKind::OnsetStrength)));
    assert!(LayerKind::Events.accepts_parent(Some(LayerKind::Energy)));
    assert_eq!(
        layers.binding(LayerId::Events).unwrap().parent,
        Some(LayerId::OnsetStrength)
    );
}

#[test]
fn move_preview_matches_commit_and_reveal_without_changing_the_document() {
    let mut layers = Layers::with_analysis();
    let filter = layers.add(LayerKind::FrequencyFilter).unwrap();
    layers.test_record_mut(filter).unwrap().header.collapsed = true;
    let before = layers.visible_layers();
    for at in [
        Placement {
            parent: Some(filter),
            before: None,
        },
        Placement {
            parent: Some(LayerId::Audio),
            before: Some(filter),
        },
        Placement {
            parent: Some(LayerId::Audio),
            before: Some(LayerId::OnsetStrength),
        },
    ] {
        let preview = layers.preview_move(LayerId::OnsetStrength, at).unwrap();
        let mut committed = layers.clone();
        committed.move_subtree(LayerId::OnsetStrength, at).unwrap();
        committed.reveal(at.parent.unwrap());
        assert_eq!(preview, committed.visible_layers());
        assert_eq!(layers.visible_layers(), before);
    }
}

#[test]
fn move_target_must_be_a_sibling_and_cannot_reparent_into_the_branch() {
    let layers = Layers::with_analysis();
    let id = LayerId::OnsetStrength;
    let at = Placement {
        parent: Some(LayerId::Audio),
        before: Some(LayerId::Events),
    };
    assert_eq!(
        layers.validate_move(id, at),
        Err("The insertion target must be a sibling")
    );
    assert!(
        layers
            .validate_move(
                id,
                Placement {
                    parent: Some(LayerId::Events),
                    before: None
                }
            )
            .is_err()
    );
    assert!(
        layers
            .validate_move(
                id,
                Placement {
                    before: Some(id),
                    ..at
                }
            )
            .is_ok()
    );
}
