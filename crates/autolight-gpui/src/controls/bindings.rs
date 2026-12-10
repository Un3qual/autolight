//! Numeric document bindings; widgets retain interaction state, not authored values.
use super::numeric_parameter::NumericParameter;
use crate::app::workspace::Workspace;
pub(crate) use crate::document::parameters::{Field, Scale, linear, logarithmic};
use gpui_kit::{App, Context, Window, component::slider::SliderScale};
fn slider_scale(value: Scale) -> SliderScale {
    match value {
        Scale::Linear => SliderScale::Linear,
        Scale::Logarithmic => SliderScale::Logarithmic,
    }
}

pub(crate) struct Parameters(Vec<(&'static str, NumericParameter)>);
impl std::ops::Index<&str> for Parameters {
    type Output = NumericParameter;
    fn index(&self, key: &str) -> &NumericParameter {
        &self.0.iter().find(|(k, _)| *k == key).unwrap().1
    }
}
impl Parameters {
    pub fn new<'a>(
        fields: impl Iterator<Item = Field<'a>>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
        change: impl Fn(&mut Workspace, &'static str, f32, &mut Window, &mut Context<Workspace>)
        + Clone
        + 'static,
        release: impl Fn(&mut Workspace, &'static str, &mut Window, &mut Context<Workspace>)
        + Clone
        + 'static,
    ) -> Self {
        Self(
            fields
                .map(|field| {
                    let key = field.key;
                    let p = NumericParameter::new_in_range(
                        field.get(),
                        field.range,
                        field.step,
                        slider_scale(field.scale),
                        cx,
                    );
                    Workspace::watch_history_parameter(&p, cx);
                    let change = change.clone();
                    let release = release.clone();
                    p.watch(
                        window,
                        cx,
                        move |v, value, w, cx| change(v, key, value, w, cx),
                        move |v, w, cx| release(v, key, w, cx),
                    );
                    (key, p)
                })
                .collect(),
        )
    }
    pub fn reconfigure<'a>(&mut self, fields: impl Iterator<Item = Field<'a>>, cx: &mut App) {
        for f in fields {
            self.0
                .iter_mut()
                .find(|(key, _)| *key == f.key)
                .unwrap()
                .1
                .reconfigure(
                    f.get(),
                    *f.range.start(),
                    *f.range.end(),
                    slider_scale(f.scale),
                    cx,
                );
        }
    }
    /// Preserve SliderState geometry and release state during a linked-parameter drag.
    pub fn sync_values_in_place<'a>(
        &self,
        fields: impl Iterator<Item = Field<'a>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        for f in fields {
            let p = &self[f.key];
            let value = f.get();
            if p.state.read(cx).value().end() != value {
                p.sync_value_in_place(value, window, cx);
            }
        }
    }
    pub fn parameters(&self) -> impl Iterator<Item = &NumericParameter> {
        self.0.iter().map(|(_, p)| p)
    }
    pub fn dragging(&self, cx: &App) -> bool {
        self.parameters().any(|p| p.dragging(cx))
    }
}
