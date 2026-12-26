use super::{BODY_SM, BODY_SM_MED, CAPTION, MONO_SM, action_btn, dot};
use crate::{Workbench, permissions, turn};
use rune::{El, Tx, col, row, spacer, text};
use session_view::palette::Pal;

pub(super) fn permission_card(online: bool, turn: &turn::Turn, p: &Pal) -> Option<El> {
    let req = turn.permissions.current()?;
    let total = turn.permissions.len();
    let heading = if total > 1 {
        format!("Permission required (1/{total})")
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
