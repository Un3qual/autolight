//! Shared inspector shell, borrowed forms and one bounded retained editor Session.
pub(crate) mod choice;
pub(crate) mod form;
mod session;
mod view;
pub(crate) use session::{NumericEditor, Session};
pub(crate) use view::inspector as render;
