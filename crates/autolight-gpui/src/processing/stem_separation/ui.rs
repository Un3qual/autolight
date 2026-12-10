use super::Model;
use crate::app::workspace::Workspace;
use gpui_kit::{
    Context, IntoElement,
    component::{
        Disableable, Sizable,
        button::{Button, ButtonVariants},
    },
};

pub(crate) fn selector(
    view: &Workspace,
    model: bool,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let id = view.layers.selected;
    let settings = view.layers.stem(id).unwrap();
    let key = if model { "stem-model" } else { "stem-output" };
    let label = if model {
        settings.model.name()
    } else {
        settings
            .model
            .outputs()
            .iter()
            .find(|s| s.id == settings.stem)
            .map_or("Select stem", |s| s.name)
    };
    let choices: Vec<_> = if model {
        Model::ALL
            .iter()
            .map(|m| (m.id().to_owned(), m.name().to_owned()))
            .collect()
    } else {
        settings
            .model
            .outputs()
            .iter()
            .map(|s| (s.id.to_owned(), s.name.to_owned()))
            .collect()
    };
    crate::layers::menu::choices(
        view,
        key,
        Button::new(format!("{key}-button"))
            .secondary()
            .small()
            .label(label)
            .dropdown_caret(true)
            .disabled(view.import.loading),
        None,
        choices
            .into_iter()
            .map(move |(value, label)| (format!("{key}-{value}"), label.into(), value)),
        cx,
        move |v, value, _, cx| {
            let Some(state) = v.layers.stem(id) else {
                return;
            };
            let mut settings = state.clone();
            if model {
                settings.model = Model::ALL.into_iter().find(|m| m.id() == value).unwrap();
            } else {
                settings.stem = value;
            }
            v.set_stem_settings(id, settings, cx);
        },
    )
}
