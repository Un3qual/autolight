use crate::{
    app::workspace::Workspace,
    layers::{LayerId, LayerKind},
    processing::{
        energy_detection::{
            EnergyAnalysis,
            methods::{self, Config},
        },
        event_detection::AdaptivePeakSettings as Settings,
        job_progress::JobProgress,
        onset_detection::{OnsetAnalysis as StrengthAnalysis, dsp::Strength},
    },
};
use autolight_analysis::{beat_grid::BeatGrid, signal_curve::SignalCurve};
use std::sync::{Arc, atomic::AtomicBool};

pub(crate) struct OnsetFixture {
    pub curve: Arc<Strength>,
    pub events: Vec<f32>,
    pub settings: Settings,
}
pub(crate) fn import_tone(v: &mut Workspace) {
    let path = autolight_audio::test_support::fixture("tone.mp3");
    let source = Arc::new(
        autolight_audio::audio_import::load_audio(&path, &JobProgress::default()).unwrap(),
    );

    v.sources.set_original(0, source);
}
/// Derive and install prepared Energy data via `publish_result`, bypassing worker-input checks.
/// Publication/currentness rejection tests must use the real completion route instead.
pub(crate) fn install_energy_scene(
    v: &mut Workspace,
    id: LayerId,
    config: Config,
    grid: Option<BeatGrid>,
) -> Arc<SignalCurve> {
    let input = v.analysis_source(id).unwrap();
    let features = Arc::new(
        methods::analyze(
            &input.audio.source,
            &AtomicBool::new(false),
            &JobProgress::default(),
        )
        .unwrap(),
    );
    let mut output =
        EnergyAnalysis::from_features(features, config, grid, &AtomicBool::new(false)).unwrap();
    output.audio_input = Some(input.provenance());
    let curve = output.curve.clone();
    *v.layers.energy_mut(id).unwrap() = config;
    v.capture_analysis_intent(id);

    let token = v.begin_job(id).unwrap();
    v.publish_result(id, &token, Ok(output), |v, id| v.energy_result_mut(&id));
    v.history.changed();
    curve
}
pub(crate) fn onset_settings(
    settings: crate::processing::event_detection::DetectorSettings,
) -> Settings {
    match settings {
        crate::processing::event_detection::DetectorSettings::AdaptivePeaks(settings) => settings,
        _ => panic!("Expected Adaptive Peaks detector"),
    }
}
/// Install a supplied strength curve as a scene, without a worker completion.
pub(crate) fn install_strength_scene(
    v: &mut crate::app::workspace::Workspace,
    id: LayerId,
    curve: Arc<Strength>,
) {
    let input = v.analysis_source(id).unwrap().provenance();

    let token = v.begin_job(id).unwrap();
    v.publish_result(
        id,
        &token,
        Ok(StrengthAnalysis::strength(Some(input), curve)),
        |v, id| v.onset_strength_result_mut(&id),
    );
    v.history.changed();
}
/// Install supplied strength/events as a scene; event times are injected, not detected here.
pub(crate) fn install_event_scene(
    v: &mut crate::app::workspace::Workspace,
    id: LayerId,
    output: OnsetFixture,
) {
    let parent = v.layers.binding(id).unwrap().parent.unwrap();
    install_strength_scene(v, parent, output.curve.clone());
    let snapshot = v.curve_input(id).unwrap();

    let token = v.begin_job(id).unwrap();
    let count = output.events.len();
    v.publish_result(
        id,
        &token,
        Ok(crate::processing::event_detection::EventAnalysis {
            parent_indices: Vec::new(),
            source: crate::processing::event_detection::EventSource::Curve {
                input: snapshot.input,
                curve: output.curve,
            },
            settings: crate::processing::event_detection::DetectorSettings::AdaptivePeaks(
                output.settings,
            ),
            events: crate::processing::event_detection::DetectedEvents::from_columns(
                output.events,
                vec![crate::processing::event_detection::EventKind::AdaptivePeak; count],
                None,
                None,
            )
            .unwrap(),
        }),
        |v, id| v.events_result_mut(&id),
    );
    v.history.changed();
}
pub(crate) fn add_under(
    v: &mut crate::app::workspace::Workspace,
    kind: LayerKind,
    parent: LayerId,
    w: &mut gpui_kit::Window,
    cx: &mut gpui_kit::Context<crate::app::workspace::Workspace>,
) -> LayerId {
    if kind == LayerKind::Changes {
        let energy = v.add_child_layer(LayerKind::Energy, parent, w, cx).unwrap();
        crate::tests::support::install_energy_scene(v, energy, Default::default(), None);
        return v.add_child_layer(kind, energy, w, cx).unwrap();
    }
    if kind != LayerKind::Events {
        return v.add_child_layer(kind, parent, w, cx).unwrap();
    }
    let strength = v
        .add_child_layer(LayerKind::OnsetStrength, parent, w, cx)
        .unwrap();
    let curve = crate::processing::onset_detection::analyze(
        &v.analysis_source(strength).unwrap().audio.source,
        &std::sync::atomic::AtomicBool::new(false),
        &crate::processing::job_progress::JobProgress::default(),
    )
    .unwrap();
    install_strength_scene(v, strength, Arc::new(curve));
    v.add_child_layer(kind, strength, w, cx).unwrap()
}
pub(crate) fn pick(curve: &Strength, settings: Settings) -> Vec<f32> {
    crate::processing::event_detection::dsp::detect(
        curve,
        crate::processing::event_detection::DetectorSettings::AdaptivePeaks(settings),
        &std::sync::atomic::AtomicBool::new(false),
        &crate::processing::job_progress::JobProgress::default(),
    )
    .unwrap()
    .times()
    .to_vec()
}
