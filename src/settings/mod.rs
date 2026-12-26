mod api;
mod parse;

pub use api::{
    archive_session, check_plugins, create_worktree, mcp_action, refresh_worktrees, reload_config,
    remove_saved_permission, remove_worktree, rename_session, set_shell, update_plugins,
    update_project, update_saved_permission,
};
#[cfg(test)]
pub use parse::{parse_config_summary, parse_providers};

use crate::connection::{Failure, Server};
use rune::TextEdit;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
    mpsc,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    General,
    Shortcuts,
    ModelsAgents,
    Permissions,
    McpPlugins,
    Project,
    Session,
    Usage,
}

impl Tab {
    pub const GROUPS: &[(&'static str, &[Tab])] = &[
        ("PREFERENCES", &[Tab::General, Tab::Shortcuts]),
        (
            "AGENT",
            &[Tab::ModelsAgents, Tab::Permissions, Tab::McpPlugins],
        ),
        ("WORKSPACE", &[Tab::Project, Tab::Session, Tab::Usage]),
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Shortcuts => "Shortcuts",
            Self::ModelsAgents => "Models & Agents",
            Self::Permissions => "Permissions",
            Self::McpPlugins => "MCP & Plugins",
            Self::Project => "Project",
            Self::Session => "Session",
            Self::Usage => "Usage",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::General => {
                "Server shell, configuration reload, and read-only config document summary."
            }
            Self::Shortcuts => "Keyboard navigation shortcuts available in ocdesk.",
            Self::ModelsAgents => {
                "Available providers (non-secret metadata) and registered agents for this directory."
            }
            Self::Permissions => {
                "Saved project permission rules. Pending prompts always stay Allow once / Deny only."
            }
            Self::McpPlugins => "Runtime MCP server connections and enabled OpenCode plugins.",
            Self::Project => {
                "Project metadata, worktree startup command, and directory scoping roots."
            }
            Self::Session => {
                "Title, directory location, and archive controls for the active session."
            }
            Self::Usage => "Local session activity statistics and OpenCode workspace budgets.",
        }
    }

    pub fn matches(self, query: &str) -> bool {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return true;
        }
        let haystack = match self {
            Self::General => {
                "general shell config reload share update snapshots timezone username compaction tool output"
            }
            Self::Shortcuts => {
                "shortcuts keyboard cmd keybind search model new session focus settings escape"
            }
            Self::ModelsAgents => "models agents providers catalog",
            Self::Permissions => "permissions saved rules allow deny security",
            Self::McpPlugins => "mcp plugins servers connect disconnect update",
            Self::Project => "project directory worktree sandbox name icon color startup command",
            Self::Session => "session title rename archive restore directory",
            Self::Usage => "usage stats cost prompts budgets limits",
        };
        self.label().to_ascii_lowercase().contains(&q) || haystack.contains(&q)
    }
}

#[derive(Clone, Debug, Default)]
pub struct ShellOption {
    pub path: String,
    pub name: String,
    pub acceptable: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ConfigSummary {
    pub shell: Option<String>,
    pub sources: Vec<String>,
    pub flags: Vec<(&'static str, String)>,
}

#[derive(Clone, Debug)]
pub struct ProviderSummary {
    pub id: String,
    pub name: String,
    pub activation: String,
}

#[derive(Clone, Debug)]
pub struct AgentSummary {
    pub id: String,
    pub name: String,
    pub mode: String,
    pub description: String,
}

#[derive(Clone, Debug)]
pub struct SavedPermission {
    pub id: String,
    pub project_id: String,
    pub action: String,
    pub resource: String,
}

#[derive(Clone, Debug)]
pub struct McpServerRow {
    pub name: String,
    pub status: &'static str,
}

#[derive(Clone, Debug)]
pub struct PluginRow {
    pub id: String,
    pub state: String,
    pub updatable: bool,
}

#[derive(Clone, Debug, Default)]
pub struct UsageSummary {
    pub prompts: u64,
    pub active_days: u64,
    pub cost_usd: Option<f64>,
    pub workspace_name: Option<String>,
    pub budgets: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default)]
pub struct Loaded {
    pub config: ConfigSummary,
    pub shells: Vec<ShellOption>,
    pub providers: Vec<ProviderSummary>,
    pub agents: Vec<AgentSummary>,
    pub saved_permissions: Vec<SavedPermission>,
    pub mcp_servers: Vec<McpServerRow>,
    pub plugins: Vec<PluginRow>,
    pub worktrees: Vec<String>,
    pub usage: Option<UsageSummary>,
    pub unavailable: Vec<&'static str>,
}

pub enum Applied {
    Shell(Option<String>),
    Reloaded,
    ProjectUpdated {
        project_id: String,
        name: Option<String>,
        start_command: Option<String>,
        icon_color: Option<String>,
    },
    WorktreesRefreshed(String, Vec<String>),
    WorktreeCreated(String, String),
    WorktreeRemoved(String, String),
    SessionRenamed(String, String),
    SessionArchived(String, bool),
    PermissionRemoved(String),
    PermissionUpdated(SavedPermission),
    McpChanged(&'static str),
    PluginsChecked(Vec<PluginRow>),
    PluginsUpdated,
}

enum Event {
    Loaded(Box<Loaded>),
    Applied(Result<Applied, Failure>),
}

pub struct OpenContext {
    pub project_id: String,
    pub project_name: String,
    pub start_cmd: String,
    pub directory: String,
    pub session_id: String,
    pub session_title: String,
}

pub struct Settings {
    pub open: bool,
    pub tab: Tab,
    pub search: TextEdit,
    pub loading: bool,
    pub busy: bool,
    pub notice: Option<(&'static str, bool)>,
    pub data: Loaded,
    pub project_name: TextEdit,
    pub project_start_cmd: TextEdit,
    pub worktree_name: TextEdit,
    pub worktree_branch: TextEdit,
    pub session_title: TextEdit,
    pub editing_perm_id: Option<String>,
    pub perm_action: TextEdit,
    pub perm_resource: TextEdit,
    generation: Arc<AtomicU64>,
    ticket: u64,
    tx: mpsc::Sender<(u64, Event)>,
    rx: mpsc::Receiver<(u64, Event)>,
}

impl Default for Settings {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            open: false,
            tab: Tab::General,
            search: TextEdit::new(""),
            loading: false,
            busy: false,
            notice: None,
            data: Loaded::default(),
            project_name: TextEdit::new(""),
            project_start_cmd: TextEdit::new(""),
            worktree_name: TextEdit::new(""),
            worktree_branch: TextEdit::new(""),
            session_title: TextEdit::new(""),
            editing_perm_id: None,
            perm_action: TextEdit::new(""),
            perm_resource: TextEdit::new(""),
            generation: Arc::new(AtomicU64::new(0)),
            ticket: 0,
            tx,
            rx,
        }
    }
}

impl Settings {
    pub fn open_with(
        &mut self,
        server: Option<Arc<Server>>,
        ctx: OpenContext,
        wake: Option<rune::Waker>,
    ) {
        self.open = true;
        self.notice = None;
        self.editing_perm_id = None;
        self.project_name = TextEdit::new(&ctx.project_name);
        self.project_start_cmd = TextEdit::new(&ctx.start_cmd);
        self.session_title = TextEdit::new(&ctx.session_title);
        if let (Some(server), Some(wake)) = (server, wake) {
            self.load(server, ctx.project_id, ctx.directory, ctx.session_id, wake);
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.search.focused = false;
        self.project_name.focused = false;
        self.project_start_cmd.focused = false;
        self.worktree_name.focused = false;
        self.worktree_branch.focused = false;
        self.session_title.focused = false;
        self.perm_action.focused = false;
        self.perm_resource.focused = false;
        self.editing_perm_id = None;
    }

    pub fn sync_inputs(&mut self, project_name: &str, start_cmd: &str, session_title: &str) {
        if !self.project_name.focused {
            self.project_name = TextEdit::new(project_name);
        }
        if !self.project_start_cmd.focused {
            self.project_start_cmd = TextEdit::new(start_cmd);
        }
        if !self.session_title.focused {
            self.session_title = TextEdit::new(session_title);
        }
    }

    fn next_ticket(&mut self) -> u64 {
        self.ticket += 1;
        self.generation.store(self.ticket, Ordering::Release);
        self.ticket
    }

    pub fn load(
        &mut self,
        server: Arc<Server>,
        project_id: String,
        directory: String,
        _session_id: String,
        wake: rune::Waker,
    ) {
        let ticket = self.next_ticket();
        self.loading = true;
        let current = self.generation.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            if current.load(Ordering::Acquire) != ticket {
                return;
            }
            let loaded = api::fetch_all(&server, &project_id, &directory);
            if current.load(Ordering::Acquire) == ticket
                && tx.send((ticket, Event::Loaded(Box::new(loaded)))).is_ok()
            {
                wake();
            }
        });
    }

    pub fn mutate(
        &mut self,
        server: Arc<Server>,
        wake: rune::Waker,
        action: impl FnOnce(&Server) -> Result<Applied, Failure> + Send + 'static,
    ) {
        if self.busy {
            return;
        }
        let ticket = self.ticket;
        self.busy = true;
        self.notice = None;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let result = action(&server);
            if tx.send((ticket, Event::Applied(result))).is_ok() {
                wake();
            }
        });
    }

    pub fn poll(&mut self) -> (bool, Option<Applied>) {
        let mut changed = false;
        let mut applied_out = None;
        while let Ok((ticket, ev)) = self.rx.try_recv() {
            match ev {
                Event::Loaded(data) if ticket == self.ticket => {
                    self.data = *data;
                    self.loading = false;
                    changed = true;
                }
                Event::Applied(res) => {
                    self.busy = false;
                    changed = true;
                    match res {
                        Ok(applied) => {
                            let msg = self.apply_local(&applied);
                            self.notice = Some((msg, false));
                            applied_out = Some(applied);
                        }
                        Err(err) => {
                            self.notice = Some((err.label(), true));
                        }
                    }
                }
                _ => {}
            }
        }
        (changed, applied_out)
    }

    fn apply_local(&mut self, applied: &Applied) -> &'static str {
        match applied {
            Applied::Shell(shell) => {
                self.data.config.shell = shell.clone();
                "Default shell updated"
            }
            Applied::Reloaded => "Server configuration reloaded",
            Applied::ProjectUpdated { .. } => "Project settings saved",
            Applied::WorktreesRefreshed(_, list) => {
                self.data.worktrees = list.clone();
                "Worktrees refreshed"
            }
            Applied::WorktreeCreated(_, dir) => {
                self.data.worktrees.push(dir.clone());
                self.worktree_name = TextEdit::new("");
                self.worktree_branch = TextEdit::new("");
                "Worktree created"
            }
            Applied::WorktreeRemoved(_, dir) => {
                self.data
                    .worktrees
                    .retain(|d| !crate::connection::same_dir(d, dir));
                "Worktree removed"
            }
            Applied::SessionRenamed(_, title) => {
                self.session_title = TextEdit::new(title);
                "Session renamed"
            }
            Applied::SessionArchived(_, archived) => {
                if *archived {
                    "Session archived"
                } else {
                    "Session restored"
                }
            }
            Applied::PermissionRemoved(id) => {
                self.data.saved_permissions.retain(|p| &p.id != id);
                if self.editing_perm_id.as_deref() == Some(id.as_str()) {
                    self.editing_perm_id = None;
                }
                "Saved permission removed"
            }
            Applied::PermissionUpdated(updated) => {
                if let Some(slot) = self
                    .data
                    .saved_permissions
                    .iter_mut()
                    .find(|p| p.id == updated.id)
                {
                    *slot = updated.clone();
                }
                self.editing_perm_id = None;
                "Saved permission updated"
            }
            Applied::McpChanged(msg) => msg,
            Applied::PluginsChecked(plugins) => {
                self.data.plugins = plugins.clone();
                "Plugin updates checked"
            }
            Applied::PluginsUpdated => "Plugins updated",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connection::{Entry, Project};
    use crate::sessions::Sessions;
    use serde_json::json;

    #[test]
    fn config_and_provider_parsers_drop_secrets() {
        let cfg = json!([
            { "type": "directory", "path": "/repo/.opencode" },
            {
                "type": "document",
                "path": "/home/user/.config/opencode/opencode.jsonc",
                "info": {
                    "shell": "/bin/zsh",
                    "share": "disabled",
                    "update": "notify",
                    "snapshots": true,
                    "compaction": { "auto": true },
                    "tool_output": { "max_bytes": 4096, "max_lines": 120 },
                    "providers": {
                        "internal": { "settings": { "apiKey": "SECRET-TOKEN-123" } }
                    },
                    "mcp": {
                        "servers": {
                            "dev": { "type": "remote", "headers": { "Authorization": "Bearer SECRET" } }
                        }
                    }
                }
            }
        ]);
        let summary = parse_config_summary(&cfg);
        assert_eq!(summary.shell.as_deref(), Some("/bin/zsh"));
        assert_eq!(summary.sources.len(), 2);
        let rendered = format!("{summary:?}");
        assert!(!rendered.contains("SECRET"));
        assert!(!rendered.contains("apiKey"));
        assert!(!rendered.contains("Authorization"));

        let prov = json!({
            "data": [{
                "id": "litellm",
                "name": "Company LiteLLM",
                "activation": "enabled",
                "settings": { "apiKey": "TOP-SECRET" },
                "headers": { "X-Key": "TOP-SECRET" }
            }]
        });
        let providers = parse_providers(&prov);
        assert_eq!(providers.len(), 1);
        let p_rendered = format!("{providers:?}");
        assert!(p_rendered.contains("Company LiteLLM"));
        assert!(!p_rendered.contains("TOP-SECRET"));
    }

    #[test]
    fn directory_scoping_filters_sessions_in_same_project() {
        let mut live = Sessions::new("http://127.0.0.1:1".into(), Arc::new(|| {}));
        live.index.projects.push(Project {
            id: "p1".into(),
            title: "ocdesk".into(),
            directory: "/repo/ocdesk".into(),
            directories: vec!["/repo/ocdesk".into(), "/repo/ocdesk-wt".into()],
            start_command: String::new(),
            icon_color: String::new(),
        });
        live.index.sessions = vec![
            Entry {
                id: "ses_main".into(),
                title: "Main checkout task".into(),
                project: "p1".into(),
                directory: "/repo/ocdesk/".into(),
            },
            Entry {
                id: "ses_wt".into(),
                title: "Worktree feature".into(),
                project: "p1".into(),
                directory: "/repo/ocdesk-wt".into(),
            },
        ];
        live.set_fixture_selection("p1", "ses_main");
        live.set_fixture_directory("/repo/ocdesk");
        let main_list = live.filtered_sessions("");
        assert_eq!(main_list.len(), 1);
        assert_eq!(main_list[0].id, "ses_main");

        live.set_fixture_directory("/repo/ocdesk-wt");
        let wt_list = live.filtered_sessions("");
        assert_eq!(wt_list.len(), 1);
        assert_eq!(wt_list[0].id, "ses_wt");

        live.set_fixture_directory("/repo/ocdesk-empty");
        assert!(live.filtered_sessions("").is_empty());
    }

    #[test]
    fn settings_tabs_match_search_and_modal_opens_with_cmd_comma() {
        assert!(Tab::Project.matches("worktree"));
        assert!(Tab::Permissions.matches("allow"));
        assert!(!Tab::Usage.matches("worktree"));

        let mut host = crate::workbench();
        host.view.setup(Arc::new(|| {}), true);
        let mut tx = rune::Tx::default();
        let cmd_comma = rune::KeyEvent {
            key: rune::Key::Text(",".into()),
            mods: rune::Mods {
                cmd: true,
                ..Default::default()
            },
        };
        assert!(crate::handle_key(&mut host, &cmd_comma, &mut tx));
        assert!(host.settings.open);

        let mut rt = rune::Runtime::new(
            host,
            crate::render,
            (1080.0, 720.0),
            rune::Env::new(true, 1.0),
        );
        rt.frame(0.0);
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.key.as_deref() == Some("settings-modal"))
        );
        assert!(rt.elements().iter().any(|e| {
            e.text
                .as_deref()
                .is_some_and(|t| t.contains("Default shell") || t.contains("Server connection"))
        }));
    }
}
