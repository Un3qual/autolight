use gpui_kit::component::slider::{Slider, SliderEvent, SliderScale, SliderState};
use gpui_kit::component::{
    Sizable,
    input::{Input, InputEvent, InputState},
};
use gpui_kit::{
    App, AppContext, Context, Entity, IntoElement, TestSupportExt, Window, div, prelude::*, px, rgb,
};
mod value_drag;

struct ValueEntry {
    dragging: bool,
    slider: Entity<SliderState>,
    focus: gpui_kit::FocusHandle,
    input: Option<Entity<InputState>>,
    editing: bool,
    error: Option<String>,
    drag: Option<value_drag::Drag>,
    activation_watch: Option<gpui_kit::Subscription>,
}
impl ValueEntry {
    fn begin(&mut self, number: String, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_drag(false, window, cx);
        let input = self.input.get_or_insert_with(|| {
            let input = cx.new(|cx| InputState::new(window, cx));
            cx.subscribe_in(&input, window, |v, _, event, w, cx| match event {
                InputEvent::PressEnter { .. } => v.commit(true, w, cx),
                InputEvent::Blur => v.commit(false, w, cx),
                InputEvent::Focus | InputEvent::Change => {}
            })
            .detach();
            input
        });
        self.editing = true;
        self.error = None;
        input.update(cx, |s, cx| {
            s.set_value(number, window, cx);
            s.focus(window, cx);
            s.select_all(window, cx);
        });
        cx.notify();
    }
    fn commit(&mut self, focus: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.editing {
            return;
        }
        let Some(input) = &self.input else {
            return;
        };
        let state = self.slider.read(cx);
        let (min, max) = (state.min_value(), state.max_value());
        let value = input
            .read(cx)
            .value()
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|v| v.is_finite() && *v >= min && *v <= max);
        if let Some(value) = value {
            self.editing = false;
            self.error = None;
            self.slider.update(cx, |s, cx| {
                s.set_value(value, window, cx);
                cx.emit(gpui_kit::component::slider::SliderEvent::Change(
                    value.into(),
                ));
                cx.emit(gpui_kit::component::slider::SliderEvent::Release(
                    value.into(),
                ));
            });
            if focus {
                self.focus.focus(window, cx);
            }
        } else {
            self.error = Some(format!("Enter a number between {min} and {max}"));
            // Invalid Enter remains editable; leaving the field discards its draft.
            self.editing = focus;
        }
        cx.notify();
    }
    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = false;
        self.error = None;
        self.focus.focus(window, cx);
        cx.notify();
    }
}

pub struct NumericParameter {
    pub state: Entity<SliderState>,
    pub focus: gpui_kit::FocusHandle,
    observed: std::rc::Rc<std::cell::Cell<f32>>,
    entry: Entity<ValueEntry>,
    step: f32,
    scale: SliderScale,
}
impl NumericParameter {
    #[cfg(test)]
    pub(crate) fn snapshot(&self, cx: &App) -> (f32, f32, f32, SliderScale) {
        let s = self.state.read(cx);
        (self.value(cx), s.min_value(), s.max_value(), self.scale)
    }

    pub(crate) fn watch<V: 'static>(
        &self,
        window: &mut Window,
        cx: &mut Context<V>,
        apply: impl Fn(&mut V, f32, &mut Window, &mut Context<V>) + Clone + 'static,
        release: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) {
        let observed = self.observed.clone();
        let changed = apply.clone();
        // Accessibility actions notify without SliderEvent; pointer input uses both paths.
        cx.observe_in(&self.state, window, move |view, state, window, cx| {
            let state = state.read(cx);
            let value = state
                .value()
                .end()
                .clamp(state.min_value(), state.max_value());
            if observed.replace(value) != value {
                changed(view, value, window, cx);
            }
        })
        .detach();
        let observed = self.observed.clone();
        cx.subscribe_in(
            &self.state,
            window,
            move |view, state, event, window, cx| {
                let state = state.read(cx);
                let value = state
                    .value()
                    .end()
                    .clamp(state.min_value(), state.max_value());
                if observed.replace(value) != value {
                    apply(view, value, window, cx);
                }
                if matches!(event, SliderEvent::Release(_)) {
                    release(view, window, cx);
                }
            },
        )
        .detach();
    }
    pub(crate) fn dragging(&self, cx: &App) -> bool {
        self.entry.read(cx).dragging
    }
    pub(crate) fn cancel_value_drag(&self, window: &mut Window, cx: &mut App) -> bool {
        if self.entry.read(cx).drag.is_none() {
            return false;
        }
        self.entry
            .update(cx, |v, cx| v.finish_drag(true, window, cx));
        true
    }
    /// Adapts model-owned inclusive limits to the existing numeric control.
    pub fn new_in_range(
        value: f32,
        range: std::ops::RangeInclusive<f32>,
        step: f32,
        scale: SliderScale,
        cx: &mut App,
    ) -> Self {
        Self::new(value, *range.start(), *range.end(), step, scale, cx)
    }
    pub fn new(
        value: f32,
        min: f32,
        max: f32,
        step: f32,
        scale: SliderScale,
        cx: &mut App,
    ) -> Self {
        let focus = cx.focus_handle();
        let state = cx.new(|_| {
            SliderState::new()
                .max(max)
                .min(min)
                .step(step)
                .scale(scale)
                .default_value(value.clamp(min, max))
        });
        let entry = cx.new(|cx| {
            cx.subscribe(&state, |v: &mut ValueEntry, _, event, cx| {
                v.dragging = matches!(event, gpui_kit::component::slider::SliderEvent::Change(_));
                cx.notify();
            })
            .detach();
            ValueEntry {
                dragging: false,
                slider: state.clone(),
                focus: focus.clone(),
                input: None,
                editing: false,
                error: None,
                drag: None,
                activation_watch: None,
            }
        });
        Self {
            focus,
            observed: std::rc::Rc::new(std::cell::Cell::new(value.clamp(min, max))),
            state,
            entry,
            step,
            scale,
        }
    }
    pub fn value(&self, cx: &App) -> f32 {
        let state = self.state.read(cx);
        // Positional step rounding can put GPUI's raw value just past an endpoint.
        state
            .value()
            .end()
            .clamp(state.min_value(), state.max_value())
    }
    /// Reconcile the model value without replacing drag geometry or release state.
    /// Kit may emit slider events; the observed value suppresses feedback into the model.
    pub fn sync_value_in_place(&self, value: f32, window: &mut Window, cx: &mut App) {
        if !value.is_finite() {
            return;
        }
        self.state.update(cx, |s, cx| {
            let value = value.clamp(s.min_value(), s.max_value());
            self.observed.set(value);
            s.set_value(value, window, cx);
        });
    }
    pub(crate) fn reconfigure_value(&mut self, value: f32, cx: &mut App) {
        let s = self.state.read(cx);
        self.reconfigure(
            value.clamp(s.min_value(), s.max_value()),
            s.min_value(),
            s.max_value(),
            self.scale,
            cx,
        );
    }
    pub fn reconfigure_range(&mut self, min: f32, max: f32, cx: &mut App) {
        let value = self.value(cx).clamp(min, max);
        self.reconfigure(value, min, max, self.scale, cx);
    }
    /// Rebuild SliderState only when value, bounds or scale changed, retaining its Entity.
    /// Use `sync_value_in_place` while a linked control is being dragged.
    pub fn reconfigure(
        &mut self,
        value: f32,
        min: f32,
        max: f32,
        scale: SliderScale,
        cx: &mut App,
    ) {
        let state = self.state.read(cx);
        if state.min_value() == min
            && state.max_value() == max
            && state.value().end() == value
            && self.scale == scale
        {
            return;
        }
        self.scale = scale;
        self.observed.set(value);
        self.state.update(cx, |s, cx| {
            *s = SliderState::new()
                .max(max)
                .min(min)
                .step(self.step)
                .scale(self.scale)
                .default_value(value);
            cx.notify();
        });
    }
}
pub fn control(
    parameter: &NumericParameter,
    id: &'static str,
    label: &str,
    unit: &str,
    disabled: bool,
    cx: &App,
) -> impl IntoElement {
    render_control(parameter, id, (label, unit), disabled, None, true, cx)
}
pub fn value_control(
    parameter: &NumericParameter,
    id: &'static str,
    label: &str,
    unit: &str,
    disabled: bool,
    precision: usize,
    cx: &App,
) -> impl IntoElement {
    render_control(
        parameter,
        id,
        (label, unit),
        disabled,
        Some(precision),
        false,
        cx,
    )
}
fn render_control(
    parameter: &NumericParameter,
    id: &'static str,
    label_unit: (&str, &str),
    disabled: bool,
    precision: Option<usize>,
    slider: bool,
    cx: &App,
) -> impl IntoElement {
    let (label, unit) = label_unit;
    let value = parameter.value(cx);
    let number = format!("{value:.6}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned();
    let display = precision.map_or_else(
        || number.clone(),
        |precision| {
            let formatted = format!("{value:.precision$}");
            if precision == 0 {
                formatted
            } else {
                formatted
                    .trim_end_matches('0')
                    .trim_end_matches('.')
                    .to_owned()
            }
        },
    );
    let readout = format!("{display}{unit}");
    let entry = parameter.entry.clone();
    let manual = entry.read(cx);
    let editing = manual.editing;
    let input = manual.input.clone().filter(|_| editing);
    let error = manual.error.clone().filter(|_| editing);
    let begin = entry.clone();
    let cancel = entry.clone();
    let cancel_action = entry.clone();
    let draft = number;
    let scale = parameter.scale;
    let drag_capture = parameter.entry.clone();
    let escape_drag = parameter.entry.clone();
    let focus = parameter.focus.clone();
    let click_focus = focus.clone();
    let keyboard = parameter.state.clone();
    let step = parameter.step;
    div()
        .when(slider, |el| el.key_context("NumericControl"))
        .track_focus(&focus)
        .tab_index(0)
        .on_mouse_down(gpui_kit::MouseButton::Left, move |_, w, cx| {
            click_focus.focus(w, cx)
        })
        .on_key_down(move |event, w, cx| {
            if event.keystroke.key == "escape" && escape_drag.read(cx).drag.is_some() {
                escape_drag.update(cx, |v, cx| v.finish_drag(true, w, cx));
                cx.stop_propagation();
                return;
            }
            let direction = match event.keystroke.key.as_str() {
                "right" | "up" => 1.0,
                "left" | "down" => -1.0,
                _ => return,
            };
            if disabled || entry.read(cx).editing {
                return;
            }
            keyboard.update(cx, |s, cx| {
                let value =
                    (s.value().end() + step * direction).clamp(s.min_value(), s.max_value());
                s.set_value(value, w, cx);
                cx.emit(gpui_kit::component::slider::SliderEvent::Change(
                    value.into(),
                ));
                cx.emit(gpui_kit::component::slider::SliderEvent::Release(
                    value.into(),
                ));
            });
            cx.stop_propagation();
        })
        .flex_1()
        .min_w(px(88.0))
        .max_w(px(220.0))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            crate::app::presentation::secondary_text()
                .flex()
                .items_center()
                .gap(px(5.0))
                .child(div().flex_1().min_w_0().truncate().child(label.to_owned()))
                .child(
                    div()
                        .id(format!("{id}-value"))
                        .test_support()
                        .aria_label(readout.clone())
                        .flex_shrink_0()
                        .when(!slider, |el| {
                            el.w(px(88.0))
                                .text_right()
                                .font_family(".AppleSystemUIFontMonospaced")
                                .cursor(gpui_kit::CursorStyle::ResizeUpDown)
                        })
                        .when(!editing, |el| {
                            el.child(readout).on_mouse_down(
                                gpui_kit::MouseButton::Left,
                                move |event, w, cx| {
                                    if event.click_count == 2 && !disabled {
                                        begin.update(cx, |v, cx| v.begin(draft.clone(), w, cx));
                                        cx.stop_propagation();
                                    } else if !slider && !disabled {
                                        begin.update(cx, |v, cx| {
                                            v.begin_drag(event.position, scale, w, cx)
                                        });
                                        cx.stop_propagation();
                                    }
                                },
                            )
                        })
                        .when_some(input, |el, input| {
                            el.key_context("NumericValueEdit")
                                .w(px(88.0))
                                .when(error.is_some(), |el| {
                                    el.border_1().border_color(rgb(0xffa1a1))
                                })
                                .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                                    cx.stop_propagation()
                                })
                                .capture_key_down(move |event, w, cx| {
                                    if event.keystroke.key == "escape" {
                                        cancel.update(cx, |v, cx| v.cancel(w, cx));
                                        cx.stop_propagation();
                                    }
                                })
                                .on_action(|_: &gpui_kit::base::actions::Confirm, _, cx| {
                                    cx.stop_propagation()
                                })
                                .on_action(move |_: &gpui_kit::base::actions::Cancel, w, cx| {
                                    cancel_action.update(cx, |v, cx| v.cancel(w, cx));
                                    cx.stop_propagation();
                                })
                                .child(
                                    Input::new(&input)
                                        .id(format!("{id}-input"))
                                        .aria_label(
                                            error.unwrap_or_else(|| format!("{label}{unit}")),
                                        )
                                        .small()
                                        .disabled(disabled),
                                )
                        }),
                ),
        )
        .when(!slider, |el| el.child(value_drag::capture(drag_capture)))
        .when(slider, |el| {
            el.child(
                div()
                    .id(id)
                    .test_support()
                    .aria_label(format!("{label}: {display}{unit}"))
                    .h(px(20.0))
                    .w_full()
                    .child(
                        Slider::new(&parameter.state)
                            .disabled(disabled)
                            .bg(rgb(0xa6a6a6))
                            .text_color(rgb(0xf4f4f4))
                            .w_full(),
                    ),
            )
        })
}
#[cfg(test)]
#[path = "../../tests/controls/numeric_parameter.rs"]
mod tests;
