use super::*;

#[test]
fn resolution_ignores_inactive_controls_but_validates_them_when_activated() {
    let draft = Config {
        aggregation: Aggregation::Beat,
        aggregation_seconds: f32::NAN,
        attack_seconds: f32::NAN,
        release_seconds: f32::INFINITY,
        novelty_seconds: -1.0,
        band_weights: [0.0; 3],
        ..Default::default()
    };
    assert!(draft.validate().is_err());
    assert_eq!(
        draft.resolve_for_execution().unwrap(),
        Config {
            aggregation: Aggregation::Beat,
            ..Default::default()
        }
    );
    for method in [
        Method::Envelope,
        Method::Multiband,
        Method::StructuralNovelty,
    ] {
        assert!(Config { method, ..draft }.resolve_for_execution().is_err());
    }
    assert!(
        Config {
            aggregation: Aggregation::Time,
            ..draft
        }
        .resolve_for_execution()
        .is_err()
    );
    assert!(
        Config {
            smoothing_seconds: f32::NAN,
            ..draft
        }
        .resolve_for_execution()
        .is_err()
    );
    // Non-weighted multiband selection ignores weight drafts but retains the selected band.
    assert_eq!(
        Config {
            method: Method::Multiband,
            band: Band::Low,
            ..draft
        }
        .resolve_for_execution()
        .unwrap(),
        Config {
            method: Method::Multiband,
            band: Band::Low,
            aggregation: Aggregation::Beat,
            ..Default::default()
        }
    );
}
