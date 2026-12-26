use crate::permissions::sanitize_inline;
use opencode_kit::model::{Message, Part, Transcript};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

pub const PLAN_VERSION: u64 = 1;
const MAX_PAYLOAD_BYTES: usize = 16 * 1024;
const MAX_TASKS: usize = 50;
const MAX_ID_CHARS: usize = 64;
const MAX_TEXT_CHARS: usize = 240;
const MAX_FALLBACK_CHARS: usize = 1024;
const SUBMITTED_PREFIX: &str = "Reviewed plan (view_id=";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanTask {
    pub id: String,
    pub title: String,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubmitState {
    Draft,
    Submitting(String),
    Submitted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanEntry {
    pub view_id: String,
    pub session_id: String,
    pub revision: u64,
    pub title: String,
    pub tasks: Vec<PlanTask>,
    pub can_reorder: bool,
    pub can_submit: bool,
    pub dirty: bool,
    pub submit: SubmitState,
}

impl PlanEntry {
    pub fn is_locked(&self) -> bool {
        !matches!(self.submit, SubmitState::Draft)
    }

    pub fn move_task(&mut self, index: usize, delta: isize) -> bool {
        if !self.can_reorder || self.is_locked() {
            return false;
        }
        let target = index as isize + delta;
        if index >= self.tasks.len() || target < 0 || target as usize >= self.tasks.len() {
            return false;
        }
        self.tasks.swap(index, target as usize);
        self.dirty = true;
        true
    }

    pub fn format_submission(&self) -> String {
        let mut out = format!(
            "{SUBMITTED_PREFIX}{}, revision={}):",
            self.view_id, self.revision
        );
        for (i, task) in self.tasks.iter().enumerate() {
            out.push_str(&format!("\n{}. [{}] {}", i + 1, task.id, task.title));
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FallbackPlan {
    pub reason: String,
    pub text: String,
}

#[derive(Default, Debug)]
pub struct Plans {
    active: BTreeMap<String, PlanEntry>,
    pub fallbacks: Vec<FallbackPlan>,
}

impl Plans {
    pub fn active(&self) -> impl Iterator<Item = &PlanEntry> {
        self.active.values()
    }

    #[cfg(test)]
    pub fn get(&self, view_id: &str) -> Option<&PlanEntry> {
        self.active.get(view_id)
    }

    pub fn has_any(&self) -> bool {
        !self.active.is_empty() || !self.fallbacks.is_empty()
    }

    pub fn move_task(&mut self, view_id: &str, index: usize, delta: isize) -> bool {
        self.active
            .get_mut(view_id)
            .is_some_and(|e| e.move_task(index, delta))
    }

    pub fn begin_submit(&mut self, view_id: &str, revision: u64) -> Option<String> {
        let entry = self.active.get(view_id)?;
        if entry.revision != revision || !entry.can_submit || entry.is_locked() {
            return None;
        }
        Some(entry.format_submission())
    }

    pub fn mark_submitting(&mut self, view_id: &str, revision: u64, msg_id: String) {
        if let Some(entry) = self.active.get_mut(view_id)
            && entry.revision == revision
            && matches!(entry.submit, SubmitState::Draft)
        {
            entry.submit = SubmitState::Submitting(msg_id);
        }
    }

    pub fn reconcile(&mut self, transcript: &Transcript) {
        let session = transcript.session.as_str();
        let mut submitted: BTreeMap<(String, u64), Vec<String>> = BTreeMap::new();
        let mut latest: BTreeMap<String, PlanEntry> = BTreeMap::new();
        let mut fallbacks = Vec::new();

        for message in &transcript.messages {
            match message {
                Message::User { text, .. } => {
                    if let Some((view_id, revision, order)) = parse_submission(&text.as_cow()) {
                        submitted.insert((view_id, revision), order);
                    }
                }
                Message::Assistant(answer) => {
                    for part in &answer.parts {
                        let Part::Text { text } = part else {
                            continue;
                        };
                        for block in extract_fences(&text.as_cow()) {
                            match parse_block(block, session) {
                                Ok(entry) => {
                                    let replace = latest
                                        .get(&entry.view_id)
                                        .is_none_or(|prev| entry.revision > prev.revision);
                                    if replace {
                                        latest.insert(entry.view_id.clone(), entry);
                                    }
                                }
                                Err(fallback) => fallbacks.push(fallback),
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        let mut next = BTreeMap::new();
        for (view_id, mut entry) in latest {
            if let Some(order) = submitted.get(&(view_id.clone(), entry.revision))
                && apply_order(&mut entry.tasks, order)
            {
                entry.dirty = false;
                entry.submit = SubmitState::Submitted;
            } else if let Some(prev) = self.active.get(&view_id)
                && prev.revision == entry.revision
            {
                // Preserve unsent local edits and in-flight submission locks across refreshes.
                entry.tasks = prev.tasks.clone();
                entry.dirty = prev.dirty;
                entry.submit = prev.submit.clone();
            }
            next.insert(view_id, entry);
        }
        self.active = next;
        self.fallbacks = fallbacks;
    }
}

fn valid_id(raw: &str) -> bool {
    !raw.is_empty()
        && raw.len() <= MAX_ID_CHARS
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn fallback(reason: impl Into<String>, raw: &str) -> FallbackPlan {
    FallbackPlan {
        reason: reason.into(),
        text: sanitize_inline(raw, MAX_FALLBACK_CHARS),
    }
}

fn parse_block(raw: &str, active_session: &str) -> Result<PlanEntry, FallbackPlan> {
    if raw.len() > MAX_PAYLOAD_BYTES {
        return Err(fallback(
            format!("Plan exceeds {MAX_PAYLOAD_BYTES} byte limit"),
            raw,
        ));
    }
    let value: Value =
        serde_json::from_str(raw).map_err(|_| fallback("Invalid plan JSON payload", raw))?;
    let Some(obj) = value.as_object() else {
        return Err(fallback("Plan payload must be a JSON object", raw));
    };
    let Some(version) = obj.get("version").and_then(Value::as_u64) else {
        let shown = obj
            .get("version")
            .map(|v| sanitize_inline(&v.to_string(), 32))
            .unwrap_or_else(|| "missing".into());
        return Err(fallback(format!("Unsupported plan version: {shown}"), raw));
    };
    if version != PLAN_VERSION {
        return Err(fallback(
            format!("Unsupported plan version: {version}"),
            raw,
        ));
    }
    let Some(view_id) = obj
        .get("view_id")
        .and_then(Value::as_str)
        .filter(|s| valid_id(s))
    else {
        return Err(fallback("Invalid or missing plan view_id", raw));
    };
    let Some(session_id) = obj
        .get("session_id")
        .and_then(Value::as_str)
        .filter(|s| valid_id(s))
    else {
        return Err(fallback("Invalid or missing plan session_id", raw));
    };
    if session_id != active_session {
        return Err(fallback("Plan belongs to a different session", raw));
    }
    let Some(revision) = obj
        .get("revision")
        .and_then(Value::as_u64)
        .filter(|&r| r >= 1)
    else {
        return Err(fallback("Invalid or missing plan revision", raw));
    };
    let title = obj
        .get("title")
        .and_then(Value::as_str)
        .map(|s| sanitize_inline(s, MAX_TEXT_CHARS))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Plan".into());
    let Some(actions) = obj.get("allowed_actions").and_then(Value::as_array) else {
        return Err(fallback("Invalid or missing allowed_actions", raw));
    };
    let mut can_reorder = false;
    let mut can_submit = false;
    for action in actions {
        match action.as_str() {
            Some("reorder") => can_reorder = true,
            Some("submit") => can_submit = true,
            Some(other) => {
                return Err(fallback(
                    format!("Unsupported plan action: {}", sanitize_inline(other, 40)),
                    raw,
                ));
            }
            None => return Err(fallback("Plan actions must be strings", raw)),
        }
    }
    let Some(raw_tasks) = obj.get("tasks").and_then(Value::as_array) else {
        return Err(fallback("Invalid or missing plan tasks", raw));
    };
    if raw_tasks.is_empty() || raw_tasks.len() > MAX_TASKS {
        return Err(fallback(
            format!("Plan must contain 1..={MAX_TASKS} tasks"),
            raw,
        ));
    }
    let mut seen = HashSet::with_capacity(raw_tasks.len());
    let mut tasks = Vec::with_capacity(raw_tasks.len());
    for item in raw_tasks {
        let Some(id) = item
            .get("id")
            .and_then(Value::as_str)
            .filter(|s| valid_id(s))
        else {
            return Err(fallback("Invalid or missing task id", raw));
        };
        if !seen.insert(id.to_owned()) {
            return Err(fallback(format!("Duplicate task id: {id}"), raw));
        }
        let Some(task_title) = item
            .get("title")
            .and_then(Value::as_str)
            .map(|s| sanitize_inline(s, MAX_TEXT_CHARS))
            .filter(|s| !s.is_empty())
        else {
            return Err(fallback(format!("Task {id} is missing title"), raw));
        };
        let detail = item
            .get("detail")
            .and_then(Value::as_str)
            .map(|s| sanitize_inline(s, MAX_TEXT_CHARS))
            .unwrap_or_default();
        tasks.push(PlanTask {
            id: id.into(),
            title: task_title,
            detail,
        });
    }
    Ok(PlanEntry {
        view_id: view_id.into(),
        session_id: session_id.into(),
        revision,
        title,
        tasks,
        can_reorder,
        can_submit,
        dirty: false,
        submit: SubmitState::Draft,
    })
}

fn extract_fences(markdown: &str) -> Vec<&str> {
    let mut blocks = Vec::new();
    let mut offset = 0usize;
    let mut open_plan: Option<(char, usize, usize)> = None;
    let mut open_other: Option<(char, usize)> = None;
    for raw_line in markdown.split_inclusive('\n') {
        let line_start = offset;
        offset += raw_line.len();
        let line = raw_line.trim_end_matches(['\r', '\n']);
        let trimmed = line.trim_start_matches(' ');
        if line.len() - trimmed.len() > 3 {
            continue;
        }
        let Some(ch) = trimmed.chars().next().filter(|c| matches!(c, '`' | '~')) else {
            continue;
        };
        let run = trimmed.chars().take_while(|&c| c == ch).count();
        if run < 3 {
            continue;
        }
        let after = &trimmed[run..];
        if let Some((oc, on, body_start)) = open_plan {
            if ch == oc && run >= on && after.trim().is_empty() {
                blocks.push(&markdown[body_start..line_start]);
                open_plan = None;
            }
        } else if let Some((oc, on)) = open_other {
            if ch == oc && run >= on && after.trim().is_empty() {
                open_other = None;
            }
        } else if ch == '`' && after.contains('`') {
            continue;
        } else if after.split_whitespace().next() == Some("workbench-plan") {
            open_plan = Some((ch, run, offset));
        } else {
            open_other = Some((ch, run));
        }
    }
    blocks
}

fn parse_submission(text: &str) -> Option<(String, u64, Vec<String>)> {
    let mut lines = text.lines();
    let head = lines.next()?;
    let rest = head.strip_prefix(SUBMITTED_PREFIX)?.strip_suffix("):")?;
    let (view_id, rev_str) = rest.split_once(", revision=")?;
    if !valid_id(view_id) {
        return None;
    }
    let revision = rev_str.parse::<u64>().ok().filter(|&r| r >= 1)?;
    let mut order = Vec::new();
    for line in lines {
        let after_num = line.split_once(". [")?.1;
        let id = after_num.split_once(']')?.0;
        if valid_id(id) {
            order.push(id.to_owned());
        }
    }
    (!order.is_empty()).then(|| (view_id.to_owned(), revision, order))
}

fn apply_order(tasks: &mut [PlanTask], order: &[String]) -> bool {
    if order.len() != tasks.len() {
        return false;
    }
    let mut seen = HashSet::with_capacity(order.len());
    if !order.iter().all(|id| seen.insert(id)) {
        return false;
    }
    let mut by_id: BTreeMap<String, PlanTask> =
        tasks.iter().cloned().map(|t| (t.id.clone(), t)).collect();
    if !order.iter().all(|id| by_id.contains_key(id)) {
        return false;
    }
    for (slot, id) in tasks.iter_mut().zip(order) {
        if let Some(task) = by_id.remove(id) {
            *slot = task;
        }
    }
    true
}
