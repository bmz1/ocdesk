use super::{card, input_box, offline_note, setting_row};
use crate::Workbench;
use crate::connection::same_dir;
use crate::ui::{action_btn, pill, subtle_chip_btn};
use rune::{El, Tx, col, row};
use session_view::palette::Pal;

const PROJECT_COLORS: &[(&str, &str)] = &[
    ("Slate", "#64748b"),
    ("Blue", "#3b82f6"),
    ("Green", "#22c55e"),
    ("Amber", "#f59e0b"),
    ("Purple", "#a855f7"),
];

pub(super) fn project_section(s: &Workbench, p: &Pal) -> El {
    let Some(live) = &s.live else {
        return offline_note(
            "Connect to an OpenCode 2.x server to manage project settings.",
            p,
        );
    };
    let Some(proj) = live
        .index
        .projects
        .iter()
        .find(|pr| pr.id == live.project())
    else {
        return offline_note("Select a project to edit its metadata and worktrees.", p);
    };
    let st = &s.settings;
    let mut color_row = row().gap(6.0);
    for (label, hex) in PROJECT_COLORS {
        let active = proj.icon_color.eq_ignore_ascii_case(hex);
        let hex_owned = (*hex).to_owned();
        color_row = color_row.child(
            subtle_chip_btn(format!("proj-color-{label}"), (*label).into(), active, p).on_press(
                move |s: &mut Workbench, _: &mut Tx| {
                    s.save_project_patch(None, None, Some(hex_owned.clone()));
                },
            ),
        );
    }

    let mut dir_rows = vec![setting_row(
        "Canonical directory",
        proj.directory.clone(),
        row()
            .gap(6.0)
            .child(
                subtle_chip_btn("proj-open-dir", "Open".into(), false, p).on_press({
                    let path = proj.directory.clone();
                    move |_: &mut Workbench, tx: &mut Tx| {
                        let _ = tx.open_path(&path);
                    }
                }),
            )
            .child(
                action_btn(
                    "worktree-refresh",
                    "Refresh worktrees",
                    false,
                    live.online && !st.busy,
                    p,
                )
                .on_press(|s: &mut Workbench, _: &mut Tx| s.refresh_project_worktrees()),
            ),
        p,
    )];
    let active_dir = live.directory();
    let mut all_dirs = proj.directories.clone();
    for wt in &st.data.worktrees {
        if !all_dirs.iter().any(|d| same_dir(d, wt)) {
            all_dirs.push(wt.clone());
        }
    }
    for dir in all_dirs {
        let is_active = same_dir(&dir, active_dir);
        let is_canonical = same_dir(&dir, &proj.directory);
        let dir_clone = dir.clone();
        let dir_rm = dir.clone();
        let pid = proj.id.clone();
        dir_rows.push(setting_row(
            dir.clone(),
            "Click Use to scope sidebar sessions and New session to this directory.",
            row()
                .gap(6.0)
                .child(
                    subtle_chip_btn(
                        format!("use-dir-{dir}"),
                        if is_active {
                            "Active".into()
                        } else {
                            "Use".into()
                        },
                        is_active,
                        p,
                    )
                    .on_press(move |s: &mut Workbench, _: &mut Tx| {
                        s.choose_directory(&pid, &dir_clone);
                    }),
                )
                .children((!is_canonical).then(|| {
                    subtle_chip_btn(format!("rm-dir-{dir}"), "Remove".into(), false, p).on_press(
                        move |s: &mut Workbench, _: &mut Tx| {
                            s.remove_project_worktree(dir_rm.clone());
                        },
                    )
                })),
            p,
        ));
    }
    dir_rows.push(setting_row(
        "Create worktree",
        "POST /api/worktree · Optional branch and worktree name.",
        row()
            .gap(6.0)
            .child(input_box(&st.worktree_branch, "wt-branch-input", p, |s| {
                &mut s.settings.worktree_branch
            }))
            .child(
                action_btn("wt-create", "Create", true, live.online && !st.busy, p)
                    .on_press(|s: &mut Workbench, _: &mut Tx| s.create_project_worktree()),
            ),
        p,
    ));

    col()
        .w_full()
        .gap(16.0)
        .child(card(
            "Project Metadata",
            vec![
                setting_row(
                    "Project name",
                    "PATCH /api/project/{projectID}",
                    row()
                        .gap(8.0)
                        .child(input_box(&st.project_name, "project-name-input", p, |s| {
                            &mut s.settings.project_name
                        }))
                        .child(
                            action_btn(
                                "project-name-save",
                                "Save",
                                true,
                                live.online && !st.busy,
                                p,
                            )
                            .on_press(
                                |s: &mut Workbench, _: &mut Tx| {
                                    let val = s.settings.project_name.text.trim().to_owned();
                                    if !val.is_empty() {
                                        s.save_project_patch(Some(val), None, None);
                                    }
                                },
                            ),
                        ),
                    p,
                ),
                setting_row(
                    "Worktree start command",
                    "commands.start executed when creating a new worktree.",
                    row()
                        .gap(8.0)
                        .child(input_box(
                            &st.project_start_cmd,
                            "project-start-input",
                            p,
                            |s| &mut s.settings.project_start_cmd,
                        ))
                        .child(
                            action_btn(
                                "project-start-save",
                                "Save",
                                false,
                                live.online && !st.busy,
                                p,
                            )
                            .on_press(
                                |s: &mut Workbench, _: &mut Tx| {
                                    let val = s.settings.project_start_cmd.text.to_string();
                                    s.save_project_patch(None, Some(val), None);
                                },
                            ),
                        ),
                    p,
                ),
                setting_row(
                    "Icon color",
                    "Accent color stored in project metadata.",
                    color_row,
                    p,
                ),
            ],
            p,
        ))
        .child(card("Scoped Directories & Worktrees", dir_rows, p))
}

pub(super) fn session_section(s: &Workbench, p: &Pal) -> El {
    let Some(live) = &s.live else {
        return offline_note(
            "Connect to an OpenCode 2.x server to edit session settings.",
            p,
        );
    };
    if live.session().is_empty() {
        return offline_note(
            "Select a session in the sidebar to rename or archive it.",
            p,
        );
    }
    let st = &s.settings;
    let dir = live.directory();
    card(
        "Active Session",
        vec![
            setting_row(
                "Session title",
                format!("PATCH /api/session/{}", live.session()),
                row()
                    .gap(8.0)
                    .child(input_box(
                        &st.session_title,
                        "session-title-input",
                        p,
                        |s| &mut s.settings.session_title,
                    ))
                    .child(
                        action_btn(
                            "session-title-save",
                            "Save",
                            true,
                            live.online && !st.busy,
                            p,
                        )
                        .on_press(|s: &mut Workbench, _: &mut Tx| {
                            let title = s.settings.session_title.text.trim().to_owned();
                            if !title.is_empty() {
                                s.rename_active_session(title);
                            }
                        }),
                    ),
                p,
            ),
            setting_row(
                "Directory scope",
                if dir.is_empty() {
                    "No directory reported"
                } else {
                    dir
                },
                pill("Scoped".into(), p.muted, p.bg_deep, p.border_muted),
                p,
            ),
            setting_row(
                "Session actions",
                "Fork creates a new branch session; Compact summarizes older context.",
                row()
                    .gap(6.0)
                    .child(
                        action_btn("session-fork", "Fork", false, live.online && !st.busy, p)
                            .on_press(|s: &mut Workbench, _: &mut Tx| {
                                if let Some(live) = &mut s.live {
                                    live.fork();
                                }
                            }),
                    )
                    .child(
                        action_btn(
                            "session-compact",
                            "Compact",
                            false,
                            live.online && !st.busy,
                            p,
                        )
                        .on_press(|s: &mut Workbench, _: &mut Tx| {
                            if let Some(live) = &mut s.live {
                                live.compact();
                            }
                        }),
                    ),
                p,
            ),
            setting_row(
                "Archive session",
                "Archives the active session and removes it from the unarchived sidebar list.",
                action_btn(
                    "session-archive",
                    "Archive",
                    false,
                    live.online && !st.busy,
                    p,
                )
                .on_press(|s: &mut Workbench, _: &mut Tx| s.archive_active_session()),
                p,
            ),
        ],
        p,
    )
}

pub(super) fn usage_section(s: &Workbench, p: &Pal) -> El {
    if s.live.is_none() {
        return offline_note(
            "Connect to an OpenCode 2.x server to view usage stats and budgets.",
            p,
        );
    }
    let Some(u) = &s.settings.data.usage else {
        return offline_note(
            if s.settings.loading {
                "Loading usage statistics…"
            } else {
                "Usage endpoints unavailable on this server."
            },
            p,
        );
    };
    let mut rows = vec![
        setting_row(
            "Prompts",
            "GET /api/experimental/session/stats",
            pill(u.prompts.to_string(), p.text, p.bg_deep, p.border_muted),
            p,
        ),
        setting_row(
            "Active days",
            "Days with recorded session activity",
            pill(u.active_days.to_string(), p.text, p.bg_deep, p.border_muted),
            p,
        ),
    ];
    if let Some(cost) = u.cost_usd {
        rows.push(setting_row(
            "Estimated cost",
            "Reported by server session stats",
            pill(format!("${cost:.4}"), p.text, p.bg_deep, p.border_muted),
            p,
        ));
    }
    let mut out = col()
        .w_full()
        .gap(16.0)
        .child(card("Session Activity", rows, p));
    if !u.budgets.is_empty() {
        let mut b_rows = Vec::new();
        if let Some(ws) = &u.workspace_name {
            b_rows.push(setting_row(
                "Workspace",
                "GET /api/experimental/usage/limits",
                pill(ws.clone(), p.muted, p.bg_deep, p.border_muted),
                p,
            ));
        }
        for (name, val) in &u.budgets {
            b_rows.push(setting_row(
                name.clone(),
                "Reported workspace budget",
                pill(val.clone(), p.text, p.bg_deep, p.border_muted),
                p,
            ));
        }
        out = out.child(card("Budgets", b_rows, p));
    }
    out
}
