use super::{
    Rolloff,
    graph::{GraphDomain, band_y},
    settings::{Band, BandKind},
};
use crate::{app::workspace::Workspace, controls::numeric_parameter, layers::LayerId};
use gpui_kit::{
    Context, DismissEvent, Focusable, IntoElement, MouseButton, TestSupportExt,
    assets::IconName,
    canvas,
    component::{
        Disableable, Icon, Selectable, Sizable,
        button::{Button, ButtonVariants},
        menu::{PopupMenu, PopupMenuItem},
        popover::Popover,
        tooltip::Tooltip,
    },
    div,
    prelude::*,
    px, rgba,
};

mod layout;
mod state;
#[cfg(test)]
pub(crate) use layout::position;
pub(super) use layout::{Attachment, hover_corridor};
pub(super) use state::State;
const WIDTH: f32 = 216.0;
const ROW_HEIGHT: f32 = 20.0;

pub fn view(
    view: &Workspace,
    id: LayerId,
    band: Band,
    domain: GraphDomain,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let editor = &view.filter_editor(id).unwrap();
    let disabled = view.import.loading;
    let anchor = editor
        .popup
        .anchor
        .filter(|a| a.id == band.id)
        .unwrap_or(band);
    let x = domain.x_at(f64::from(anchor.frequency_hz()));
    let y = band_y(anchor);
    let curves = editor
        .graph_cache
        .borrow()
        .as_ref()
        .map(|c| c.curves.clone());
    let handles: Vec<_> = view
        .layers
        .eq(id)
        .into_iter()
        .flat_map(|s| &s.bands)
        .map(|b| (domain.x_at(f64::from(b.frequency_hz())), band_y(*b)))
        .collect();
    if !editor.popup.kind_open() {
        editor.popup.kind_bounds.set(None);
    }
    let menu_bounds = editor.popup.kind_bounds.clone();
    let owner = cx.entity();
    let content_owner = owner.clone();
    let type_menu = Popover::new("eq-band-type-popover")
        .p(px(0.0))
        .open(editor.popup.kind_open())
        .on_open_change(move |open, _, cx| {
            owner.update(cx, |v, cx| {
                if let Some(e) = v.filter_editor_mut(id) {
                    e.popup.set_kind_open(*open);
                }
                cx.notify();
            })
        })
        .trigger(
            Button::new("eq-band-type")
                .ghost()
                .small()
                .compact()
                .child(super::band_icon::view(band.kind))
                .icon(IconName::ChevronDown)
                .accessibility_label(format!("Band type: {}", band.kind.label()))
                .tooltip(band.kind.label())
                .disabled(disabled),
        )
        .content(move |_, _, _| {
            let menu_bounds = menu_bounds.clone();
            let mut menu = div()
                .id("eq-kind-menu")
                .test_support()
                .relative()
                .p(px(2.0))
                .flex()
                .gap(px(2.0))
                .child(
                    canvas(
                        move |bounds, _, _| menu_bounds.set(Some(bounds)),
                        |_, _, _, _| (),
                    )
                    .absolute()
                    .size_full(),
                );
            for kind in BandKind::ALL {
                let owner = content_owner.clone();
                menu = menu.child(
                    Button::new(format!("eq-kind-{kind:?}"))
                        .ghost()
                        .small()
                        .compact()
                        .child(super::band_icon::view(kind))
                        .accessibility_label(kind.label())
                        .tooltip(kind.label())
                        .selected(band.kind == kind)
                        .on_click(move |_, w, cx| {
                            owner.update(cx, |v, cx| {
                                v.choose_eq_settings(id, Some(kind), None, false, w, cx);
                                if let Some(e) = v.filter_editor_mut(id) {
                                    e.popup.set_kind_open(false);
                                }
                                cx.notify();
                            })
                        }),
                );
            }
            menu.into_any_element()
        });
    let content = div()
        .id("eq-band-popup")
        .test_support()
        .relative()
        .w(px(WIDTH))
        .h_auto()
        .flex_shrink_0()
        .p(px(8.0))
        .rounded(px(7.0))
        .bg(rgba(0x292a30f5))
        .border_1()
        .border_color(rgba(0xffffff20))
        .shadow_lg()
        .occlude()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .on_mouse_down_out(
            cx.listener(move |v, event: &gpui_kit::MouseDownEvent, _, cx| {
                if let Some(e) = v.filter_editor_mut(id) {
                    if e.popup.contains_menu(event.position) {
                        return;
                    }
                    e.popup.hide();
                    cx.notify();
                }
            }),
        )
        .capture_any_mouse_down(
            cx.listener(move |v, event: &gpui_kit::MouseDownEvent, _, _| {
                if event.button != MouseButton::Left {
                    return;
                }
                if let Some(e) = v.filter_editor_mut(id) {
                    e.popup.pin();
                }
            }),
        )
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_action(|_: &gpui_kit::base::actions::Confirm, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .h(px(24.0))
                .child(type_menu)
                .child(div().flex_1())
                .child(super::audition::control(view, id, band.id, cx))
                .child(
                    Button::new("eq-bypass-band")
                        .ghost()
                        .small()
                        .icon(IconName::Power)
                        .selected(band.enabled)
                        .toggled(band.enabled)
                        .accessibility_label("Enable or bypass selected band")
                        .tooltip("Enable or bypass band")
                        .disabled(disabled)
                        .on_click(cx.listener(move |v, _, w, cx| {
                            v.choose_eq_settings(id, None, None, true, w, cx)
                        })),
                )
                .child(
                    Button::new("eq-remove-band")
                        .ghost()
                        .small()
                        .icon(IconName::Trash)
                        .accessibility_label("Remove selected band")
                        .tooltip("Remove band")
                        .disabled(disabled)
                        .on_click(
                            cx.listener(move |v, _, w, cx| v.remove_eq_band(id, band.id, w, cx)),
                        ),
                )
                .child(
                    Button::new("eq-close-popup")
                        .ghost()
                        .small()
                        .icon(IconName::X)
                        .accessibility_label("Hide band controls")
                        .tooltip("Hide band controls")
                        .on_click(cx.listener(move |v, _, _, cx| {
                            if let Some(e) = v.filter_editor_mut(id) {
                                e.popup.hide();
                            }
                            cx.notify();
                        })),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(parameter_row(numeric_parameter::value_control(
                    &editor.frequency,
                    "eq-frequency",
                    "Freq",
                    " Hz",
                    disabled,
                    0,
                    cx,
                )))
                .when(band.kind.has_gain(), |el| {
                    el.child(parameter_row(numeric_parameter::value_control(
                        &editor.gain,
                        "eq-gain",
                        "Gain",
                        " dB",
                        disabled,
                        1,
                        cx,
                    )))
                })
                .child(
                    div()
                        .id("eq-q-row")
                        .min_h(px(ROW_HEIGHT))
                        .flex()
                        .items_center()
                        .when(!band.has_adjustable_q(), |el| {
                            el.opacity(0.5).tooltip(|w, cx| {
                                Tooltip::new("Q is fixed for a one-pole 6 dB/octave cut")
                                    .build(w, cx)
                            })
                        })
                        .child(numeric_parameter::value_control(
                            &editor.q,
                            "eq-q",
                            "Q",
                            "",
                            disabled || !band.has_adjustable_q(),
                            if band.kind.is_cut() { 3 } else { 2 },
                            cx,
                        )),
                )
                .when(band.kind.is_cut(), |el| {
                    el.child(parameter_row(slope_control(view, id, band, disabled, cx)))
                }),
        );
    layout::Popup {
        content: content.into_any_element(),
        band: band.id,
        anchor: (x, y),
        drag_offset: if editor.graph_dragging() {
            (
                domain.x_at(f64::from(band.frequency_hz())) - x,
                band_y(band) - y,
            )
        } else {
            (0.0, 0.0)
        },
        fixed: editor.popup.anchor.is_some() && !editor.graph_dragging(),
        position: editor.popup.position.clone(),
        attachment: editor.popup.attachment.clone(),
        size: editor.popup.size.clone(),
        plot: editor.graph_bounds.clone(),
        curves,
        handles,
    }
}

fn parameter_row(control: impl IntoElement) -> impl IntoElement {
    div()
        .min_h(px(ROW_HEIGHT))
        .flex_shrink_0()
        .flex()
        .items_center()
        .child(control)
}

fn slope_control(
    view: &Workspace,
    id: LayerId,
    band: Band,
    disabled: bool,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let editor = &view.filter_editor(id).unwrap();
    if editor.popup.slope_menu().is_none() {
        editor.popup.slope_bounds.set(None);
    }
    let bounds = editor.popup.slope_bounds.clone();
    let focus = editor.graph_focus.clone();
    let owner = cx.entity().downgrade();
    let menu = editor.popup.slope_menu().cloned();
    let label = |slope: Rolloff| {
        if slope == Rolloff::Brickwall {
            "Brickwall".to_owned()
        } else {
            format!("{:.0} dB/oct", slope.db_per_octave())
        }
    };
    div()
        .flex_1()
        .flex()
        .items_center()
        .text_size(px(10.0))
        .text_color(rgba(0xa5a5aeff))
        .child(div().flex_1().child("Slope"))
        .child(
            Popover::new("eq-slope-popover")
                .appearance(false)
                .overlay_closable(false)
                .open(menu.is_some())
                .on_open_change(move |open, w, cx| {
                    let _ = owner.update(cx, |v, cx| {
                        if !*open {
                            if let Some(editor) = v.filter_editor_mut(id) {
                                editor.popup.close_slope_menu();
                            }
                        } else {
                            let menu = PopupMenu::build(w, cx, |mut menu, _, _| {
                                for slope in Rolloff::ALL.into_iter().chain([Rolloff::Brickwall]) {
                                    let owner = owner.clone();
                                    menu = menu.item(
                                        PopupMenuItem::new(label(slope))
                                            .checked(band.rolloff == slope)
                                            .on_click(move |_, w, cx| {
                                                let _ = owner.update(cx, |v, cx| {
                                                    v.choose_eq_settings(
                                                        id,
                                                        None,
                                                        Some(slope),
                                                        false,
                                                        w,
                                                        cx,
                                                    )
                                                });
                                            }),
                                    );
                                }
                                menu.scrollable(true).action_context(focus.clone())
                            });
                            cx.subscribe_in(
                                &menu,
                                w,
                                move |v, dismissed, _: &DismissEvent, _, cx| {
                                    if let Some(editor) = v.filter_editor_mut(id)
                                        && editor.popup.slope_menu() == Some(dismissed)
                                    {
                                        editor.popup.close_slope_menu();
                                        cx.notify();
                                    }
                                },
                            )
                            .detach();
                            menu.focus_handle(cx).focus(w, cx);
                            if let Some(editor) = v.filter_editor_mut(id) {
                                editor.popup.set_slope_menu(menu);
                            }
                        }
                        cx.notify();
                    });
                })
                .trigger(
                    Button::new("eq-slope-select")
                        .ghost()
                        .small()
                        .compact()
                        .h(px(ROW_HEIGHT))
                        .accessibility_label(label(band.rolloff))
                        .p(px(0.0))
                        .child(
                            crate::app::presentation::secondary_text()
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .font_family(".AppleSystemUIFontMonospaced")
                                .child(
                                    div()
                                        .id("eq-slope-readout")
                                        .test_support()
                                        .child(label(band.rolloff)),
                                )
                                .child(Icon::new(IconName::ChevronDown).size(px(10.0))),
                        )
                        .disabled(disabled),
                )
                .content(move |_, _, _| {
                    let bounds = bounds.clone();
                    div()
                        .id("eq-slope-menu")
                        .test_support()
                        .relative()
                        .child(
                            canvas(move |b, _, _| bounds.set(Some(b)), |_, _, _, _| ())
                                .absolute()
                                .size_full(),
                        )
                        .when_some(menu.clone(), |el, menu| el.child(menu))
                        .into_any_element()
                }),
        )
}
