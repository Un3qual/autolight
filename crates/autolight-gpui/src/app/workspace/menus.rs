use crate::layers::LayerId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Menu {
    Grid,
    HiddenLayers,
    Layers,
    Child(LayerId),
    Manage(LayerId),
    Audio(LayerId),
    Processor(&'static str),
}

#[derive(Default)]
pub(crate) struct Menus {
    pub root: Option<Menu>,
    pub selector: Option<&'static str>,
}
impl Menus {
    /// A stale dismissal cannot close a newer root; reopening the same root retains its child.
    pub fn set(&mut self, menu: Menu, open: bool) {
        if open && self.root != Some(menu) {
            *self = Self {
                root: Some(menu),
                selector: None,
            };
        } else if !open && self.root == Some(menu) {
            *self = Self::default();
        }
    }
    /// Spectrogram selectors belong to their audio-appearance root.
    pub fn set_selector(&mut self, layer: LayerId, key: &'static str, open: bool) {
        if self.root == Some(Menu::Audio(layer)) {
            if open {
                self.selector = Some(key);
            } else if self.selector == Some(key) {
                self.selector = None;
            }
        }
    }
}
