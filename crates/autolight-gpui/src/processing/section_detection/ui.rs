//! Ordinary Sections analysis fields and algorithm selection.
use super::dsp::{Algorithm, Settings as S};
use crate::app::workspace::Workspace;
use crate::controls::bindings::{linear, logarithmic};
use crate::layers::inspector::{
    choice::{Selector, field as choice, options},
    form::{Form, Item, number, pad},
};
use gpui_kit::Context;
options!(Algorithm, Algorithm::ALL, Algorithm::name);
pub(crate) fn fields(c: &mut S) -> Form<'_> {
    let algorithm = c.algorithm;
    pad([
        Item::Label("Algorithm"),
        Item::Choice(choice(Selector::SectionAlgorithm, &mut c.algorithm)),
        Item::Hint(if algorithm == Algorithm::Sonara {
            "Native defaults · Up to 12 sections · 10-minute limit"
        } else {
            ""
        }),
        Item::Row,
        number(
            linear("sensitivity", &mut c.sensitivity, S::SENSITIVITY, 1.0),
            matches!(algorithm, Algorithm::TimbreHarmony | Algorithm::Energy),
            "section-sensitivity",
            "Sensitivity",
            "",
        ),
        number(
            logarithmic("context", &mut c.context_seconds, S::CONTEXT_SECONDS, 0.1),
            matches!(algorithm, Algorithm::TimbreHarmony | Algorithm::Energy),
            "section-context",
            "Context each side",
            " s",
        ),
        number(
            linear(
                "groups",
                &mut c.groups,
                f32::from(*S::GROUPS.start())..=f32::from(*S::GROUPS.end()),
                1.0,
            ),
            algorithm == Algorithm::Spectral,
            "section-groups",
            "Groups",
            "",
        ),
        number(
            logarithmic("minimum", &mut c.minimum_seconds, S::MINIMUM_SECONDS, 0.1),
            algorithm != Algorithm::Sonara,
            "section-minimum",
            "Minimum length",
            " s",
        ),
    ])
}

pub(crate) fn select_algorithm(
    v: &mut Workspace,
    id: crate::layers::LayerId,
    i: usize,
    cx: &mut Context<Workspace>,
) {
    if v.import.loading || v.event_drag.is_some() || v.layers.sections_result(&id).is_none() {
        return;
    }
    v.edit_settings(id, true, cx, |settings| {
        if let crate::document::settings::Settings::Sections(config) = settings
            && let Some(algorithm) = Algorithm::ALL.get(i)
        {
            config.algorithm = *algorithm;
        }
    });
    v.menus.set(
        crate::app::workspace::Menu::Processor(Selector::SectionAlgorithm.key()),
        false,
    );
}
