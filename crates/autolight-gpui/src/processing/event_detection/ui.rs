use crate::app::workspace::Workspace;
use gpui_kit::component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
};
use gpui_kit::{AnyElement, Context, IntoElement, div, prelude::*, px};

pub(crate) fn region_controls(
    view: &Workspace,
    disabled: bool,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let id = view.layers.selected;
    let _editor = view.numeric_controls_for(id).expect("Filter editor exists");
    let label = match view.layers.detector(id).unwrap().region_source {
        Some(source) if view.layers.binding(source).is_some() => view.layers.name(source),
        Some(_) => "Regions removed".into(),
        None => "Choose Regions".into(),
    };
    let choices: Vec<_> = view
        .layers
        .records()
        .iter()
        .filter(|l| view.region_source_allowed(id, l.id))
        .map(|l| {
            let mut path = Vec::new();
            let mut current = Some(l.id);
            while let Some(id) = current {
                path.push(view.layers.name(id));
                current = view.layers.binding(id).and_then(|b| b.parent);
            }
            path.reverse();
            (l.id, view.layers.name(l.id), path.join(" / "))
        })
        .collect();
    div()
        .flex()
        .flex_wrap()
        .max_w_full()
        .items_center()
        .gap(px(8.0))
        .child(crate::layers::menu::processor_selector(
            view,
            "region-filter-source",
            Button::new("region-filter-source-button")
                .secondary()
                .small()
                .max_w(px(280.0))
                .tooltip(label.clone())
                .label(label.clone())
                .dropdown_caret(true)
                .disabled(disabled),
            cx,
            move |menu_owner, state| {
                div()
                    .id("region-filter-sources")
                    .max_w(px(360.0))
                    .max_h(px(280.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .child(crate::layers::menu::choice_button(
                        "region-filter-source-none",
                        "None",
                        menu_owner,
                        state,
                        move |v, _, cx| v.set_region_filter_source(id, None, cx),
                    ))
                    .children(choices.iter().map(|(source, name, path)| {
                        let source = *source;
                        crate::layers::menu::choice_button(
                            format!("region-filter-source-{}", source.key()),
                            name.clone(),
                            menu_owner,
                            state,
                            move |v, _, cx| v.set_region_filter_source(id, Some(source), cx),
                        )
                        .tooltip(path.clone())
                    }))
            },
        ))
        .child(crate::processing::event_detection::ui::region_filter_mode(
            view, disabled, cx,
        ))
}

use super::{
    BeatGroup, ChangeSettings, CrossingSettings, DetectorKind as K, DetectorKind,
    DetectorSettings as D, Direction, RegionFilterMode, RegionMode, RegionSettings,
};
use crate::controls::bindings::{linear, logarithmic};
use crate::document::settings::events::Config;
use crate::layers::inspector::{
    choice::{Selector, field as choice, options},
    form::{Form, Item, number, pad},
};
options!(
    DetectorKind,
    [
        DetectorKind::Peaks,
        DetectorKind::Crossings,
        DetectorKind::AdaptivePeaks
    ],
    DetectorKind::name
);
options!(
    BeatGroup,
    [BeatGroup::HalfBeat, BeatGroup::Beat, BeatGroup::Bar],
    |v| match v {
        BeatGroup::HalfBeat => "Half beat",
        BeatGroup::Beat => "Beat",
        BeatGroup::Bar => "Bar",
    }
);
options!(
    Direction,
    [Direction::Rising, Direction::Falling, Direction::Both],
    |v| match v {
        Direction::Rising => "Rising",
        Direction::Falling => "Falling",
        Direction::Both => "Both",
    }
);
options!(
    RegionMode,
    [RegionMode::Above, RegionMode::Below],
    |v| match v {
        RegionMode::Above => "Above",
        RegionMode::Below => "Below",
    }
);
options!(
    RegionFilterMode,
    [RegionFilterMode::Inside, RegionFilterMode::Outside],
    |v| match v {
        RegionFilterMode::Inside => "Keep inside",
        RegionFilterMode::Outside => "Keep outside",
    }
);

pub(crate) fn fields(c: &mut Config) -> Form<'_> {
    let kind = c.detector;
    let changes = kind == K::Changes;
    let spacing = kind.spacing_range();
    let step = if changes { 0.05 } else { 1.0 };
    let exit = c.region_mode.exit_range(c.entry);
    let max_rearm = CrossingSettings::maximum_rearm(c.threshold);
    let (sensitivity_id, spacing_id) = if changes {
        ("changes-sensitivity", "changes-spacing")
    } else {
        (
            "adaptive-peaks-sensitivity",
            if kind == K::AdaptivePeaks {
                "adaptive-peaks-spacing"
            } else {
                "events-spacing"
            },
        )
    };
    pad([
        if kind == K::RegionFilter {
            Item::RegionFilter
        } else {
            Item::Empty
        },
        number(
            linear("sensitivity", &mut c.sensitivity, D::PERCENT, 1.0),
            changes || kind == K::AdaptivePeaks,
            sensitivity_id,
            "Sensitivity",
            "",
        ),
        number(
            linear("minimum_height", &mut c.minimum_height, D::PERCENT, 1.0),
            kind == K::Peaks,
            "events-height",
            "Min. height",
            "%",
        ),
        number(
            linear("prominence", &mut c.prominence, D::PERCENT, 1.0),
            kind == K::Peaks,
            "events-prominence",
            "Prominence",
            "%",
        ),
        number(
            linear("threshold", &mut c.threshold, D::PERCENT, 1.0),
            kind == K::Crossings,
            "events-threshold",
            "Threshold",
            "%",
        ),
        number(
            linear("rearm", &mut c.rearm, 0.0..=max_rearm, 0.5),
            kind == K::Crossings,
            "events-rearm",
            "Reset margin",
            " percentage points",
        ),
        number(
            logarithmic(
                "window",
                &mut c.window,
                ChangeSettings::WINDOW_SECONDS,
                0.05,
            ),
            changes,
            "changes-window",
            "Window",
            " s",
        ),
        number(
            logarithmic("spacing", &mut c.spacing, spacing, step),
            matches!(
                kind,
                K::Changes | K::AdaptivePeaks | K::Peaks | K::Crossings
            ),
            spacing_id,
            "Spacing",
            if changes { " s" } else { " ms" },
        ),
        number(
            linear("entry", &mut c.entry, D::PERCENT, 1.0),
            kind == K::Regions,
            "regions-entry",
            "Entry",
            "%",
        ),
        number(
            linear("exit", &mut c.exit, exit, 1.0),
            kind == K::Regions,
            "regions-exit",
            "Exit",
            "%",
        ),
        number(
            logarithmic(
                "minimum_duration",
                &mut c.minimum_duration,
                RegionSettings::MINIMUM_DURATION_SECONDS,
                0.05,
            ),
            kind == K::Regions,
            "regions-minimum-duration",
            "Minimum duration",
            " s",
        ),
        number(
            linear(
                "join_gaps",
                &mut c.join_gaps,
                RegionSettings::JOIN_GAP_SECONDS,
                0.05,
            ),
            kind == K::Regions,
            "regions-join-gaps",
            "Join gaps",
            " s",
        ),
        number(
            linear("minimum_strength", &mut c.minimum_strength, D::PERCENT, 1.0),
            kind == K::BeatFilter,
            "beat-filter-strength",
            "Minimum strength",
            "%",
        ),
        match kind {
            K::BeatFilter => Item::Choice(choice(Selector::BeatGroup, &mut c.beat_group)),
            K::Crossings => Item::Choice(choice(Selector::EventDirection, &mut c.direction)),
            K::Regions => Item::Choice(choice(Selector::RegionMode, &mut c.region_mode)),
            _ => Item::Empty,
        },
    ])
}

pub(crate) fn detector_selector(
    v: &Workspace,
    disabled: bool,
    cx: &Context<Workspace>,
) -> AnyElement {
    let mut config = *v.layers.detector(v.layers.selected).unwrap();
    choice(Selector::EventDetector, &mut config.detector)
        .max_options(
            if v.detector_supported(v.layers.selected, DetectorKind::AdaptivePeaks) {
                3
            } else {
                2
            },
        )
        .view(v, disabled, cx)
}
pub(crate) fn region_filter_mode(
    v: &Workspace,
    disabled: bool,
    cx: &Context<Workspace>,
) -> AnyElement {
    let mut config = *v.layers.detector(v.layers.selected).unwrap();
    choice(Selector::RegionFilterMode, &mut config.region_filter_mode).view(v, disabled, cx)
}
