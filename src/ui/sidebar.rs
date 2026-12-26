use super::{
    BODY_SM, BODY_SM_MED, CAPTION, MONO_SM, TITLEBAR_H, dot, kbd, status_dot_color, subtle_chip_btn,
};
use crate::{Workbench, sessions::Sessions};
use rune::{ChromeInsets, Color, El, TextEdit, TextStyle, Tx, col, row, spacer, text};
use session_view::palette::Pal;

const SIDEBAR_W: f32 = 256.0;
const BRAND: TextStyle = TextStyle::new(14.0, 650.0).tracking(-0.2);
const SECTION: TextStyle = TextStyle::new(10.5, 600.0).tracking(0.6);

fn titlebar_strip(insets: ChromeInsets, dot_color: Color, trailing: Option<El>, p: &Pal) -> El {
    let lead = if insets.leading > 0.0 {
        insets.leading + 12.0
    } else {
        14.0
    };
    row()
        .key("sidebar-titlebar")
        .w_full()
        .h(TITLEBAR_H + insets.top)
        .pt(insets.top)
        .pl(lead)
        .pr(12.0)
        .gap(7.0)
        .center_y()
        .window_drag()
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border_muted)
        .child(dot(dot_color, 7.0))
        .child(
            text("ocdesk")
                .font(BRAND)
                .color(p.text)
                .truncate()
                .shrink()
                .min_w(0.0),
        )
        .child(spacer())
        .children(trailing)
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

pub fn fixture_sidebar(insets: ChromeInsets, p: &Pal) -> El {
    col()
        .key("sidebar")
        .w(SIDEBAR_W)
        .h_full()
        .fill(p.bg_deep)
        .border_sides([0.0, 1.0, 0.0, 0.0], p.border_muted)
        .child(titlebar_strip(insets, p.accent, None, p))
        .child(
            col()
                .w_full()
                .grow(1.0)
                .shrink()
                .min_h(0.0)
                .padding(12.0)
                .gap(14.0)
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
                .child(settings_button(p)),
        )
}

fn top_controls(live: &Sessions, search: &TextEdit, p: &Pal) -> El {
    let mut top = col().w_full().gap(8.0);
    if !live.project().is_empty() {
        let can_create = live.online && !live.creating;
        top = top
            .child(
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
            )
            .child(
                row()
                    .key("open-automations")
                    .w_full()
                    .h(28.0)
                    .px(10.0)
                    .radius(7.0)
                    .center_y()
                    .hover(p.hover)
                    .on_press(|s: &mut Workbench, _: &mut Tx| s.open_automations())
                    .child(text("Automations").font(BODY_SM).color(p.muted)),
            );
    }
    if live.search_open || !search.text.is_empty() {
        top.child(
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
        )
    } else {
        top.child(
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
        )
    }
}

fn dir_label(path: &str) -> &str {
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(path)
}

fn settings_button(p: &Pal) -> El {
    row()
        .key("open-settings")
        .w_full()
        .h(30.0)
        .px(9.0)
        .radius(7.0)
        .gap(8.0)
        .center_y()
        .hover(p.hover)
        .on_press(|s: &mut Workbench, _: &mut Tx| s.open_settings())
        .child(text("Settings").font(BODY_SM).color(p.muted))
        .child(spacer())
        .child(kbd("⌘,", p))
}

fn nav_list(live: &Sessions, search: &TextEdit, p: &Pal) -> El {
    let mut projects_group = col().w_full().gap(2.0).child(
        text("PROJECTS")
            .font(SECTION)
            .color(p.faint)
            .px(9.0)
            .pb(3.0),
    );
    let active_dir = live.directory();
    for project in &live.index.projects {
        let id = project.id.clone();
        let active = live.project() == id;
        projects_group = projects_group.child(
            nav_row(format!("project-{id}"), project.title.clone(), active, p)
                .on_press(move |s: &mut Workbench, _: &mut Tx| s.select(Some((&id, None)))),
        );
        if active && project.directories.len() > 1 {
            for dir in &project.directories {
                let dir_active = crate::connection::same_dir(dir, active_dir);
                let pid = project.id.clone();
                let dir_owned = dir.clone();
                projects_group = projects_group.child(
                    row()
                        .key(format!("dir-{pid}-{dir}"))
                        .w_full()
                        .h(25.0)
                        .pl(20.0)
                        .pr(9.0)
                        .radius(6.0)
                        .center_y()
                        .fill(if dir_active {
                            p.layer1
                        } else {
                            Color::TRANSPARENT
                        })
                        .hover(p.hover)
                        .on_press(move |s: &mut Workbench, _: &mut Tx| {
                            s.choose_directory(&pid, &dir_owned);
                        })
                        .child(
                            text(dir_label(dir).to_owned())
                                .font(MONO_SM)
                                .color(if dir_active { p.text } else { p.faint })
                                .truncate()
                                .shrink()
                                .min_w(0.0),
                        ),
                );
            }
        }
    }
    if live.index.projects.is_empty() {
        projects_group =
            projects_group.child(text("No projects").font(CAPTION).color(p.faint).px(9.0));
    }

    let mut recents_header = row()
        .w_full()
        .px(9.0)
        .pb(3.0)
        .gap(6.0)
        .center_y()
        .child(
            text(if live.show_archived {
                "ARCHIVED"
            } else {
                "RECENTS"
            })
            .font(SECTION)
            .color(p.faint),
        )
        .child(spacer());
    if !active_dir.is_empty() {
        recents_header = recents_header.child(
            text(dir_label(active_dir).to_owned())
                .font(CAPTION)
                .color(p.faint)
                .truncate()
                .shrink()
                .min_w(0.0),
        );
    }
    recents_header = recents_header.child(
        subtle_chip_btn(
            "toggle-archived",
            if live.show_archived {
                "Active".into()
            } else {
                "Archived".into()
            },
            live.show_archived,
            p,
        )
        .on_press(|s: &mut Workbench, _: &mut Tx| {
            if let Some(live) = &mut s.live {
                live.toggle_archived();
            }
        }),
    );
    let mut recents_group = col().w_full().gap(2.0).child(recents_header);
    let matches = live.filtered_sessions(&search.text);
    if matches.is_empty() && !search.text.trim().is_empty() {
        recents_group = recents_group.child(
            text("No matching sessions")
                .font(CAPTION)
                .color(p.faint)
                .px(9.0),
        );
    }
    let (running, idle): (Vec<_>, Vec<_>) = matches
        .into_iter()
        .partition(|s| live.is_session_running(&s.id));
    if !running.is_empty() {
        recents_group = recents_group.child(
            text("RUNNING")
                .font(SECTION)
                .color(p.warning)
                .px(9.0)
                .pt(4.0),
        );
        for session in running {
            let id = session.id.clone();
            let project = session.project.clone();
            let active = live.session() == id;
            recents_group = recents_group.child(
                nav_row(format!("session-{id}"), session.title.clone(), active, p)
                    .child(spacer())
                    .child(dot(p.warning, 5.0))
                    .on_press(move |s: &mut Workbench, _: &mut Tx| {
                        s.select(Some((&project, Some(&id))))
                    }),
            );
        }
        if !idle.is_empty() {
            recents_group =
                recents_group.child(text("IDLE").font(SECTION).color(p.faint).px(9.0).pt(6.0));
        }
    }
    for session in idle {
        let id = session.id.clone();
        let project = session.project.clone();
        let active = live.session() == id;
        recents_group = recents_group.child(
            nav_row(format!("session-{id}"), session.title.clone(), active, p).on_press(
                move |s: &mut Workbench, _: &mut Tx| s.select(Some((&project, Some(&id)))),
            ),
        );
    }

    col()
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .gap(14.0)
        .child(projects_group)
        .child(recents_group)
}

fn footer(live: &Sessions, p: &Pal) -> El {
    let version_text = if live.version.is_empty() {
        "OpenCode".into()
    } else {
        format!("OpenCode {}", live.version)
    };
    col()
        .w_full()
        .pt(10.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border_muted)
        .gap(8.0)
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
        .child(settings_button(p))
}

pub fn sidebar(live: &Sessions, search: &TextEdit, insets: ChromeInsets, p: &Pal) -> El {
    let retry = subtle_chip_btn("retry", "Retry".into(), false, p)
        .on_press(|s: &mut Workbench, _: &mut Tx| s.select(None));
    col()
        .key("navigation")
        .w(SIDEBAR_W)
        .h_full()
        .fill(p.bg_deep)
        .border_sides([0.0, 1.0, 0.0, 0.0], p.border_muted)
        .child(titlebar_strip(
            insets,
            status_dot_color(live, p),
            Some(retry),
            p,
        ))
        .child(
            col()
                .w_full()
                .grow(1.0)
                .shrink()
                .min_h(0.0)
                .padding(12.0)
                .gap(14.0)
                .child(top_controls(live, search, p))
                .child(nav_list(live, search, p))
                .child(footer(live, p)),
        )
}
