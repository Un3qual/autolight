//! Explicit timeline lane routing; specialized painters stay with their features.
mod signals;

use crate::{
    app::workspace::Workspace,
    layers::{
        LayerKind, Row,
        row_chrome::{frame, resize_grip},
    },
    timeline::spectrogram::overlay::spectrogram_overlay,
};
use gpui_kit::{Context, IntoElement, TestSupportExt, prelude::*};

pub(crate) fn lane_content(
    view: &Workspace,
    row: Row,
    interactive: bool,
    cx: &mut Context<Workspace>,
) -> gpui_kit::AnyElement {
    if row.layer.id.kind() == LayerKind::Regions {
        return crate::annotations::events::regions::lane_content(view, row, interactive, cx)
            .into_any_element();
    }
    if row.layer.id.kind() == LayerKind::Sections {
        return crate::processing::section_detection::lane::lane_content(
            view,
            row,
            interactive,
            cx,
        )
        .into_any_element();
    }
    if row.layer.id.kind() == LayerKind::Annotations && !row.layer.collapsed {
        frame(row)
            .child(crate::annotations::cues::lane::lane_content(
                view,
                row.layer.id,
                interactive,
                cx,
            ))
            .when(interactive, |el| el.child(resize_grip(row, "lane", cx)))
            .into_any_element()
    } else if row.layer.id.kind().is_audio() && !row.layer.collapsed {
        frame(row)
            .id(format!(
                "{}lane-{}",
                if interactive { "" } else { "ghost-" },
                row.layer.id.key()
            ))
            .test_support()
            .child(spectrogram_overlay(view, row, interactive, cx))
            .when(interactive, |el| el.child(resize_grip(row, "lane", cx)))
            .into_any_element()
    } else {
        signals::lane_content(view, row, interactive, cx).into_any_element()
    }
}
