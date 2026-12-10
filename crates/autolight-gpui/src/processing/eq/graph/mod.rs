//! EQ graph coordinates, response projection, drawing and pointer gestures.
mod geometry;
mod interaction;
mod response;
mod spectrum;
mod view;

pub(crate) use geometry::band_y;
pub use geometry::{GraphDomain, gain_at, smooth_segments, y_at};
pub use response::{Cache, Curves};
pub(crate) use spectrum::SpectrumCache;
#[cfg(test)]
pub(crate) use spectrum::rounded_spectrum;
pub use view::view;
