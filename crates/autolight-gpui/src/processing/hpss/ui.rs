//! Feature-owned inspector fields and choices.

use super::{Settings, Width};
use crate::layers::inspector::{
    choice::{Selector, field as choice, options},
    form::{Form, Item, pad},
};
options!(
    Width,
    [Width::Short, Width::Standard, Width::Long],
    |v| match v {
        Width::Short => "Short",
        Width::Standard => "Standard",
        Width::Long => "Long",
    }
);
pub(crate) fn fields(c: &mut Settings) -> Form<'_> {
    pad([
        Item::Label("Time smoothing"),
        Item::Choice(choice(Selector::HpssTime, &mut c.time)),
        Item::Label("Frequency smoothing"),
        Item::Choice(choice(Selector::HpssFrequency, &mut c.frequency)),
    ])
}

#[derive(Clone, Copy)]
pub(crate) enum Smoothing {
    Time,
    Frequency,
}
pub(crate) fn width_label(
    index: usize,
    name: &'static str,
    smoothing: Smoothing,
    rate: f64,
) -> gpui_kit::SharedString {
    let bins = [Width::Short, Width::Standard, Width::Long][index].bins() as f64;
    match smoothing {
        Smoothing::Time => format!(
            "{name} · {:.0} ms",
            bins * super::dsp::HOP as f64 / rate * 1000.0
        )
        .into(),
        Smoothing::Frequency => {
            format!("{name} · {:.0} Hz", bins * rate / super::dsp::FFT as f64).into()
        }
    }
}
