mod tabs;

use super::{CAPTION, review, subtle_chip_btn};
use crate::{Workbench, inspector::InspectorTab};
use rune::{El, Tx, col, row, spacer, text};
use session_view::palette::Pal;

const PANEL_W: f32 = 430.0;

pub fn inspector_panel(s: &Workbench, p: &Pal) -> El {
    let active = s.inspector.tab;
    let mut tab_row = row().key("inspector-tabs").gap(4.0).center_y();
    for tab in InspectorTab::ALL {
        let count = match tab {
            InspectorTab::Review => s.review.data.files.len(),
            InspectorTab::Subagents => s.inspector.children.len() + s.inspector.jobs.len(),
            InspectorTab::Artifacts => s.inspector.artifacts.len(),
            InspectorTab::Files => 0,
        };
        let label = if count > 0 {
            format!("{} ({count})", tab.label())
        } else {
            tab.label().into()
        };
        let t = *tab;
        tab_row = tab_row.child(
            subtle_chip_btn(
                format!("inspector-tab-{}", tab.label().to_ascii_lowercase()),
                label,
                active == t,
                p,
            )
            .on_press(move |s: &mut Workbench, _: &mut Tx| s.set_inspector_tab(t)),
        );
    }

    let header = row()
        .key("inspector-header")
        .w_full()
        .h(44.0)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border_muted)
        .child(tab_row)
        .child(spacer())
        .child(
            subtle_chip_btn("inspector-refresh", "↻".into(), false, p)
                .on_press(|s: &mut Workbench, _: &mut Tx| s.refresh_inspector()),
        )
        .child(
            subtle_chip_btn("inspector-close", "×".into(), false, p)
                .on_press(|s: &mut Workbench, _: &mut Tx| s.review.open = false),
        );

    let body = match active {
        InspectorTab::Review => review::review_body(s, p),
        InspectorTab::Subagents => tabs::subagents_view(s, p),
        InspectorTab::Artifacts => tabs::artifacts_view(s, p),
        InspectorTab::Files => tabs::files_view(s, p),
    };

    col()
        .key("inspector-panel")
        .w(PANEL_W)
        .h_full()
        .fill(p.bg_deep)
        .border_sides([0.0, 0.0, 0.0, 1.0], p.border_muted)
        .child(header)
        .child(body)
}

pub(super) fn empty_state(key: &'static str, msg: &str, p: &Pal) -> El {
    col()
        .key(key)
        .w_full()
        .grow(1.0)
        .center()
        .px(20.0)
        .child(text(msg.to_owned()).font(CAPTION).color(p.muted))
}
