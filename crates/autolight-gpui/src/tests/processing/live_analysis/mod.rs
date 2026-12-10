use super::*;
use crate::app::workspace::Workspace;
use crate::document::results::sections::SectionAnalysis;
use crate::layers::LayerId;
use crate::layers::LayerKind;
use crate::{
    processing::{
        event_detection::AdaptivePeakSettings as Settings, onset_detection::dsp::Strength,
    },
    tests::support::{Gate, OnsetFixture as OnsetAnalysis, Wait, setup},
};
use autolight_analysis::{
    energy_detection::methods, event_detection::DetectorSettings,
    section_detection::dsp as sections,
};
use gpui_kit::Context;
use gpui_kit::{Entity, TestAppContext, VisualTestContext, Window};
use std::sync::Arc;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

fn prepare_sections(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Arc<SectionAnalysis> {
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources
                .set_original(0, crate::tests::support::readable_source());
            v.select_layer(LayerId::Sections, w, cx);
            let profile = Arc::new(sections::Profile {
                features: (0..200)
                    .map(|i| {
                        let mut frame = [0.0; sections::FEATURE_COUNT];
                        frame[0] = if i / 40 % 2 == 0 { 2.0 } else { -2.0 };
                        frame
                    })
                    .collect(),
                levels_db: vec![-20.0; 200],
                sonara_boundaries: None,
                duration: 100.0,
                step_seconds: sections::STEP_SECONDS,
            });
            let mut output =
                SectionAnalysis::derive(profile, Default::default(), &AtomicBool::new(false))
                    .unwrap();
            output.audio_input = Some(v.analysis_source(LayerId::Sections).unwrap().provenance());

            let token = v.begin_job(LayerId::Sections).unwrap();
            v.publish_result(LayerId::Sections, &token, Ok(output), |v, id| {
                v.sections_result_mut(&id)
            });
        })
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        v.layers
            .sections_result(&LayerId::Sections)
            .unwrap()
            .output
            .clone()
            .unwrap()
    })
}
fn change_sections(v: &mut Workspace, value: f32, w: &mut Window, cx: &mut Context<Workspace>) {
    let state = v.numeric_controls_for(LayerId::Sections).unwrap()["sensitivity"]
        .state
        .clone();
    state.update(cx, |s, cx| {
        s.set_value(value, w, cx);
        cx.emit(gpui_kit::component::slider::SliderEvent::Change(s.value()));
        cx.emit(gpui_kit::component::slider::SliderEvent::Release(s.value()));
    });
}

fn changing_audio() -> Arc<autolight_audio::source::WaveformSource> {
    autolight_audio::test_support::AudioFixture::new(48000, 1, 96000, |i, _| {
        let amplitude = [0.2, 0.8, 0.1, 0.6][i / 24000];
        (std::f32::consts::TAU * 440.0 * i as f32 / 48000.0).sin() * amplitude
    })
    .source
}
pub(super) fn prepare(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Arc<Strength> {
    let mut values = vec![0.0; 2000];
    values[25] = 1.0;
    values[35] = 0.2;
    values[45] = 0.8;
    let curve = Arc::new(Strength::new(values, 0.05, 100.0).unwrap());
    cx.update(|w, cx| {
        view.update(cx, |v, cx| {
            v.sources
                .set_original(0, crate::tests::support::readable_source());
            crate::tests::support::install_event_scene(
                v,
                LayerId::Events,
                OnsetAnalysis {
                    curve: curve.clone(),
                    events: vec![1.25, 1.75, 2.25],
                    settings: Settings::default(),
                },
            );
            v.select_layer(LayerId::Events, w, cx);
        })
    });
    curve
}
fn change(
    v: &mut Workspace,
    id: LayerId,
    value: f32,
    release: bool,
    w: &mut Window,
    cx: &mut Context<Workspace>,
) {
    v.select_layer(id, w, cx);
    v.set_numeric_value(id, "sensitivity", value, cx);
    v.queue_live_update(id, release, cx).unwrap();
}

mod preparation;

mod events;
mod grid;
mod scheduler;
mod section_updates;

impl Workspace {
    pub(crate) fn fail_queued_audio(&mut self, id: LayerId, error: &str, cx: &mut Context<Self>) {
        let slot = self.jobs.get(&id).unwrap();
        let request = slot.queued_request().cloned().unwrap();
        let token = slot.token().cloned().unwrap();
        self.finish_queued(
            id,
            crate::processing::jobs::state::Revision {
                epoch: self.jobs.epoch(),
                generation: slot.queue().generation,
            },
            request,
            &token,
            Output::Audio(Err(error.into())),
            cx,
        );
    }
}
