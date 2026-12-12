//! Cache nearby rail controls; retain the complete focus chain during interaction.
use super::rail::row_with_labels;
use crate::timeline::audio_appearance::AudioAppearance;
use crate::{
    app::workspace::{Menu, Workspace},
    layers::{LayerId, LayerKind, RULER_HEIGHT, Row},
};
use std::collections::HashMap;

use gpui_kit::{
    AnyElement, Context, Entity, FocusHandle, IntoElement, Render, StyleRefinement, WeakEntity,
    Window, div, prelude::*,
};

#[derive(Default)]
pub(crate) struct Rows(Option<Entity<Rail>>);

#[derive(Clone, PartialEq)]
struct Inputs {
    row: Row,
    visual: bool,
    name: String,
    path: String,
    detector: Option<&'static str>,
    selected: bool,
    drop_target: Option<(LayerId, bool)>,
    renaming: bool,
    menu: Option<Menu>,
    selector: Option<&'static str>,
    appearance: Option<AudioAppearance>,
    listening: bool,
    listen_disabled: bool,
    progress: Option<f32>,
}
impl Inputs {
    fn capture(view: &Workspace, row: Row) -> Self {
        let id = row.layer.id;
        let audio = id.kind().is_audio();
        let cache = view.spectrogram.borrow();
        Self {
            row,
            visual: true,
            name: view.layers.name(id),
            path: view.layer_path(id),
            detector: (id.kind() == LayerKind::Events)
                .then(|| view.layers.detector(id).map(|c| c.detector.name()))
                .flatten(),
            selected: view.layers.selected == id,
            drop_target: view.layer_drop_target(),
            renaming: view.layer_name.target == Some(id),
            menu: view.menus.root,
            selector: view.menus.selector,
            appearance: view.layers.appearance(id).copied(),
            listening: view.audition_layer == Some(id),
            listen_disabled: audio
                && (view.import.loading
                    || (!view.can_listen_to(id) && view.audition_layer != Some(id))),
            progress: (audio && cache.pending(id)).then(|| cache.progress(id).unwrap_or(0.0)),
        }
    }
}

struct Rail {
    owner: WeakEntity<Workspace>,
    focus_scope: FocusHandle,
    inputs: Vec<Inputs>,
    cached: bool,
    decorated: bool,
    cache_rows: bool,
    controls: HashMap<LayerId, Entity<Control>>,
}

struct Control {
    owner: WeakEntity<Workspace>,
    input: Inputs,
    decorated: bool,
    cached: bool,
}
impl Render for Control {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(owner) = self.owner.upgrade() else {
            return div().into_any_element();
        };
        owner.update(cx, |view, cx| {
            div()
                .absolute()
                .inset_0()
                .when(self.cached, |el| el.relative().w_full().h_full())
                .child(row_with_labels(
                    view,
                    self.input.row,
                    true,
                    self.decorated,
                    self.input.visual,
                    &self.input.path,
                    cx,
                ))
                .into_any_element()
        })
    }
}

impl Render for Rail {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(owner) = self.owner.upgrade() else {
            return div().into_any_element();
        };
        owner.update(cx, |view, cx| {
            self.controls
                .retain(|id, _| view.layers.record(*id).is_some());
            div()
                .absolute()
                .inset_0()
                .track_focus(&self.focus_scope)
                .when(self.cached, |el| el.relative().w_full().h_full())
                .children(
                    self.inputs
                        .iter()
                        .filter(|i| view.layers.record(i.row.layer.id).is_some())
                        .map(|input| {
                            let control =
                                self.controls.entry(input.row.layer.id).or_insert_with(|| {
                                    cx.new(|_| Control {
                                        owner: self.owner.clone(),
                                        input: input.clone(),
                                        decorated: self.decorated,
                                        cached: false,
                                    })
                                });
                            let changed = control.read(cx).input != *input
                                || control.read(cx).decorated != self.decorated;
                            let cached = !changed && self.cache_rows;
                            control.update(cx, |control, cx| {
                                control.cached = cached;
                                if changed {
                                    control.input = input.clone();
                                    control.decorated = self.decorated;
                                    cx.notify();
                                }
                            });
                            if cached {
                                control
                                    .clone()
                                    .cached(StyleRefinement::default().absolute().inset_0())
                                    .into_any_element()
                            } else {
                                control.clone().into_any_element()
                            }
                        }),
                )
                .into_any_element()
        })
    }
}
impl Rows {
    pub(super) fn element(
        &mut self,
        view: &Workspace,
        rows: &[Row],
        window: &Window,
        cx: &mut Context<Workspace>,
    ) -> AnyElement {
        let entity = self.0.get_or_insert_with(|| {
            let owner = cx.entity().downgrade();
            cx.new(|cx| Rail {
                owner,
                focus_scope: cx.focus_handle(),
                inputs: Vec::new(),
                cached: false,
                decorated: false,
                cache_rows: false,
                controls: HashMap::new(),
            })
        });
        let decorated = view.layer_edit.is_some();
        let accessibility = window.is_a11y_active();
        // Keep the complete focus chain while using the keyboard or editing.
        // Boundary rows preserve Tab / Shift-Tab entry; selected rows survive deferred reveal.
        // A window of overscan above the viewport also covers resize/reveal transitions.
        let focused = entity.read(cx).focus_scope.contains_focused(window, cx);
        let actual_geometry = accessibility
            || decorated
            || view.layer_name.target.is_some()
            || matches!(
                view.menus.root,
                Some(Menu::Audio(_) | Menu::Child(_) | Menu::Manage(_))
            );
        let keep_all = actual_geometry || focused;
        let window_height = f32::from(window.viewport_size().height);
        let inputs: Vec<_> = rows
            .iter()
            .enumerate()
            .filter(|(index, row)| {
                keep_all
                    || *index == 0
                    || *index + 1 == rows.len()
                    || row.layer.id == view.layers.selected
                    || (row.top + row.height > RULER_HEIGHT - window_height
                        && row.top - RULER_HEIGHT < window_height)
            })
            .map(|(_, row)| {
                let mut input = Inputs::capture(view, *row);
                input.visual = accessibility
                    || decorated
                    || input.renaming
                    || (row.top + row.height > RULER_HEIGHT
                        && row.top - RULER_HEIGHT < window_height);
                if focused && !actual_geometry && !input.visual {
                    // Keep clipped controls in the Tab chain at a stable position.
                    // Their real geometry returns before reveal, editing or accessibility.
                    input.row.top = RULER_HEIGHT - row.height;
                }
                input
            })
            .collect();
        // GPUI's cached prepaint replay does not include accessibility nodes.
        let live = accessibility
            || decorated
            || inputs.iter().any(|i| {
                i.renaming
                    || matches!(i.menu,
            Some(Menu::Audio(id) | Menu::Child(id) | Menu::Manage(id)) if id == i.row.layer.id)
            });
        let changed = entity.read(cx).inputs != inputs || entity.read(cx).decorated != decorated;
        entity.update(cx, |rail, cx| {
            // Focused redraws use row caches; an outer cache miss would rebuild them all.
            rail.cached = !changed && !live && !focused;
            rail.decorated = decorated;
            rail.cache_rows = focused && !live;
            if changed || live {
                rail.inputs = inputs;
                cx.notify();
            }
        });
        // Parent-render notifications take effect on the next frame. Render edits now.
        if changed || live || focused {
            entity.clone().into_any_element()
        } else {
            entity
                .clone()
                .cached(StyleRefinement::default().absolute().inset_0())
                .into_any_element()
        }
    }
}
