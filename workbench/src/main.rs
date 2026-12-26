use opencode_kit::model::{Transcript, parse_messages};
use rune::{App, AppSpec, Cx, El, Key, Tx, col, row, text};
use rune_knobs::Knobs;
use serde_json::json;
use session_view::{TimelineHost, ViewState, palette::pal};

const SESSION: &str = "ses_temperature";
const NOW: i64 = 1_700_000_000_000;

fn fixture() -> Transcript {
    let mut messages = Vec::new();
    for (i, celsius) in [-40, -10, 0, 20, 37, 100].into_iter().enumerate() {
        let start = NOW - (6 - i as i64) * 60_000;
        let fahrenheit = f64::from(celsius) * 1.8 + 32.0;
        messages.push(json!({
            "id": format!("msg_{i}_user"), "type": "user", "time": {"created": start},
            "text": format!("What is {celsius} °C in Fahrenheit?")
        }));
        messages.push(json!({
            "id": format!("msg_{i}_answer"), "type": "assistant",
            "time": {"created": start + 500, "completed": start + 2500},
            "content": [
                {"type": "tool", "id": format!("prt_{i}"), "name": "convert_temperature",
                 "state": {"status": "completed", "input": {"celsius": celsius},
                           "content": [{"type":"text", "text":format!("{fahrenheit:.1} °F")}]}},
                {"type":"text", "text": format!("**{celsius} °C equals {fahrenheit:.1} °F.** Multiply by 1.8 and add 32.\n\n```rust\nlet fahrenheit = ({celsius}.0_f64) * 1.8 + 32.0;\n```")}
            ]
        }));
    }
    Transcript::new(SESSION.into(), parse_messages(&json!({"data": messages})))
}

struct Workbench {
    talk: Transcript,
    view: ViewState,
    knobs: Knobs,
    clock: f64,
}

impl TimelineHost for Workbench {
    fn knobs(&self) -> &Knobs {
        &self.knobs
    }
    fn clock(&self) -> f64 {
        self.clock
    }
    fn now_ms(&self) -> i64 {
        NOW + (self.clock * 1000.0) as i64
    }
    fn active_session_id(&self) -> Option<&str> {
        Some(SESSION)
    }
    fn with_transcript<R>(&self, id: &str, f: impl FnOnce(&Transcript) -> R) -> Option<R> {
        (id == self.talk.session).then(|| f(&self.talk))
    }
    session_view::delegate_view_state!(view);
}

fn render(s: &Workbench, cx: &mut Cx<Workbench>) -> El {
    session_view::scroller::set_device_scale(cx.env().scale);
    let p = &pal(cx.system_dark());
    let sidebar = col()
        .key("sidebar")
        .w(220.0)
        .h_full()
        .fill(p.bg_deep)
        .padding(18.0)
        .gap(16.0)
        .child(
            text("Rune Workbench")
                .font(rune::TextStyle::new(18.0, 650.0))
                .color(p.text),
        )
        .child(
            text("LOCAL FIXTURE")
                .font(rune::TextStyle::new(11.0, 500.0))
                .color(p.muted),
        )
        .child(
            col()
                .w_full()
                .padding(10.0)
                .radius(8.0)
                .fill(p.pressed)
                .child(
                    text("Temperature lab")
                        .font(rune::TextStyle::new(14.0, 500.0))
                        .color(p.text),
                ),
        )
        .child(
            text("6 turns  ·  Read only")
                .font(rune::TextStyle::new(12.0, 500.0))
                .color(p.muted),
        );
    row()
        .w_full()
        .h_full()
        .fill(p.bg_base)
        .child(sidebar)
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .h_full()
                .child(session_view::read_only(s, p, SESSION, Some(&s.talk))),
        )
        .children(session_view::overlays(s, p, cx))
}

fn poll(s: &mut Workbench, now: f64, tx: &mut Tx) -> bool {
    s.clock = now;
    session_view::poll(s, now, tx)
}

fn workbench() -> Workbench {
    Workbench {
        talk: fixture(),
        view: ViewState::default(),
        knobs: Knobs::default(),
        clock: 0.0,
    }
}

fn main() {
    let spec = AppSpec {
        fonts: rune_theme_opencode::FONTS,
        families: ("Inter", "OpenMono"),
        setup: Some(|s: &mut Workbench, wake| {
            let headless = std::env::args()
                .any(|a| matches!(a.as_str(), "--snap" | "--tree" | "--trace" | "--frames"));
            s.view.setup(wake, headless);
        }),
        poll: Some(poll),
        on_key: Some(|s, ev, tx| {
            if ev.key == Key::Escape && s.view.diagram.is_open() {
                session_view::diagram::close(s, tx);
                return true;
            }
            false
        }),
        ..AppSpec::new("Rune Workbench", (1080.0, 720.0), workbench, render)
    };
    App::new(spec).gpu_backend(rune::GpuBackend::Metal).run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use opencode_kit::model::{Message, Part};

    #[test]
    fn tool_result_survives_parsing() {
        let host = workbench();
        assert!(host.with_transcript("other", |_| ()).is_none());
        let talk = &host.talk;
        assert_eq!(talk.messages.len(), 12);
        let Message::Assistant(answer) = talk.messages.last().unwrap() else {
            panic!("missing answer")
        };
        let Part::Tool(tool) = &answer.parts[0] else {
            panic!("missing conversion")
        };
        assert_eq!(
            tool.payload.output(&tool.status).as_deref(),
            Some("212.0 °F")
        );
    }

    #[test]
    fn timeline_interactions() {
        let mut host = workbench();
        host.view.setup(std::sync::Arc::new(|| {}), true);
        let mut rt = rune::Runtime::new(host, render, (1080.0, 720.0), rune::Env::new(true, 1.0));
        for frame in 0..10 {
            rt.frame(frame as f64 / 60.0);
        }
        let key = format!("scroll-{SESSION}");
        let before = rt.scroll_offset_f64(&key).unwrap().1;
        rt.wheel(650.0, 360.0, if before > 100.0 { 180.0 } else { -180.0 });
        for frame in 10..40 {
            rt.frame(frame as f64 / 60.0);
        }
        let after = rt.scroll_offset_f64(&key).unwrap().1;
        println!("scroll {before} -> {after}");
        assert!((before - after).abs() > 50.0);
        rt.pointer_down(260.0, 80.0);
        rt.pointer_move(900.0, 650.0);
        rt.pointer_up(900.0, 650.0);
        let selected = rt.selected_text().unwrap_or_default();
        assert!(selected.contains("Multiply"), "{selected:?}");
    }
}
