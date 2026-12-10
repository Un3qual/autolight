//! Feature-owned inspector fields and choices.

use super::{BalanceBand, Settings as Descriptor};
use crate::controls::bindings::logarithmic;
use crate::layers::inspector::{
    choice::{Selector, field as choice, options},
    form::{Form, Item, number, pad},
};
use autolight_analysis::signal_descriptors::{BalanceConfig, DensityConfig};
options!(BalanceBand, BalanceBand::ALL, BalanceBand::name);
pub(crate) fn fields(c: &mut Descriptor) -> Form<'_> {
    match c {
        Descriptor::Density(c) => pad([
            number(
                logarithmic(
                    "window",
                    &mut c.window_seconds,
                    DensityConfig::WINDOW_SECONDS,
                    0.05,
                ),
                true,
                "descriptor-window",
                "Counting window",
                " s",
            ),
            number(
                logarithmic("ceiling", &mut c.ceiling, DensityConfig::CEILING, 0.25),
                true,
                "descriptor-ceiling",
                "Display ceiling",
                " events/s",
            ),
        ]),
        Descriptor::Balance(c) => pad([
            number(
                logarithmic(
                    "window",
                    &mut c.smoothing_seconds,
                    BalanceConfig::SMOOTHING_SECONDS,
                    0.05,
                ),
                true,
                "descriptor-window",
                "Smoothing",
                " s",
            ),
            Item::Choice(choice(Selector::BalanceBand, &mut c.band)),
        ]),
    }
}
