mod automations;
mod composer_popovers;
mod inspector;
mod model_picker;
mod permission;
mod plan;
mod review;
mod settings;
mod sidebar;
mod tools;

pub use automations::automations_modal;
pub use composer_popovers::{agent_picker_chip, attachment_chips};
pub use inspector::inspector_panel;
pub use model_picker::model_picker_chip;
pub use settings::settings_modal;
pub use sidebar::{fixture_sidebar, sidebar};

use crate::{Workbench, sessions::Sessions, turn};
use rune::{Color, El, TextStyle, Tx, col, el, row, spacer, text};
use session_view::palette::Pal;

pub const TITLEBAR_H: f32 = 44.0;
const DOCK_SIDE: f32 = 12.0;

pub(super) const BODY_SM: TextStyle = TextStyle::new(12.5, 440.0).lh(18.0);
pub(super) const BODY_SM_MED: TextStyle = TextStyle::new(12.5, 560.0).lh(18.0);
pub(super) const CAPTION: TextStyle = TextStyle::new(11.0, 440.0).lh(15.0);
pub(super) const MONO_SM: TextStyle = TextStyle::new(11.5, 440.0).mono().lh(16.0);
pub(super) const TABULAR_SM: TextStyle = TextStyle::new(11.0, 500.0).features("\"tnum\"");
const HEADER_TITLE: TextStyle = TextStyle::new(13.5, 580.0).tracking(-0.1);
const KBD: TextStyle = TextStyle::new(10.0, 500.0).mono().lh(13.0);

pub(super) fn dot(color: Color, size: f32) -> El {
    el().w(size).h(size).radius(size * 0.5).fill(color)
}

pub(super) fn kbd(label: &'static str, p: &Pal) -> El {
    row()
        .px(5.0)
        .py(1.5)
        .radius(4.0)
        .fill(p.layer1)
        .border(0.5, p.border_muted)
        .center()
        .child(text(label).font(KBD).color(p.faint))
}

pub(super) fn pill(label: String, fg: Color, bg: Color, border: Color) -> El {
    row()
        .px(7.0)
        .py(2.0)
        .radius(999.0)
        .fill(bg)
        .border(0.5, border)
        .center_y()
        .child(text(label).font(CAPTION).color(fg))
}

pub(super) fn action_btn(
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

pub(super) fn subtle_chip_btn(key: impl Into<String>, label: String, active: bool, p: &Pal) -> El {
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

pub(super) fn status_dot_color(live: &Sessions, p: &Pal) -> Color {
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

pub fn top_header(s: &Workbench, live: Option<&Sessions>, p: &Pal) -> El {
    let header = row()
        .key("workspace-header")
        .w_full()
        .h(TITLEBAR_H)
        .px(18.0)
        .gap(8.0)
        .center_y()
        .window_drag()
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
        .chain(live.archived_sessions.iter())
        .find(|s| s.id == live.session())
        .map(|s| s.title.clone());
    let project_title = live
        .index
        .projects
        .iter()
        .find(|pr| pr.id == live.project())
        .map(|pr| pr.title.clone());
    let has_dir = !live.directory().is_empty();
    let has_session = !live.session().is_empty();
    let has_parent = s.inspector.parent_session.is_some();
    header
        .children(has_parent.then(|| {
            subtle_chip_btn("back-parent", "← Parent".into(), false, p)
                .on_press(|s: &mut Workbench, _: &mut Tx| s.return_to_parent_session())
        }))
        .children(session_title.map(|title| {
            text(title)
                .font(HEADER_TITLE)
                .color(p.text)
                .truncate()
                .shrink()
                .min_w(0.0)
        }))
        .children(project_title.map(|name| pill(name, p.muted, p.layer1, p.border_muted)))
        .child(spacer())
        .children(has_dir.then(|| {
            subtle_chip_btn("open-dir", "Open".into(), false, p).on_press(
                |s: &mut Workbench, tx: &mut Tx| {
                    if let Some(live) = &s.live {
                        let _ = tx.open_path(live.directory());
                    }
                },
            )
        }))
        .children(has_session.then(|| {
            subtle_chip_btn("fork-session", "Fork".into(), false, p).on_press(
                |s: &mut Workbench, _: &mut Tx| {
                    if let Some(live) = &mut s.live {
                        live.fork();
                    }
                },
            )
        }))
        .children(has_session.then(|| {
            subtle_chip_btn("compact-session", "Compact".into(), false, p).on_press(
                |s: &mut Workbench, _: &mut Tx| {
                    if let Some(live) = &mut s.live {
                        live.compact();
                    }
                },
            )
        }))
        .child(
            subtle_chip_btn("inspector-toggle", "Inspector".into(), s.review.open, p)
                .on_press(|s: &mut Workbench, _: &mut Tx| s.toggle_review()),
        )
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(dot(status_dot_color(live, p), 6.0))
                .child(text(live.status).font(CAPTION).color(p.muted)),
        )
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
        let label = if live.show_plan {
            "Hide plan"
        } else {
            "Show plan"
        };
        bar = bar.child(
            subtle_chip_btn("plan-toggle", label.into(), live.show_plan, p).on_press(
                |s: &mut Workbench, _: &mut Tx| {
                    if let Some(live) = &mut s.live {
                        live.show_plan = !live.show_plan;
                    }
                },
            ),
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
    let slash_popup = crate::composer_extras::active_slash_query(s.drafts.text())
        .and_then(|q| composer_popovers::slash_popover(s, q, p));
    let mention_popup = slash_popup
        .is_none()
        .then(|| composer_popovers::mention_popover(s, p))
        .flatten();
    let stack = col()
        .w_full()
        .max_w(inner_w)
        .gap(8.0)
        .children(turn.and_then(|t| permission::permission_card(live.online, t, p)))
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
                .then(|| turn.map(|t| plan::plan_panel(live, t, p)))
                .flatten(),
        )
        .children(
            live.show_tools
                .then(|| turn.map(|t| tools::tools_panel(live, t, p)))
                .flatten(),
        )
        .children(slash_popup)
        .children(mention_popup)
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
        .children((live.show_models || s.extras.show_agents).then(|| {
            let show_models = live.show_models;
            col()
                .key("composer-popover-layer")
                .w_full()
                .h(0.0)
                .px(DOCK_SIDE)
                .center()
                .child(
                    col()
                        .w_full()
                        .max_w(session_view::style::dock_w())
                        .h(0.0)
                        .children(if show_models {
                            live.turn().map(|t| {
                                model_picker::model_popover(t, p).pin(
                                    Some(38.0),
                                    None,
                                    None,
                                    Some(56.0),
                                )
                            })
                        } else {
                            Some(composer_popovers::agent_popover(s, live, p).pin(
                                Some(120.0),
                                None,
                                None,
                                Some(56.0),
                            ))
                        }),
                )
        }))
}
