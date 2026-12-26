use super::{BODY_SM, BODY_SM_MED, CAPTION, MONO_SM, action_btn, pill, subtle_chip_btn};
use crate::{Workbench, automations::WhenKind};
use rune::{El, ScrollSpec, TextStyle, Tx, col, row, spacer, text};
use session_view::palette::Pal;

const MODAL_TITLE: TextStyle = TextStyle::new(20.0, 620.0).tracking(-0.3);
const CARD_TITLE: TextStyle = TextStyle::new(13.0, 600.0).tracking(-0.1);

pub fn automations_modal(s: &Workbench, p: &Pal) -> El {
    let st = &s.automations;
    let online = s.live.as_ref().is_some_and(|l| l.online);
    let has_session = s.live.as_ref().is_some_and(|l| !l.session().is_empty());

    let header = row()
        .w_full()
        .px(24.0)
        .pt(20.0)
        .pb(12.0)
        .gap(12.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border_muted)
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(2.0)
                .child(text("Automations").font(MODAL_TITLE).color(p.text))
                .child(
                    text("Scheduled prompts backed by POST /api/experimental/schedule.")
                        .font(BODY_SM)
                        .color(p.muted),
                ),
        )
        .child(
            subtle_chip_btn("auto-close", "×".into(), false, p)
                .on_press(|s: &mut Workbench, _: &mut Tx| s.automations.close()),
        );

    let mut form_when = row().gap(6.0);
    for wk in [WhenKind::Every, WhenKind::Cron, WhenKind::In] {
        form_when = form_when.child(
            subtle_chip_btn(
                format!("auto-when-{}", wk.label()),
                wk.label().into(),
                st.when_kind == wk,
                p,
            )
            .on_press(move |s: &mut Workbench, _: &mut Tx| {
                s.automations.when_kind = wk;
                s.automations.when_value = rune::TextEdit::new(wk.placeholder());
            }),
        );
    }

    let create_card = col()
        .w_full()
        .padding(14.0)
        .radius(10.0)
        .fill(p.layer1)
        .border(0.5, p.border_muted)
        .gap(10.0)
        .child(text("New automation").font(CARD_TITLE).color(p.text))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(input(
                    &st.name,
                    "auto-name-input",
                    "Optional name",
                    p,
                    |s| &mut s.automations.name,
                ))
                .child(input(
                    &st.when_value,
                    "auto-when-input",
                    st.when_kind.placeholder(),
                    p,
                    |s| &mut s.automations.when_value,
                )),
        )
        .child(input(
            &st.prompt,
            "auto-prompt-input",
            "Prompt to send when the schedule fires",
            p,
            |s| &mut s.automations.prompt,
        ))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(form_when)
                .child(spacer())
                .child(
                    action_btn(
                        "auto-create",
                        if st.busy { "Saving…" } else { "Create" },
                        true,
                        online && has_session && !st.busy,
                        p,
                    )
                    .on_press(|s: &mut Workbench, _: &mut Tx| s.create_automation()),
                ),
        );

    let mut list_col = col().w_full().gap(8.0);
    if !has_session {
        list_col = list_col.child(
            text("Select an active session to view or create automations.")
                .font(CAPTION)
                .color(p.muted),
        );
    } else if st.loading {
        list_col = list_col.child(text("Loading automations…").font(CAPTION).color(p.muted));
    } else if st.items.is_empty() {
        list_col = list_col.child(
            text("No automations scheduled for this session.")
                .font(CAPTION)
                .color(p.muted),
        );
    }
    for item in &st.items {
        let id_toggle = item.id.clone();
        let id_del = item.id.clone();
        let paused = item.status == "paused";
        let badge_color = match item.status.as_str() {
            "active" => p.success,
            "paused" => p.warning,
            _ => p.muted,
        };
        list_col = list_col.child(
            row()
                .key(format!("auto-row-{}", item.id))
                .w_full()
                .padding(12.0)
                .radius(10.0)
                .fill(p.layer1)
                .border(0.5, p.border_muted)
                .gap(12.0)
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .gap(3.0)
                        .child(
                            row()
                                .gap(6.0)
                                .center_y()
                                .child(text(item.name.clone()).font(BODY_SM_MED).color(p.text))
                                .child(pill(
                                    item.status.clone(),
                                    badge_color,
                                    p.bg_deep,
                                    p.border_muted,
                                ))
                                .child(pill(
                                    item.when_label.clone(),
                                    p.muted,
                                    p.bg_deep,
                                    p.border_muted,
                                )),
                        )
                        .child(
                            text(item.prompt.clone())
                                .font(MONO_SM)
                                .color(p.muted)
                                .truncate(),
                        )
                        .children(item.last_outcome.as_ref().map(|out| {
                            text(format!("Last outcome: {out}"))
                                .font(CAPTION)
                                .color(p.faint)
                        })),
                )
                .child(
                    subtle_chip_btn(
                        format!("auto-toggle-{}", item.id),
                        if paused {
                            "Resume".into()
                        } else {
                            "Pause".into()
                        },
                        false,
                        p,
                    )
                    .on_press(move |s: &mut Workbench, _: &mut Tx| {
                        s.toggle_automation(id_toggle.clone(), !paused);
                    }),
                )
                .child(
                    subtle_chip_btn(format!("auto-del-{}", item.id), "Delete".into(), false, p)
                        .on_press(move |s: &mut Workbench, _: &mut Tx| {
                            s.delete_automation(id_del.clone());
                        }),
                ),
        );
    }

    let body = col()
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .px(24.0)
        .py(18.0)
        .gap(16.0)
        .children(st.notice.map(|(msg, is_err)| {
            row()
                .w_full()
                .px(12.0)
                .py(8.0)
                .radius(8.0)
                .fill(p.layer1)
                .border(
                    0.5,
                    if is_err {
                        p.danger.alpha(0.45)
                    } else {
                        p.border
                    },
                )
                .child(
                    text(msg)
                        .font(CAPTION)
                        .color(if is_err { p.danger } else { p.text }),
                )
        }))
        .child(create_card)
        .child(list_col);

    let panel = col()
        .key("automations-modal")
        .w_full()
        .max_w(720.0)
        .h_full()
        .max_h(560.0)
        .radius(14.0)
        .fill(p.bg_base)
        .border(1.0, p.border)
        .clip_rounded(14.0)
        .on_press(|_: &mut Workbench, _: &mut Tx| {})
        .child(header)
        .child(body);

    row()
        .key("automations-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(p.bg_deep.alpha(0.76))
        .padding(32.0)
        .center()
        .on_press(|s: &mut Workbench, _: &mut Tx| s.automations.close())
        .child(panel)
}

fn input(
    edit: &rune::TextEdit,
    key: &'static str,
    placeholder: &'static str,
    p: &Pal,
    pick: fn(&mut Workbench) -> &mut rune::TextEdit,
) -> El {
    row()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h(30.0)
        .px(9.0)
        .radius(7.0)
        .fill(p.search_bg)
        .border(0.5, p.border)
        .center_y()
        .on_press(move |s: &mut Workbench, tx: &mut Tx| {
            pick(s).focused = true;
            tx.focus(key, false);
        })
        .child(if edit.text.is_empty() && !edit.focused {
            text(placeholder).font(BODY_SM).color(p.faint)
        } else {
            rune::text_input(edit, BODY_SM)
                .key(key)
                .w_full()
                .on_edit(pick)
        })
}
