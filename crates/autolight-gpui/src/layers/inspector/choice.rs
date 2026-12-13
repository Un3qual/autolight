//! Shared choice presentation and typed dispatch; option definitions live with features.
use super::form::Item;
use crate::{app::workspace::Workspace, layers::LayerId};
use gpui_kit::{
    AnyElement, Context, IntoElement, Window,
    component::{
        Disableable, Selectable, Sizable,
        button::{Button, ButtonGroup, ButtonVariants},
    },
};
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Selector {
    EnergyMethod,
    EnergyAggregation,
    EnergyBand,
    EventDetector,
    BeatGroup,
    EventDirection,
    RegionMode,
    SectionAlgorithm,
    HpssTime,
    HpssFrequency,
    BalanceBand,
    RegionFilterMode,
}
impl Selector {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::EnergyMethod => "energy-method",
            Self::EnergyAggregation => "energy-aggregation",
            Self::EnergyBand => "energy-band",
            Self::EventDetector => "events-detector",
            Self::BeatGroup => "beat-filter-group",
            Self::EventDirection => "events-direction",
            Self::RegionMode => "regions-mode",
            Self::SectionAlgorithm => "section-algorithm",
            Self::HpssTime => "hpss-time",
            Self::HpssFrequency => "hpss-frequency",
            Self::BalanceBand => "balance-band",
            Self::RegionFilterMode => "region-filter-mode",
        }
    }
}
#[derive(Clone, Copy)]
pub(crate) struct Options {
    pub(crate) count: usize,
    pub(crate) name: fn(usize) -> &'static str,
    pub(crate) id: fn(&str, usize) -> String,
}
pub(crate) trait Value {
    fn options(&self) -> Options;
    fn index(&self) -> usize;
    fn at_index(index: usize) -> Option<Self>
    where
        Self: Sized;
    fn select(&mut self, index: usize);
}
macro_rules! options {
    ($type:ty, $values:expr, $name:expr) => {
        impl $crate::layers::inspector::choice::Value for $type {
            fn options(&self) -> $crate::layers::inspector::choice::Options {
                $crate::layers::inspector::choice::Options {
                    count: $values.len(),
                    name: |i| ($name)($values[i]),
                    id: |key, i| format!("{key}-{:?}", $values[i]),
                }
            }
            fn index(&self) -> usize {
                $values.iter().position(|v| v == self).unwrap_or(0)
            }
            fn at_index(index: usize) -> Option<Self> {
                $values.get(index).copied()
            }
            fn select(&mut self, index: usize) {
                if let Some(value) = Self::at_index(index) {
                    *self = value;
                }
            }
        }
    };
}

pub(crate) use options;
pub(crate) struct Choice<'a> {
    pub selector: Selector,
    value: &'a mut dyn Value,
    pub visible: bool,
}
impl<'a> Choice<'a> {
    fn new(selector: Selector, value: &'a mut dyn Value) -> Self {
        Self {
            selector,
            value,
            visible: true,
        }
    }
    pub fn when(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }
    pub fn view(self, v: &Workspace, disabled: bool, cx: &Context<Workspace>) -> AnyElement {
        let id = v.layers.selected;
        let selector = self.selector;
        let key = selector.key();
        let options = self.value.options();
        if matches!(selector, Selector::BalanceBand | Selector::RegionFilterMode) {
            let region = selector == Selector::RegionFilterMode;
            let group = ButtonGroup::new(key);
            let group = if region {
                group.secondary().small().compact()
            } else {
                group
            };
            let current = self.value.index();
            return group
                .children((0..options.count).map(|i| {
                    let button =
                        Button::new((options.id)(if region { "region-filter" } else { key }, i))
                            .small()
                            .label((options.name)(i))
                            .selected(current == i)
                            .disabled(disabled);
                    let button = if region {
                        button.ghost().compact()
                    } else {
                        button
                    };
                    button
                        .on_click(cx.listener(move |v, _, w, cx| apply(v, id, selector, i, w, cx)))
                }))
                .into_any_element();
        }
        let rate = v
            .sources
            .original_source()
            .map_or(44100.0, |s| f64::from(s.sample_rate));
        let label = move |i| -> gpui_kit::SharedString {
            let name = (options.name)(i);
            match selector {
                Selector::HpssTime => crate::processing::hpss::ui::width_label(
                    i,
                    name,
                    crate::processing::hpss::ui::Smoothing::Time,
                    rate,
                ),
                Selector::HpssFrequency => crate::processing::hpss::ui::width_label(
                    i,
                    name,
                    crate::processing::hpss::ui::Smoothing::Frequency,
                    rate,
                ),
                _ => name.into(),
            }
        };
        let current = label(self.value.index());
        let omit_adaptive = selector == Selector::EventDetector
            && !v.detector_supported(id, DetectorKind::AdaptivePeaks);
        let section = selector == Selector::SectionAlgorithm;
        let caret = section || matches!(selector, Selector::HpssTime | Selector::HpssFrequency);
        let trigger = Button::new(format!("{key}-button"))
            .secondary()
            .small()
            .label(if caret {
                current.clone()
            } else {
                format!(
                    "{}{current} ▾",
                    if selector == Selector::BeatGroup {
                        "Group size: "
                    } else {
                        ""
                    }
                )
                .into()
            })
            .dropdown_caret(caret)
            .disabled(disabled);
        let trigger = if section {
            trigger.accessibility_label(format!("Section algorithm: {current}"))
        } else {
            trigger
        };
        crate::layers::menu::choices(
            v,
            key,
            trigger,
            Some(
                if section
                    || matches!(
                        selector,
                        Selector::EnergyMethod | Selector::EnergyBand | Selector::EnergyAggregation
                    )
                {
                    240.0
                } else {
                    200.0
                },
            ),
            (0..options.count)
                .filter(move |&i| {
                    !omit_adaptive || DetectorKind::at_index(i) != Some(DetectorKind::AdaptivePeaks)
                })
                .map(move |i| (format!("{key}-{i}"), label(i), i)),
            cx,
            move |v, i, w, cx| apply(v, id, selector, i, w, cx),
        )
        .into_any_element()
    }
}
pub(crate) fn field<'a>(selector: Selector, value: &'a mut dyn Value) -> Choice<'a> {
    Choice::new(selector, value)
}

use crate::processing::event_detection::{
    BeatGroup, DetectorKind, Direction, RegionFilterMode, RegionMode,
};
fn apply(
    v: &mut Workspace,
    id: LayerId,
    selector: Selector,
    i: usize,
    w: &mut Window,
    cx: &mut Context<Workspace>,
) {
    match selector {
        Selector::RegionFilterMode => {
            if let Some(value) = RegionFilterMode::at_index(i) {
                v.set_region_filter_mode(id, value, cx);
            }
        }
        Selector::EventDetector => {
            if let Some(value) = DetectorKind::at_index(i) {
                v.set_event_detector(id, value, cx);
            }
        }
        Selector::EventDirection => {
            if let Some(value) = Direction::at_index(i) {
                v.set_event_direction(id, value, cx);
            }
        }
        Selector::RegionMode => {
            if let Some(value) = RegionMode::at_index(i) {
                v.set_region_mode(id, value, w, cx);
            }
        }
        Selector::BeatGroup => {
            if let Some(value) = BeatGroup::at_index(i) {
                v.set_beat_filter_group(id, value, cx);
            }
        }
        Selector::SectionAlgorithm => {
            crate::processing::section_detection::ui::select_algorithm(v, id, i, cx)
        }
        Selector::EnergyMethod
        | Selector::EnergyAggregation
        | Selector::EnergyBand
        | Selector::HpssTime
        | Selector::HpssFrequency
        | Selector::BalanceBand => {
            v.edit_settings(id, true, cx, |settings| {
                if let Some(choice) = super::form::items(settings).find_map(|item| match item {
                    Item::Choice(c) if c.selector == selector => Some(c),
                    _ => None,
                }) && i < choice.value.options().count
                {
                    choice.value.select(i);
                }
            });
        }
    }
}

#[cfg(test)]
#[test]
fn event_choice_labels_and_actions_use_the_same_order() {
    fn check<T: Value + Copy>(value: T) {
        for i in 0..value.options().count {
            assert_eq!(T::at_index(i).unwrap().index(), i);
        }
        assert!(T::at_index(value.options().count).is_none());
    }
    check(DetectorKind::Peaks);
    check(Direction::Both);
    check(RegionMode::Above);
    check(BeatGroup::Beat);
    check(RegionFilterMode::Inside);
}
