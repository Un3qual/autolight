use super::Model;
use crate::app::workspace::Workspace;
use gpui_kit::{
    Context, IntoElement,
    component::{
        Disableable, Sizable,
        button::{Button, ButtonVariants},
    },
};

fn button(view: &Workspace, key: &'static str, label: &'static str) -> Button {
    Button::new(format!("{key}-button"))
        .secondary()
        .small()
        .label(label)
        .dropdown_caret(true)
        .disabled(view.import.loading)
}

pub(crate) fn model_selector(view: &Workspace, cx: &Context<Workspace>) -> impl IntoElement {
    let id = view.layers.selected;
    let model = view.layers.stem(id).unwrap().model;
    crate::layers::menu::choices(
        view,
        "stem-model",
        button(view, "stem-model", model.name()),
        None,
        Model::ALL
            .into_iter()
            .map(|m| (format!("stem-model-{}", m.id()), m.name().into(), m)),
        cx,
        move |v, model, _, cx| {
            if let Some(mut settings) = v.layers.stem(id).cloned() {
                settings.model = model;
                v.set_stem_settings(id, settings, cx);
            }
        },
    )
}

pub(crate) fn output_selector(view: &Workspace, cx: &Context<Workspace>) -> impl IntoElement {
    let id = view.layers.selected;
    let settings = view.layers.stem(id).unwrap();
    let outputs = settings.model.outputs();
    let label = outputs
        .iter()
        .find(|s| s.id == settings.stem)
        .map_or("Select stem", |s| s.name);
    crate::layers::menu::choices(
        view,
        "stem-output",
        button(view, "stem-output", label),
        None,
        outputs
            .iter()
            .map(|s| (format!("stem-output-{}", s.id), s.name.into(), s.id)),
        cx,
        move |v, stem, _, cx| {
            if let Some(mut settings) = v.layers.stem(id).cloned() {
                settings.stem = stem.to_owned();
                v.set_stem_settings(id, settings, cx);
            }
        },
    )
}
