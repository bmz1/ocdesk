mod composer;
mod connection;
mod models;
mod permissions;
mod plan_view;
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
    settings: settings::Settings,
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
        if s.settings.open {
            s.settings.close();
            return true;
        }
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
        || s.settings.search.is_composing()
        || s.settings.project_name.is_composing()
        || s.settings.project_start_cmd.is_composing()
        || s.settings.session_title.is_composing()
        || s.settings.perm_action.is_composing()
        || s.settings.perm_resource.is_composing()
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
        self.sync_settings_inputs();
    }

    fn choose_directory(&mut self, project: &str, directory: &str) {
        let reload = {
            let Some(live) = &mut self.live else { return };
            self.talk = None;
            self.view = ViewState::default();
            self.view.setup(self.wake.clone().unwrap(), self.headless);
            live.choose_directory(project, directory);
            self.drafts.select(live.project(), live.session());
            self.settings.open.then(|| {
                live.server().map(|server| {
                    (
                        server,
                        live.project().to_owned(),
                        live.directory().to_owned(),
                        live.session().to_owned(),
                        live.wake(),
                    )
                })
            })
        };
        self.sync_settings_inputs();
        if let Some(Some((server, pid, dir, sid, wake))) = reload {
            self.settings.load(server, pid, dir, sid, wake);
        }
    }

    fn active_settings_context(&self) -> settings::OpenContext {
        let Some(live) = &self.live else {
            return settings::OpenContext {
                project_id: String::new(),
                project_name: String::new(),
                start_cmd: String::new(),
                directory: String::new(),
                session_id: String::new(),
                session_title: String::new(),
            };
        };
        let proj = live.index.projects.iter().find(|p| p.id == live.project());
        let sess = live.index.sessions.iter().find(|s| s.id == live.session());
        settings::OpenContext {
            project_id: live.project().to_owned(),
            project_name: proj.map(|p| p.title.clone()).unwrap_or_default(),
            start_cmd: proj.map(|p| p.start_command.clone()).unwrap_or_default(),
            directory: live.directory().to_owned(),
            session_id: live.session().to_owned(),
            session_title: sess.map(|s| s.title.clone()).unwrap_or_default(),
        }
    }

    fn sync_settings_inputs(&mut self) {
        let ctx = self.active_settings_context();
        self.settings
            .sync_inputs(&ctx.project_name, &ctx.start_cmd, &ctx.session_title);
    }

    fn open_settings(&mut self) {
        let ctx = self.active_settings_context();
        let (server, wake) = match &self.live {
            Some(l) => (l.server(), Some(l.wake())),
            None => (None, self.wake.clone()),
        };
        self.settings.open_with(server, ctx, wake);
    }

    fn open_settings_tab(&mut self, tab: settings::Tab) {
        self.settings.tab = tab;
        self.open_settings();
    }

    fn set_server_shell(&mut self, shell: Option<String>) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        let wake = live.wake();
        self.settings
            .mutate(server, wake, move |s| settings::set_shell(s, shell));
    }

    fn reload_server_config(&mut self) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        let wake = live.wake();
        self.settings.mutate(server, wake, settings::reload_config);
    }

    fn save_project_patch(
        &mut self,
        name: Option<String>,
        start_command: Option<String>,
        icon_color: Option<String>,
    ) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        let pid = live.project().to_owned();
        if pid.is_empty() {
            return;
        }
        let wake = live.wake();
        self.settings.mutate(server, wake, move |s| {
            settings::update_project(s, &pid, name, start_command, icon_color)
        });
    }

    fn refresh_project_worktrees(&mut self) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        let pid = live.project().to_owned();
        if pid.is_empty() {
            return;
        }
        let wake = live.wake();
        self.settings
            .mutate(server, wake, move |s| settings::refresh_worktrees(s, &pid));
    }

    fn rename_active_session(&mut self, title: String) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        let sid = live.session().to_owned();
        if sid.is_empty() {
            return;
        }
        let wake = live.wake();
        self.settings.mutate(server, wake, move |s| {
            settings::rename_session(s, &sid, title)
        });
    }

    fn archive_active_session(&mut self) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        let sid = live.session().to_owned();
        if sid.is_empty() {
            return;
        }
        let wake = live.wake();
        self.settings.mutate(server, wake, move |s| {
            settings::archive_session(s, &sid, true)
        });
    }

    fn remove_saved_permission(&mut self, id: String) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        let wake = live.wake();
        self.settings.mutate(server, wake, move |s| {
            settings::remove_saved_permission(s, &id)
        });
    }

    fn save_edited_permission(&mut self, id: String, project_id: String) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        let action = self.settings.perm_action.text.trim().to_owned();
        let resource = self.settings.perm_resource.text.trim().to_owned();
        if action.is_empty() || resource.is_empty() {
            return;
        }
        let wake = live.wake();
        self.settings.mutate(server, wake, move |s| {
            settings::update_saved_permission(s, &id, project_id, action, resource)
        });
    }

    fn run_mcp_action(&mut self, name: String, action: &'static str) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        let dir = live.directory().to_owned();
        let wake = live.wake();
        self.settings.mutate(server, wake, move |s| {
            settings::mcp_action(s, &name, &dir, action)
        });
    }

    fn check_server_plugins(&mut self) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        let dir = live.directory().to_owned();
        let wake = live.wake();
        self.settings
            .mutate(server, wake, move |s| settings::check_plugins(s, &dir));
    }

    fn update_server_plugins(&mut self) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        let targets: Vec<String> = self
            .settings
            .data
            .plugins
            .iter()
            .filter(|pl| pl.updatable)
            .map(|pl| pl.id.clone())
            .collect();
        if targets.is_empty() {
            return;
        }
        let dir = live.directory().to_owned();
        let wake = live.wake();
        self.settings.mutate(server, wake, move |s| {
            settings::update_plugins(s, &dir, targets)
        });
    }

    fn apply_settings_update(&mut self, applied: settings::Applied) {
        let mut reload = false;
        match applied {
            settings::Applied::ProjectUpdated {
                project_id,
                name,
                start_command,
                icon_color,
            } => {
                if let Some(live) = &mut self.live
                    && let Some(proj) = live.index.projects.iter_mut().find(|p| p.id == project_id)
                {
                    if let Some(n) = name {
                        proj.title = n;
                    }
                    if let Some(cmd) = start_command {
                        proj.start_command = cmd;
                    }
                    if let Some(color) = icon_color {
                        proj.icon_color = color;
                    }
                }
            }
            settings::Applied::WorktreesRefreshed(project_id, dirs) => {
                if let Some(live) = &mut self.live
                    && let Some(proj) = live.index.projects.iter_mut().find(|p| p.id == project_id)
                {
                    for dir in dirs {
                        if !proj
                            .directories
                            .iter()
                            .any(|existing| connection::same_dir(existing, &dir))
                        {
                            proj.directories.push(dir);
                        }
                    }
                }
            }
            settings::Applied::SessionRenamed(sid, title) => {
                if let Some(live) = &mut self.live
                    && let Some(entry) = live.index.sessions.iter_mut().find(|s| s.id == sid)
                {
                    entry.title = title;
                }
            }
            settings::Applied::SessionArchived(sid, true) => {
                if let Some(live) = &mut self.live {
                    live.index.sessions.retain(|s| s.id != sid);
                    let project = live.project().to_owned();
                    let dir = live.directory().to_owned();
                    self.choose_directory(&project, &dir);
                }
            }
            settings::Applied::Reloaded
            | settings::Applied::McpChanged(_)
            | settings::Applied::PluginsUpdated => reload = true,
            _ => {}
        }
        if reload
            && self.settings.open
            && let Some(live) = &self.live
            && let Some(server) = live.server()
        {
            self.settings.load(
                server,
                live.project().to_owned(),
                live.directory().to_owned(),
                live.session().to_owned(),
                live.wake(),
            );
        }
    }
}

fn render(s: &Workbench, cx: &mut Cx<Workbench>) -> El {
    session_view::scroller::set_device_scale(cx.env().scale);
    let p = &pal(cx.system_dark());
    let insets = cx.chrome_insets();
    let sidebar = if let Some(live) = &s.live {
        ui::sidebar(live, &s.search, insets, p)
    } else {
        ui::fixture_sidebar(insets, p)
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
                .child(ui::top_header(s.live.as_ref(), p))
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
                .children(
                    s.live
                        .as_ref()
                        .filter(|_| s.talk.is_some())
                        .map(|live| ui::bottom_lane(s, live, p)),
                ),
        )
        .children(session_view::overlays(s, p, cx))
        .children(s.settings.open.then(|| ui::settings_modal(s, p)))
}

fn poll(s: &mut Workbench, now: f64, tx: &mut Tx) -> bool {
    s.clock = now;
    let mut changed = s.update();
    let (settings_changed, applied) = s.settings.poll();
    changed |= settings_changed;
    if let Some(a) = applied {
        s.apply_settings_update(a);
    }
    changed | session_view::poll(s, now, tx)
}

fn workbench() -> Workbench {
    Workbench {
        talk: Some(fixture()),
        live: None,
        drafts: Default::default(),
        settings: Default::default(),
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
