use opencode_kit::{
    client::{EventHub, EventReceiver, Incoming, Server},
    model::Transcript,
};
use serde_json::Value;
use std::{collections::HashSet, time::Duration};

pub struct Stream {
    hub: EventHub,
    receiver: EventReceiver,
}
impl Stream {
    pub fn new(server: Server, wake: rune::Waker) -> Self {
        let hub = EventHub::start(server, Duration::from_secs(45));
        let receiver = hub.subscribe(wake);
        Self { hub, receiver }
    }
    pub fn watch(&self, id: &str) {
        if let Some(filter) = self.hub.stream_filter() {
            filter.replace_watched([id]);
        }
    }
    pub fn drain(&self) -> Vec<Incoming> {
        self.receiver.try_iter().collect()
    }
}

pub struct Event {
    pub kind: String,
    pub data: Value,
}
impl Event {
    pub fn decode(frame: Incoming) -> Option<Self> {
        let (kind, data) = match frame {
            Incoming::Event { ty, data } => (ty, data),
            Incoming::Delta(d) => (d.kind.as_str().into(), d.to_value()),
            Incoming::PartLifecycle(d) => (d.kind.as_str().into(), d.to_value()),
            Incoming::StepStreamed(d) => ("session.step.streamed".into(), d.to_value()),
            Incoming::ToolEvent(d) => (
                d.kind.as_str().into(),
                d.materialize_full_data()
                    .unwrap_or_else(|| d.lightweight_event_data()),
            ),
            _ => return None,
        };
        Some(Self { kind, data })
    }
    pub fn matches(&self, session: &str, project: &str) -> bool {
        !session.is_empty()
            && self.data["sessionID"] == session
            && self.data["projectID"]
                .as_str()
                .is_none_or(|id| id == project)
    }
    pub fn apply(&self, t: &mut Transcript, gaps: &mut HashSet<String>, now: i64) {
        let d = &self.data;
        if self.kind == "session.inbox.enqueued" && d["item"]["type"] == "user" {
            let user = serde_json::json!({
                "sessionID":d["sessionID"],
                "messageID":d["inboxID"],
                "text":d["item"]["payload"]["text"]
            });
            t.apply("session.user.message", &user, now);
        } else {
            t.apply_caught_from(&self.kind, d, now, gaps);
        }
    }
}

#[derive(Default)]
pub struct Projection {
    pub gaps: HashSet<String>,
    buffered: Vec<Event>,
    pub loading: bool,
}
impl Projection {
    pub fn begin(&mut self) {
        self.buffered.clear();
        self.loading = true;
    }
    pub fn event(&mut self, event: Event, talk: &mut Option<Transcript>, now: i64) {
        if self.loading {
            self.buffered.push(event)
        } else if let Some(t) = talk {
            event.apply(t, &mut self.gaps, now)
        }
    }
    pub fn install(&mut self, mut t: Transcript, now: i64) -> Transcript {
        self.loading = false;
        // A completed step already includes all of its deltas. An open step's
        // REST text is empty until text.ended, so replay only its live suffix.
        let closed: HashSet<_> = t
            .messages
            .iter()
            .filter_map(|m| match m {
                opencode_kit::model::Message::Assistant(a) if a.completed.is_some() => {
                    Some(a.id.clone())
                }
                _ => None,
            })
            .collect();
        for event in self.buffered.drain(..) {
            if event.data["assistantMessageID"]
                .as_str()
                .is_some_and(|id| closed.contains(id))
            {
                continue;
            }
            event.apply(&mut t, &mut self.gaps, now);
        }
        t
    }
}
