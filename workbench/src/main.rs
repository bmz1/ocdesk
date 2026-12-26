mod composer;
mod connection;
mod models;
mod permissions;
mod plan_view;
mod sessions;
mod stream;
mod tools;
mod turn;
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

fn sidebar(live: &Sessions, search: &rune::TextEdit, p: &session_view::palette::Pal) -> El {
    let mut list = col()
        .key("navigation")
        .w(255.0)
        .h_full()
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .fill(p.bg_deep)
        .padding(16.0)
        .gap(8.0)
        .child(
            text("Rune Workbench")
                .font(rune::TextStyle::new(18., 650.))
                .color(p.text),
        )
        .child(text(format!("OpenCode {}", live.version)).color(p.muted))
        .child(text(live.status).color(p.text))
        .child(
            text(if live.online {
                "Events connected"
            } else {
                "Events offline"
            })
            .color(p.muted),
        );
    let button = |key: String, title: String, active: bool| {
        col()
            .key(key)
            .w_full()
            .padding(8.)
            .radius(6.)
            .fill(if active { p.pressed } else { p.layer1 })
            .child(text(title).color(p.text))
    };
    list = list.child(
        button("retry".into(), "Retry connection".into(), false)
            .on_press(|s: &mut Workbench, _: &mut Tx| s.select(None)),
    );
    if let Some(turn) = live.turn() {
        let catalog = &turn.catalog;
        let label = if turn.switching {
            "Changing model…".into()
        } else if let Some(m) = catalog.available() {
            m.label()
        } else {
            "Choose a model".into()
        };
        list = list.child(text("SESSION MODEL").color(p.muted)).child(
            button("model-menu".into(), label, live.show_models).on_press(
                |s: &mut Workbench, _: &mut Tx| {
                    let live = s.live.as_mut().unwrap();
                    live.show_models = !live.show_models;
                },
            ),
        );
        if live.show_models {
            if catalog.choices.is_empty() {
                list = list.child(text("No accessible models").color(p.muted));
            }
            for m in &catalog.choices {
                let choice = m.clone();
                list = list.child(
                    button(
                        format!("model-{}", m.label()),
                        m.label(),
                        Some(m) == catalog.available(),
                    )
                    .on_press(move |s: &mut Workbench, _: &mut Tx| {
                        s.live.as_mut().unwrap().select_model(choice.clone())
                    }),
                );
            }
        }
    }
    list = list.child(text("PROJECTS").color(p.muted));
    for project in &live.index.projects {
        let id = project.id.clone();
        list = list.child(
            button(
                format!("project-{id}"),
                project.title.clone(),
                live.project() == id,
            )
            .on_press(move |s: &mut Workbench, _: &mut Tx| s.select(Some((&id, None)))),
        );
    }
    if !live.project().is_empty() {
        list = list.child(
            button(
                "new-session".into(),
                if live.creating {
                    "Creating…"
                } else {
                    "+ New session"
                }
                .into(),
                false,
            )
            .on_press(|s: &mut Workbench, _: &mut Tx| s.live.as_mut().unwrap().create()),
        );
    }
    list = list.child(text("RECENT SESSIONS").color(p.muted));
    if live.search_open || !search.text.is_empty() {
        list = list.child(
            col()
                .key("session-search-box")
                .w_full()
                .padding(6.)
                .radius(6.)
                .fill(p.layer1)
                .child(
                    rune::text_input(search, rune::TextStyle::new(13., 400.))
                        .key("session-search")
                        .w_full()
                        .on_edit(|s: &mut Workbench| &mut s.search),
                ),
        );
    } else {
        list = list.child(
            button(
                "session-search-toggle".into(),
                "Search sessions  ⌘K".into(),
                false,
            )
            .on_press(|s: &mut Workbench, tx: &mut Tx| {
                if let Some(live) = &mut s.live {
                    live.search_open = true;
                    live.show_models = false;
                }
                s.search.focused = true;
                session_view::composer::ComposerHost::composer_edit_mut(s).focused = false;
                tx.focus("session-search", false);
            }),
        );
    }
    let matches = live.filtered_sessions(&search.text);
    if matches.is_empty() && !search.text.trim().is_empty() {
        list = list.child(text("No matching sessions").color(p.muted));
    }
    for session in matches {
        let id = session.id.clone();
        let project = session.project.clone();
        list = list.child(
            button(
                format!("session-{id}"),
                session.title.clone(),
                live.session() == id,
            )
            .on_press(move |s: &mut Workbench, _: &mut Tx| s.select(Some((&project, Some(&id))))),
        );
    }
    list = list.child(text("⌘N new · ⌘K search · ⌘M model · ⌘L focus").color(p.muted));
    list
}

fn permission_card(online: bool, turn: &turn::Turn, p: &session_view::palette::Pal) -> Option<El> {
    let req = turn.permissions.current()?;
    let total = turn.permissions.len();
    let heading = if total > 1 {
        format!("Permission required (1 of {total})")
    } else {
        "Permission required".into()
    };
    let mut card = col()
        .key("permission-card")
        .w_full()
        .padding(10.)
        .gap(6.)
        .fill(p.layer1)
        .radius(8.)
        .child(
            text(heading)
                .font(rune::TextStyle::new(13., 600.))
                .color(p.text),
        )
        .child(text(format!("Action: {}", req.action)).color(p.text));
    if !req.resources.is_empty() {
        card = card.child(text(format!("Target: {}", req.resources.join(", "))).color(p.muted));
    }
    if !req.message.is_empty() {
        card = card.child(text(req.message.clone()).color(p.muted));
    }
    for (k, v) in &req.arguments {
        card = card.child(text(format!("{k}: {v}")).color(p.muted));
    }
    match req.reply {
        permissions::ReplyState::Sending => {
            card = card.child(text("Sending decision…").color(p.muted));
        }
        permissions::ReplyState::Failed(msg) => {
            card = card.child(text(msg).color(p.text));
        }
        permissions::ReplyState::Idle => {}
    }
    let can_reply = online && !req.is_sending();
    let allow_id = req.id.clone();
    let deny_id = req.id.clone();
    let btn = |key: &'static str, label: &'static str| {
        col()
            .key(key)
            .padding(6.)
            .radius(6.)
            .fill(if can_reply { p.pressed } else { p.bg_deep })
            .child(text(label).color(if can_reply { p.text } else { p.muted }))
    };
    let mut actions = row().gap(8.);
    let mut allow = btn("permission-allow-once", "Allow once");
    let mut deny = btn("permission-deny", "Deny");
    if can_reply {
        allow = allow.on_press(move |s: &mut Workbench, _: &mut Tx| {
            if let Some(live) = &mut s.live {
                live.decide_permission(allow_id.clone(), "once");
            }
        });
        deny = deny.on_press(move |s: &mut Workbench, _: &mut Tx| {
            if let Some(live) = &mut s.live {
                live.decide_permission(deny_id.clone(), "reject");
            }
        });
    }
    actions = actions.child(deny).child(allow);
    Some(card.child(actions))
}

fn tools_panel(live: &Sessions, turn: &turn::Turn, p: &session_view::palette::Pal) -> El {
    let mut panel = col()
        .key("tools-panel")
        .w_full()
        .max_h(220.)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .padding(8.)
        .gap(6.)
        .fill(p.bg_deep)
        .radius(6.);
    if turn.tools.is_empty() {
        return panel.child(text("No tool calls in this session").color(p.muted));
    }
    for tool in &turn.tools {
        let open = live.expanded_tools.contains(&tool.id);
        let toggle_id = tool.id.clone();
        let header = format!(
            "{} {}  ·  {}  ·  {}",
            if open { "▾" } else { "▸" },
            tool.display_name(),
            tool.status,
            tool.elapsed_label()
        );
        let mut entry = col()
            .key(format!("tool-entry-{}", tool.id))
            .w_full()
            .padding(6.)
            .radius(6.)
            .fill(p.layer1)
            .gap(4.)
            .child(
                col()
                    .key(format!("tool-toggle-{}", tool.id))
                    .w_full()
                    .on_press(move |s: &mut Workbench, _: &mut Tx| {
                        if let Some(live) = &mut s.live
                            && !live.expanded_tools.remove(&toggle_id)
                        {
                            live.expanded_tools.insert(toggle_id.clone());
                        }
                    })
                    .child(text(header).color(p.text))
                    .children(
                        (!tool.summary.is_empty())
                            .then(|| text(tool.summary.clone()).color(p.muted)),
                    ),
            );
        if open {
            if !tool.output.is_empty() {
                let mut body = tool.output.clone();
                if tool.truncated {
                    body.push_str(&format!(
                        "\n… (truncated, {} bytes total)",
                        tool.output_bytes
                    ));
                }
                entry = entry.child(text(body).color(p.text));
            }
            for raw in &tool.unsupported {
                entry = entry.child(text(raw.clone()).color(p.muted));
            }
            if tool.output.is_empty() && tool.unsupported.is_empty() {
                entry = entry.child(text("(no output)").color(p.muted));
            }
        }
        panel = panel.child(entry);
    }
    panel
}

fn plan_panel(live: &Sessions, turn: &turn::Turn, p: &session_view::palette::Pal) -> El {
    let mut panel = col()
        .key("plan-panel")
        .w_full()
        .max_h(260.)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .padding(8.)
        .gap(8.)
        .fill(p.bg_deep)
        .radius(6.);
    let can_send =
        live.online && turn.model_ready() && !turn.phase.busy() && turn.pending.is_none();
    for entry in turn.plans.active() {
        let status = match &entry.submit {
            plan_view::SubmitState::Draft if entry.dirty => "Draft · unsent local edits",
            plan_view::SubmitState::Draft => "Draft",
            plan_view::SubmitState::Submitting(_) => "Submitting…",
            plan_view::SubmitState::Submitted => "Submitted",
        };
        let mut card = col()
            .key(format!("plan-{}", entry.view_id))
            .w_full()
            .padding(8.)
            .gap(6.)
            .fill(p.layer1)
            .radius(6.)
            .child(
                text(format!(
                    "{} (rev {})  ·  {status}",
                    entry.title, entry.revision
                ))
                .font(rune::TextStyle::new(13., 600.))
                .color(p.text),
            );
        let len = entry.tasks.len();
        for (idx, task) in entry.tasks.iter().enumerate() {
            let mut item = row()
                .key(format!("plan-{}-task-{}", entry.view_id, task.id))
                .w_full()
                .gap(6.)
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .child(text(format!("{}. {}", idx + 1, task.title)).color(p.text))
                        .children(
                            (!task.detail.is_empty())
                                .then(|| text(task.detail.clone()).color(p.muted)),
                        ),
                );
            if entry.can_reorder && !entry.is_locked() {
                let up_vid = entry.view_id.clone();
                let down_vid = entry.view_id.clone();
                let mut up = col()
                    .key(format!("plan-{}-up-{}", entry.view_id, task.id))
                    .padding(4.)
                    .radius(4.)
                    .fill(if idx > 0 { p.pressed } else { p.bg_deep })
                    .child(text("↑").color(if idx > 0 { p.text } else { p.muted }));
                if idx > 0 {
                    up = up.on_press(move |s: &mut Workbench, _: &mut Tx| {
                        if let Some(live) = &mut s.live {
                            live.move_plan_task(&up_vid, idx, -1);
                        }
                    });
                }
                let mut down = col()
                    .key(format!("plan-{}-down-{}", entry.view_id, task.id))
                    .padding(4.)
                    .radius(4.)
                    .fill(if idx + 1 < len { p.pressed } else { p.bg_deep })
                    .child(text("↓").color(if idx + 1 < len { p.text } else { p.muted }));
                if idx + 1 < len {
                    down = down.on_press(move |s: &mut Workbench, _: &mut Tx| {
                        if let Some(live) = &mut s.live {
                            live.move_plan_task(&down_vid, idx, 1);
                        }
                    });
                }
                item = item.child(up).child(down);
            }
            card = card.child(item);
        }
        if entry.can_submit && !entry.is_locked() {
            let vid = entry.view_id.clone();
            let rev = entry.revision;
            let mut submit = col()
                .key(format!("plan-submit-{}-{}", entry.view_id, entry.revision))
                .padding(6.)
                .radius(6.)
                .fill(if can_send { p.pressed } else { p.bg_deep })
                .child(text("Submit reviewed plan").color(if can_send { p.text } else { p.muted }));
            if can_send {
                submit = submit.on_press(move |s: &mut Workbench, _: &mut Tx| {
                    if let Some(live) = &mut s.live {
                        live.submit_plan(&vid, rev);
                    }
                });
            }
            card = card.child(submit);
        }
        panel = panel.child(card);
    }
    for (idx, fb) in turn.plans.fallbacks.iter().enumerate() {
        panel = panel.child(
            col()
                .key(format!("plan-fallback-{idx}"))
                .w_full()
                .padding(8.)
                .gap(4.)
                .fill(p.layer1)
                .radius(6.)
                .child(text(fb.reason.clone()).color(p.text))
                .child(text(fb.text.clone()).color(p.muted)),
        );
    }
    panel
}

fn handle_key(s: &mut Workbench, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    if ev.key == Key::Escape {
        if s.view.diagram.is_open() {
            session_view::diagram::close(s, tx);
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
        return false;
    }
    if !ev.mods.cmd || ev.mods.alt || ev.mods.ctrl || ev.mods.shift {
        return false;
    }
    if session_view::composer::ComposerHost::composer_edit(s).is_composing()
        || s.search.is_composing()
    {
        return false;
    }
    let Key::Text(ch) = &ev.key else {
        return false;
    };
    match ch.to_ascii_lowercase().as_str() {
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
                return true;
            }
            false
        }
        "l" => {
            if let Some(live) = &mut s.live {
                live.show_models = false;
            }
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
        let Some(live) = &mut self.live else { return };
        self.talk = None;
        self.view = ViewState::default();
        self.view.setup(self.wake.clone().unwrap(), self.headless);
        match selection {
            Some((project, id)) => live.choose(project, id),
            None => live.retry(),
        }
        self.drafts.select(live.project(), live.session());
    }
}

fn render(s: &Workbench, cx: &mut Cx<Workbench>) -> El {
    session_view::scroller::set_device_scale(cx.env().scale);
    let p = &pal(cx.system_dark());
    let sidebar = if let Some(live) = &s.live {
        sidebar(live, &s.search, p)
    } else {
        col()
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
            )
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
                .child(match &s.talk {
                    Some(t) if s.live.is_some() => {
                        session_view::timeline_area(s, p, &t.session, Some(t), vec![], None)
                    }
                    Some(t) if !t.messages.is_empty() => {
                        session_view::read_only(s, p, &t.session, Some(t))
                    }
                    _ => {
                        col().w_full().h_full().center().child(
                            text(s.live.as_ref().map_or("Empty", |l| l.status)).color(p.muted),
                        )
                    }
                })
                .children(s.live.as_ref().filter(|_| s.talk.is_some()).map(|live| {
                    let turn = live.turn();
                    let phase = turn.map_or(&turn::Phase::Idle, |t| &t.phase);
                    let count = turn.map_or(0, |t| t.permissions.len());
                    let tool_count = turn.map_or(0, |t| t.tools.len());
                    let has_plan = turn.is_some_and(|t| t.plans.has_any());
                    let mut bar = row().gap(12.).child(text(phase.label()).color(p.muted));
                    if has_plan {
                        let label = if live.show_plan {
                            "Hide plan"
                        } else {
                            "Show plan"
                        };
                        bar = bar.child(text(label).key("plan-toggle").color(p.text).on_press(
                            |s: &mut Workbench, _: &mut Tx| {
                                if let Some(live) = &mut s.live {
                                    live.show_plan = !live.show_plan;
                                }
                            },
                        ));
                    }
                    if tool_count > 0 || live.show_tools {
                        let label = if live.show_tools {
                            format!("Hide tools ({tool_count})")
                        } else {
                            format!("Tools ({tool_count})")
                        };
                        bar = bar.child(text(label).key("tools-toggle").color(p.text).on_press(
                            |s: &mut Workbench, _: &mut Tx| {
                                if let Some(live) = &mut s.live {
                                    live.show_tools = !live.show_tools;
                                }
                            },
                        ));
                    }
                    if count > 0 {
                        bar = bar.child(text(format!("{count} pending permissions")).color(p.text))
                    }
                    if *phase == turn::Phase::Retry {
                        bar = bar.child(text("Retry prompt").color(p.text).on_press(
                            |s: &mut Workbench, _: &mut Tx| s.live.as_mut().unwrap().retry_prompt(),
                        ))
                    }
                    if *phase == turn::Phase::Running {
                        bar = bar.child(text("Stop").color(p.text).on_press(
                            |s: &mut Workbench, _: &mut Tx| s.live.as_mut().unwrap().stop(),
                        ))
                    }
                    col()
                        .w_full()
                        .padding(8.)
                        .gap(6.)
                        .center()
                        .children(turn.and_then(|t| permission_card(live.online, t, p)))
                        .children(
                            turn.and_then(|t| t.permissions.notice)
                                .map(|msg| text(msg).key("permission-notice").color(p.muted)),
                        )
                        .children(
                            (live.show_plan && has_plan)
                                .then(|| turn.map(|t| plan_panel(live, t, p)))
                                .flatten(),
                        )
                        .children(
                            live.show_tools
                                .then(|| turn.map(|t| tools_panel(live, t, p)))
                                .flatten(),
                        )
                        .children(turn.and_then(|t| {
                            let hint = t.model_error.or_else(|| {
                                (!t.switching && !t.model_ready())
                                    .then_some("Model unavailable · Select an accessible model")
                            });
                            hint.map(|msg| text(msg).color(p.text))
                        }))
                        .child(bar)
                        .child(session_view::composer::dock(s, p))
                })),
        )
        .children(session_view::overlays(s, p, cx))
}

fn poll(s: &mut Workbench, now: f64, tx: &mut Tx) -> bool {
    s.clock = now;
    let changed = s.update();
    changed | session_view::poll(s, now, tx)
}

fn workbench() -> Workbench {
    Workbench {
        talk: Some(fixture()),
        live: None,
        drafts: Default::default(),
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
