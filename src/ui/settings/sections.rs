use super::{card, input_box, offline_note, setting_row};
use crate::Workbench;
use crate::ui::{action_btn, kbd, pill, subtle_chip_btn};
use rune::{El, Tx, col, row, spacer};
use session_view::palette::Pal;

pub(super) fn general_section(s: &Workbench, p: &Pal) -> El {
    let prefs = &s.prefs;
    let theme_controls = row().gap(6.0).children(
        [
            ("System", crate::prefs::ThemeMode::System),
            ("Dark", crate::prefs::ThemeMode::Dark),
            ("Light", crate::prefs::ThemeMode::Light),
        ]
        .into_iter()
        .map(|(label, mode)| {
            subtle_chip_btn(
                format!("pref-theme-{label}"),
                label.into(),
                prefs.theme == mode,
                p,
            )
            .on_press(move |s: &mut Workbench, _: &mut Tx| s.set_theme_pref(mode))
        }),
    );
    let send_controls = row()
        .gap(6.0)
        .child(
            subtle_chip_btn(
                "pref-send-enter",
                "Enter".into(),
                !prefs.send_on_cmd_enter,
                p,
            )
            .on_press(|s: &mut Workbench, _: &mut Tx| s.set_send_on_cmd_enter(false)),
        )
        .child(
            subtle_chip_btn(
                "pref-send-cmd-enter",
                "⌘Enter".into(),
                prefs.send_on_cmd_enter,
                p,
            )
            .on_press(|s: &mut Workbench, _: &mut Tx| s.set_send_on_cmd_enter(true)),
        );
    let app_card = card(
        "Application (Local preferences)",
        vec![
            setting_row(
                "Appearance",
                "Override system appearance locally in ~/.config/ocdesk/prefs.json.",
                theme_controls,
                p,
            ),
            setting_row(
                "Send message",
                "Choose whether Enter or ⌘Enter submits the composer.",
                send_controls,
                p,
            ),
            setting_row(
                "Prevent sleep",
                "Hold a macOS system sleep assertion while ocdesk is open.",
                subtle_chip_btn(
                    "pref-prevent-sleep",
                    if prefs.prevent_sleep { "On" } else { "Off" }.into(),
                    prefs.prevent_sleep,
                    p,
                )
                .on_press(|s: &mut Workbench, _: &mut Tx| s.toggle_prevent_sleep()),
                p,
            ),
            setting_row(
                "Keep in menu bar",
                "Show a native macOS status bar icon (rune::Tray).",
                subtle_chip_btn(
                    "pref-tray",
                    if prefs.menu_bar_tray { "On" } else { "Off" }.into(),
                    prefs.menu_bar_tray,
                    p,
                )
                .on_press(|s: &mut Workbench, _: &mut Tx| s.toggle_menu_bar_tray()),
                p,
            ),
            setting_row(
                "Notifications",
                "macOS UNUserNotificationCenter requires a bundled .app with a bundle ID (M5).",
                pill("Pending .app".into(), p.muted, p.bg_deep, p.border_muted),
                p,
            ),
        ],
        p,
    );

    let Some(live) = &s.live else {
        return col().w_full().gap(16.0).child(app_card).child(offline_note(
            "Connect to an OpenCode 2.x server to inspect or update server settings.",
            p,
        ));
    };
    let st = &s.settings;
    let current_shell = st.data.config.shell.as_deref().unwrap_or("System default");
    let mut shell_controls = row().gap(6.0).flex_wrap().child(
        subtle_chip_btn(
            "shell-default",
            "Default".into(),
            st.data.config.shell.is_none(),
            p,
        )
        .on_press(|s: &mut Workbench, _: &mut Tx| s.set_server_shell(None)),
    );
    for sh in st.data.shells.iter().filter(|sh| sh.acceptable).take(5) {
        let path = sh.path.clone();
        let active = st.data.config.shell.as_deref() == Some(path.as_str());
        shell_controls = shell_controls.child(
            subtle_chip_btn(format!("shell-{}", sh.name), sh.name.clone(), active, p).on_press(
                move |s: &mut Workbench, _: &mut Tx| s.set_server_shell(Some(path.clone())),
            ),
        );
    }

    let mut out = col().w_full().gap(16.0).child(app_card).child(card(
        "Execution",
        vec![
            setting_row(
                "Default shell",
                format!("PATCH /api/experimental/config · Active: {current_shell}"),
                shell_controls,
                p,
            ),
            setting_row(
                "Reload configuration",
                "POST /api/location/reload · Rebuilds loaded locations. Pending permissions and forms are cancelled.",
                action_btn(
                    "settings-reload",
                    if st.busy { "Reloading…" } else { "Reload" },
                    false,
                    live.online && !st.busy,
                    p,
                )
                .on_press(|s: &mut Workbench, _: &mut Tx| s.reload_server_config()),
                p,
            ),
        ],
        p,
    ));

    let mut ro_rows = Vec::new();
    for (label, value) in &st.data.config.flags {
        ro_rows.push(setting_row(
            *label,
            "Read-only in OpenCode 2.2.6 HTTP API (edit opencode.json / config files).",
            pill(value.clone(), p.text, p.bg_deep, p.border_muted),
            p,
        ));
    }
    if ro_rows.is_empty() {
        ro_rows.push(setting_row(
            if st.loading {
                "Loading config…"
            } else {
                "No extra scalar flags"
            },
            "OpenCode 2.2.6 only allows mutating `shell` via PATCH /api/experimental/config.",
            pill("File-managed".into(), p.muted, p.bg_deep, p.border_muted),
            p,
        ));
    }
    out = out.child(card("Configuration Flags (Read-only)", ro_rows, p));

    if !st.data.config.sources.is_empty() {
        let source_rows = st
            .data
            .config
            .sources
            .iter()
            .map(|path| {
                setting_row(
                    path.clone(),
                    "Discovery source from GET /api/config",
                    pill("Document".into(), p.muted, p.bg_deep, p.border_muted),
                    p,
                )
            })
            .collect();
        out = out.child(card("Config Sources", source_rows, p));
    }
    out
}

pub(super) fn shortcuts_section(p: &Pal) -> El {
    let entries = [
        (
            "New session",
            "Create a session in the active project directory.",
            "⌘N",
        ),
        (
            "Search sessions",
            "Filter sessions inside the active directory.",
            "⌘K",
        ),
        ("Switch model", "Open the session model selector.", "⌘M"),
        (
            "Focus composer",
            "Jump cursor to the message composer.",
            "⌘L",
        ),
        ("Settings", "Open or close this settings dialog.", "⌘,"),
        (
            "Dismiss",
            "Close overlays, menus, search, or settings.",
            "Esc",
        ),
    ];
    let rows = entries
        .into_iter()
        .map(|(t, d, k)| setting_row(t, d, kbd(k, p), p))
        .collect();
    card("Keyboard Shortcuts", rows, p)
}

pub(super) fn models_agents_section(s: &Workbench, p: &Pal) -> El {
    if s.live.is_none() {
        return offline_note(
            "Connect to an OpenCode 2.x server to inspect providers and agents.",
            p,
        );
    }
    let st = &s.settings;
    let model_count = s
        .live
        .as_ref()
        .and_then(|l| l.turn())
        .map_or(0, |t| t.catalog.choices.len());
    let mut provider_rows: Vec<El> = st
        .data
        .providers
        .iter()
        .map(|pr| {
            setting_row(
                pr.name.clone(),
                format!("{} · Secret settings omitted", pr.id),
                pill(pr.activation.clone(), p.text, p.bg_deep, p.border_muted),
                p,
            )
        })
        .collect();
    if provider_rows.is_empty() {
        provider_rows.push(setting_row(
            if st.loading {
                "Loading providers…"
            } else {
                "No providers reported"
            },
            "GET /api/provider (non-secret metadata only)",
            pill(
                format!("{model_count} models"),
                p.muted,
                p.bg_deep,
                p.border_muted,
            ),
            p,
        ));
    }

    let mut agent_rows: Vec<El> = st
        .data
        .agents
        .iter()
        .map(|ag| {
            setting_row(
                ag.name.clone(),
                if ag.description.is_empty() {
                    format!("Agent ID: {}", ag.id)
                } else {
                    ag.description.clone()
                },
                pill(ag.mode.clone(), p.muted, p.bg_deep, p.border_muted),
                p,
            )
        })
        .collect();
    if agent_rows.is_empty() {
        agent_rows.push(setting_row(
            if st.loading {
                "Loading agents…"
            } else {
                "No visible agents"
            },
            "GET /api/agent for the active directory",
            pill("Read only".into(), p.muted, p.bg_deep, p.border_muted),
            p,
        ));
    }
    col()
        .w_full()
        .gap(16.0)
        .child(card(
            &format!("Providers ({model_count} accessible chat models)"),
            provider_rows,
            p,
        ))
        .child(card("Agents", agent_rows, p))
}

pub(super) fn permissions_section(s: &Workbench, p: &Pal) -> El {
    let Some(live) = &s.live else {
        return offline_note(
            "Connect to an OpenCode 2.x server to inspect saved permissions.",
            p,
        );
    };
    let st = &s.settings;
    let mut rows = Vec::new();
    for perm in &st.data.saved_permissions {
        let id = perm.id.clone();
        let pid = perm.project_id.clone();
        if st.editing_perm_id.as_deref() == Some(perm.id.as_str()) {
            rows.push(
                col()
                    .w_full()
                    .px(14.0)
                    .py(12.0)
                    .gap(8.0)
                    .child(
                        row()
                            .w_full()
                            .gap(8.0)
                            .child(input_box(&st.perm_action, "perm-action-input", p, |s| {
                                &mut s.settings.perm_action
                            }))
                            .child(input_box(
                                &st.perm_resource,
                                "perm-resource-input",
                                p,
                                |s| &mut s.settings.perm_resource,
                            )),
                    )
                    .child(
                        row()
                            .w_full()
                            .gap(8.0)
                            .child(spacer())
                            .child(
                                action_btn("perm-cancel", "Cancel", false, true, p).on_press(
                                    |s: &mut Workbench, _: &mut Tx| {
                                        s.settings.editing_perm_id = None
                                    },
                                ),
                            )
                            .child(
                                action_btn("perm-save", "Save", true, live.online && !st.busy, p)
                                    .on_press(move |s: &mut Workbench, _: &mut Tx| {
                                        s.save_edited_permission(id.clone(), pid.clone());
                                    }),
                            ),
                    ),
            );
        } else {
            let edit_id = perm.id.clone();
            let edit_act = perm.action.clone();
            let edit_res = perm.resource.clone();
            let del_id = perm.id.clone();
            rows.push(setting_row(
                perm.action.clone(),
                format!("Resource: {}", perm.resource),
                row()
                    .gap(6.0)
                    .child(
                        subtle_chip_btn(format!("perm-edit-{edit_id}"), "Edit".into(), false, p)
                            .on_press(move |s: &mut Workbench, _: &mut Tx| {
                                s.settings.editing_perm_id = Some(edit_id.clone());
                                s.settings.perm_action = rune::TextEdit::new(&edit_act);
                                s.settings.perm_resource = rune::TextEdit::new(&edit_res);
                            }),
                    )
                    .child(
                        subtle_chip_btn(format!("perm-del-{del_id}"), "Remove".into(), false, p)
                            .on_press(move |s: &mut Workbench, _: &mut Tx| {
                                s.remove_saved_permission(del_id.clone());
                            }),
                    ),
                p,
            ));
        }
    }
    if rows.is_empty() {
        rows.push(setting_row(
            if st.loading {
                "Loading saved permissions…"
            } else {
                "No saved permissions"
            },
            "GET /api/permission/saved · Live prompts in ocdesk only support Allow once / Deny.",
            pill(
                "Scoped to project".into(),
                p.muted,
                p.bg_deep,
                p.border_muted,
            ),
            p,
        ));
    }
    card("Saved Permissions", rows, p)
}

pub(super) fn mcp_plugins_section(s: &Workbench, p: &Pal) -> El {
    let Some(live) = &s.live else {
        return offline_note(
            "Connect to an OpenCode 2.x server to manage MCP servers and plugins.",
            p,
        );
    };
    let st = &s.settings;
    let mut mcp_rows = Vec::new();
    for srv in &st.data.mcp_servers {
        let name_c = srv.name.clone();
        let name_r = srv.name.clone();
        let connected = srv.status == "Connected";
        let toggle_action = if connected { "disconnect" } else { "connect" };
        let toggle_label = if connected { "Disconnect" } else { "Connect" };
        mcp_rows.push(setting_row(
            srv.name.clone(),
            "Runtime MCP server (credentials/env omitted)",
            row()
                .gap(6.0)
                .center_y()
                .child(pill(
                    srv.status.into(),
                    if connected { p.success } else { p.muted },
                    p.bg_deep,
                    p.border_muted,
                ))
                .child(
                    subtle_chip_btn(
                        format!("mcp-toggle-{}", srv.name),
                        toggle_label.into(),
                        false,
                        p,
                    )
                    .on_press(move |s: &mut Workbench, _: &mut Tx| {
                        s.run_mcp_action(name_c.clone(), toggle_action);
                    }),
                )
                .child(
                    subtle_chip_btn(format!("mcp-rm-{}", srv.name), "Remove".into(), false, p)
                        .on_press(move |s: &mut Workbench, _: &mut Tx| {
                            s.run_mcp_action(name_r.clone(), "remove");
                        }),
                ),
            p,
        ));
    }
    if mcp_rows.is_empty() {
        mcp_rows.push(setting_row(
            if st.loading {
                "Loading MCP servers…"
            } else {
                "No MCP servers configured"
            },
            "GET /api/mcp for the active directory",
            pill("None".into(), p.muted, p.bg_deep, p.border_muted),
            p,
        ));
    }

    let mut plugin_rows = vec![setting_row(
        "Plugin updates",
        "Check or apply package plugin updates via POST /api/plugin/check and /update.",
        row()
            .gap(6.0)
            .child(
                subtle_chip_btn("plugin-check", "Check".into(), false, p)
                    .on_press(|s: &mut Workbench, _: &mut Tx| s.check_server_plugins()),
            )
            .child(
                action_btn(
                    "plugin-update",
                    "Update all",
                    false,
                    live.online && !st.busy && st.data.plugins.iter().any(|pl| pl.updatable),
                    p,
                )
                .on_press(|s: &mut Workbench, _: &mut Tx| s.update_server_plugins()),
            ),
        p,
    )];
    for pl in &st.data.plugins {
        let badge = if pl.updatable {
            "Update available".into()
        } else {
            pl.state.clone()
        };
        plugin_rows.push(setting_row(
            pl.id.clone(),
            "Enabled OpenCode server plugin",
            pill(
                badge,
                if pl.updatable { p.warning } else { p.muted },
                p.bg_deep,
                p.border_muted,
            ),
            p,
        ));
    }
    col()
        .w_full()
        .gap(16.0)
        .child(card("MCP Servers", mcp_rows, p))
        .child(card("Plugins", plugin_rows, p))
}
