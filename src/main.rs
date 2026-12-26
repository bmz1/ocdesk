mod actions;
mod automations;
mod composer;
mod composer_extras;
mod connection;
mod inspector;
mod models;
mod permissions;
mod plan_view;
mod prefs;
mod review;
mod sessions;
mod settings;
mod stream;
mod tools;
mod turn;
mod ui;
use opencode_kit::model::{Transcript, parse_messages};
use rune::{App, AppSpec, Cx, El, Key, Tx, col, row, text};
use rune_knobs::Knobs;
use serde_json::json;
use session_view::{TimelineHost, ViewState, palette::pal};
use sessions::Sessions;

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
    talk: Option<Transcript>,
    live: Option<Sessions>,
    drafts: composer::Drafts,
    extras: composer_extras::ComposerExtras,
    settings: settings::Settings,
    review: review::ReviewState,
    inspector: inspector::InspectorState,
    automations: automations::AutomationsState,
    prefs: prefs::Prefs,
    os: prefs::OsHandles,
    search: rune::TextEdit,
    wake: Option<rune::Waker>,
    headless: bool,
    base_ms: i64,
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
        self.base_ms + (self.clock * 1000.0) as i64
    }
    fn is_session_live(&self, id: &str) -> bool {
        self.live
            .as_ref()
            .and_then(|l| l.turns.get(id))
            .is_some_and(|t| t.phase.busy())
    }
    fn active_session_id(&self) -> Option<&str> {
        self.talk.as_ref().map(|t| t.session.as_str())
    }
    fn with_transcript<R>(&self, id: &str, f: impl FnOnce(&Transcript) -> R) -> Option<R> {
        self.talk.as_ref().filter(|t| t.session == id).map(f)
    }
    session_view::delegate_view_state!(view);
}

fn handle_key(s: &mut Workbench, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    if ev.key == Key::Escape {
        if s.automations.open {
            s.automations.close();
            return true;
        }
        if s.settings.open {
            s.settings.close();
            return true;
        }
        if s.view.diagram.is_open() {
            session_view::diagram::close(s, tx);
            return true;
        }
        if s.extras.show_agents {
            s.extras.show_agents = false;
            return true;
        }
        if let Some(live) = &mut s.live {
            if live.show_models {
                live.show_models = false;
                return true;
            }
            if live.search_open || !s.search.text.is_empty() {
                live.search_open = false;
                s.search = rune::TextEdit::new("");
                return true;
            }
        }
        if s.review.open {
            s.review.open = false;
            return true;
        }
        return false;
    }
    if ev.key == Key::Enter
        && ev.mods.cmd
        && s.prefs.send_on_cmd_enter
        && !ev.mods.alt
        && !ev.mods.ctrl
        && !session_view::composer::ComposerHost::composer_edit(s).is_composing()
    {
        session_view::composer::ComposerHost::composer_send(s, tx);
        return true;
    }
    if ev.mods.cmd
        && ev.mods.shift
        && !ev.mods.alt
        && !ev.mods.ctrl
        && matches!(&ev.key, Key::Text(ch) if ch.eq_ignore_ascii_case("d") || ch.eq_ignore_ascii_case("i"))
    {
        s.toggle_review();
        return true;
    }
    if !ev.mods.cmd || ev.mods.alt || ev.mods.ctrl || ev.mods.shift {
        return false;
    }
    if session_view::composer::ComposerHost::composer_edit(s).is_composing()
        || s.search.is_composing()
        || s.settings.search.is_composing()
        || s.settings.project_name.is_composing()
        || s.settings.project_start_cmd.is_composing()
        || s.settings.worktree_branch.is_composing()
        || s.settings.worktree_name.is_composing()
        || s.settings.session_title.is_composing()
        || s.settings.perm_action.is_composing()
        || s.settings.perm_resource.is_composing()
        || s.automations.name.is_composing()
        || s.automations.prompt.is_composing()
        || s.automations.when_value.is_composing()
        || s.inspector.file_filter.is_composing()
    {
        return false;
    }
    let Key::Text(ch) = &ev.key else {
        return false;
    };
    match ch.to_ascii_lowercase().as_str() {
        "," => {
            if s.settings.open {
                s.settings.close();
            } else {
                s.open_settings();
            }
            true
        }
        "n" => {
            if let Some(live) = &mut s.live {
                live.create();
                return true;
            }
            false
        }
        "k" => {
            if let Some(live) = &mut s.live {
                live.search_open = !live.search_open;
                live.show_models = false;
                s.extras.show_agents = false;
                if live.search_open {
                    s.search.focused = true;
                    session_view::composer::ComposerHost::composer_edit_mut(s).focused = false;
                    tx.focus("session-search", false);
                } else {
                    s.search = rune::TextEdit::new("");
                    s.search.focused = false;
                }
                return true;
            }
            false
        }
        "m" => {
            if let Some(live) = &mut s.live {
                live.show_models = !live.show_models;
                if live.show_models {
                    s.extras.show_agents = false;
                }
                return true;
            }
            false
        }
        "l" => {
            if let Some(live) = &mut s.live {
                live.show_models = false;
            }
            s.extras.show_agents = false;
            s.search.focused = false;
            session_view::composer::ComposerHost::composer_edit_mut(s).focused = true;
            tx.focus("composer", false);
            true
        }
        _ => false,
    }
}

impl Workbench {
    fn setup(&mut self, wake: rune::Waker, headless: bool, base: Option<String>) {
        self.headless = headless;
        self.wake = Some(wake.clone());
        self.view.setup(wake.clone(), headless);
        if !headless {
            self.prefs = prefs::Prefs::load();
            self.os.sync(&self.prefs, headless);
        }
        if let Some(base) = base {
            self.base_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as i64;
            let mut live = Sessions::new(base, wake);
            live.retry();
            self.live = Some(live);
            self.talk = None;
        }
    }

    fn update(&mut self) -> bool {
        let now = self.now_ms();
        let Some(live) = &mut self.live else {
            return false;
        };
        live.now = now;
        let prior = live.address;
        let changed = live.poll(&mut self.talk);
        if prior.is_some() && live.address != prior {
            self.drafts = Default::default();
        }
        if live.stream.is_none() && !live.version.is_empty() {
            live.subscribe()
        }
        if changed {
            self.drafts.select(live.project(), live.session());
        }
        changed
    }

    fn select(&mut self, selection: Option<(&str, Option<&str>)>) {
        let prev_dir = self
            .live
            .as_ref()
            .map(|l| l.directory().to_owned())
            .unwrap_or_default();
        let Some(live) = &mut self.live else { return };
        self.talk = None;
        self.view = ViewState::default();
        self.view.setup(self.wake.clone().unwrap(), self.headless);
        match selection {
            Some((project, id)) => live.choose(project, id),
            None => live.retry(),
        }
        let next_dir = live.directory().to_owned();
        self.drafts.select(live.project(), live.session());
        self.inspector
            .clear_session(!connection::same_dir(&prev_dir, &next_dir));
        self.sync_settings_inputs();
        if self.review.open {
            self.refresh_inspector();
        }
    }
}

fn render(s: &Workbench, cx: &mut Cx<Workbench>) -> El {
    session_view::scroller::set_device_scale(cx.env().scale);
    let p = &pal(s.prefs.theme.resolve_dark(cx.system_dark()));
    let insets = cx.chrome_insets();
    let sidebar = if let Some(live) = &s.live {
        ui::sidebar(live, &s.search, insets, p)
    } else {
        ui::fixture_sidebar(insets, p)
    };
    let timeline = match &s.talk {
        Some(t) if s.live.is_some() => {
            session_view::timeline_area(s, p, &t.session, Some(t), vec![], None)
        }
        Some(t) if !t.messages.is_empty() => session_view::read_only(s, p, &t.session, Some(t)),
        _ => col()
            .w_full()
            .h_full()
            .center()
            .child(text(s.live.as_ref().map_or("Empty", |l| l.status)).color(p.muted)),
    };
    let timeline_dismiss = if s.live.as_ref().is_some_and(|l| l.show_models) || s.extras.show_agents
    {
        col()
            .grow(1.0)
            .shrink()
            .min_h(0.0)
            .w_full()
            .on_press(|s: &mut Workbench, _: &mut Tx| {
                if let Some(live) = &mut s.live {
                    live.show_models = false;
                }
                s.extras.show_agents = false;
            })
            .child(timeline)
    } else {
        timeline
    };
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
                .child(ui::top_header(s, s.live.as_ref(), p))
                .child(
                    row()
                        .grow(1.0)
                        .shrink()
                        .min_h(0.0)
                        .w_full()
                        .child(
                            col()
                                .grow(1.0)
                                .shrink()
                                .min_w(0.0)
                                .h_full()
                                .child(timeline_dismiss)
                                .children(
                                    s.live
                                        .as_ref()
                                        .filter(|_| s.talk.is_some())
                                        .map(|live| ui::bottom_lane(s, live, p)),
                                ),
                        )
                        .children(s.review.open.then(|| ui::inspector_panel(s, p))),
                ),
        )
        .children(session_view::overlays(s, p, cx))
        .children(s.settings.open.then(|| ui::settings_modal(s, p)))
        .children(s.automations.open.then(|| ui::automations_modal(s, p)))
}

fn poll(s: &mut Workbench, now: f64, tx: &mut Tx) -> bool {
    s.clock = now;
    let mut changed = s.update();
    changed |= s.extras.poll();
    changed |= s.review.poll();
    changed |= s.inspector.poll();
    let (settings_changed, applied) = s.settings.poll();
    changed |= settings_changed;
    if let Some(a) = applied {
        s.apply_settings_update(a);
    }
    let (auto_changed, auto_reload) = s.automations.poll();
    changed |= auto_changed;
    if auto_reload
        && let Some(live) = &self_live(s)
        && let Some(server) = live.server()
        && !live.session().is_empty()
    {
        s.automations
            .load(server, live.session().to_owned(), live.wake());
    }
    changed | session_view::poll(s, now, tx)
}

fn self_live(s: &Workbench) -> &Option<Sessions> {
    &s.live
}

fn workbench() -> Workbench {
    Workbench {
        talk: Some(fixture()),
        live: None,
        drafts: Default::default(),
        extras: Default::default(),
        settings: Default::default(),
        review: Default::default(),
        inspector: Default::default(),
        automations: Default::default(),
        prefs: Default::default(),
        os: Default::default(),
        search: rune::TextEdit::new(""),
        wake: None,
        headless: false,
        base_ms: NOW,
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
            s.setup(wake, headless, std::env::var("WORKBENCH_SERVER").ok());
        }),
        poll: Some(poll),
        on_key: Some(handle_key),
        ..AppSpec::new("ocdesk", (1080.0, 720.0), workbench, render)
    };
    App::new(spec)
        .titlebar(rune::Titlebar::new(ui::TITLEBAR_H))
        .gpu_backend(rune::GpuBackend::Metal)
        .run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use opencode_kit::model::{Message, Part};

    #[test]
    fn tool_result_survives_parsing() {
        let host = workbench();
        assert!(host.with_transcript("other", |_| ()).is_none());
        let talk = host.talk.as_ref().unwrap();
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

#[cfg(test)]
mod verification;
