use super::{Attachment, Band};
use crate::processing::eq::settings::BandId;
use gpui_kit::{Bounds, Entity, Pixels, Point, Size, component::menu::PopupMenu};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy)]
enum Visibility {
    Hidden,
    Hover,
    Pinned,
}
enum Menu {
    Kind,
    Slope(Entity<PopupMenu>),
}

/// Selection survives hiding; visibility and mutually exclusive menus are local UI state.
pub struct State {
    selected: Option<BandId>,
    visibility: Visibility,
    menu: Option<Menu>,
    pub anchor: Option<Band>,
    pub position: Rc<Cell<Option<(BandId, f32, f32)>>>,
    pub attachment: Rc<Cell<Option<Attachment>>>,
    pub size: Rc<Cell<Option<Size<Pixels>>>>,
    pub kind_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub slope_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}
impl State {
    pub fn new(selected: Option<BandId>) -> Self {
        Self {
            selected,
            visibility: Visibility::Hover,
            menu: None,
            anchor: None,
            position: Default::default(),
            attachment: Default::default(),
            size: Default::default(),
            kind_bounds: Default::default(),
            slope_bounds: Default::default(),
        }
    }
    pub fn selected(&self) -> Option<BandId> {
        self.selected
    }
    pub fn reconcile_selection(&mut self, selected: Option<BandId>) {
        self.selected = selected;
    }
    pub fn is_open(&self) -> bool {
        !matches!(self.visibility, Visibility::Hidden)
    }
    pub fn is_pinned(&self) -> bool {
        matches!(self.visibility, Visibility::Pinned)
    }
    pub fn hide(&mut self) {
        self.visibility = Visibility::Hidden;
        self.menu = None;
    }
    pub fn pin(&mut self) {
        self.visibility = Visibility::Pinned;
    }
    pub fn select(&mut self, band: BandId) {
        if self.selected != Some(band) || !self.is_open() {
            self.attachment.set(None);
        }
        self.selected = Some(band);
        self.pin();
        self.anchor = None;
        self.menu = None;
    }
    pub fn hover(&mut self, band: BandId) {
        self.select(band);
        self.visibility = Visibility::Hover;
    }
    pub fn grab(&mut self, band: Band) {
        // Outside-click dismissal must not move an existing gesture's attachment.
        self.selected = Some(band.id);
        self.anchor = Some(band);
        self.pin();
        self.menu = None;
    }
    pub fn wheel_select(&mut self, band: BandId) {
        if !self.is_open() {
            self.attachment.set(None);
        }
        self.selected = Some(band);
        self.pin();
    }
    pub fn close_menus(&mut self) {
        self.menu = None;
    }
    pub fn kind_open(&self) -> bool {
        matches!(self.menu, Some(Menu::Kind))
    }
    pub fn set_kind_open(&mut self, open: bool) {
        if open {
            self.menu = Some(Menu::Kind);
            self.pin();
        } else if self.kind_open() {
            self.menu = None;
        }
    }
    pub fn slope_menu(&self) -> Option<&Entity<PopupMenu>> {
        if let Some(Menu::Slope(menu)) = &self.menu {
            Some(menu)
        } else {
            None
        }
    }
    pub fn set_slope_menu(&mut self, menu: Entity<PopupMenu>) {
        self.menu = Some(Menu::Slope(menu));
        self.pin();
    }
    pub fn close_slope_menu(&mut self) {
        if self.slope_menu().is_some() {
            self.menu = None;
        }
    }
    pub fn contains_menu(&self, pointer: Point<Pixels>) -> bool {
        let bounds = match &self.menu {
            Some(Menu::Kind) => self.kind_bounds.get(),
            Some(Menu::Slope(_)) => self.slope_bounds.get(),
            None => None,
        };
        bounds.is_some_and(|bounds| bounds.contains(&pointer))
    }
}

#[cfg(test)]
#[path = "../../../tests/processing/eq/popup_state.rs"]
mod tests;
