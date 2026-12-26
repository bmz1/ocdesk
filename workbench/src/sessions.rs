use crate::connection::{Failure, Index, Server};
use opencode_kit::model::Transcript;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
    mpsc,
};

enum Update {
    Connected(Arc<Server>, String),
    Listed(Index),
    Loaded(Box<Transcript>),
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
    jobs: mpsc::Sender<(Ticket, Job)>,
    results: mpsc::Receiver<(Ticket, ResultMessage)>,
    generation: Arc<AtomicU64>,
    server: Option<Arc<Server>>,
    pub version: String,
    pub index: Index,
    ticket: Ticket,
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
        Self {
            base,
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
            status: "Connecting…",
        }
    }
    pub fn project(&self) -> &str {
        &self.ticket.project
    }
    pub fn session(&self) -> &str {
        &self.ticket.session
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
        self.server = None;
        self.version.clear();
        self.index.projects.clear();
        self.index.sessions.clear();
        self.start("Connecting…", move || {
            let (server, version) = Server::connect(&base)?;
            Ok(Update::Connected(Arc::new(server), version))
        });
    }

    pub fn choose(&mut self, project: &str, session: Option<&str>) {
        let Some(server) = self.server.clone() else {
            return;
        };

        self.ticket.project = project.into();
        let mut matches = self.index.sessions.iter().filter(|s| s.project == project);
        let selected = session
            .and_then(|id| matches.clone().find(|s| s.id == id))
            .or_else(|| matches.next());
        let Some(entry) = selected else {
            self.invalidate();
            self.ticket.session.clear();
            self.status = "No sessions";
            return;
        };
        self.ticket.session = entry.id.clone();
        let id = entry.id.clone();
        self.start("Loading transcript…", move || {
            server.history(&id).map(Box::new).map(Update::Loaded)
        });
    }

    pub fn poll(&mut self, talk: &mut Option<Transcript>) -> bool {
        let result = loop {
            match self.results.try_recv() {
                Ok((ticket, msg)) if ticket == self.ticket => break msg,
                Ok(_) => continue,
                Err(_) => return false,
            }
        };
        match result {
            Err(error) => self.status = error.label(),
            Ok(Update::Connected(server, version)) => {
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
                    self.status = "No projects"
                }
            }
            Ok(Update::Loaded(t)) => {
                self.status = if t.messages.is_empty() {
                    "No messages"
                } else {
                    "Connected"
                };
                *talk = Some(*t);
            }
        }
        true
    }
}
