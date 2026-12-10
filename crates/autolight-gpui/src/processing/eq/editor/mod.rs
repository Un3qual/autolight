mod gestures;
pub use gestures::Drag;
mod workspace;
use super::{
    frequency_bounds,
    settings::{Band, EqSettings},
};
use crate::{
    app::workspace::Workspace, controls::numeric_parameter::NumericParameter, layers::LayerId,
};
use gpui_kit::{App, Context, Window, component::slider::SliderScale};
#[derive(Clone, Copy)]
enum Parameter {
    Frequency,
    Gain,
    Q,
}
pub struct Editor {
    pub spectrum: super::spectrum_ui::Editor,
    pub inspection: std::cell::RefCell<super::spectrum_display::Inspection>,
    pub popup: super::popup::State,
    pub frequency: NumericParameter,
    pub gain: NumericParameter,
    pub q: NumericParameter,
    pub graph_drag: Option<Drag>,
    pub wheel_start: Option<EqSettings>,
    pub wheel_slope_remainder: f32,
    pub wheel_generation: u64,
    pub audition_focus: gpui_kit::FocusHandle,
    pub graph_focus: gpui_kit::FocusHandle,
    pub graph_bounds: std::rc::Rc<std::cell::Cell<Option<gpui_kit::Bounds<gpui_kit::Pixels>>>>,
    pub spectrum_cache: std::rc::Rc<std::cell::RefCell<super::graph::SpectrumCache>>,
    pub graph_cache: std::cell::RefCell<Option<super::graph::Cache>>,
    rate: u32,
}
impl Editor {
    pub fn new(
        id: LayerId,
        settings: &EqSettings,
        rate: u32,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Self {
        let (lo, hi) = frequency_bounds(rate).unwrap_or((1.0, 2.0));
        let selected = settings.bands.first().map(|b| b.id);
        let band = settings.bands.first().copied();
        let editor = Self {
            spectrum: super::spectrum_ui::Editor::new(id, window, cx),
            inspection: Default::default(),
            popup: super::popup::State::new(selected),
            frequency: NumericParameter::new(
                band.map_or(1000.0, Band::frequency_hz).clamp(lo, hi),
                lo,
                hi,
                0.001,
                SliderScale::Logarithmic,
                cx,
            ),
            gain: NumericParameter::new_in_range(
                band.map_or(0.0, Band::gain_db),
                Band::GAIN_DB,
                0.001,
                SliderScale::Linear,
                cx,
            ),
            q: NumericParameter::new_in_range(
                band.map_or(1.0, Band::q),
                Band::Q,
                0.001,
                SliderScale::Logarithmic,
                cx,
            ),
            graph_drag: None,
            wheel_start: None,
            wheel_slope_remainder: 0.0,
            wheel_generation: 0,
            audition_focus: cx.focus_handle(),
            graph_focus: cx.focus_handle(),
            graph_bounds: Default::default(),
            graph_cache: Default::default(),
            spectrum_cache: Default::default(),
            rate,
        };
        for (kind, p) in [
            (Parameter::Frequency, &editor.frequency),
            (Parameter::Gain, &editor.gain),
            (Parameter::Q, &editor.q),
        ] {
            Workspace::watch_history_parameter(p, cx);
            p.watch(
                window,
                cx,
                move |v, value, w, cx| v.apply_eq_parameter(id, kind, value, w, cx),
                move |v, _, cx| {
                    if let Some(editor) = v.filter_editor_mut(id) {
                        editor.popup.anchor = None;
                    }
                    if let Some(settings) = v.layers.eq(id).cloned() {
                        let _ = v.request_frequency_filter(id, settings, true, cx);
                    }
                    cx.notify();
                },
            );
        }
        editor
    }
    pub fn hover_locked(&self, cx: &App) -> bool {
        self.popup.is_pinned()
            || self.popup.kind_open()
            || self.popup.slope_menu().is_some()
            || self.gesture_active(cx)
    }
    pub fn graph_dragging(&self) -> bool {
        self.graph_drag.is_some() || self.wheel_start.is_some()
    }
    pub fn gesture_active(&self, cx: &App) -> bool {
        self.graph_dragging()
            || self.frequency.dragging(cx)
            || self.gain.dragging(cx)
            || self.q.dragging(cx)
            || self.spectrum.dragging(cx)
    }
    pub fn sync_domain(&mut self, settings: &EqSettings, rate: u32, cx: &mut App) {
        let selected = self
            .popup
            .selected()
            .filter(|id| settings.bands.iter().any(|b| b.id == *id))
            .or_else(|| settings.bands.first().map(|b| b.id));
        if self.rate != rate || self.popup.selected() != selected {
            self.popup.reconcile_selection(selected);
            let (lo, hi) = frequency_bounds(rate).unwrap_or((1.0, 2.0));
            let band = settings.bands.iter().find(|b| Some(b.id) == selected);
            self.frequency.reconfigure(
                band.map_or(lo, |b| b.frequency_hz()).clamp(lo, hi),
                lo,
                hi,
                SliderScale::Logarithmic,
                cx,
            );
            self.rate = rate;
        }
    }
    pub fn sync(&mut self, settings: &EqSettings, rate: u32, window: &mut Window, cx: &mut App) {
        self.sync_domain(settings, rate, cx);
        if let Some(band) = settings
            .bands
            .iter()
            .find(|b| Some(b.id) == self.popup.selected())
        {
            self.frequency
                .sync_value_in_place(band.frequency_hz(), window, cx);
            self.gain.sync_value_in_place(band.gain_db(), window, cx);
            self.q.sync_value_in_place(band.q(), window, cx);
        }
    }
}
