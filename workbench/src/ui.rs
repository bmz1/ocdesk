use crate::{Workbench, permissions, plan_view, sessions::Sessions, turn};
use rune::{Color, El, TextEdit, TextStyle, Tx, col, el, row, spacer, text};
use session_view::palette::Pal;

const SIDEBAR_W: f32 = 256.0;
const DOCK_SIDE: f32 = 12.0;

const BRAND: TextStyle = TextStyle::new(14.5, 650.0).tracking(-0.2);
const HEADER_TITLE: TextStyle = TextStyle::new(13.5, 580.0).tracking(-0.1);
const BODY_SM: TextStyle = TextStyle::new(12.5, 440.0).lh(18.0);
const BODY_SM_MED: TextStyle = TextStyle::new(12.5, 560.0).lh(18.0);
const SECTION: TextStyle = TextStyle::new(10.5, 600.0).tracking(0.6);
const CAPTION: TextStyle = TextStyle::new(11.0, 440.0).lh(15.0);
const KBD: TextStyle = TextStyle::new(10.0, 500.0).mono().lh(13.0);
const MONO_SM: TextStyle = TextStyle::new(11.5, 440.0).mono().lh(16.0);
const TABULAR_SM: TextStyle = TextStyle::new(11.0, 500.0).features("\"tnum\"");

fn dot(color: Color, size: f32) -> El {
    el().w(size).h(size).radius(size * 0.5).fill(color)
}

fn kbd(label: &'static str, p: &Pal) -> El {
    row()
        .px(5.0)
        .py(1.5)
        .radius(4.0)
        .fill(p.layer1)
        .border(0.5, p.border_muted)
        .center()
        .child(text(label).font(KBD).color(p.faint))
}

fn pill(label: String, fg: Color, bg: Color, border: Color) -> El {
    row()
        .px(7.0)
        .py(2.0)
        .radius(999.0)
        .fill(bg)
        .border(0.5, border)
        .center_y()
        .child(text(label).font(CAPTION).color(fg))
}

fn action_btn(
    key: impl Into<String>,
    label: impl Into<String>,
    primary: bool,
    enabled: bool,
    p: &Pal,
) -> El {
    let (bg, fg, brd) = if !enabled {
        (p.bg_deep, p.faint, p.border_muted)
    } else if primary {
        (p.contrast, p.on_fill, p.contrast)
    } else {
        (p.layer2, p.text, p.border)
    };
    let mut b = row()
        .key(key.into())
        .h(28.0)
        .px(11.0)
        .radius(7.0)
        .fill(bg)
        .border(0.5, brd)
        .center()
        .child(text(label.into()).font(BODY_SM_MED).color(fg));
    if enabled && !primary {
        b = b.hover(p.hover);
    }
    b
}

fn subtle_chip_btn(key: impl Into<String>, label: String, active: bool, p: &Pal) -> El {
    row()
        .key(key.into())
        .h(24.0)
        .px(9.0)
        .radius(6.0)
        .fill(if active { p.row_active } else { p.layer1 })
        .border(0.5, if active { p.border } else { p.border_muted })
        .hover(p.hover)
        .center()
        .child(
            text(label)
                .font(CAPTION)
                .color(if active { p.text } else { p.muted }),
        )
}

fn status_dot_color(live: &Sessions, p: &Pal) -> Color {
    if live.online
        && matches!(
            live.status,
            "Connected" | "No messages" | "No sessions" | "No projects"
        )
    {
        p.success
    } else if live.status.ends_with('…') {
        p.warning
    } else {
        p.danger
    }
}

fn phase_dot_color(phase: &turn::Phase, p: &Pal) -> Color {
    match phase {
        turn::Phase::Running | turn::Phase::Sending | turn::Phase::Checking => p.warning,
        turn::Phase::Failed | turn::Phase::Retry => p.danger,
        turn::Phase::Completed | turn::Phase::Idle => p.success,
        turn::Phase::Stopping | turn::Phase::Stopped => p.muted,
    }
}

fn nav_row(key: String, title: String, active: bool, p: &Pal) -> El {
    row()
        .key(key)
        .w_full()
        .h(30.0)
        .px(9.0)
        .radius(7.0)
        .gap(8.0)
        .center_y()
        .fill(if active {
            p.row_active
        } else {
            Color::TRANSPARENT
        })
        .border(0.5, if active { p.border } else { Color::TRANSPARENT })
        .hover(p.hover)
        .child(
            text(title)
                .font(if active { BODY_SM_MED } else { BODY_SM })
                .color(if active { p.text } else { p.muted })
                .truncate()
                .shrink()
                .min_w(0.0),
        )
}

pub fn fixture_sidebar(p: &Pal) -> El {
    col()
        .key("sidebar")
        .w(SIDEBAR_W)
        .h_full()
        .fill(p.bg_deep)
        .border_sides([0.0, 1.0, 0.0, 0.0], p.border_muted)
        .padding(14.0)
        .gap(14.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(dot(p.accent, 8.0))
                .child(text("Rune Workbench").font(BRAND).color(p.text)),
        )
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(text("LOCAL FIXTURE").font(SECTION).color(p.faint).px(9.0))
                .child(nav_row(
                    "fixture-session".into(),
                    "Temperature lab".into(),
                    true,
                    p,
                )),
        )
        .child(spacer())
        .child(
            row()
                .w_full()
                .pt(10.0)
                .border_sides([1.0, 0.0, 0.0, 0.0], p.border_muted)
                .gap(6.0)
                .center_y()
                .child(dot(p.muted, 6.0))
                .child(text("6 turns · Read only").font(CAPTION).color(p.muted)),
        )
}

pub fn sidebar(live: &Sessions, search: &TextEdit, p: &Pal) -> El {
    let mut nav = col()
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .gap(14.0);

    let mut projects_group = col().w_full().gap(2.0).child(
        text("PROJECTS")
            .font(SECTION)
            .color(p.faint)
            .px(9.0)
            .pb(3.0),
    );
    for project in &live.index.projects {
        let id = project.id.clone();
        let active = live.project() == id;
        projects_group = projects_group.child(
            nav_row(format!("project-{id}"), project.title.clone(), active, p)
                .on_press(move |s: &mut Workbench, _: &mut Tx| s.select(Some((&id, None)))),
        );
    }
    if live.index.projects.is_empty() {
        projects_group =
            projects_group.child(text("No projects").font(CAPTION).color(p.faint).px(9.0));
    }
    nav = nav.child(projects_group);

    let mut recents_group = col()
        .w_full()
        .gap(2.0)
        .child(text("RECENTS").font(SECTION).color(p.faint).px(9.0).pb(3.0));
    let matches = live.filtered_sessions(&search.text);
    if matches.is_empty() && !search.text.trim().is_empty() {
        recents_group = recents_group.child(
            text("No matching sessions")
                .font(CAPTION)
                .color(p.faint)
                .px(9.0),
        );
    }
    for session in matches {
        let id = session.id.clone();
        let project = session.project.clone();
        let active = live.session() == id;
        recents_group = recents_group.child(
            nav_row(format!("session-{id}"), session.title.clone(), active, p).on_press(
                move |s: &mut Workbench, _: &mut Tx| s.select(Some((&project, Some(&id)))),
            ),
        );
    }
    nav = nav.child(recents_group);

    let mut top = col().w_full().gap(8.0).child(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(dot(status_dot_color(live, p), 7.0))
            .child(
                text("Rune Workbench")
                    .font(BRAND)
                    .color(p.text)
                    .truncate()
                    .shrink()
                    .min_w(0.0),
            )
            .child(spacer())
            .child(
                subtle_chip_btn("retry", "Retry".into(), false, p)
                    .on_press(|s: &mut Workbench, _: &mut Tx| s.select(None)),
            ),
    );

    if !live.project().is_empty() {
        let can_create = live.online && !live.creating;
        top = top.child(
            row()
                .key("new-session")
                .w_full()
                .h(32.0)
                .px(10.0)
                .radius(8.0)
                .fill(if can_create { p.layer2 } else { p.layer1 })
                .border(0.5, p.border)
                .hover(p.hover)
                .center_y()
                .gap(8.0)
                .on_press(|s: &mut Workbench, _: &mut Tx| {
                    if let Some(live) = &mut s.live {
                        live.create();
                    }
                })
                .child(
                    text(if live.creating {
                        "Creating session…"
                    } else {
                        "+ New session"
                    })
                    .font(BODY_SM_MED)
                    .color(if can_create { p.text } else { p.faint }),
                )
                .child(spacer())
                .child(kbd("⌘N", p)),
        );
    }

    if live.search_open || !search.text.is_empty() {
        top = top.child(
            row()
                .key("session-search-box")
                .w_full()
                .h(30.0)
                .px(9.0)
                .radius(8.0)
                .fill(p.search_bg)
                .border(0.5, p.border)
                .center_y()
                .child(
                    rune::text_input(search, BODY_SM)
                        .key("session-search")
                        .w_full()
                        .on_edit(|s: &mut Workbench| &mut s.search),
                ),
        );
    } else {
        top = top.child(
            row()
                .key("session-search-toggle")
                .w_full()
                .h(30.0)
                .px(9.0)
                .radius(8.0)
                .fill(p.layer1)
                .border(0.5, p.border_muted)
                .hover(p.hover)
                .center_y()
                .gap(6.0)
                .on_press(|s: &mut Workbench, tx: &mut Tx| {
                    if let Some(live) = &mut s.live {
                        live.search_open = true;
                        live.show_models = false;
                    }
                    s.search.focused = true;
                    session_view::composer::ComposerHost::composer_edit_mut(s).focused = false;
                    tx.focus("session-search", false);
                })
                .child(text("Search sessions").font(BODY_SM).color(p.faint))
                .child(spacer())
                .child(kbd("⌘K", p)),
        );
    }

    let mut footer = col()
        .w_full()
        .pt(10.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border_muted)
        .gap(8.0);

    if let Some(turn) = live.turn() {
        let catalog = &turn.catalog;
        if live.show_models {
            let mut menu = col()
                .w_full()
                .max_h(180.0)
                .scroll(rune::ScrollSpec {
                    stick_bottom: false,
                })
                .padding(5.0)
                .radius(9.0)
                .fill(p.layer1)
                .border(0.5, p.border)
                .gap(2.0);
            if catalog.choices.is_empty() {
                menu = menu.child(
                    text("No accessible models")
                        .font(CAPTION)
                        .color(p.muted)
                        .padding(6.0),
                );
            }
            for m in &catalog.choices {
                let choice = m.clone();
                let selected = Some(m) == catalog.available();
                menu = menu.child(
                    row()
                        .key(format!("model-{}", m.label()))
                        .w_full()
                        .h(28.0)
                        .px(8.0)
                        .radius(6.0)
                        .gap(6.0)
                        .center_y()
                        .fill(if selected {
                            p.row_active
                        } else {
                            Color::TRANSPARENT
                        })
                        .hover(p.hover)
                        .on_press(move |s: &mut Workbench, _: &mut Tx| {
                            s.live.as_mut().unwrap().select_model(choice.clone())
                        })
                        .child(dot(
                            if selected {
                                p.accent
                            } else {
                                Color::TRANSPARENT
                            },
                            5.0,
                        ))
                        .child(
                            text(m.label())
                                .font(MONO_SM)
                                .color(if selected { p.text } else { p.muted })
                                .truncate()
                                .shrink()
                                .min_w(0.0),
                        ),
                );
            }
            footer = footer.child(menu);
        }
        let label = if turn.switching {
            "Changing model…".into()
        } else if let Some(m) = catalog.available() {
            m.label()
        } else {
            "Choose a model".into()
        };
        footer = footer.child(
            row()
                .key("model-menu")
                .w_full()
                .h(30.0)
                .px(9.0)
                .radius(8.0)
                .fill(if live.show_models {
                    p.row_active
                } else {
                    p.layer1
                })
                .border(0.5, p.border)
                .hover(p.hover)
                .center_y()
                .gap(6.0)
                .on_press(|s: &mut Workbench, _: &mut Tx| {
                    if let Some(live) = &mut s.live {
                        live.show_models = !live.show_models;
                    }
                })
                .child(
                    text(label)
                        .font(MONO_SM)
                        .color(p.text)
                        .truncate()
                        .shrink()
                        .min_w(0.0),
                )
                .child(spacer())
                .child(kbd("⌘M", p)),
        );
    }

    let version_text = if live.version.is_empty() {
        "OpenCode".into()
    } else {
        format!("OpenCode {}", live.version)
    };
    footer = footer
        .child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(dot(if live.online { p.success } else { p.danger }, 6.0))
                .child(
                    text(if live.online {
                        "Events connected"
                    } else {
                        "Events offline"
                    })
                    .font(CAPTION)
                    .color(p.muted),
                )
                .child(spacer())
                .child(text(version_text).font(CAPTION).color(p.faint)),
        )
        .child(
            text("⌘N New · ⌘K Search\n⌘M Model · ⌘L Focus")
                .font(CAPTION)
                .color(p.faint)
                .wrap(),
        );

    col()
        .key("navigation")
        .w(SIDEBAR_W)
        .h_full()
        .fill(p.bg_deep)
        .border_sides([0.0, 1.0, 0.0, 0.0], p.border_muted)
        .padding(12.0)
        .gap(14.0)
        .child(top)
        .child(nav)
        .child(footer)
}

pub fn top_header(live: Option<&Sessions>, p: &Pal) -> El {
    let header = row()
        .key("workspace-header")
        .w_full()
        .h(44.0)
        .px(18.0)
        .gap(10.0)
        .center_y()
        .fill(p.bg_base)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border_muted);
    let Some(live) = live else {
        return header
            .child(text("Temperature lab").font(HEADER_TITLE).color(p.text))
            .child(spacer())
            .child(pill(
                "Local fixture · Read only".into(),
                p.muted,
                p.layer1,
                p.border_muted,
            ));
    };
    let session_title = live
        .index
        .sessions
        .iter()
        .find(|s| s.id == live.session())
        .map(|s| s.title.clone())
        .unwrap_or_else(|| "Rune Workbench".into());
    let project_title = live
        .index
        .projects
        .iter()
        .find(|pr| pr.id == live.project())
        .map(|pr| pr.title.clone());
    header
        .child(
            text(session_title)
                .font(HEADER_TITLE)
                .color(p.text)
                .truncate()
                .shrink()
                .min_w(0.0),
        )
        .children(project_title.map(|name| pill(name, p.muted, p.layer1, p.border_muted)))
        .child(spacer())
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(dot(status_dot_color(live, p), 6.0))
                .child(text(live.status).font(CAPTION).color(p.muted)),
        )
}

fn permission_card(online: bool, turn: &turn::Turn, p: &Pal) -> Option<El> {
    let req = turn.permissions.current()?;
    let total = turn.permissions.len();
    let heading = if total > 1 {
        format!("Permission required ({}/{total})", 1)
    } else {
        "Permission required".into()
    };
    let header = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(dot(p.warning, 7.0))
        .child(text(heading).font(BODY_SM_MED).color(p.text))
        .child(spacer())
        .child(
            row()
                .px(7.0)
                .py(2.0)
                .radius(5.0)
                .fill(p.bg_deep)
                .border(0.5, p.border_muted)
                .child(text(req.action.clone()).font(MONO_SM).color(p.text)),
        );
    let mut card = col()
        .key("permission-card")
        .w_full()
        .padding(14.0)
        .gap(10.0)
        .fill(p.layer1)
        .border(1.0, p.warning.alpha(0.45))
        .radius(12.0)
        .child(header);

    let mut details = col().w_full().gap(4.0);
    let arg_target = req
        .arguments
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("target"))
        .map(|(_, v)| v.as_str());
    let unique_resources: Vec<&str> = req
        .resources
        .iter()
        .map(String::as_str)
        .filter(|r| Some(*r) != arg_target)
        .collect();
    if !unique_resources.is_empty() {
        details = details.child(kv_row("Target", unique_resources.join(", "), p));
    }
    if !req.message.is_empty() {
        details = details.child(
            text(req.message.clone())
                .font(BODY_SM)
                .color(p.muted)
                .wrap(),
        );
    }
    for (k, v) in &req.arguments {
        details = details.child(kv_row(k, v.clone(), p));
    }
    if !unique_resources.is_empty() || !req.message.is_empty() || !req.arguments.is_empty() {
        card = card.child(details);
    }

    let note = match req.reply {
        permissions::ReplyState::Sending => Some(("Sending decision…", p.muted)),
        permissions::ReplyState::Failed(msg) => Some((msg, p.danger)),
        permissions::ReplyState::Idle => None,
    };
    let can_reply = online && !req.is_sending();
    let allow_id = req.id.clone();
    let deny_id = req.id.clone();
    let mut deny = action_btn("permission-deny", "Deny", false, can_reply, p);
    let mut allow = action_btn("permission-allow-once", "Allow once", true, can_reply, p);
    if can_reply {
        deny = deny.on_press(move |s: &mut Workbench, _: &mut Tx| {
            if let Some(live) = &mut s.live {
                live.decide_permission(deny_id.clone(), "reject");
            }
        });
        allow = allow.on_press(move |s: &mut Workbench, _: &mut Tx| {
            if let Some(live) = &mut s.live {
                live.decide_permission(allow_id.clone(), "once");
            }
        });
    }
    let footer = row()
        .w_full()
        .pt(2.0)
        .gap(8.0)
        .center_y()
        .children(note.map(|(msg, color)| text(msg).font(CAPTION).color(color)))
        .child(spacer())
        .child(deny)
        .child(allow);
    Some(card.child(footer))
}

fn kv_row(key: &str, value: String, p: &Pal) -> El {
    row()
        .w_full()
        .gap(10.0)
        .items_start()
        .child(
            text(key.to_owned())
                .font(CAPTION)
                .color(p.faint)
                .w(76.0)
                .shrink(),
        )
        .child(
            text(value)
                .font(MONO_SM)
                .color(p.text)
                .wrap()
                .grow(1.0)
                .shrink()
                .min_w(0.0),
        )
}

fn plan_panel(live: &Sessions, turn: &turn::Turn, p: &Pal) -> El {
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
        let len = entry.tasks.len();
        for (idx, task) in entry.tasks.iter().enumerate() {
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
                let up_vid = entry.view_id.clone();
                let down_vid = entry.view_id.clone();
                let mut up = row()
                    .key(format!("plan-{}-up-{}", entry.view_id, task.id))
                    .size(26.0, 26.0)
                    .radius(6.0)
                    .fill(if idx > 0 {
                        p.layer2
                    } else {
                        Color::TRANSPARENT
                    })
                    .border(0.5, if idx > 0 { p.border } else { p.border_muted })
                    .center()
                    .child(
                        text("↑")
                            .font(BODY_SM)
                            .color(if idx > 0 { p.text } else { p.faint }),
                    );
                if idx > 0 {
                    up = up
                        .hover(p.hover)
                        .on_press(move |s: &mut Workbench, _: &mut Tx| {
                            if let Some(live) = &mut s.live {
                                live.move_plan_task(&up_vid, idx, -1);
                            }
                        });
                }
                let mut down = row()
                    .key(format!("plan-{}-down-{}", entry.view_id, task.id))
                    .size(26.0, 26.0)
                    .radius(6.0)
                    .fill(if idx + 1 < len {
                        p.layer2
                    } else {
                        Color::TRANSPARENT
                    })
                    .border(
                        0.5,
                        if idx + 1 < len {
                            p.border
                        } else {
                            p.border_muted
                        },
                    )
                    .center()
                    .child(text("↓").font(BODY_SM).color(if idx + 1 < len {
                        p.text
                    } else {
                        p.faint
                    }));
                if idx + 1 < len {
                    down = down
                        .hover(p.hover)
                        .on_press(move |s: &mut Workbench, _: &mut Tx| {
                            if let Some(live) = &mut s.live {
                                live.move_plan_task(&down_vid, idx, 1);
                            }
                        });
                }
                item = item.child(row().gap(4.0).child(up).child(down));
            }
            list = list.child(item);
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

fn tools_panel(live: &Sessions, turn: &turn::Turn, p: &Pal) -> El {
    let mut panel = col()
        .key("tools-panel")
        .w_full()
        .max_h(220.0)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .padding(10.0)
        .gap(2.0)
        .fill(p.layer1)
        .border(1.0, p.border)
        .radius(12.0);
    if turn.tools.is_empty() {
        return panel.child(
            text("No tool calls in this session")
                .font(CAPTION)
                .color(p.muted)
                .padding(4.0),
        );
    }
    for (idx, tool) in turn.tools.iter().enumerate() {
        let open = live.expanded_tools.contains(&tool.id);
        let toggle_id = tool.id.clone();
        let mut entry = col()
            .key(format!("tool-entry-{}", tool.id))
            .w_full()
            .py(6.0)
            .px(4.0)
            .gap(6.0);
        if idx > 0 {
            entry = entry.border_sides([1.0, 0.0, 0.0, 0.0], p.border_muted);
        }
        entry = entry.child(
            col()
                .key(format!("tool-toggle-{}", tool.id))
                .w_full()
                .padding(4.0)
                .radius(6.0)
                .hover(p.hover)
                .gap(2.0)
                .on_press(move |s: &mut Workbench, _: &mut Tx| {
                    if let Some(live) = &mut s.live
                        && !live.expanded_tools.remove(&toggle_id)
                    {
                        live.expanded_tools.insert(toggle_id.clone());
                    }
                })
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(
                            text(if open { "▾" } else { "▸" })
                                .font(CAPTION)
                                .color(p.faint),
                        )
                        .child(
                            text(tool.display_name())
                                .font(MONO_SM)
                                .color(p.text)
                                .truncate()
                                .shrink()
                                .min_w(0.0),
                        )
                        .child(spacer())
                        .child(pill(
                            tool.status.clone(),
                            p.muted,
                            p.bg_deep,
                            p.border_muted,
                        ))
                        .child(text(tool.elapsed_label()).font(TABULAR_SM).color(p.faint)),
                )
                .children((!tool.summary.is_empty()).then(|| {
                    text(tool.summary.clone())
                        .font(CAPTION)
                        .color(p.muted)
                        .pl(14.0)
                        .truncate()
                })),
        );
        if open {
            let mut body_box = col()
                .w_full()
                .padding(8.0)
                .gap(4.0)
                .fill(p.bg_deep)
                .border(0.5, p.border_muted)
                .radius(8.0);
            if !tool.output.is_empty() {
                let mut body = tool.output.clone();
                if tool.truncated {
                    body.push_str(&format!(
                        "\n… (truncated, {} bytes total)",
                        tool.output_bytes
                    ));
                }
                body_box = body_box.child(text(body).font(MONO_SM).color(p.text).wrap());
            }
            for raw in &tool.unsupported {
                body_box = body_box.child(text(raw.clone()).font(MONO_SM).color(p.muted).wrap());
            }
            if tool.output.is_empty() && tool.unsupported.is_empty() {
                body_box = body_box.child(text("(no output)").font(CAPTION).color(p.faint));
            }
            entry = entry.child(body_box);
        }
        panel = panel.child(entry);
    }
    panel
}

pub fn bottom_lane(s: &Workbench, live: &Sessions, p: &Pal) -> El {
    let turn = live.turn();
    let phase = turn.map_or(&turn::Phase::Idle, |t| &t.phase);
    let count = turn.map_or(0, |t| t.permissions.len());
    let tool_count = turn.map_or(0, |t| t.tools.len());
    let has_plan = turn.is_some_and(|t| t.plans.has_any());

    let mut bar = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .px(2.0)
        .child(dot(phase_dot_color(phase, p), 6.0))
        .child(text(phase.label()).font(CAPTION).color(p.muted));
    if count > 0 {
        let label = if count == 1 {
            "1 pending permission".into()
        } else {
            format!("{count} pending permissions")
        };
        bar = bar.child(pill(label, p.warning, p.layer1, p.warning.alpha(0.35)));
    }
    bar = bar.child(spacer());
    if has_plan {
        bar = bar.child(
            subtle_chip_btn(
                "plan-toggle",
                if live.show_plan {
                    "Hide plan"
                } else {
                    "Show plan"
                }
                .into(),
                live.show_plan,
                p,
            )
            .on_press(|s: &mut Workbench, _: &mut Tx| {
                if let Some(live) = &mut s.live {
                    live.show_plan = !live.show_plan;
                }
            }),
        );
    }
    if tool_count > 0 || live.show_tools {
        let label = if live.show_tools {
            format!("Hide tools ({tool_count})")
        } else {
            format!("Tools ({tool_count})")
        };
        bar = bar.child(
            subtle_chip_btn("tools-toggle", label, live.show_tools, p).on_press(
                |s: &mut Workbench, _: &mut Tx| {
                    if let Some(live) = &mut s.live {
                        live.show_tools = !live.show_tools;
                    }
                },
            ),
        );
    }
    if *phase == turn::Phase::Retry {
        bar = bar.child(
            subtle_chip_btn("retry-prompt", "Retry prompt".into(), false, p).on_press(
                |s: &mut Workbench, _: &mut Tx| {
                    if let Some(live) = &mut s.live {
                        live.retry_prompt();
                    }
                },
            ),
        );
    }
    if *phase == turn::Phase::Running {
        bar = bar.child(
            subtle_chip_btn("stop-run", "Stop".into(), false, p).on_press(
                |s: &mut Workbench, _: &mut Tx| {
                    if let Some(live) = &mut s.live {
                        live.stop();
                    }
                },
            ),
        );
    }

    let hint = turn.and_then(|t| {
        t.model_error.or_else(|| {
            (!t.switching && !t.model_ready())
                .then_some("Model unavailable · Select an accessible model")
        })
    });

    // Align cards and status bar to the exact width of `session_view::composer::dock`.
    let inner_w = session_view::style::dock_w() - 2.0 * DOCK_SIDE;
    let stack = col()
        .w_full()
        .max_w(inner_w)
        .gap(8.0)
        .children(turn.and_then(|t| permission_card(live.online, t, p)))
        .children(turn.and_then(|t| t.permissions.notice).map(|msg| {
            row()
                .key("permission-notice")
                .w_full()
                .px(12.0)
                .py(7.0)
                .radius(8.0)
                .fill(p.layer1)
                .border(0.5, p.border_muted)
                .child(text(msg).font(CAPTION).color(p.muted))
        }))
        .children(
            (live.show_plan && has_plan)
                .then(|| turn.map(|t| plan_panel(live, t, p)))
                .flatten(),
        )
        .children(
            live.show_tools
                .then(|| turn.map(|t| tools_panel(live, t, p)))
                .flatten(),
        )
        .children(hint.map(|msg| {
            row()
                .w_full()
                .px(12.0)
                .py(7.0)
                .radius(8.0)
                .fill(p.layer1)
                .border(0.5, p.danger.alpha(0.35))
                .child(text(msg).font(CAPTION).color(p.text))
        }))
        .child(bar);

    col()
        .w_full()
        .center()
        .child(col().w_full().px(DOCK_SIDE).pb(6.0).center().child(stack))
        .child(session_view::composer::dock(s, p))
}
