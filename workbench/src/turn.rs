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
    pub catalog: crate::models::Catalog,
    pub switching: bool,
    pub requested: Option<crate::models::Model>,
    pub model_error: Option<&'static str>,
    pub phase: Phase,
    pub pending: Option<(String, String)>,
    pub permissions: crate::permissions::Permissions,
    pub tools: Vec<crate::tools::ToolRow>,
    pub plans: crate::plan_view::Plans,
}
impl Turn {
    // Don't submit on the previous model after an unsuccessful switch.
    pub fn model_ready(&self) -> bool {
        !self.switching
            && self
                .catalog
                .available()
                .is_some_and(|m| self.requested.as_ref().is_none_or(|wanted| wanted == m))
    }

    pub fn reconcile(&mut self, s: &Snapshot) {
        match &s.catalog {
            Ok(c) => {
                self.catalog = c.clone();
                if self.model_ready() {
                    self.requested = None;
                }
            }
            Err(e) => {
                self.catalog = Default::default();
                self.model_error = Some(e.label());
            }
        }
        self.permissions.reconcile(&s.permissions);
        self.tools = s.tools.clone();
        self.plans.reconcile(&s.talk);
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
            "permission.asked" => self.permissions.asked(data),
            "permission.replied" => self.permissions.replied(data),
            "session.execution.started" if self.phase != Phase::Stopping => {
                self.phase = Phase::Running
            }
            "session.retry.scheduled" if data["error"]["type"] != "aborted" => {
                self.model_error = Some(crate::models::inference_error(&data["error"]));
            }
            "session.step.failed" | "session.execution.failed"
                if data["error"]["type"] != "aborted" =>
            {
                self.model_error = Some(crate::models::inference_error(&data["error"]));
                if kind == "session.execution.failed" {
                    self.phase = Phase::Failed
                }
            }
            "session.execution.succeeded" => {
                self.model_error = None;
                self.phase = Phase::Completed
            }
            "session.execution.interrupted" => self.phase = Phase::Stopped,
            "session.execution.failed" => self.phase = Phase::Failed,
            _ => {}
        }
    }
}
pub enum Receipt {
    Model(Result<(), Failure>),
    Prompt(String, Result<(), Failure>),
    Command(Result<(), Failure>),
    Agent(String, Result<(), Failure>),
    Stop(Result<bool, Failure>),
    Create(Result<Entry, Failure>),
    Fork(Result<Entry, Failure>),
    Compact(Result<(), Failure>),
    ArchivedList(Result<Vec<Entry>, Failure>),
    Permission(String, Result<(), Failure>),
}
