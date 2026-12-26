use super::{BODY_SM, BODY_SM_MED, CAPTION, MONO_SM, dot, kbd, status_dot_color, subtle_chip_btn};
use crate::{Workbench, sessions::Sessions};
use rune::{Color, El, TextEdit, TextStyle, Tx, col, row, spacer, text};
use session_view::palette::Pal;

const SIDEBAR_W: f32 = 256.0;
const BRAND: TextStyle = TextStyle::new(14.5, 650.0).tracking(-0.2);
const SECTION: TextStyle = TextStyle::new(10.5, 600.0).tracking(0.6);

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

fn top_controls(live: &Sessions, search: &TextEdit, p: &Pal) -> El {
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

fn nav_list(live: &Sessions, search: &TextEdit, p: &Pal) -> El {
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
    let mut foot = col()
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
                let bg = if selected {
                    p.row_active
                } else {
                    Color::TRANSPARENT
                };
                let dot_c = if selected {
                    p.accent
                } else {
                    Color::TRANSPARENT
                };
                menu = menu.child(
                    row()
                        .key(format!("model-{}", m.label()))
                        .w_full()
                        .h(28.0)
                        .px(8.0)
                        .radius(6.0)
                        .gap(6.0)
                        .center_y()
                        .fill(bg)
                        .hover(p.hover)
                        .on_press(move |s: &mut Workbench, _: &mut Tx| {
                            s.live.as_mut().unwrap().select_model(choice.clone())
                        })
                        .child(dot(dot_c, 5.0))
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
            foot = foot.child(menu);
        }
        let label = if turn.switching {
            "Changing model…".into()
        } else if let Some(m) = catalog.available() {
            m.label()
        } else {
            "Choose a model".into()
        };
        let fill = if live.show_models {
            p.row_active
        } else {
            p.layer1
        };
        foot = foot.child(
            row()
                .key("model-menu")
                .w_full()
                .h(30.0)
                .px(9.0)
                .radius(8.0)
                .fill(fill)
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
    foot.child(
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
    )
}

pub fn sidebar(live: &Sessions, search: &TextEdit, p: &Pal) -> El {
    col()
        .key("navigation")
        .w(SIDEBAR_W)
        .h_full()
        .fill(p.bg_deep)
        .border_sides([0.0, 1.0, 0.0, 0.0], p.border_muted)
        .padding(12.0)
        .gap(14.0)
        .child(top_controls(live, search, p))
        .child(nav_list(live, search, p))
        .child(footer(live, p))
}
