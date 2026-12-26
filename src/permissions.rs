use crate::connection::Failure;
use opencode_kit::model::{Pending, PermissionInput, parse_permission};
use serde_json::Value;

const MAX_FIELD_CHARS: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplyState {
    Idle,
    Sending,
    Failed(&'static str),
}

#[derive(Clone, Debug)]
pub struct Permission {
    pub id: String,
    pub action: String,
    pub resources: Vec<String>,
    pub message: String,
    pub arguments: Vec<(String, String)>,
    pub reply: ReplyState,
}

impl Permission {
    fn from_value(value: &Value) -> Option<Self> {
        let Pending::Permission {
            id,
            action,
            resources,
            message,
            input,
            ..
        } = parse_permission(value)?
        else {
            return None;
        };
        let arguments = match input.as_deref() {
            Some(PermissionInput::Arguments(pairs)) => pairs
                .iter()
                .map(|(k, v)| (sanitize_inline(k, 80), sanitize_inline(v, MAX_FIELD_CHARS)))
                .collect(),
            Some(PermissionInput::Publish {
                title,
                provider,
                destination,
                visibility,
            }) => vec![
                ("title".into(), sanitize_inline(title, MAX_FIELD_CHARS)),
                ("provider".into(), sanitize_inline(provider, 120)),
                (
                    "destination".into(),
                    sanitize_inline(destination, MAX_FIELD_CHARS),
                ),
                ("visibility".into(), sanitize_inline(visibility, 80)),
            ],
            None => Vec::new(),
        };
        Some(Self {
            id,
            action: sanitize_inline(&action, 120),
            resources: resources
                .into_iter()
                .map(|r| sanitize_inline(&r, MAX_FIELD_CHARS))
                .collect(),
            message: sanitize_inline(&message, MAX_FIELD_CHARS),
            arguments,
            reply: ReplyState::Idle,
        })
    }

    pub fn is_sending(&self) -> bool {
        self.reply == ReplyState::Sending
    }
}

#[derive(Default, Debug)]
pub struct Permissions {
    queue: Vec<Permission>,
    pub notice: Option<&'static str>,
}

impl Permissions {
    pub fn len(&self) -> usize {
        self.queue.len()
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    pub fn current(&self) -> Option<&Permission> {
        self.queue.first()
    }

    pub fn reconcile(&mut self, list: &[Value]) {
        let mut next = Vec::with_capacity(list.len());
        for raw in list {
            let Some(mut parsed) = Permission::from_value(raw) else {
                continue;
            };
            if next.iter().any(|p: &Permission| p.id == parsed.id) {
                continue;
            }
            if let Some(existing) = self.queue.iter().find(|p| p.id == parsed.id) {
                parsed.reply = existing.reply;
            }
            next.push(parsed);
        }
        self.queue = next;
    }

    pub fn asked(&mut self, data: &Value) {
        let Some(parsed) = Permission::from_value(data) else {
            return;
        };
        if self.queue.iter().any(|p| p.id == parsed.id) {
            return;
        }
        self.notice = None;
        self.queue.push(parsed);
    }

    pub fn replied(&mut self, data: &Value) {
        let Some(id) = data["requestID"]
            .as_str()
            .or_else(|| data["id"].as_str())
            .filter(|s| !s.is_empty())
        else {
            return;
        };
        self.queue.retain(|p| p.id != id);
    }

    /// Disconnect/retry abandons in-flight Sending state without inferring approval or denial.
    pub fn abandon_sending(&mut self) {
        for req in &mut self.queue {
            if req.reply == ReplyState::Sending {
                req.reply = ReplyState::Idle;
            }
        }
    }

    pub fn begin_reply(&mut self, id: &str) -> bool {
        let Some(req) = self.queue.iter_mut().find(|p| p.id == id) else {
            return false;
        };
        if req.reply == ReplyState::Sending {
            return false;
        }
        req.reply = ReplyState::Sending;
        self.notice = None;
        true
    }

    pub fn finish_reply(&mut self, id: &str, result: Result<(), Failure>) {
        match result {
            Ok(()) => {
                self.queue.retain(|p| p.id != id);
                self.notice = None;
            }
            Err(Failure::Stale) => {
                self.queue.retain(|p| p.id != id);
                self.notice = Some(Failure::Stale.label());
            }
            Err(err) => {
                if let Some(req) = self.queue.iter_mut().find(|p| p.id == id) {
                    req.reply = ReplyState::Failed(err.label());
                }
            }
        }
    }
}

pub fn sanitize_inline(raw: &str, max_chars: usize) -> String {
    let mut out = String::with_capacity(raw.len().min(max_chars));
    let mut count = 0usize;
    let mut truncated = false;
    for ch in raw.chars() {
        let safe = if ch == '\n' || ch == '\r' || ch == '\t' {
            ' '
        } else if ch.is_control() {
            continue;
        } else {
            ch
        };
        if count == max_chars {
            truncated = true;
            break;
        }
        out.push(safe);
        count += 1;
    }
    if truncated {
        out.push('…');
    }
    out
}

pub fn valid_decision(decision: &str) -> bool {
    matches!(decision, "once" | "reject")
}
