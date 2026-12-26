mod sections;
mod workspace;

use super::{BODY_SM, BODY_SM_MED, CAPTION, MONO_SM, pill};
use crate::{Workbench, settings::Tab};
use rune::{Color, El, ScrollSpec, TextStyle, Tx, col, row, text};
use session_view::palette::Pal;

const RAIL_W: f32 = 216.0;
const MODAL_TITLE: TextStyle = TextStyle::new(20.0, 620.0).tracking(-0.3);
const GROUP_LABEL: TextStyle = TextStyle::new(10.5, 600.0).tracking(0.6);
const CARD_TITLE: TextStyle = TextStyle::new(13.0, 600.0).tracking(-0.1);

pub fn settings_modal(s: &Workbench, p: &Pal) -> El {
    let st = &s.settings;
    let body = col()
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .px(28.0)
        .pb(24.0)
        .gap(18.0)
        .children(st.notice.map(|(msg, is_err)| {
            row()
                .key("settings-notice")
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
        .child(section_body(s, p));

    let header = row()
        .w_full()
        .px(28.0)
        .pt(22.0)
        .pb(14.0)
        .gap(12.0)
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(4.0)
                .child(text(st.tab.label()).font(MODAL_TITLE).color(p.text))
                .child(text(st.tab.subtitle()).font(BODY_SM).color(p.muted).wrap()),
        )
        .child(
            row()
                .key("settings-close")
                .w(28.0)
                .h(28.0)
                .radius(7.0)
                .hover(p.hover)
                .center()
                .on_press(|s: &mut Workbench, _: &mut Tx| s.settings.close())
                .child(text("×").font(MODAL_TITLE).color(p.muted)),
        );

    let panel = row()
        .key("settings-modal")
        .w_full()
        .max_w(880.0)
        .h_full()
        .max_h(600.0)
        .radius(14.0)
        .fill(p.bg_base)
        .border(1.0, p.border)
        .clip_rounded(14.0)
        .on_press(|_: &mut Workbench, _: &mut Tx| {})
        .child(left_rail(s, p))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .h_full()
                .child(header)
                .child(body),
        );

    row()
        .key("settings-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(p.bg_deep.alpha(0.76))
        .padding(32.0)
        .center()
        .on_press(|s: &mut Workbench, _: &mut Tx| s.settings.close())
        .child(panel)
}

fn left_rail(s: &Workbench, p: &Pal) -> El {
    let st = &s.settings;
    let mut nav = col()
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .gap(14.0);
    for (group, tabs) in Tab::GROUPS {
        let visible: Vec<_> = tabs
            .iter()
            .copied()
            .filter(|t| t.matches(&st.search.text))
            .collect();
        if visible.is_empty() {
            continue;
        }
        let mut g = col().w_full().gap(2.0).child(
            text(*group)
                .font(GROUP_LABEL)
                .color(p.faint)
                .px(9.0)
                .pb(2.0),
        );
        for tab in visible {
            let active = st.tab == tab;
            g = g.child(
                row()
                    .key(format!(
                        "settings-tab-{}",
                        tab.label().to_ascii_lowercase().replace(' ', "-")
                    ))
                    .w_full()
                    .h(30.0)
                    .px(10.0)
                    .radius(7.0)
                    .center_y()
                    .fill(if active {
                        p.row_active
                    } else {
                        Color::TRANSPARENT
                    })
                    .border(0.5, if active { p.border } else { Color::TRANSPARENT })
                    .hover(p.hover)
                    .on_press(move |s: &mut Workbench, _: &mut Tx| {
                        s.settings.tab = tab;
                        s.settings.notice = None;
                    })
                    .child(
                        text(tab.label())
                            .font(if active { BODY_SM_MED } else { BODY_SM })
                            .color(if active { p.text } else { p.muted }),
                    ),
            );
        }
        nav = nav.child(g);
    }

    let footer_label = s
        .live
        .as_ref()
        .filter(|l| !l.version.is_empty())
        .map(|l| format!("OpenCode {}", l.version))
        .unwrap_or_else(|| "Local fixture".into());
    let dir_short = s
        .live
        .as_ref()
        .map(|l| l.directory())
        .filter(|d| !d.is_empty())
        .map(|d| d.rsplit('/').next().filter(|x| !x.is_empty()).unwrap_or(d));

    col()
        .w(RAIL_W)
        .h_full()
        .fill(p.bg_deep)
        .border_sides([0.0, 1.0, 0.0, 0.0], p.border_muted)
        .padding(12.0)
        .gap(12.0)
        .child(
            row()
                .w_full()
                .h(30.0)
                .px(9.0)
                .radius(8.0)
                .fill(p.search_bg)
                .border(0.5, p.border_muted)
                .center_y()
                .on_press(|s: &mut Workbench, tx: &mut Tx| {
                    s.settings.search.focused = true;
                    tx.focus("settings-search", false);
                })
                .child(if st.search.text.is_empty() && !st.search.focused {
                    text("Search settings").font(BODY_SM).color(p.faint)
                } else {
                    rune::text_input(&st.search, BODY_SM)
                        .key("settings-search")
                        .w_full()
                        .on_edit(|s: &mut Workbench| &mut s.settings.search)
                }),
        )
        .child(nav)
        .child(
            col()
                .w_full()
                .pt(10.0)
                .gap(2.0)
                .border_sides([1.0, 0.0, 0.0, 0.0], p.border_muted)
                .child(text(footer_label).font(CAPTION).color(p.muted))
                .children(
                    dir_short.map(|d| text(d.to_owned()).font(MONO_SM).color(p.faint).truncate()),
                ),
        )
}

fn section_body(s: &Workbench, p: &Pal) -> El {
    let tab = s.settings.tab;
    let content = match tab {
        Tab::General => sections::general_section(s, p),
        Tab::Shortcuts => sections::shortcuts_section(p),
        Tab::ModelsAgents => sections::models_agents_section(s, p),
        Tab::Permissions => sections::permissions_section(s, p),
        Tab::McpPlugins => sections::mcp_plugins_section(s, p),
        Tab::Project => workspace::project_section(s, p),
        Tab::Session => workspace::session_section(s, p),
        Tab::Usage => workspace::usage_section(s, p),
    };
    col()
        .key(format!("settings-body-{}", tab.label()))
        .w_full()
        .child(content)
}

pub(super) fn card(title: &str, rows: Vec<El>, p: &Pal) -> El {
    let mut inner = col()
        .w_full()
        .radius(10.0)
        .fill(p.layer1)
        .border(0.5, p.border_muted);
    for (i, r) in rows.into_iter().enumerate() {
        let keyed = r.key(format!("card-{title}-row-{i}"));
        if i > 0 {
            inner = inner.child(keyed.border_sides([1.0, 0.0, 0.0, 0.0], p.border_muted));
        } else {
            inner = inner.child(keyed);
        }
    }
    col()
        .key(format!("card-{title}"))
        .w_full()
        .gap(8.0)
        .child(text(title.to_owned()).font(CARD_TITLE).color(p.text))
        .child(inner)
}

pub(super) fn setting_row(
    title: impl Into<String>,
    desc: impl Into<String>,
    control: El,
    p: &Pal,
) -> El {
    row()
        .w_full()
        .px(14.0)
        .py(12.0)
        .gap(16.0)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(2.0)
                .child(text(title.into()).font(BODY_SM_MED).color(p.text))
                .child(text(desc.into()).font(CAPTION).color(p.muted).wrap()),
        )
        .child(control)
}

pub(super) fn offline_note(label: &str, p: &Pal) -> El {
    card(
        "Server connection",
        vec![setting_row(
            "Unavailable offline",
            label.to_owned(),
            pill("Read only".into(), p.muted, p.bg_deep, p.border_muted),
            p,
        )],
        p,
    )
}

pub(super) fn input_box(
    edit: &rune::TextEdit,
    key: &'static str,
    p: &Pal,
    pick: fn(&mut Workbench) -> &mut rune::TextEdit,
) -> El {
    row()
        .w(200.0)
        .h(28.0)
        .px(8.0)
        .radius(7.0)
        .fill(p.search_bg)
        .border(0.5, p.border)
        .center_y()
        .child(
            rune::text_input(edit, BODY_SM)
                .key(key)
                .w_full()
                .on_edit(pick),
        )
}
