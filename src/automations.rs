use crate::connection::{Failure, Server, encode_query_value, validate};
use rune::TextEdit;
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
    mpsc,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WhenKind {
    #[default]
    Every,
    Cron,
    In,
}

impl WhenKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Every => "Every",
            Self::Cron => "Cron",
            Self::In => "In",
        }
    }

    pub fn placeholder(self) -> &'static str {
        match self {
            Self::Every => "5 minutes",
            Self::Cron => "0 9 * * 1-5",
            Self::In => "10 minutes",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ScheduleRow {
    pub id: String,
    pub name: String,
    pub status: String,
    pub when_label: String,
    pub prompt: String,
    pub last_outcome: Option<String>,
}

enum Event {
    Loaded(Vec<ScheduleRow>),
    Mutated(Result<&'static str, Failure>),
}

pub struct AutomationsState {
    pub open: bool,
    pub loading: bool,
    pub busy: bool,
    pub notice: Option<(&'static str, bool)>,
    pub items: Vec<ScheduleRow>,
    pub name: TextEdit,
    pub prompt: TextEdit,
    pub when_kind: WhenKind,
    pub when_value: TextEdit,
    generation: Arc<AtomicU64>,
    ticket: u64,
    tx: mpsc::Sender<(u64, Event)>,
    rx: mpsc::Receiver<(u64, Event)>,
}

impl Default for AutomationsState {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            open: false,
            loading: false,
            busy: false,
            notice: None,
            items: Vec::new(),
            name: TextEdit::new(""),
            prompt: TextEdit::new(""),
            when_kind: WhenKind::Every,
            when_value: TextEdit::new("5 minutes"),
            generation: Arc::new(AtomicU64::new(0)),
            ticket: 0,
            tx,
            rx,
        }
    }
}

impl AutomationsState {
    pub fn close(&mut self) {
        self.open = false;
        self.name.focused = false;
        self.prompt.focused = false;
        self.when_value.focused = false;
    }

    pub fn load(&mut self, server: Arc<Server>, session_id: String, wake: rune::Waker) {
        self.ticket += 1;
        let ticket = self.ticket;
        self.generation.store(ticket, Ordering::Release);
        self.loading = true;
        self.notice = None;
        let current = self.generation.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let url = format!(
                "/api/experimental/schedule?sessionID={}",
                encode_query_value(&session_id)
            );
            let rows = server
                .get(&url)
                .map(|v| parse_schedules(&v))
                .unwrap_or_default();
            if current.load(Ordering::Acquire) == ticket
                && tx.send((ticket, Event::Loaded(rows))).is_ok()
            {
                wake();
            }
        });
    }

    pub fn mutate(
        &mut self,
        server: Arc<Server>,
        wake: rune::Waker,
        action: impl FnOnce(&Server) -> Result<&'static str, Failure> + Send + 'static,
    ) {
        if self.busy {
            return;
        }
        let ticket = self.ticket;
        self.busy = true;
        self.notice = None;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let res = action(&server);
            if tx.send((ticket, Event::Mutated(res))).is_ok() {
                wake();
            }
        });
    }

    pub fn poll(&mut self) -> (bool, bool) {
        let mut changed = false;
        let mut reload = false;
        while let Ok((ticket, ev)) = self.rx.try_recv() {
            match ev {
                Event::Loaded(rows) if ticket == self.ticket => {
                    self.items = rows;
                    self.loading = false;
                    changed = true;
                }
                Event::Mutated(res) => {
                    self.busy = false;
                    changed = true;
                    match res {
                        Ok(msg) => {
                            self.notice = Some((msg, false));
                            reload = true;
                        }
                        Err(err) => self.notice = Some((err.label(), true)),
                    }
                }
                _ => {}
            }
        }
        (changed, reload)
    }
}

pub fn parse_schedules(value: &Value) -> Vec<ScheduleRow> {
    value["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let id = row["id"].as_str()?.to_owned();
            let name = row["name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(&id)
                .to_owned();
            let status = row["status"].as_str().unwrap_or("active").to_owned();
            let prompt = row
                .pointer("/action/prompt")
                .or_else(|| row.get("prompt"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let when = &row["when"];
            let when_label = match when["type"].as_str() {
                Some("every") => format!("Every {}", when["every"].as_str().unwrap_or("?")),
                Some("cron") => format!("Cron {}", when["cron"].as_str().unwrap_or("?")),
                Some("in") => format!("In {}", when["in"].as_str().unwrap_or("?")),
                Some("at") => format!("At {}", when["at"].as_str().unwrap_or("?")),
                _ => "Manual".into(),
            };
            let last_outcome = row["lastOutcome"].as_str().map(str::to_owned);
            Some(ScheduleRow {
                id,
                name,
                status,
                when_label,
                prompt,
                last_outcome,
            })
        })
        .collect()
}

pub fn create_schedule(
    server: &Server,
    session_id: &str,
    name: String,
    prompt: String,
    kind: WhenKind,
    when_value: String,
) -> Result<&'static str, Failure> {
    validate(session_id)?;
    let trimmed_when = when_value.trim();
    let when_obj = match kind {
        WhenKind::Every => json!({ "every": trimmed_when }),
        WhenKind::Cron => json!({ "cron": trimmed_when }),
        WhenKind::In => json!({ "in": trimmed_when }),
    };
    let mut body = json!({
        "sessionID": session_id,
        "prompt": prompt.trim(),
        "when": when_obj,
    });
    if !name.trim().is_empty() {
        body["name"] = json!(name.trim());
    }
    server.post("/api/experimental/schedule", body)?;
    Ok("Automation created")
}

pub fn toggle_schedule(server: &Server, id: &str, pause: bool) -> Result<&'static str, Failure> {
    validate(id)?;
    let verb = if pause { "pause" } else { "resume" };
    server.post(
        &format!("/api/experimental/schedule/{id}/{verb}"),
        json!({}),
    )?;
    Ok(if pause {
        "Automation paused"
    } else {
        "Automation resumed"
    })
}

pub fn delete_schedule(server: &Server, id: &str) -> Result<&'static str, Failure> {
    validate(id)?;
    server.delete(&format!("/api/experimental/schedule/{id}"))?;
    Ok("Automation deleted")
}
