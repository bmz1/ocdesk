use super::{BODY_SM, BODY_SM_MED, CAPTION, MONO_SM, TABULAR_SM, action_btn, pill};
use crate::{Workbench, plan_view, sessions::Sessions, turn};
use rune::{Color, El, Tx, col, row, spacer, text};
use session_view::palette::Pal;

fn move_btn(
    key: String,
    glyph: &'static str,
    enabled: bool,
    view_id: String,
    idx: usize,
    delta: isize,
    p: &Pal,
) -> El {
    let mut btn = row()
        .key(key)
        .size(26.0, 26.0)
        .radius(6.0)
        .fill(if enabled {
            p.layer2
        } else {
            Color::TRANSPARENT
        })
        .border(0.5, if enabled { p.border } else { p.border_muted })
        .center()
        .child(
            text(glyph)
                .font(BODY_SM)
                .color(if enabled { p.text } else { p.faint }),
        );
    if enabled {
        btn = btn
            .hover(p.hover)
            .on_press(move |s: &mut Workbench, _: &mut Tx| {
                if let Some(live) = &mut s.live {
                    live.move_plan_task(&view_id, idx, delta);
                }
            });
    }
    btn
}

fn task_row(entry: &plan_view::PlanEntry, idx: usize, task: &plan_view::PlanTask, p: &Pal) -> El {
    let mut item = row()
        .key(format!("plan-{}-task-{}", entry.view_id, task.id))
        .w_full()
        .py(7.0)
        .gap(10.0)
        .center_y();
    if idx > 0 {
        item = item.border_sides([1.0, 0.0, 0.0, 0.0], p.border_muted);
    }
    item = item
        .child(
            row()
                .size(22.0, 22.0)
                .radius(6.0)
                .fill(p.bg_deep)
                .border(0.5, p.border_muted)
                .center()
                .child(text(format!("{}", idx + 1)).font(TABULAR_SM).color(p.muted)),
        )
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(1.0)
                .child(text(task.title.clone()).font(BODY_SM).color(p.text).wrap())
                .children((!task.detail.is_empty()).then(|| {
                    text(task.detail.clone())
                        .font(CAPTION)
                        .color(p.muted)
                        .wrap()
                })),
        );
    if entry.can_reorder && !entry.is_locked() {
        let up = move_btn(
            format!("plan-{}-up-{}", entry.view_id, task.id),
            "↑",
            idx > 0,
            entry.view_id.clone(),
            idx,
            -1,
            p,
        );
        let down = move_btn(
            format!("plan-{}-down-{}", entry.view_id, task.id),
            "↓",
            idx + 1 < entry.tasks.len(),
            entry.view_id.clone(),
            idx,
            1,
            p,
        );
        item = item.child(row().gap(4.0).child(up).child(down));
    }
    item
}

pub(super) fn plan_panel(live: &Sessions, turn: &turn::Turn, p: &Pal) -> El {
    let mut panel = col()
        .key("plan-panel")
        .w_full()
        .max_h(280.0)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .gap(8.0);
    let can_send =
        live.online && turn.model_ready() && !turn.phase.busy() && turn.pending.is_none();

    for entry in turn.plans.active() {
        let (status_label, status_color) = match &entry.submit {
            plan_view::SubmitState::Draft if entry.dirty => ("Unsent edits", p.warning),
            plan_view::SubmitState::Draft => ("Draft", p.muted),
            plan_view::SubmitState::Submitting(_) => ("Submitting…", p.warning),
            plan_view::SubmitState::Submitted => ("Submitted", p.success),
        };
        let mut card = col()
            .key(format!("plan-{}", entry.view_id))
            .w_full()
            .padding(14.0)
            .gap(10.0)
            .fill(p.layer1)
            .border(1.0, p.border)
            .radius(12.0)
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(text(entry.title.clone()).font(BODY_SM_MED).color(p.text))
                    .child(pill(
                        format!("rev {}", entry.revision),
                        p.faint,
                        p.bg_deep,
                        p.border_muted,
                    ))
                    .child(spacer())
                    .child(pill(
                        status_label.into(),
                        status_color,
                        p.bg_deep,
                        p.border_muted,
                    )),
            );

        let mut list = col().w_full();
        for (idx, task) in entry.tasks.iter().enumerate() {
            list = list.child(task_row(entry, idx, task, p));
        }
        card = card.child(list);

        if entry.can_submit && !entry.is_locked() {
            let vid = entry.view_id.clone();
            let rev = entry.revision;
            let mut submit = action_btn(
                format!("plan-submit-{}-{}", entry.view_id, entry.revision),
                "Submit reviewed plan",
                true,
                can_send,
                p,
            );
            if can_send {
                submit = submit.on_press(move |s: &mut Workbench, _: &mut Tx| {
                    if let Some(live) = &mut s.live {
                        live.submit_plan(&vid, rev);
                    }
                });
            }
            card = card.child(
                row()
                    .w_full()
                    .pt(2.0)
                    .center_y()
                    .child(
                        text("Edits stay local until submitted")
                            .font(CAPTION)
                            .color(p.faint),
                    )
                    .child(spacer())
                    .child(submit),
            );
        }
        panel = panel.child(card);
    }

    for (idx, fb) in turn.plans.fallbacks.iter().enumerate() {
        panel = panel.child(
            col()
                .key(format!("plan-fallback-{idx}"))
                .w_full()
                .padding(12.0)
                .gap(6.0)
                .fill(p.layer1)
                .border(1.0, p.border_muted)
                .radius(12.0)
                .child(text(fb.reason.clone()).font(BODY_SM_MED).color(p.text))
                .child(text(fb.text.clone()).font(MONO_SM).color(p.muted).wrap()),
        );
    }
    panel
}
