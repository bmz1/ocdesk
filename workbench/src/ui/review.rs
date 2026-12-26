use super::{BODY_SM_MED, CAPTION, MONO_SM, pill, subtle_chip_btn};
use crate::{
    Workbench,
    review::{LineKind, Mode},
};
use rune::{Color, El, ScrollSpec, TextStyle, Tx, col, row, spacer, text};
use session_view::palette::Pal;

const PANEL_W: f32 = 430.0;
const HEADER_TITLE: TextStyle = TextStyle::new(13.0, 620.0).tracking(-0.1);

pub fn review_panel(s: &Workbench, p: &Pal) -> El {
    let rv = &s.review;
    let total_add: u64 = rv.data.files.iter().map(|f| f.additions).sum();
    let total_del: u64 = rv.data.files.iter().map(|f| f.deletions).sum();

    let header = row()
        .w_full()
        .h(44.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border_muted)
        .child(text("Review").font(HEADER_TITLE).color(p.text))
        .children(
            (!rv.data.branch.is_empty())
                .then(|| pill(rv.data.branch.clone(), p.muted, p.layer1, p.border_muted)),
        )
        .child(spacer())
        .child(
            subtle_chip_btn("review-refresh", "Refresh".into(), false, p)
                .on_press(|s: &mut Workbench, _: &mut Tx| s.refresh_review()),
        )
        .child(
            subtle_chip_btn("review-close", "×".into(), false, p)
                .on_press(|s: &mut Workbench, _: &mut Tx| s.review.open = false),
        );

    let mode_bar = row()
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(6.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border_muted)
        .child(
            subtle_chip_btn(
                "review-mode-working",
                "Working tree".into(),
                rv.mode == Mode::WorkingTree,
                p,
            )
            .on_press(|s: &mut Workbench, _: &mut Tx| s.set_review_mode(Mode::WorkingTree)),
        )
        .child(
            subtle_chip_btn(
                "review-mode-session",
                "Session diff".into(),
                rv.mode == Mode::SessionChanges,
                p,
            )
            .on_press(|s: &mut Workbench, _: &mut Tx| s.set_review_mode(Mode::SessionChanges)),
        )
        .child(spacer())
        .child(text(format!("+{total_add}")).font(CAPTION).color(p.success))
        .child(text(format!("-{total_del}")).font(CAPTION).color(p.danger));

    let mut file_list = col()
        .w_full()
        .max_h(160.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .padding(8.0)
        .gap(2.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border_muted);
    for f in &rv.data.files {
        let active = rv.selected_file.as_deref() == Some(f.file.as_str());
        let name = f.file.clone();
        let status_color = match f.status {
            "A" => p.success,
            "D" => p.danger,
            _ => p.warning,
        };
        file_list = file_list.child(
            row()
                .key(format!("diff-file-{}", f.file))
                .w_full()
                .h(26.0)
                .px(8.0)
                .radius(6.0)
                .gap(6.0)
                .center_y()
                .fill(if active {
                    p.row_active
                } else {
                    Color::TRANSPARENT
                })
                .hover(p.hover)
                .on_press(move |s: &mut Workbench, _: &mut Tx| {
                    s.review.selected_file = Some(name.clone());
                })
                .child(text(f.status).font(MONO_SM).color(status_color))
                .child(
                    text(f.file.clone())
                        .font(MONO_SM)
                        .color(if active { p.text } else { p.muted })
                        .truncate()
                        .shrink()
                        .min_w(0.0),
                )
                .child(spacer())
                .child(
                    text(format!("+{}", f.additions))
                        .font(CAPTION)
                        .color(p.success),
                )
                .child(
                    text(format!("-{}", f.deletions))
                        .font(CAPTION)
                        .color(p.danger),
                ),
        );
    }

    let body = if rv.loading {
        col()
            .w_full()
            .grow(1.0)
            .center()
            .child(text("Loading diff…").font(CAPTION).color(p.muted))
    } else if let Some(err) = rv.error {
        col()
            .w_full()
            .grow(1.0)
            .center()
            .child(text(err).font(CAPTION).color(p.danger))
    } else if rv.data.files.is_empty() {
        col()
            .w_full()
            .grow(1.0)
            .center()
            .child(text("No changed files").font(CAPTION).color(p.muted))
    } else {
        let selected = rv
            .selected_file
            .as_deref()
            .and_then(|sel| rv.data.files.iter().find(|f| f.file == sel))
            .or_else(|| rv.data.files.first());
        let mut lines_col = col()
            .w_full()
            .grow(1.0)
            .shrink()
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .py(6.0);
        if let Some(f) = selected {
            lines_col = lines_col.child(
                row().w_full().px(12.0).pb(6.0).child(
                    text(f.file.clone())
                        .font(BODY_SM_MED)
                        .color(p.text)
                        .truncate(),
                ),
            );
            for (i, line) in f.lines.iter().enumerate() {
                let (bg, fg) = match line.kind {
                    LineKind::Add => (p.success.alpha(0.14), p.text),
                    LineKind::Del => (p.danger.alpha(0.14), p.text),
                    LineKind::Hunk => (p.layer1, p.accent),
                    LineKind::Meta => (Color::TRANSPARENT, p.faint),
                    LineKind::Context => (Color::TRANSPARENT, p.muted),
                };
                lines_col = lines_col.child(
                    row()
                        .key(format!("diff-ln-{i}"))
                        .w_full()
                        .px(12.0)
                        .py(1.0)
                        .fill(bg)
                        .child(text(line.text.clone()).font(MONO_SM).color(fg)),
                );
            }
            if f.truncated {
                lines_col = lines_col.child(
                    text("Patch truncated at 1,200 lines")
                        .font(CAPTION)
                        .color(p.warning)
                        .px(12.0)
                        .py(6.0),
                );
            }
        }
        lines_col
    };

    col()
        .key("review-panel")
        .w(PANEL_W)
        .h_full()
        .fill(p.bg_deep)
        .border_sides([0.0, 0.0, 0.0, 1.0], p.border_muted)
        .child(header)
        .child(mode_bar)
        .children((!rv.data.files.is_empty()).then_some(file_list))
        .child(body)
}
