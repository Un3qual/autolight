use crate::{app::workspace::Workspace, layers::LayerId};
use autolight_audio::{source::WaveformSource, viewport::Viewport};
use gpui_kit::{
    AppContext, Bounds, Entity, TestAppContext, VisualTestContext, px, test::TestWindowExt,
};
use std::sync::{Arc, atomic::AtomicBool};

/// Metadata-only identity/layout scene; its PCM is deliberately unreadable.
pub(crate) fn metadata_source(name: &str) -> Arc<WaveformSource> {
    Arc::new(autolight_audio::test_support::source_stub(name))
}
/// A readable, owned 100-second source for UI tests that apply cached features.
pub(crate) fn readable_source() -> Arc<WaveformSource> {
    autolight_audio::test_support::AudioFixture::new(8000, 1, 800000, |_, _| 0.0).source
}

pub(crate) fn setup(
    cx: &mut TestAppContext,
) -> (
    Entity<Workspace>,
    &mut VisualTestContext,
    Bounds<gpui_kit::Pixels>,
) {
    setup_with_preferences(cx, crate::app::preferences::Preferences::at(None))
}
pub(crate) fn setup_with_preferences(
    cx: &mut TestAppContext,
    preferences: crate::app::preferences::Preferences,
) -> (
    Entity<Workspace>,
    &mut VisualTestContext,
    Bounds<gpui_kit::Pixels>,
) {
    setup_layers(cx, preferences, crate::layers::Layers::with_analysis())
}

pub(crate) fn setup_layers(
    cx: &mut TestAppContext,
    preferences: crate::app::preferences::Preferences,
    layers: crate::layers::Layers,
) -> (
    Entity<Workspace>,
    &mut VisualTestContext,
    Bounds<gpui_kit::Pixels>,
) {
    cx.update(gpui_kit::init);
    let mut workspace = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| Workspace::with_layers(window, cx, preferences, layers));
        workspace = Some(view.clone());
        gpui_kit::base::Root::new(view, window, cx)
    });
    let view = workspace.unwrap();
    view.update(cx, |view, cx| {
        view.sources.set_original(0, metadata_source("test.wav"));
        *view.layers.active_cues_mut().unwrap() =
            crate::annotations::cues::CueEditor::new(10000, 100);
        view.viewport = Viewport::new(100.0, 1000.0);
        cx.notify();
    });
    cx.update(|window, cx| window.render_frame(cx));
    let bounds = view.read_with(cx, |view, _| view.timeline_bounds);
    assert!(bounds.size.width > px(0.0));
    view.update(cx, |view, _| {
        view.viewport = Viewport::new(100.0, f64::from(bounds.size.width))
    });
    (view, cx, bounds)
}

impl Workspace {
    pub(crate) fn finish_beat_analysis(
        &mut self,
        layer: crate::layers::LayerId,
        token: &Arc<std::sync::atomic::AtomicBool>,
        result: Result<crate::processing::beat_detection::BeatAnalysis, String>,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        let published = self.publish_result(layer, token, result, |v, id| {
            v.analysis_result_mut(&id).map(|s| &mut s.completed)
        });
        if published == crate::processing::jobs::Outcome::Published {
            self.history.changed();
        }
        self.accept_beat_analysis(
            layer,
            published == crate::processing::jobs::Outcome::Published,
            window,
            cx,
        );
    }
}

impl Workspace {
    pub(crate) fn publish_test_beats(
        &mut self,
        id: LayerId,
        token: &Arc<AtomicBool>,
        result: Result<crate::processing::beat_detection::BeatAnalysis, String>,
    ) -> bool {
        let published = self.publish_result(id, token, result, |v, id| {
            v.analysis_result_mut(&id).map(|s| &mut s.completed)
        });
        if published == crate::processing::jobs::Outcome::Published {
            let duration = self
                .analysis_source(id)
                .unwrap()
                .audio
                .source
                .duration_seconds();
            self.layers
                .analysis_result_mut(&id)
                .unwrap()
                .accept_output(duration);
        }
        published == crate::processing::jobs::Outcome::Published
    }
}
