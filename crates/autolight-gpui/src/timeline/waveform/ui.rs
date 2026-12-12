use crate::app::presentation::layer_action;
use crate::app::workspace::Menu;
use crate::{app::workspace::Workspace, layers::LayerId, timeline::waveform::theme::THEMES};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Selectable, Sizable,
    button::{Button, ButtonVariants},
    popover::Popover,
};
use gpui_kit::{Context, IntoElement, div, prelude::*, px, relative, rgb};

pub fn selector(view: &Workspace, id: LayerId, cx: &mut Context<Workspace>) -> impl IntoElement {
    let owner = cx.entity();
    let content_owner = owner.clone();
    let appearance = view.layers.appearance(id).unwrap();
    let name = if appearance.mode == crate::timeline::audio_appearance::AudioDisplay::Spectrogram {
        "Spectrogram"
    } else {
        super::theme::resolve(appearance.theme).name
    };
    let label = format!("Waveform theme: {name}");
    Popover::new(format!("waveform-settings-{}", id.key()))
        .trigger_style(gpui_kit::StyleRefinement::default().h_full())
        .open(view.menus.root == Some(Menu::Audio(id)))
        .overlay_closable(view.menus.selector.is_none())
        .on_open_change(move |open, window, cx| {
            owner.update(cx, |v, cx| {
                if *open {
                    v.mount_spectrogram_controls(id, window, cx);
                }
                v.menus.set(Menu::Audio(id), *open);
                cx.notify();
            });
        })
        .trigger(
            layer_action(format!("waveform-theme-{}", id.key()))
                .w(px(40.0))
                .px(px(3.0))
                .py_0()
                .icon(
                    gpui_kit::component::Icon::new(IconName::AudioLines)
                        .size(px(14.0))
                        .max_h(relative(1.0)),
                )
                .when(view.spectrogram.borrow().pending(id), |button| {
                    button.icon(
                        gpui_kit::component::progress::ProgressCircle::new(format!(
                            "spectrogram-progress-{}",
                            id.key()
                        ))
                        .value(view.spectrogram.borrow().progress(id).unwrap_or(0.0))
                        .accessibility_label("Visible spectrogram tiles"),
                    )
                })
                .tooltip(label.clone())
                .dropdown_caret(true)
                .accessibility_label(label),
        )
        .content(move |_, _, cx| {
            let Some(appearance) = content_owner.read(cx).layers.appearance(id).copied() else {
                return div().into_any_element();
            };
            let spectrum =
                appearance.mode == crate::timeline::audio_appearance::AudioDisplay::Spectrogram;
            let active = (!spectrum).then_some(appearance.theme);
            let error = content_owner.read(cx).preference_error.clone();
            let state_entity = cx.entity();
            let panel = div()
                .id("waveform-theme-panel")
                .w(px(330.0))
                .max_h(px(416.0))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .child("Audio appearance"),
                );
            let panel = panel.child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .when(!spectrum, |row| row.flex_col())
                    .children(THEMES.iter().map(|theme| {
                        div()
                            .when(spectrum, |el| el.flex_1())
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                crate::layers::menu::choice_button(
                                    theme.id,
                                    theme.name,
                                    &content_owner,
                                    &state_entity,
                                    move |v, _, cx| v.select_layer_theme(id, theme, cx),
                                )
                                .selected(Some(theme.id) == active)
                                .toggled(Some(theme.id) == active)
                                .accessibility_label(format!("{} waveform", theme.name)),
                            )
                            .when(!spectrum, |panel| {
                                panel.child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(rgb(0xb5b5b5))
                                        .child(theme.description),
                                )
                            })
                            .when(!spectrum, |panel| {
                                panel.child(div().flex().gap(px(12.0)).children(
                                    theme.legend.iter().map(|entry| {
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(4.0))
                                            .text_size(px(11.0))
                                            .text_color(rgb(0xcccccc))
                                            .child(
                                                div()
                                                    .size(px(7.0))
                                                    .rounded_full()
                                                    .bg(rgb(entry.color)),
                                            )
                                            .child(entry.label)
                                    }),
                                ))
                            })
                    })),
            );
            let owner = content_owner.clone();
            let panel = panel.child(
                Button::new("spectrogram")
                    .ghost()
                    .small()
                    .w_full()
                    .key_context("GridControl")
                    .accessibility_label("Spectrogram")
                    .selected(spectrum)
                    .toggled(spectrum)
                    .child(div().w_full().text_left().child("Spectrogram"))
                    .on_click(move |_, w, cx| {
                        owner.update(cx, |v, cx| {
                            if let Some(mut a) = v.layers.appearance(id).copied() {
                                a.mode =
                                    crate::timeline::audio_appearance::AudioDisplay::Spectrogram;
                                v.set_audio_appearance(id, a, w, cx);
                            }
                        });
                    }),
            );
            let panel = panel.when(spectrum, |panel| {
                panel.child(content_owner.update(cx, |v, cx| {
                    crate::timeline::spectrogram::ui::controls(v, id, cx).into_any_element()
                }))
            });
            // Popover supplies Escape/outside dismissal and restores prior focus.
            panel
                .when_some(error, |panel, error| {
                    panel.child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(0xffc4c4))
                            .child(error),
                    )
                })
                .into_any_element()
        })
}
