//! Shared borrowed form vocabulary, widget mounting and rendering.
use super::choice::Choice;
use crate::{
    app::workspace::Workspace,
    controls::{
        bindings::{Field, Parameters},
        numeric_parameter::NumericParameter,
    },
    document::settings::Settings,
};
use gpui_kit::{App, Context, Window};
pub(crate) fn number<'a>(
    field: Field<'a>,
    visible: bool,
    id: &'static str,
    label: &'static str,
    unit: &'static str,
) -> Item<'a> {
    Item::Number(field, visible.then_some((id, label, unit)))
}

pub(crate) enum Item<'a> {
    Number(
        Field<'a>,
        Option<(&'static str, &'static str, &'static str)>,
    ),
    Choice(Choice<'a>),
    RegionFilter,
    Empty,
    Label(&'static str),
    Hint(&'static str),
    Row,
}
pub(crate) fn pad<const N: usize>(fields: [Item<'_>; N]) -> Form<'_> {
    const {
        assert!(N <= 14);
    }
    let mut fields = fields.into_iter();
    std::array::from_fn(|_| fields.next())
}

pub(crate) type Form<'a> = [Option<Item<'a>>; 14];
pub(super) fn items(settings: &mut Settings) -> impl Iterator<Item = Item<'_>> {
    use crate::processing::{
        energy_detection, event_detection, hpss, section_detection, signal_descriptors,
    };
    match settings {
        Settings::Energy(c) => energy_detection::ui::fields(c),
        Settings::Detector(c) => event_detection::ui::fields(c),
        Settings::Sections(c) => section_detection::ui::fields(c),
        Settings::Descriptor(c) => signal_descriptors::ui::fields(c),
        Settings::Separation(c) => hpss::ui::fields(c),
        _ => pad([]),
    }
    .into_iter()
    .flatten()
}
pub(crate) fn numbers(settings: &mut Settings) -> impl Iterator<Item = Field<'_>> {
    items(settings).filter_map(|item| match item {
        Item::Number(field, _) => Some(field),
        _ => None,
    })
}

/// Numeric widgets cache interaction state; authored values live in the layer document.
pub(crate) struct Controls {
    fields: Parameters,
    pub error: Option<String>,
}
impl std::ops::Index<&str> for Controls {
    type Output = NumericParameter;
    fn index(&self, key: &str) -> &NumericParameter {
        &self.fields[key]
    }
}
impl Controls {
    pub fn new(
        id: crate::layers::LayerId,
        settings: &mut Settings,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Self {
        let fields = Parameters::new(
            numbers(settings),
            window,
            cx,
            move |v, key, value, _, cx| {
                v.edit_settings(id, false, cx, |settings| {
                    set_numeric(settings, key, value);
                });
            },
            move |v, _, _, cx| {
                let _ = v.queue_live_update(id, true, cx);
            },
        );
        Self {
            fields,
            error: None,
        }
    }
    pub fn reconfigure(&mut self, settings: &mut Settings, cx: &mut App) {
        self.fields.reconfigure(numbers(settings), cx);
    }
    pub fn parameters(&self) -> impl Iterator<Item = &NumericParameter> {
        self.fields.parameters()
    }
}

pub(crate) fn set_numeric(settings: &mut Settings, key: &str, value: f32) {
    if value.is_finite()
        && let Some(mut field) = numbers(settings).find(|f| f.key == key)
    {
        field.set(value.clamp(*field.range.start(), *field.range.end()));
    }
}

#[cfg(test)]
#[path = "../../tests/support/settings.rs"]
mod test_settings;

/// Render rows from the same definitions used to mount and synchronize numeric controls.
pub(crate) fn inspector_controls(
    view: &Workspace,
    mut frame: gpui_kit::base::ObservedElement<gpui_kit::Stateful<gpui_kit::Div>>,
    disabled: bool,
    cx: &mut Context<Workspace>,
) -> gpui_kit::base::ObservedElement<gpui_kit::Stateful<gpui_kit::Div>> {
    use gpui_kit::{div, prelude::*, px};
    let id = view.layers.selected;
    let settings = &view.layers.record(id).unwrap().settings;
    if matches!(settings, Settings::None | Settings::Beat { .. }) {
        return frame;
    }
    let gap = if matches!(settings, Settings::Energy(_) | Settings::Descriptor(_)) {
        12.0
    } else {
        8.0
    };
    let row = || {
        crate::app::presentation::secondary_text()
            .flex()
            .items_center()
            .gap(px(gap))
    };
    // Choice-only stem controls do not need a mutable settings copy.
    if matches!(settings, Settings::Stem(_)) {
        return frame.child(
            row()
                .child("Model")
                .child(crate::processing::stem_separation::ui::selector(
                    view, true, cx,
                ))
                .child("Stem")
                .child(crate::processing::stem_separation::ui::selector(
                    view, false, cx,
                )),
        );
    }
    let mut settings = settings.clone();
    let mut current = row().when(matches!(settings, Settings::Detector(_)), |el| {
        el.flex_wrap()
    });
    for item in items(&mut settings) {
        match item {
            Item::Number(field, presentation) => {
                if let Some((key, label, unit)) = presentation {
                    current = current.child(crate::controls::numeric_parameter::control(
                        &view.numeric_controls_for(id).unwrap()[field.key],
                        key,
                        label,
                        unit,
                        disabled,
                        cx,
                    ));
                }
            }
            Item::Row => {
                frame = frame.child(current);
                current = row();
            }
            Item::Label("") | Item::Empty | Item::Hint("") => {}
            Item::Label(label) => {
                current = current.child(label);
            }
            Item::Hint(label) => {
                current = current.child(div().flex_1().min_w_0().truncate().child(label));
            }
            Item::Choice(choice) => {
                if choice.visible {
                    current = current.child(choice.view(view, disabled, cx));
                }
            }
            Item::RegionFilter => {
                current = current.child(crate::processing::event_detection::ui::region_controls(
                    view, disabled, cx,
                ));
            }
        }
    }
    if id.is_event_processor() && view.event_selection().is_some() {
        current = current.child(crate::annotations::events::review::controls(
            view,
            view.import.loading || view.layer_processing(id),
            cx,
        ));
    }
    frame.child(current)
}
