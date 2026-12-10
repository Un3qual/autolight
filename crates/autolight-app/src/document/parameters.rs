//! Borrowed numeric values and display-domain constraints, independent of widgets.
use std::ops::RangeInclusive;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    Linear,
    Logarithmic,
}
pub trait Number {
    fn get(&self) -> f32;
    fn set(&mut self, value: f32);
}
macro_rules! number {
    ($type:ty, $convert:expr) => {
        impl Number for $type {
            fn get(&self) -> f32 {
                *self as f32
            }
            fn set(&mut self, value: f32) {
                *self = ($convert)(value);
            }
        }
    };
}
impl Number for f32 {
    fn get(&self) -> f32 {
        *self
    }
    fn set(&mut self, value: f32) {
        *self = value;
    }
}
number!(u8, |v: f32| v as u8);
number!(u16, |v: f32| v.round() as u16);
number!(i16, |v: f32| v.round() as i16);
number!(u64, |v: f32| v.round() as u64);

pub struct Field<'a> {
    pub key: &'static str,
    value: &'a mut dyn Number,
    units: f32,
    pub range: RangeInclusive<f32>,
    pub step: f32,
    pub scale: Scale,
}
impl Field<'_> {
    /// Stored units per displayed unit (e.g. millihertz per hertz).
    pub fn units(mut self, units: f32) -> Self {
        self.units = units;
        self
    }
    pub fn get(&self) -> f32 {
        self.value.get() / self.units
    }
    pub fn set(&mut self, value: f32) {
        self.value.set(value * self.units);
    }
}
pub fn linear<'a>(
    key: &'static str,
    value: &'a mut dyn Number,
    range: RangeInclusive<f32>,
    step: f32,
) -> Field<'a> {
    Field {
        key,
        value,
        units: 1.0,
        range,
        step,
        scale: Scale::Linear,
    }
}
pub fn logarithmic<'a>(
    key: &'static str,
    value: &'a mut dyn Number,
    range: RangeInclusive<f32>,
    step: f32,
) -> Field<'a> {
    Field {
        scale: Scale::Logarithmic,
        ..linear(key, value, range, step)
    }
}
