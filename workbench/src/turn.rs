use crate::connection::{Entry, Failure, Snapshot};
use serde_json::Value;

#[derive(Default, Debug, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    Sending,
    Running,
    Stopping,
    Stopped,
    Failed,
    Completed,
    Checking,
    Retry,
}
impl Phase {
    pub fn busy(&self) -> bool {
        matches!(self, Self::Sending | Self::Running | Self::Stopping)
    }
    pub fn label(&self) -> &'static str {
        match self {
            Self::Idle => "Ready",
            Self::Sending => "Sending…",
            Self::Running => "Running",
            Self::Stopping => "Stopping…",
            Self::Stopped => "Stopped",
            Self::Failed => "Failed",
            Self::Completed => "Completed",
            Self::Checking => "Checking admission…",
            Self::Retry => "Admission unconfirmed",
        }
    }
}

#[derive(Default)]
pub struct Turn {
    pub phase: Phase,
    pub pending: Option<(String, String)>,
    pub permissions: Vec<Value>,
}
impl Turn {
    pub fn reconcile(&mut self, s: &Snapshot) {
        self.permissions = s.permissions.clone();
        if let Some((id, _)) = &self.pending {
            if s.talk.messages.iter().any(|m| m.id() == id)
                || s.inbox
                    .iter()
                    .any(|m| m["id"] == *id || m["inboxID"] == *id)
            {
                self.pending = None;
            } else if self.phase == Phase::Checking {
                self.phase = Phase::Retry;
                return;
            } else {
                return;
            }
        }
        if s.active {
            if self.phase != Phase::Stopping {
                self.phase = Phase::Running
            }
        } else if self.phase.busy() || matches!(self.phase, Phase::Checking | Phase::Retry) {
            self.phase = Phase::Idle;
        }
    }
    pub fn event(&mut self, kind: &str, data: &Value) {
        if self
            .pending
            .as_ref()
            .is_some_and(|(id, _)| data["inboxID"] == *id || data["messageID"] == *id)
        {
            self.pending = None;
        }
        match kind {
            "session.execution.started" if self.phase != Phase::Stopping => {
                self.phase = Phase::Running
            }
            "session.execution.succeeded" => self.phase = Phase::Completed,
            "session.execution.interrupted" => self.phase = Phase::Stopped,
            "session.execution.failed" => self.phase = Phase::Failed,
            _ => {}
        }
    }
}
pub enum Receipt {
    Prompt(String, Result<(), Failure>),
    Stop(Result<bool, Failure>),
    Create(Result<Entry, Failure>),
}
