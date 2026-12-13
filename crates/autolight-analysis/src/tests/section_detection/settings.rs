use super::*;

#[test]
fn validation_preserves_supplied_values_for_every_algorithm() {
    for algorithm in Algorithm::ALL {
        let settings = Settings {
            algorithm,
            groups: 3,
            sensitivity: 63.0,
            minimum_seconds: 12.0,
            context_seconds: 2.0,
        };
        assert_eq!(settings.validate().unwrap(), settings, "{algorithm:?}");
    }
}

#[test]
fn validation_checks_numerical_values_instead_of_resolving_them() {
    for algorithm in Algorithm::ALL {
        for settings in [
            Settings {
                algorithm,
                sensitivity: f32::NAN,
                ..Default::default()
            },
            Settings {
                algorithm,
                minimum_seconds: 0.0,
                ..Default::default()
            },
            Settings {
                algorithm,
                context_seconds: f32::INFINITY,
                ..Default::default()
            },
        ] {
            assert!(settings.validate().is_err(), "{settings:?}");
        }
    }
}

#[test]
fn resolution_uses_only_active_algorithm_controls() {
    let draft = Settings {
        algorithm: Algorithm::TimbreHarmony,
        groups: 255,
        sensitivity: 63.0,
        minimum_seconds: 12.0,
        context_seconds: 2.0,
    };
    for algorithm in [Algorithm::TimbreHarmony, Algorithm::Energy] {
        let draft = Settings { algorithm, ..draft };
        let resolved = draft.resolve_for_execution().unwrap();
        assert_eq!(resolved, Settings { groups: 8, ..draft });
        assert_eq!(resolved.resolve_for_execution().unwrap(), resolved);
    }
    let spectral = Settings {
        algorithm: Algorithm::Spectral,
        groups: 4,
        sensitivity: f32::NAN,
        context_seconds: f32::INFINITY,
        ..draft
    };
    assert_eq!(
        spectral.resolve_for_execution().unwrap(),
        Settings {
            algorithm: Algorithm::Spectral,
            groups: 4,
            sensitivity: 100.0,
            context_seconds: 8.0,
            minimum_seconds: 12.0,
        }
    );
    for groups in [1, 13] {
        assert!(
            Settings { groups, ..spectral }
                .resolve_for_execution()
                .is_err()
        );
    }
    for algorithm in [
        Algorithm::TimbreHarmony,
        Algorithm::Energy,
        Algorithm::Spectral,
    ] {
        assert!(
            Settings {
                algorithm,
                minimum_seconds: 0.0,
                ..spectral
            }
            .resolve_for_execution()
            .is_err()
        );
    }
    assert_eq!(
        Settings {
            algorithm: Algorithm::Sonara,
            minimum_seconds: f32::NAN,
            ..spectral
        }
        .resolve_for_execution()
        .unwrap(),
        Settings {
            algorithm: Algorithm::Sonara,
            sensitivity: 50.0,
            minimum_seconds: 8.0,
            context_seconds: 4.0,
            groups: 8,
        }
    );
}
