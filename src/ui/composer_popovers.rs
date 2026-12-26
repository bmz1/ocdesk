use super::{BODY_SM, CAPTION, MONO_SM, dot};
use crate::{Workbench, sessions::Sessions};
use rune::{Color, El, ScrollSpec, TextStyle, Tx, col, row, spacer, text};
use session_view::palette::Pal;

const POPOVER_TITLE: TextStyle = TextStyle::new(12.0, 600.0).tracking(-0.1);

pub fn agent_picker_chip(s: &Workbench, live: &Sessions, p: &Pal) -> El {
    let active_agent = live
        .active_agents
        .get(live.session())
        .map(String::as_str)
        .unwrap_or("Agent");
    let open = s.extras.show_agents;
    row()
        .key("agent-menu")
        .h(28.0)
        .px(9.0)
        .radius(7.0)
        .gap(5.0)
        .center_y()
        .fill(if open {
            p.row_active
        } else {
            Color::TRANSPARENT
        })
        .border(0.5, if open { p.border } else { Color::TRANSPARENT })
        .hover(p.hover)
        .on_press(|s: &mut Workbench, _: &mut Tx| {
            s.extras.show_agents = !s.extras.show_agents;
            if s.extras.show_agents
                && let Some(live) = &mut s.live
            {
                live.show_models = false;
                if let Some(server) = live.server() {
                    s.extras
                        .ensure_catalog(server, live.directory(), live.wake());
                }
            }
        })
        .child(text(active_agent.to_owned()).font(CAPTION).color(p.muted))
        .child(text("⌄").font(CAPTION).color(p.faint))
}

pub fn agent_popover(s: &Workbench, live: &Sessions, p: &Pal) -> El {
    let current = live.active_agents.get(live.session()).map(String::as_str);
    let mut list = col()
        .w_full()
        .max_h(200.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .padding(4.0)
        .gap(2.0);
    if s.extras.agents.is_empty() {
        list = list.child(
            text("No agents available")
                .font(CAPTION)
                .color(p.muted)
                .px(8.0)
                .py(6.0),
        );
    }
    for ag in &s.extras.agents {
        let id = ag.id.clone();
        let selected = current == Some(ag.id.as_str());
        list = list.child(
            row()
                .key(format!("agent-{}", ag.id))
                .w_full()
                .h(30.0)
                .px(8.0)
                .radius(6.0)
                .gap(8.0)
                .center_y()
                .fill(if selected {
                    p.row_active
                } else {
                    Color::TRANSPARENT
                })
                .hover(p.hover)
                .on_press(move |s: &mut Workbench, _: &mut Tx| {
                    s.extras.show_agents = false;
                    if let Some(live) = &mut s.live {
                        live.select_agent(id.clone());
                    }
                })
                .child(dot(
                    if selected {
                        p.accent
                    } else {
                        Color::TRANSPARENT
                    },
                    6.0,
                ))
                .child(text(ag.name.clone()).font(BODY_SM).color(if selected {
                    p.text
                } else {
                    p.muted
                }))
                .child(spacer())
                .child(text(ag.mode.clone()).font(CAPTION).color(p.faint)),
        );
    }

    col()
        .key("agent-popover")
        .w(240.0)
        .radius(11.0)
        .fill(p.layer1)
        .border(0.5, p.border)
        .on_press(|_: &mut Workbench, _: &mut Tx| {})
        .child(
            row()
                .w_full()
                .px(12.0)
                .py(8.0)
                .border_sides([0.0, 0.0, 1.0, 0.0], p.border_muted)
                .child(text("Agent").font(POPOVER_TITLE).color(p.muted)),
        )
        .child(list)
}

pub fn slash_popover(s: &Workbench, query: &str, p: &Pal) -> Option<El> {
    let q = query.to_ascii_lowercase();
    let hits: Vec<_> = s
        .extras
        .slash_items
        .iter()
        .filter(|it| q.is_empty() || it.name.to_ascii_lowercase().contains(&q))
        .take(8)
        .cloned()
        .collect();
    if hits.is_empty() {
        return None;
    }
    let mut list = col().w_full().padding(4.0).gap(2.0);
    for it in hits {
        let name = it.name.clone();
        let cmd_name = name.clone();
        let id = it.id.clone();
        let is_skill = it.is_skill;
        list = list.child(
            row()
                .key(format!("slash-{name}"))
                .w_full()
                .h(28.0)
                .px(8.0)
                .radius(6.0)
                .gap(8.0)
                .center_y()
                .hover(p.hover)
                .on_press(move |s: &mut Workbench, _: &mut Tx| {
                    if is_skill {
                        if !s.extras.staged_skills.contains(&id) {
                            s.extras.staged_skills.push(id.clone());
                        }
                        s.set_composer_text("");
                    } else {
                        s.extras.pending_command = Some(cmd_name.clone());
                        s.set_composer_text(&format!("/{cmd_name} "));
                    }
                })
                .child(text(format!("/{name}")).font(MONO_SM).color(p.text))
                .child(
                    text(it.description)
                        .font(CAPTION)
                        .color(p.faint)
                        .truncate()
                        .shrink()
                        .min_w(0.0),
                )
                .child(spacer())
                .child(
                    text(if is_skill { "skill" } else { "cmd" })
                        .font(CAPTION)
                        .color(p.faint),
                ),
        );
    }
    Some(
        col()
            .key("slash-popover")
            .w_full()
            .max_w(420.0)
            .radius(10.0)
            .fill(p.layer1)
            .border(0.5, p.border)
            .child(list),
    )
}

pub fn mention_popover(s: &Workbench, p: &Pal) -> Option<El> {
    if s.extras.mentions.is_empty() {
        return None;
    }
    let mut list = col().w_full().padding(4.0).gap(2.0);
    for hit in s.extras.mentions.iter().take(8) {
        let path = hit.path.clone();
        let insert = path.clone();
        list = list.child(
            row()
                .key(format!("mention-{path}"))
                .w_full()
                .h(26.0)
                .px(8.0)
                .radius(6.0)
                .gap(8.0)
                .center_y()
                .hover(p.hover)
                .on_press(move |s: &mut Workbench, _: &mut Tx| {
                    s.insert_mention(&insert);
                })
                .child(
                    text(if hit.is_dir { format!("{path}/") } else { path })
                        .font(MONO_SM)
                        .color(p.text)
                        .truncate(),
                ),
        );
    }
    Some(
        col()
            .key("mention-popover")
            .w_full()
            .max_w(420.0)
            .radius(10.0)
            .fill(p.layer1)
            .border(0.5, p.border)
            .child(list),
    )
}

pub fn attachment_chips(s: &Workbench, p: &Pal) -> Option<El> {
    if s.extras.staged_files.is_empty() && s.extras.staged_skills.is_empty() {
        return None;
    }
    let mut strip = row().w_full().px(12.0).pt(8.0).gap(6.0).flex_wrap();
    for file in &s.extras.staged_files {
        let uri = file.uri.clone();
        strip = strip.child(
            row()
                .key(format!("att-{}", file.uri))
                .px(8.0)
                .py(3.0)
                .radius(6.0)
                .gap(6.0)
                .fill(p.layer2)
                .border(0.5, p.border_muted)
                .center_y()
                .hover(p.hover)
                .on_press(move |s: &mut Workbench, _: &mut Tx| {
                    s.extras.staged_files.retain(|f| f.uri != uri);
                })
                .child(text(file.name.clone()).font(CAPTION).color(p.text))
                .child(text("×").font(CAPTION).color(p.faint)),
        );
    }
    for skill in &s.extras.staged_skills {
        let id = skill.clone();
        strip = strip.child(
            row()
                .key(format!("skill-{skill}"))
                .px(8.0)
                .py(3.0)
                .radius(6.0)
                .gap(6.0)
                .fill(p.row_active)
                .border(0.5, p.border)
                .center_y()
                .hover(p.hover)
                .on_press(move |s: &mut Workbench, _: &mut Tx| {
                    s.extras.staged_skills.retain(|x| x != &id);
                })
                .child(text(format!("skill:{skill}")).font(CAPTION).color(p.text))
                .child(text("×").font(CAPTION).color(p.faint)),
        );
    }
    Some(strip)
}
