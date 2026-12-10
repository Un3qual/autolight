//! Feature-owned inspector fields and choices.

use super::methods::{Aggregation, Band, Config as E, Method};
use crate::controls::bindings::{linear, logarithmic};
use crate::layers::inspector::{
    choice::{Selector, field as choice, options},
    form::{Form, Item, number, pad},
};
options!(Method, Method::ALL, Method::name);
options!(Band, Band::ALL, Band::name);
options!(Aggregation, Aggregation::ALL, Aggregation::name);
pub(crate) fn fields(c: &mut E) -> Form<'_> {
    let method = c.method;
    let band = c.band;
    let aggregation = c.aggregation;
    let [low, mid, high] = &mut c.band_weights;
    let weights = method == Method::Multiband && band == Band::Weighted;
    pad([
        Item::Choice(choice(Selector::EnergyMethod, &mut c.method)),
        number(
            logarithmic(
                "smoothing",
                &mut c.smoothing_seconds,
                E::SMOOTHING_SECONDS,
                0.01,
            ),
            true,
            "energy-smoothing",
            "Smoothing",
            " s",
        ),
        Item::Choice(choice(Selector::EnergyAggregation, &mut c.aggregation)),
        number(
            logarithmic(
                "bins",
                &mut c.aggregation_seconds,
                E::AGGREGATION_SECONDS,
                0.01,
            ),
            aggregation == Aggregation::Time,
            "energy-bin",
            "Bin",
            " s",
        ),
        Item::Row,
        Item::Choice(choice(Selector::EnergyBand, &mut c.band).when(method == Method::Multiband)),
        number(
            linear("weight-low", low, E::BAND_WEIGHT, 0.1),
            weights,
            "energy-low-weight",
            "Low weight",
            "",
        ),
        number(
            linear("weight-mid", mid, E::BAND_WEIGHT, 0.1),
            weights,
            "energy-mid-weight",
            "Mid weight",
            "",
        ),
        number(
            linear("weight-high", high, E::BAND_WEIGHT, 0.1),
            weights,
            "energy-high-weight",
            "High weight",
            "",
        ),
        number(
            logarithmic("attack", &mut c.attack_seconds, E::ATTACK_SECONDS, 0.005),
            method == Method::Envelope,
            "energy-attack",
            "Attack",
            " s",
        ),
        number(
            logarithmic("release", &mut c.release_seconds, E::RELEASE_SECONDS, 0.005),
            method == Method::Envelope,
            "energy-release",
            "Release",
            " s",
        ),
        number(
            logarithmic("contrast", &mut c.novelty_seconds, E::NOVELTY_SECONDS, 0.05),
            method == Method::StructuralNovelty,
            "energy-contrast",
            "Contrast each side",
            " s",
        ),
    ])
}
