use crate::document::layers::{LayerId, LayerKind, Layers, Placement};

#[test]
fn onset_parent_contract() {
    let mut layers = Layers::default();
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
