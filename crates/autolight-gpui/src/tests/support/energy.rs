//! Shared stepped-energy scenes for detector, history and timeline checks.
use super::curves::install_energy_scene;
use crate::{
    app::workspace::Workspace,
    layers::LayerId,
    processing::energy_detection::methods::{Aggregation, Config},
};
use autolight_analysis::signal_curve::SignalCurve;
use std::sync::Arc;

/// Replace the computed Energy curve with synthetic steps; not a tone-analysis assertion.
pub(crate) fn install_energy_steps(v: &mut Workspace) -> Arc<SignalCurve> {
    v.sources.set_original(
        0,
        autolight_audio::test_support::AudioFixture::new(8000, 1, 160000, |i, _| {
            0.4_f32 * (std::f32::consts::TAU * 220.0 * i as f32 / 8000.0).sin()
        })
        .source,
    );
    install_energy_scene(v, LayerId::Energy, Config::default(), None);
    let curve = Arc::new(
        SignalCurve::new(
            [vec![0.4; 50], vec![0.8; 50], vec![0.1; 50], vec![0.8; 50]].concat(),
            0.1,
            20.0,
        )
        .unwrap(),
    );
    Arc::get_mut(
        v.layers
            .energy_result_mut(&LayerId::Energy)
            .unwrap()
            .output
            .as_mut()
            .unwrap(),
    )
    .unwrap()
    .curve = curve.clone();
    curve
}

/// A beat-aggregated prepared scene whose curve is replaced with synthetic steps.
pub(crate) fn install_grid_energy(v: &mut Workspace) -> Arc<SignalCurve> {
    let curve = install_energy_steps(v);
    v.grid_visible = true;
    let config = Config {
        aggregation: Aggregation::Beat,
        ..Default::default()
    };
    *v.layers.energy_mut(LayerId::Energy).unwrap() = config;
    install_energy_scene(v, LayerId::Energy, config, Some(v.grid));
    Arc::get_mut(
        v.layers
            .energy_result_mut(&LayerId::Energy)
            .unwrap()
            .output
            .as_mut()
            .unwrap(),
    )
    .unwrap()
    .curve = curve.clone();
    curve
}

/// Synthetic Energy steps used to exercise region review and editing.
pub(crate) fn install_region_steps(v: &mut Workspace) -> Arc<SignalCurve> {
    install_energy_steps(v);
    let source = v.sources.original_source().unwrap();
    for (_, cues) in v.layers.cue_layers_mut() {
        *cues = crate::annotations::cues::CueEditor::new(source.frames, source.sample_rate);
    }
    let curve = Arc::new(
        SignalCurve::new(
            [
                vec![0.2; 20],
                vec![0.8; 30],
                vec![0.2; 40],
                vec![0.8; 30],
                vec![0.2; 80],
            ]
            .concat(),
            0.1,
            20.0,
        )
        .unwrap(),
    );
    Arc::get_mut(
        v.layers
            .energy_result_mut(&LayerId::Energy)
            .unwrap()
            .output
            .as_mut()
            .unwrap(),
    )
    .unwrap()
    .curve = curve.clone();
    curve
}
