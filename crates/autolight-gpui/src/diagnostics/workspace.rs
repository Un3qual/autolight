use super::{
    capture::{Outcome, Span},
    window::DiagnosticsWindow,
};
use crate::{app::workspace::Workspace, layers::LayerId};
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Context, TitlebarOptions, Window,
    WindowBackgroundAppearance, WindowBounds, WindowOptions, px, size,
};
gpui_kit::actions!(autolight_diagnostics, [OpenDiagnostics]);
impl Workspace {
    pub fn diagnostic_span(
        &self,
        id: LayerId,
        kind: &str,
        mode: &str,
        settings: impl FnOnce() -> String,
        seconds: Option<f64>,
    ) -> Option<Span> {
        let mut metrics = self.perf.borrow_mut();
        if !metrics.capture.enabled || metrics.capture.paused {
            return None;
        }
        metrics.capture.begin(
            kind,
            mode,
            &id.key(),
            &self.layers.name(id),
            &settings(),
            seconds,
        )
    }
    pub fn finish_diagnostic(&self, span: Option<Span>, outcome: Outcome) {
        if let Some(span) = span {
            self.perf.borrow_mut().capture.finish(span, outcome);
        }
    }
    pub fn diagnostic_event(&self, message: &str) {
        self.perf.borrow_mut().capture.event(message);
    }
    pub fn open_diagnostics(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyWindowHandle> {
        if let Some(handle) = self.diagnostics_window
            && handle == window.window_handle()
        {
            window.activate_window();
            return Some(handle);
        }
        if let Some(handle) = self.diagnostics_window
            && handle.update(cx, |_, w, _| w.activate_window()).is_ok()
        {
            return Some(handle);
        }
        let owner = cx.entity().downgrade();
        let main = window.window_handle();
        let metrics = self.perf.clone();
        let audio_baseline = self.playback.diagnostics();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(760.0), px(520.0)),
                cx,
            ))),
            titlebar: Some(TitlebarOptions {
                title: Some("Performance & Diagnostics".into()),
                ..Default::default()
            }),
            window_background: WindowBackgroundAppearance::Blurred,
            window_min_size: Some(size(px(620.0), px(420.0))),
            ..Default::default()
        };
        match gpui_kit::open_window(options, cx, move |window, cx| {
            cx.new(|cx| DiagnosticsWindow::new(owner, main, metrics, audio_baseline, window, cx))
        }) {
            Ok((handle, _)) => {
                self.diagnostics_window = Some(handle);
                Some(handle)
            }
            Err(error) => {
                self.diagnostic_event(&format!("Cannot open diagnostics: {error}"));
                None
            }
        }
    }
}
