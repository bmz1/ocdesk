use super::{BODY_SM, CAPTION, MONO_SM, dot, kbd};
use crate::{Workbench, sessions::Sessions, turn::Turn};
use rune::{Color, El, ScrollSpec, TextStyle, Tx, col, row, spacer, text};
use session_view::palette::Pal;

const POPOVER_TITLE: TextStyle = TextStyle::new(12.0, 600.0).tracking(-0.1);

pub fn model_picker_chip(live: &Sessions, p: &Pal) -> El {
    let Some(turn) = live.turn() else {
        return col();
    };
    let label = if turn.switching {
        "Changing model…".into()
    } else if let Some(m) = turn.catalog.available() {
        m.label()
    } else {
        "Choose a model".into()
    };
    let active = live.show_models;
    let dot_color = if turn.switching {
        p.warning
    } else if turn.model_ready() {
        p.accent
    } else {
        p.danger
    };
    row()
        .key("model-menu")
        .h(28.0)
        .px(9.0)
        .radius(7.0)
        .gap(6.0)
        .center_y()
        .fill(if active {
            p.row_active
        } else {
            Color::TRANSPARENT
        })
        .border(0.5, if active { p.border } else { Color::TRANSPARENT })
        .hover(p.hover)
        .on_press(|s: &mut Workbench, _: &mut Tx| {
            if let Some(live) = &mut s.live {
                live.show_models = !live.show_models;
                if live.show_models {
                    s.extras.show_agents = false;
                }
            }
        })
        .child(dot(dot_color, 6.0))
        .child(
            text(label)
                .font(MONO_SM)
                .color(if turn.model_ready() || turn.switching {
                    p.text
                } else {
                    p.warning
                })
                .truncate()
                .shrink()
                .min_w(0.0),
        )
        .child(text("⌄").font(CAPTION).color(p.muted))
}

pub fn model_popover(turn: &Turn, p: &Pal) -> El {
    let catalog = &turn.catalog;
    let mut list = col()
        .w_full()
        .max_h(240.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .padding(4.0)
        .gap(2.0);
    if catalog.choices.is_empty() {
        list = list.child(
            text("No accessible models")
                .font(CAPTION)
                .color(p.muted)
                .px(8.0)
                .py(6.0),
        );
    }
    for m in &catalog.choices {
        let choice = m.clone();
        let selected = Some(m) == catalog.available();
        list = list.child(
            row()
                .key(format!("model-{}", m.label()))
                .w_full()
                .h(30.0)
                .px(8.0)
                .radius(6.0)
                .gap(8.0)
                .center_y()
                .fill(if selected {
                    p.row_active
                } else {
                    Color::TRANSPARENT
                })
                .hover(p.hover)
                .on_press(move |s: &mut Workbench, _: &mut Tx| {
                    if let Some(live) = &mut s.live {
                        live.select_model(choice.clone());
                    }
                })
                .child(dot(
                    if selected {
                        p.accent
                    } else {
                        Color::TRANSPARENT
                    },
                    6.0,
                ))
                .child(
                    text(m.label())
                        .font(MONO_SM)
                        .color(if selected { p.text } else { p.muted })
                        .truncate()
                        .shrink()
                        .min_w(0.0),
                )
                .child(spacer())
                .children(selected.then(|| text("✓").font(CAPTION).color(p.accent))),
        );
    }

    col()
        .key("model-popover")
        .w(292.0)
        .radius(11.0)
        .fill(p.layer1)
        .border(0.5, p.border)
        .on_press(|_: &mut Workbench, _: &mut Tx| {})
        .child(
            row()
                .w_full()
                .px(12.0)
                .py(8.0)
                .center_y()
                .border_sides([0.0, 0.0, 1.0, 0.0], p.border_muted)
                .child(text("Model").font(POPOVER_TITLE).color(p.muted))
                .child(spacer())
                .child(kbd("⌘M", p)),
        )
        .child(list)
        .child(
            row()
                .key("model-view-usage")
                .w_full()
                .px(12.0)
                .py(8.0)
                .center_y()
                .border_sides([1.0, 0.0, 0.0, 0.0], p.border_muted)
                .hover(p.hover)
                .on_press(|s: &mut Workbench, _: &mut Tx| {
                    if let Some(live) = &mut s.live {
                        live.show_models = false;
                    }
                    s.open_settings_tab(crate::settings::Tab::Usage);
                })
                .child(text("View Usage").font(BODY_SM).color(p.muted))
                .child(spacer())
                .child(text("›").font(BODY_SM).color(p.faint)),
        )
}
