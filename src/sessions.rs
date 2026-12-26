use crate::connection::{Failure, Index, Server};
use crate::{
    connection::Snapshot,
    stream::{Event, Projection, Stream},
    turn::{Phase, Receipt, Turn},
};
use opencode_kit::client::Incoming;
use opencode_kit::model::Transcript;
use std::collections::HashMap;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
    mpsc,
};

enum Update {
    Connected(Arc<Server>, String),
    Listed(Index),
    Loaded(Box<Snapshot>),
}
type ResultMessage = Result<Update, Failure>;

#[derive(Clone, PartialEq)]
struct Ticket {
    generation: u64,
    project: String,
    session: String,
}

type Job = Box<dyn FnOnce() -> ResultMessage + Send>;

pub struct Sessions {
    base: String,
    wake: rune::Waker,
    pub stream: Option<Stream>,
    pub online: bool,
    pub address: Option<std::net::SocketAddr>,
    pub turns: HashMap<String, Turn>,
    pub active_sessions: std::collections::HashSet<String>,
    pub active_agents: HashMap<String, String>,
    pub show_archived: bool,
    pub archived_sessions: Vec<crate::connection::Entry>,
    projection: Projection,
    writes: mpsc::Sender<(Ticket, Receipt)>,
    receipts: mpsc::Receiver<(Ticket, Receipt)>,
    pub creating: bool,
    pub show_models: bool,
    pub show_tools: bool,
    pub show_plan: bool,
    pub expanded_tools: std::collections::HashSet<String>,
    pub search_open: bool,
    pub now: i64,
    jobs: mpsc::Sender<(Ticket, Job)>,
    results: mpsc::Receiver<(Ticket, ResultMessage)>,
    generation: Arc<AtomicU64>,
    server: Option<Arc<Server>>,
    pub version: String,
    pub index: Index,
    ticket: Ticket,
    directory: String,
    pub status: &'static str,
}

impl Sessions {
    pub fn new(base: String, wake: rune::Waker) -> Self {
        // Two workers let a new selection progress during a slow request.
        // Queued reads that have lost their demand never start.
        let (jobs, queue) = mpsc::channel::<(Ticket, Job)>();
        let queue = Arc::new(Mutex::new(queue));
        let (tx, results) = mpsc::channel();
        let generation = Arc::new(AtomicU64::new(0));
        for _ in 0..2 {
            let (queue, tx, wake, current) =
                (queue.clone(), tx.clone(), wake.clone(), generation.clone());
            std::thread::spawn(move || {
                loop {
                    let next = queue.lock().unwrap().recv();
                    let Ok((ticket, read)) = next else { break };
                    if current.load(Ordering::Acquire) != ticket.generation {
                        continue;
                    }
                    if tx.send((ticket, read())).is_err() {
                        break;
                    }
                    wake();
                }
            });
        }
        let (writes, receipts) = mpsc::channel();
        Self {
            base,
            wake,
            stream: None,
            online: false,
            address: None,
            turns: HashMap::new(),
            active_sessions: std::collections::HashSet::new(),
            active_agents: HashMap::new(),
            show_archived: false,
            archived_sessions: Vec::new(),
            projection: Projection::default(),
            writes,
            receipts,
            creating: false,
            show_models: false,
            show_tools: false,
            show_plan: true,
            expanded_tools: std::collections::HashSet::new(),
            search_open: false,
            now: 0,
            jobs,
            results,
            generation,
            server: None,
            version: String::new(),
            index: Index {
                projects: vec![],
                sessions: vec![],
            },
            ticket: Ticket {
                generation: 0,
                project: String::new(),
                session: String::new(),
            },
            directory: String::new(),
            status: "Connecting…",
        }
    }
    pub fn project(&self) -> &str {
        &self.ticket.project
    }
    pub fn session(&self) -> &str {
        &self.ticket.session
    }
    pub fn directory(&self) -> &str {
        &self.directory
    }
    pub fn server(&self) -> Option<Arc<Server>> {
        self.server.clone()
    }
    pub fn wake(&self) -> rune::Waker {
        self.wake.clone()
    }

    fn invalidate(&mut self) {
        self.ticket.generation += 1;
        self.generation
            .store(self.ticket.generation, Ordering::Release);
    }

    fn start(
        &mut self,
        label: &'static str,
        read: impl FnOnce() -> ResultMessage + Send + 'static,
    ) {
        self.invalidate();
        self.status = label;
        if self
            .jobs
            .send((self.ticket.clone(), Box::new(read)))
            .is_err()
        {
            self.status = Failure::Offline.label();
        }
    }

    pub fn retry(&mut self) {
        let base = self.base.clone();
        self.stream = None;
        self.online = false;
        self.projection = Projection::default();
        for turn in self.turns.values_mut() {
            turn.switching = false;
            turn.model_error = None;
            turn.permissions.abandon_sending();
            if turn.pending.is_some() {
                turn.phase = Phase::Checking
            }
        }
        (self.writes, self.receipts) = mpsc::channel();
        self.creating = false;
        self.server = None;
        self.version.clear();
        self.directory.clear();
        self.active_sessions.clear();
        self.active_agents.clear();
        self.archived_sessions.clear();
        self.index.projects.clear();
        self.index.sessions.clear();
        self.start("Connecting…", move || {
            let (server, version) = Server::connect(&base)?;
            Ok(Update::Connected(Arc::new(server), version))
        });
    }

    pub fn choose(&mut self, project: &str, session: Option<&str>) {
        self.choose_in(project, None, session);
    }

    pub fn choose_directory(&mut self, project: &str, directory: &str) {
        self.choose_in(project, Some(directory), None);
    }

    fn choose_in(&mut self, project: &str, directory: Option<&str>, session: Option<&str>) {
        self.projection = Projection::default();
        if self.server.is_none() {
            return;
        }
        self.show_models = false;
        self.expanded_tools.clear();
        let project_changed = self.ticket.project != project;
        self.ticket.project = project.into();
        let default_dir = self
            .index
            .projects
            .iter()
            .find(|p| p.id == project)
            .map(|p| p.directory.clone())
            .unwrap_or_default();
        if let Some(dir) = directory {
            self.directory = dir.into();
        } else if project_changed || self.directory.is_empty() {
            let session_dir = session.and_then(|id| {
                self.index
                    .sessions
                    .iter()
                    .find(|s| s.project == project && s.id == id && !s.directory.is_empty())
                    .map(|s| s.directory.clone())
            });
            self.directory = session_dir.unwrap_or(default_dir);
        }
        let target_dir = self.directory.clone();
        let matches = self.index.sessions.iter().filter(|s| {
            s.project == project
                && (target_dir.is_empty()
                    || s.directory.is_empty()
                    || crate::connection::same_dir(&s.directory, &target_dir))
        });
        let selected = session
            .and_then(|id| matches.clone().find(|s| s.id == id))
            .or_else(|| matches.clone().next());
        let Some(entry) = selected else {
            self.invalidate();
            self.ticket.session.clear();
            self.status = "No sessions";
            return;
        };
        self.ticket.session = entry.id.clone();
        if !entry.directory.is_empty() {
            self.directory = entry.directory.clone();
        }
        self.refresh();
    }

    fn refresh(&mut self) {
        let Some(server) = self.server.clone() else {
            return;
        };
        let id = self.ticket.session.clone();
        if id.is_empty()
            || !self
                .index
                .sessions
                .iter()
                .any(|s| s.id == id && s.project == self.project())
        {
            return;
        }
        if let Some(stream) = &self.stream {
            stream.watch(&id)
        }
        self.projection.begin();
        self.start("Loading transcript…", move || {
            server.snapshot(&id).map(Box::new).map(Update::Loaded)
        });
    }

    pub fn subscribe(&mut self) {
        if let Some(server) = &self.server {
            self.stream = Some(server.events(self.wake.clone()));
            self.online = false;
        }
    }

    pub fn poll(&mut self, talk: &mut Option<Transcript>) -> bool {
        let mut changed = false;
        if let Some(stream) = &self.stream {
            for frame in stream.drain() {
                changed |= self.frame(frame, talk);
            }
        }
        while let Ok((ticket, receipt)) = self.receipts.try_recv() {
            self.received(ticket, receipt, talk);
            changed = true;
        }
        changed | self.read_result(talk)
    }

    fn read_result(&mut self, talk: &mut Option<Transcript>) -> bool {
        let result = loop {
            match self.results.try_recv() {
                Ok((ticket, msg)) if ticket == self.ticket => break msg,
                Ok(_) => continue,
                Err(_) => return false,
            }
        };
        match result {
            Err(error) => {
                self.projection = Projection::default();
                self.status = error.label()
            }
            Ok(Update::Connected(server, version)) => {
                if self
                    .address
                    .replace(server.address)
                    .is_some_and(|prior| prior != server.address)
                {
                    self.turns.clear();
                    self.ticket.session.clear();
                    self.ticket.project.clear();
                    self.directory.clear();
                }
                self.version = version;
                self.server = Some(server.clone());
                self.start("Loading projects…", move || {
                    server.index().map(Update::Listed)
                });
            }
            Ok(Update::Listed(index)) => {
                self.index = index;
                let project = self
                    .index
                    .projects
                    .iter()
                    .find(|p| p.id == self.project())
                    .or_else(|| self.index.projects.first())
                    .map(|p| p.id.clone());
                if let Some(p) = project {
                    let session = self.ticket.session.clone();
                    self.choose(&p, Some(&session));
                } else {
                    self.ticket.project.clear();
                    self.ticket.session.clear();
                    self.directory.clear();
                    self.status = "No projects"
                }
            }
            Ok(Update::Loaded(t)) => {
                self.active_sessions = t.active_sessions.clone();
                self.turns
                    .entry(self.ticket.session.clone())
                    .or_default()
                    .reconcile(&t);
                self.status = if t.talk.messages.is_empty() {
                    "No messages"
                } else {
                    "Connected"
                };
                *talk = Some(self.projection.install(t.talk, self.now));
            }
        }
        true
    }
}

impl Sessions {
    pub fn turn(&self) -> Option<&Turn> {
        self.turns.get(self.session())
    }

    fn frame(&mut self, frame: Incoming, talk: &mut Option<Transcript>) -> bool {
        match frame {
            Incoming::Opened | Incoming::Reconnected => {
                self.online = true;
                self.refresh();
                true
            }
            Incoming::StreamDown(_) | Incoming::Unanswered(_) => {
                self.online = false;
                for turn in self.turns.values_mut() {
                    turn.permissions.abandon_sending();
                }
                if let Some(t) = talk {
                    self.projection.gaps = t.open_steps();
                }
                true
            }
            frame => {
                let Some(event) = Event::decode(frame) else {
                    return false;
                };
                if !event.matches(self.session(), self.project()) {
                    return false;
                }
                let kind = event.kind.as_str();
                if let Some(sid) = event.data["sessionID"].as_str() {
                    match kind {
                        "session.execution.started" => {
                            self.active_sessions.insert(sid.to_owned());
                        }
                        "session.execution.succeeded"
                        | "session.execution.interrupted"
                        | "session.execution.failed" => {
                            self.active_sessions.remove(sid);
                        }
                        _ => {}
                    }
                }
                if kind == "session.renamed"
                    && let Some(title) = event.data["title"].as_str()
                    && let Some(entry) = self
                        .index
                        .sessions
                        .iter_mut()
                        .find(|s| s.id == self.ticket.session)
                {
                    entry.title = title.into();
                }
                self.turns
                    .entry(self.ticket.session.clone())
                    .or_default()
                    .event(kind, &event.data);
                let refresh = matches!(
                    kind,
                    "session.model.selected"
                        | "session.execution.succeeded"
                        | "session.execution.interrupted"
                        | "session.execution.failed"
                        | "permission.asked"
                        | "permission.replied"
                );
                self.projection.event(event, talk, self.now);
                if refresh {
                    self.refresh()
                }
                true
            }
        }
    }

    // Mutations outlive selection changes. The receipt channel belongs to
    // one connection, and never shares the cancellable read queue.
    fn write(&self, action: impl FnOnce(&Server, &str) -> Receipt + Send + 'static) {
        let server = self.server.clone().unwrap();
        let (ticket, tx, wake) = (self.ticket.clone(), self.writes.clone(), self.wake.clone());
        std::thread::spawn(move || {
            let receipt = action(&server, &ticket.session);
            if tx.send((ticket, receipt)).is_ok() {
                wake()
            }
        });
    }
    pub fn create(&mut self) {
        if !self.online || self.creating || self.index.projects.is_empty() {
            return;
        }
        let Some(p) = self.index.projects.iter().find(|p| p.id == self.project()) else {
            return;
        };
        let dir = if !self.directory.is_empty() {
            self.directory.clone()
        } else {
            p.directory.clone()
        };
        if dir.is_empty() {
            self.status = "Project has no directory";
            return;
        }
        self.creating = true;
        self.write(move |s, _| Receipt::Create(s.create(&dir)));
    }
    pub fn select_model(&mut self, model: crate::models::Model) {
        if !self.online || self.projection.loading {
            return;
        }
        let Some(turn) = self.turns.get_mut(&self.ticket.session) else {
            return;
        };
        if turn.switching
            || turn.phase.busy()
            || turn.pending.is_some()
            || !turn.catalog.choices.contains(&model)
        {
            return;
        }
        turn.requested = Some(model.clone());
        turn.switching = true;
        turn.model_error = None;
        self.show_models = false;
        self.write(move |s, id| Receipt::Model(s.switch_model(id, &model)));
    }

    pub fn move_plan_task(&mut self, view_id: &str, index: usize, delta: isize) -> bool {
        let Some(turn) = self.turns.get_mut(&self.ticket.session) else {
            return false;
        };
        turn.plans.move_task(view_id, index, delta)
    }

    pub fn submit_plan(&mut self, view_id: &str, revision: u64) -> bool {
        let text = {
            let Some(turn) = self.turns.get_mut(&self.ticket.session) else {
                return false;
            };
            let Some(text) = turn.plans.begin_submit(view_id, revision) else {
                return false;
            };
            text
        };
        if !self.send(text) {
            return false;
        }
        if let Some(turn) = self.turns.get_mut(&self.ticket.session)
            && let Some((msg_id, _)) = &turn.pending
        {
            turn.plans
                .mark_submitting(view_id, revision, msg_id.clone());
        }
        true
    }

    pub fn send(&mut self, text: String) -> bool {
        self.send_rich(text, None, Vec::new(), Vec::new())
    }

    pub fn send_rich(
        &mut self,
        text: String,
        command: Option<String>,
        files: Vec<serde_json::Value>,
        skills: Vec<serde_json::Value>,
    ) -> bool {
        if !self.online
            || self.session().is_empty()
            || self.projection.loading
            || (text.trim().is_empty() && files.is_empty() && command.is_none())
        {
            return false;
        }
        let turn = self.turns.entry(self.ticket.session.clone()).or_default();
        if !turn.model_ready() || turn.phase.busy() || turn.pending.is_some() {
            return false;
        }
        turn.model_error = None;
        if let Some(cmd) = command {
            turn.phase = Phase::Sending;
            self.write(move |s, sid| Receipt::Command(s.run_command(sid, &cmd, &text, files)));
            return true;
        }
        let id = opencode_kit::client::message_id();
        turn.pending = Some((id.clone(), text.clone()));
        turn.phase = Phase::Sending;
        self.write(move |s, sid| {
            Receipt::Prompt(id.clone(), s.prompt_rich(sid, &id, &text, files, skills))
        });
        true
    }

    pub fn select_agent(&mut self, agent: String) {
        if !self.online || self.session().is_empty() {
            return;
        }
        let wanted = agent.clone();
        self.write(move |s, sid| Receipt::Agent(wanted.clone(), s.switch_agent(sid, &wanted)));
    }

    pub fn fork(&mut self) {
        if !self.online || self.session().is_empty() {
            return;
        }
        self.write(|s, sid| Receipt::Fork(s.fork(sid)));
    }

    pub fn compact(&mut self) {
        if !self.online || self.session().is_empty() {
            return;
        }
        self.write(|s, sid| Receipt::Compact(s.compact(sid)));
    }

    pub fn toggle_archived(&mut self) {
        self.show_archived = !self.show_archived;
        if self.show_archived && self.server.is_some() {
            self.write(|s, _| Receipt::ArchivedList(s.list_archived_sessions()));
        }
    }

    pub fn is_session_running(&self, id: &str) -> bool {
        self.active_sessions.contains(id) || self.turns.get(id).is_some_and(|t| t.phase.busy())
    }
    pub fn retry_prompt(&mut self) {
        if !self.online || self.projection.loading {
            return;
        }
        if let Some(t) = self.turns.get_mut(&self.ticket.session)
            && t.model_ready()
            && t.phase == Phase::Retry
            && let Some((id, text)) = t.pending.clone()
        {
            t.model_error = None;
            t.phase = Phase::Sending;
            self.write(move |s, sid| Receipt::Prompt(id.clone(), s.prompt(sid, &id, &text)));
        }
    }
    #[cfg(test)]
    pub fn set_fixture_selection(&mut self, project: &str, session: &str) {
        self.ticket.project = project.into();
        self.ticket.session = session.into();
    }

    #[cfg(test)]
    pub fn set_fixture_directory(&mut self, directory: &str) {
        self.directory = directory.into();
    }

    pub fn filtered_sessions<'a>(&'a self, query: &str) -> Vec<&'a crate::connection::Entry> {
        let q = query.trim().to_ascii_lowercase();
        let target_dir = &self.directory;
        let source = if self.show_archived {
            &self.archived_sessions
        } else {
            &self.index.sessions
        };
        source
            .iter()
            .filter(|s| {
                s.project == self.project()
                    && (target_dir.is_empty()
                        || s.directory.is_empty()
                        || crate::connection::same_dir(&s.directory, target_dir))
                    && (q.is_empty()
                        || s.title.to_ascii_lowercase().contains(&q)
                        || s.id.to_ascii_lowercase().contains(&q))
            })
            .collect()
    }

    pub fn decide_permission(&mut self, request_id: String, decision: &'static str) -> bool {
        if !self.online || !crate::permissions::valid_decision(decision) {
            return false;
        }
        let Some(turn) = self.turns.get_mut(&self.ticket.session) else {
            return false;
        };
        if !turn.permissions.begin_reply(&request_id) {
            return false;
        }
        let id = request_id.clone();
        self.write(move |s, session| {
            Receipt::Permission(id.clone(), s.reply_permission(session, &id, decision))
        });
        true
    }

    pub fn stop(&mut self) {
        if let Some(t) = self.turns.get_mut(&self.ticket.session)
            && t.phase == Phase::Running
        {
            t.phase = Phase::Stopping;
            self.write(|s, sid| Receipt::Stop(s.stop(sid)));
        }
    }
    fn received(&mut self, ticket: Ticket, receipt: Receipt, talk: &mut Option<Transcript>) {
        let selected =
            ticket.project == self.ticket.project && ticket.session == self.ticket.session;
        let turn = self.turns.entry(ticket.session.clone()).or_default();
        match receipt {
            Receipt::Model(result) => {
                turn.switching = false;
                turn.model_error = result.err().map(|e| e.label());
                if selected {
                    self.refresh()
                }
            }
            Receipt::Create(result) => {
                self.creating = false;
                match result {
                    Ok(entry) => {
                        let id = entry.id.clone();
                        let project = entry.project.clone();
                        let dir = entry.directory.clone();
                        self.index.sessions.retain(|s| s.id != id);
                        self.index.sessions.insert(0, entry);
                        if ticket == self.ticket && project == self.ticket.project {
                            *talk = None;
                            let target_dir = if dir.is_empty() {
                                None
                            } else {
                                Some(dir.as_str())
                            };
                            self.choose_in(&project, target_dir, Some(&id));
                        }
                    }
                    Err(_) => self.status = "Create failed · Refresh before retry",
                }
            }
            Receipt::Prompt(id, result) => {
                if turn.pending.as_ref().is_none_or(|(mid, _)| *mid != id) {
                    return;
                }
                if result.is_ok() {
                    turn.pending = None;
                    if turn.phase == Phase::Sending {
                        turn.phase = Phase::Running
                    }
                } else {
                    turn.model_error = result.err().map(|e| e.label());
                    turn.phase = Phase::Checking;
                    if selected {
                        self.refresh()
                    }
                }
            }
            Receipt::Command(result) => {
                if result.is_ok() {
                    if turn.phase == Phase::Sending {
                        turn.phase = Phase::Running;
                    }
                } else {
                    turn.model_error = result.err().map(|e| e.label());
                    turn.phase = Phase::Idle;
                }
                if selected {
                    self.refresh()
                }
            }
            Receipt::Agent(agent, result) => {
                if result.is_ok() {
                    self.active_agents.insert(ticket.session, agent);
                } else {
                    turn.model_error = result.err().map(|e| e.label());
                }
            }
            Receipt::Fork(result) => match result {
                Ok(entry) => {
                    let id = entry.id.clone();
                    let project = entry.project.clone();
                    let dir = entry.directory.clone();
                    self.index.sessions.retain(|s| s.id != id);
                    self.index.sessions.insert(0, entry);
                    if ticket.project == self.ticket.project {
                        *talk = None;
                        let target_dir = (!dir.is_empty()).then_some(dir.as_str());
                        self.choose_in(&project, target_dir, Some(&id));
                    }
                }
                Err(_) => self.status = "Fork failed",
            },
            Receipt::Compact(result) => {
                if result.is_err() {
                    turn.model_error = Some("Compaction failed");
                } else if selected {
                    self.refresh()
                }
            }
            Receipt::ArchivedList(result) => {
                if let Ok(list) = result {
                    self.archived_sessions = list;
                }
            }
            Receipt::Stop(result) => {
                if turn.phase == Phase::Stopping && !matches!(result, Ok(true)) {
                    turn.phase = Phase::Failed;
                    if selected {
                        self.refresh()
                    }
                }
            }
            Receipt::Permission(id, result) => {
                turn.permissions.finish_reply(&id, result);
                if selected {
                    self.refresh()
                }
            }
        }
    }
}
