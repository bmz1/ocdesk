use super::{CAPTION, MONO_SM, TABULAR_SM, pill};
use crate::{Workbench, sessions::Sessions, turn};
use rune::{El, Tx, col, row, spacer, text};
use session_view::palette::Pal;

pub(super) fn tools_panel(live: &Sessions, turn: &turn::Turn, p: &Pal) -> El {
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
