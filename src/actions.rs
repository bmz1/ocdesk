use crate::{Workbench, automations, connection, inspector, prefs, review, settings};

impl Workbench {
    pub(crate) fn choose_directory(&mut self, project: &str, directory: &str) {
        let reload = {
            let Some(live) = &mut self.live else { return };
            self.talk = None;
            self.view = session_view::ViewState::default();
            self.view.setup(self.wake.clone().unwrap(), self.headless);
            live.choose_directory(project, directory);
            self.drafts.select(live.project(), live.session());
            live.server().map(|server| {
                (
                    server,
                    live.project().to_owned(),
                    live.directory().to_owned(),
                    live.session().to_owned(),
                    live.wake(),
                )
            })
        };
        self.inspector.clear_session(true);
        self.sync_settings_inputs();
        if let Some((server, pid, dir, sid, wake)) = reload {
            if self.settings.open {
                self.settings
                    .load(server.clone(), pid, dir.clone(), sid.clone(), wake.clone());
            }
            if self.review.open {
                self.refresh_inspector();
            }
        }
    }

    pub(crate) fn active_settings_context(&self) -> settings::OpenContext {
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

    pub(crate) fn sync_settings_inputs(&mut self) {
        let ctx = self.active_settings_context();
        self.settings
            .sync_inputs(&ctx.project_name, &ctx.start_cmd, &ctx.session_title);
    }

    pub(crate) fn open_settings(&mut self) {
        let ctx = self.active_settings_context();
        let (server, wake) = match &self.live {
            Some(l) => (l.server(), Some(l.wake())),
            None => (None, self.wake.clone()),
        };
        self.settings.open_with(server, ctx, wake);
    }

    pub(crate) fn open_settings_tab(&mut self, tab: settings::Tab) {
        self.settings.tab = tab;
        self.open_settings();
    }

    pub(crate) fn set_theme_pref(&mut self, mode: prefs::ThemeMode) {
        self.prefs.theme = mode;
        self.prefs.save();
    }

    pub(crate) fn set_send_on_cmd_enter(&mut self, enabled: bool) {
        self.prefs.send_on_cmd_enter = enabled;
        self.prefs.save();
    }

    pub(crate) fn toggle_prevent_sleep(&mut self) {
        self.prefs.prevent_sleep = !self.prefs.prevent_sleep;
        self.prefs.save();
        self.os.sync(&self.prefs, self.headless);
    }

    pub(crate) fn toggle_menu_bar_tray(&mut self) {
        self.prefs.menu_bar_tray = !self.prefs.menu_bar_tray;
        self.prefs.save();
        self.os.sync(&self.prefs, self.headless);
    }

    pub(crate) fn set_composer_text(&mut self, value: &str) {
        self.drafts.set_text(value);
    }

    pub(crate) fn insert_mention(&mut self, path: &str) {
        let current = self.drafts.text().to_owned();
        let next = if let Some(idx) = current.rfind('@') {
            format!("{}@{path} ", &current[..idx])
        } else {
            format!("{current}@{path} ")
        };
        self.drafts.set_text(&next);
        self.extras.mentions.clear();
        self.extras.mention_query.clear();
    }

    pub(crate) fn toggle_review(&mut self) {
        self.review.open = !self.review.open;
        if self.review.open {
            self.refresh_inspector();
        }
    }

    pub(crate) fn set_inspector_tab(&mut self, tab: inspector::InspectorTab) {
        self.inspector.tab = tab;
        self.refresh_inspector();
    }

    pub(crate) fn refresh_inspector(&mut self) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        let dir = live.directory().to_owned();
        let sid = live.session().to_owned();
        let wake = live.wake();
        match self.inspector.tab {
            inspector::InspectorTab::Review => self.review.load(server, dir, sid, wake),
            inspector::InspectorTab::Subagents => {
                if !sid.is_empty() {
                    self.inspector.load_subagents(server, sid, wake);
                }
            }
            inspector::InspectorTab::Artifacts => {
                self.inspector.load_artifacts(server, dir, sid, wake);
            }
            inspector::InspectorTab::Files => {
                let path = self.inspector.current_path.clone();
                let query = self.inspector.file_filter.text.to_string();
                self.inspector.load_files(server, dir, path, query, wake);
            }
        }
    }

    pub(crate) fn browse_inspector_dir(&mut self, rel_path: String) {
        self.inspector.file_filter = rune::TextEdit::new("");
        self.inspector.current_path = rel_path;
        self.refresh_inspector();
    }

    pub(crate) fn open_inspector_file(&mut self, rel_path: String) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        self.inspector
            .open_file(server, live.directory().to_owned(), rel_path, live.wake());
    }

    pub(crate) fn open_inspector_artifact(
        &mut self,
        artifact_id: String,
        preferred_file: Option<String>,
    ) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        self.inspector.open_artifact(
            server,
            live.directory().to_owned(),
            artifact_id,
            preferred_file,
            live.wake(),
        );
    }

    pub(crate) fn open_child_session(&mut self, project: &str, id: &str, dir: &str) {
        let parent = self.live.as_ref().map(|l| {
            (
                l.project().to_owned(),
                l.session().to_owned(),
                l.directory().to_owned(),
            )
        });
        let next_parent = parent.filter(|(_, ps, _)| !ps.is_empty() && ps != id);
        let target_proj = if project.is_empty() {
            self.live
                .as_ref()
                .map(|l| l.project().to_owned())
                .unwrap_or_default()
        } else {
            project.to_owned()
        };
        if let Some(live) = &mut self.live
            && !live.index.sessions.iter().any(|s| s.id == id)
        {
            live.index.sessions.push(connection::Entry {
                id: id.to_owned(),
                title: id.to_owned(),
                project: target_proj.clone(),
                directory: dir.to_owned(),
            });
        }
        self.select(Some((&target_proj, Some(id))));
        if next_parent.is_some() {
            self.inspector.parent_session = next_parent;
        }
    }

    pub(crate) fn return_to_parent_session(&mut self) {
        if let Some((pp, ps, _)) = self.inspector.parent_session.take() {
            self.select(Some((&pp, Some(&ps))));
        }
    }

    pub(crate) fn set_review_mode(&mut self, mode: review::Mode) {
        self.review.mode = mode;
        self.refresh_review();
    }

    pub(crate) fn refresh_review(&mut self) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        self.review.load(
            server,
            live.directory().to_owned(),
            live.session().to_owned(),
            live.wake(),
        );
    }

    pub(crate) fn open_automations(&mut self) {
        self.automations.open = true;
        self.automations.notice = None;
        if let Some(live) = &self.live
            && let Some(server) = live.server()
            && !live.session().is_empty()
        {
            self.automations
                .load(server, live.session().to_owned(), live.wake());
        }
    }

    pub(crate) fn create_automation(&mut self) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        let sid = live.session().to_owned();
        let prompt = self.automations.prompt.text.to_string();
        if sid.is_empty() || prompt.trim().is_empty() {
            return;
        }
        let name = self.automations.name.text.to_string();
        let kind = self.automations.when_kind;
        let when_val = self.automations.when_value.text.to_string();
        let wake = live.wake();
        self.automations.mutate(server, wake, move |s| {
            automations::create_schedule(s, &sid, name, prompt, kind, when_val)
        });
    }

    pub(crate) fn toggle_automation(&mut self, id: String, pause: bool) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        let wake = live.wake();
        self.automations.mutate(server, wake, move |s| {
            automations::toggle_schedule(s, &id, pause)
        });
    }

    pub(crate) fn delete_automation(&mut self, id: String) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        let wake = live.wake();
        self.automations
            .mutate(server, wake, move |s| automations::delete_schedule(s, &id));
    }

    pub(crate) fn set_server_shell(&mut self, shell: Option<String>) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        let wake = live.wake();
        self.settings
            .mutate(server, wake, move |s| settings::set_shell(s, shell));
    }

    pub(crate) fn reload_server_config(&mut self) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        let wake = live.wake();
        self.settings.mutate(server, wake, settings::reload_config);
    }

    pub(crate) fn save_project_patch(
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

    pub(crate) fn refresh_project_worktrees(&mut self) {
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

    pub(crate) fn create_project_worktree(&mut self) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        let pid = live.project().to_owned();
        if pid.is_empty() {
            return;
        }
        let branch = Some(self.settings.worktree_branch.text.to_string());
        let name = Some(self.settings.worktree_name.text.to_string());
        let wake = live.wake();
        self.settings.mutate(server, wake, move |s| {
            settings::create_worktree(s, &pid, branch, name)
        });
    }

    pub(crate) fn remove_project_worktree(&mut self, directory: String) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        let pid = live.project().to_owned();
        if pid.is_empty() {
            return;
        }
        let wake = live.wake();
        self.settings.mutate(server, wake, move |s| {
            settings::remove_worktree(s, &pid, &directory)
        });
    }

    pub(crate) fn rename_active_session(&mut self, title: String) {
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

    pub(crate) fn archive_active_session(&mut self) {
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

    pub(crate) fn remove_saved_permission(&mut self, id: String) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        let wake = live.wake();
        self.settings.mutate(server, wake, move |s| {
            settings::remove_saved_permission(s, &id)
        });
    }

    pub(crate) fn save_edited_permission(&mut self, id: String, project_id: String) {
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

    pub(crate) fn run_mcp_action(&mut self, name: String, action: &'static str) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        let dir = live.directory().to_owned();
        let wake = live.wake();
        self.settings.mutate(server, wake, move |s| {
            settings::mcp_action(s, &name, &dir, action)
        });
    }

    pub(crate) fn check_server_plugins(&mut self) {
        let Some(live) = &self.live else { return };
        let Some(server) = live.server() else { return };
        let dir = live.directory().to_owned();
        let wake = live.wake();
        self.settings
            .mutate(server, wake, move |s| settings::check_plugins(s, &dir));
    }

    pub(crate) fn update_server_plugins(&mut self) {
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

    pub(crate) fn apply_settings_update(&mut self, applied: settings::Applied) {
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
            settings::Applied::WorktreeCreated(project_id, dir) => {
                if let Some(live) = &mut self.live
                    && let Some(proj) = live.index.projects.iter_mut().find(|p| p.id == project_id)
                    && !proj
                        .directories
                        .iter()
                        .any(|existing| connection::same_dir(existing, &dir))
                {
                    proj.directories.push(dir);
                }
            }
            settings::Applied::WorktreeRemoved(project_id, dir) => {
                let mut switch_to = None;
                if let Some(live) = &mut self.live {
                    let cur_dir = live.directory().to_owned();
                    if let Some(proj) = live.index.projects.iter_mut().find(|p| p.id == project_id)
                    {
                        proj.directories
                            .retain(|existing| !connection::same_dir(existing, &dir));
                        if connection::same_dir(&cur_dir, &dir) {
                            switch_to = Some((project_id.clone(), proj.directory.clone()));
                        }
                    }
                }
                if let Some((pid, canon)) = switch_to {
                    self.choose_directory(&pid, &canon);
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
