use crate::connection::{Failure, Server, encode_query_value, validate};
use rune::TextEdit;
use serde_json::Value;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
    mpsc,
};

pub const MAX_PREVIEW_BYTES: usize = 64 * 1024;
pub const MAX_PREVIEW_LINES: usize = 600;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum InspectorTab {
    #[default]
    Review,
    Subagents,
    Artifacts,
    Files,
}

impl InspectorTab {
    pub const ALL: &[InspectorTab] = &[
        InspectorTab::Review,
        InspectorTab::Subagents,
        InspectorTab::Artifacts,
        InspectorTab::Files,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Review => "Review",
            Self::Subagents => "Agents",
            Self::Artifacts => "Artifacts",
            Self::Files => "Files",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ChildSessionRow {
    pub id: String,
    pub project: String,
    pub directory: String,
    pub title: String,
    pub running: bool,
}

#[derive(Clone, Debug)]
pub struct JobRow {
    pub id: String,
    pub kind: String,
    pub status: String,
    pub title: String,
    pub subtitle: String,
    pub child_session_id: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ArtifactRow {
    pub id: String,
    pub provider: String,
    pub title: String,
    pub entry: String,
}

#[derive(Clone, Debug)]
pub struct FsEntry {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Preview {
    pub title: String,
    pub file_tabs: Vec<String>,
    pub active_file: String,
    pub lines: Vec<String>,
    pub truncated: bool,
    pub error: Option<&'static str>,
}

enum Event {
    Subagents(Result<(Vec<ChildSessionRow>, Vec<JobRow>), Failure>),
    Artifacts(Result<Vec<ArtifactRow>, Failure>),
    ArtifactPreview(Result<Preview, Failure>),
    Files(String, Result<Vec<FsEntry>, Failure>),
    FilePreview(Result<Preview, Failure>),
}

pub struct InspectorState {
    pub tab: InspectorTab,
    pub loading: bool,
    pub error: Option<&'static str>,
    pub children: Vec<ChildSessionRow>,
    pub jobs: Vec<JobRow>,
    pub artifacts: Vec<ArtifactRow>,
    pub selected_artifact: Option<String>,
    pub artifact_preview: Option<Preview>,
    pub current_path: String,
    pub file_filter: TextEdit,
    pub files: Vec<FsEntry>,
    pub file_preview: Option<Preview>,
    pub parent_session: Option<(String, String, String)>,
    generation: Arc<AtomicU64>,
    ticket: u64,
    tx: mpsc::Sender<(u64, Event)>,
    rx: mpsc::Receiver<(u64, Event)>,
}

impl Default for InspectorState {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tab: InspectorTab::Review,
            loading: false,
            error: None,
            children: Vec::new(),
            jobs: Vec::new(),
            artifacts: Vec::new(),
            selected_artifact: None,
            artifact_preview: None,
            current_path: String::new(),
            file_filter: TextEdit::new(""),
            files: Vec::new(),
            file_preview: None,
            parent_session: None,
            generation: Arc::new(AtomicU64::new(0)),
            ticket: 0,
            tx,
            rx,
        }
    }
}

impl InspectorState {
    fn next_ticket(&mut self) -> u64 {
        self.ticket += 1;
        self.generation.store(self.ticket, Ordering::Release);
        self.ticket
    }

    pub fn clear_session(&mut self, dir_changed: bool) {
        self.next_ticket();
        self.loading = false;
        self.error = None;
        self.children.clear();
        self.jobs.clear();
        self.artifacts.clear();
        self.selected_artifact = None;
        self.artifact_preview = None;
        self.parent_session = None;
        if dir_changed {
            self.current_path.clear();
            self.file_filter = TextEdit::new("");
            self.files.clear();
            self.file_preview = None;
        }
    }

    pub fn load_subagents(&mut self, server: Arc<Server>, session_id: String, wake: rune::Waker) {
        let ticket = self.next_ticket();
        self.loading = true;
        self.error = None;
        let current = self.generation.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let res = fetch_subagents(&server, &session_id);
            if current.load(Ordering::Acquire) == ticket
                && tx.send((ticket, Event::Subagents(res))).is_ok()
            {
                wake();
            }
        });
    }

    pub fn load_artifacts(
        &mut self,
        server: Arc<Server>,
        directory: String,
        session_id: String,
        wake: rune::Waker,
    ) {
        let ticket = self.next_ticket();
        self.loading = true;
        self.error = None;
        let current = self.generation.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let res = fetch_artifacts(&server, &directory, &session_id);
            if current.load(Ordering::Acquire) == ticket
                && tx.send((ticket, Event::Artifacts(res))).is_ok()
            {
                wake();
            }
        });
    }

    pub fn open_artifact(
        &mut self,
        server: Arc<Server>,
        directory: String,
        artifact_id: String,
        preferred_file: Option<String>,
        wake: rune::Waker,
    ) {
        let ticket = self.next_ticket();
        self.selected_artifact = Some(artifact_id.clone());
        self.loading = true;
        self.error = None;
        let current = self.generation.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let res = fetch_artifact_preview(&server, &directory, &artifact_id, preferred_file);
            if current.load(Ordering::Acquire) == ticket
                && tx.send((ticket, Event::ArtifactPreview(res))).is_ok()
            {
                wake();
            }
        });
    }

    pub fn load_files(
        &mut self,
        server: Arc<Server>,
        directory: String,
        rel_path: String,
        query: String,
        wake: rune::Waker,
    ) {
        let ticket = self.next_ticket();
        self.loading = true;
        self.error = None;
        let current = self.generation.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let res = fetch_files(&server, &directory, &rel_path, &query);
            if current.load(Ordering::Acquire) == ticket
                && tx.send((ticket, Event::Files(rel_path, res))).is_ok()
            {
                wake();
            }
        });
    }

    pub fn open_file(
        &mut self,
        server: Arc<Server>,
        directory: String,
        rel_path: String,
        wake: rune::Waker,
    ) {
        let ticket = self.next_ticket();
        self.loading = true;
        self.error = None;
        let current = self.generation.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let res = fetch_file_preview(&server, &directory, &rel_path);
            if current.load(Ordering::Acquire) == ticket
                && tx.send((ticket, Event::FilePreview(res))).is_ok()
            {
                wake();
            }
        });
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok((ticket, ev)) = self.rx.try_recv() {
            if ticket != self.ticket {
                continue;
            }
            self.loading = false;
            changed = true;
            match ev {
                Event::Subagents(Ok((children, jobs))) => {
                    self.error = None;
                    self.children = children;
                    self.jobs = jobs;
                }
                Event::Artifacts(Ok(list)) => {
                    self.error = None;
                    if self
                        .selected_artifact
                        .as_deref()
                        .is_none_or(|id| !list.iter().any(|a| a.id == id))
                    {
                        self.selected_artifact = None;
                        self.artifact_preview = None;
                    }
                    self.artifacts = list;
                }
                Event::ArtifactPreview(Ok(preview)) => {
                    self.error = None;
                    self.artifact_preview = Some(preview);
                }
                Event::Files(path, Ok(entries)) => {
                    self.error = None;
                    self.current_path = path;
                    self.files = entries;
                }
                Event::FilePreview(Ok(preview)) => {
                    self.error = None;
                    self.file_preview = Some(preview);
                }
                Event::Subagents(Err(err))
                | Event::Artifacts(Err(err))
                | Event::ArtifactPreview(Err(err))
                | Event::Files(_, Err(err))
                | Event::FilePreview(Err(err)) => {
                    self.error = Some(err.label());
                }
            }
        }
        changed
    }
}

pub fn validate_rel_path(path: &str) -> Result<String, Failure> {
    let trimmed = path.trim_start_matches("./").trim_matches('/');
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if path.starts_with('/') || path.contains('\0') {
        return Err(Failure::Incompatible);
    }
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(Failure::Incompatible);
        }
    }
    Ok(trimmed.to_owned())
}

fn loc_param(directory: &str) -> String {
    if directory.is_empty() {
        String::new()
    } else {
        format!("location%5Bdirectory%5D={}", encode_query_value(directory))
    }
}

fn fetch_subagents(
    server: &Server,
    session_id: &str,
) -> Result<(Vec<ChildSessionRow>, Vec<JobRow>), Failure> {
    validate(session_id)?;
    let active: std::collections::HashSet<String> = server
        .get("/api/session/active")
        .ok()
        .and_then(|v| v["data"].as_object().map(|m| m.keys().cloned().collect()))
        .unwrap_or_default();
    let sess_json = server.get(&format!(
        "/api/session?parentID={}&order=desc&limit=50",
        encode_query_value(session_id)
    ))?;
    let children = parse_child_sessions(&sess_json, &active);
    let jobs = server
        .get(&format!(
            "/api/experimental/job?sessionID={}&descendants=true",
            encode_query_value(session_id)
        ))
        .map(|v| parse_jobs(&v))
        .unwrap_or_default();
    Ok((children, jobs))
}

fn fetch_artifacts(
    server: &Server,
    directory: &str,
    session_id: &str,
) -> Result<Vec<ArtifactRow>, Failure> {
    let mut parts = Vec::new();
    let loc = loc_param(directory);
    if !loc.is_empty() {
        parts.push(loc);
    }
    if !session_id.is_empty() {
        parts.push(format!("sessionID={}", encode_query_value(session_id)));
    }
    let query = if parts.is_empty() {
        String::new()
    } else {
        format!("?{}", parts.join("&"))
    };
    let json = server.get(&format!("/api/experimental/artifacts{query}"))?;
    Ok(parse_artifacts(&json))
}

fn fetch_artifact_preview(
    server: &Server,
    directory: &str,
    artifact_id: &str,
    preferred_file: Option<String>,
) -> Result<Preview, Failure> {
    validate(artifact_id)?;
    let loc = loc_param(directory);
    let suffix = if loc.is_empty() {
        String::new()
    } else {
        format!("?{loc}")
    };
    let json = server.get(&format!(
        "/api/experimental/artifacts/{artifact_id}{suffix}"
    ))?;
    Ok(parse_artifact_preview(&json, preferred_file.as_deref()))
}

fn fetch_files(
    server: &Server,
    directory: &str,
    rel_path: &str,
    query: &str,
) -> Result<Vec<FsEntry>, Failure> {
    let loc = loc_param(directory);
    let url = if !query.trim().is_empty() {
        let q = encode_query_value(query.trim());
        if loc.is_empty() {
            format!("/api/fs/find?query={q}&limit=40")
        } else {
            format!("/api/fs/find?{loc}&query={q}&limit=40")
        }
    } else {
        let clean = validate_rel_path(rel_path)?;
        let mut params = Vec::new();
        if !loc.is_empty() {
            params.push(loc);
        }
        if !clean.is_empty() {
            params.push(format!("path={}", encode_query_value(&clean)));
        }
        if params.is_empty() {
            "/api/fs/list".into()
        } else {
            format!("/api/fs/list?{}", params.join("&"))
        }
    };
    let json = server.get(&url)?;
    Ok(parse_fs_entries(&json))
}

fn encode_path_segment(seg: &str) -> String {
    let mut out = String::with_capacity(seg.len());
    for b in seg.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn fetch_file_preview(
    server: &Server,
    directory: &str,
    rel_path: &str,
) -> Result<Preview, Failure> {
    let clean = validate_rel_path(rel_path)?;
    if clean.is_empty() {
        return Err(Failure::Incompatible);
    }
    let encoded_path = clean
        .split('/')
        .map(encode_path_segment)
        .collect::<Vec<_>>()
        .join("/");
    let loc = loc_param(directory);
    let suffix = if loc.is_empty() {
        String::new()
    } else {
        format!("?{loc}")
    };
    let text = server.get_text(
        &format!("/api/fs/read/{encoded_path}{suffix}"),
        MAX_PREVIEW_BYTES,
    );
    match text {
        Ok(content) => Ok(bounded_preview(clean, Vec::new(), String::new(), &content)),
        Err(Failure::TooLarge) => Ok(Preview {
            title: clean,
            error: Some("File exceeds 64 KiB preview limit"),
            ..Default::default()
        }),
        Err(Failure::Incompatible) => Ok(Preview {
            title: clean,
            error: Some("Binary or unsupported file preview"),
            ..Default::default()
        }),
        Err(e) => Err(e),
    }
}

pub fn bounded_preview(
    title: String,
    file_tabs: Vec<String>,
    active_file: String,
    raw: &str,
) -> Preview {
    let mut lines = Vec::new();
    let mut truncated = raw.len() > MAX_PREVIEW_BYTES;
    let slice = if truncated {
        let mut end = MAX_PREVIEW_BYTES;
        while !raw.is_char_boundary(end) {
            end -= 1;
        }
        &raw[..end]
    } else {
        raw
    };
    for line in slice.lines() {
        if lines.len() >= MAX_PREVIEW_LINES {
            truncated = true;
            break;
        }
        let clean: String = line
            .chars()
            .filter(|c| !c.is_control() || *c == '\t')
            .collect();
        lines.push(clean);
    }
    Preview {
        title,
        file_tabs,
        active_file,
        lines,
        truncated,
        error: None,
    }
}

pub fn parse_child_sessions(
    value: &Value,
    active: &std::collections::HashSet<String>,
) -> Vec<ChildSessionRow> {
    value["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let id = row["id"].as_str()?.to_owned();
            let project = row["projectID"].as_str().unwrap_or_default().to_owned();
            let directory = row
                .pointer("/location/directory")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let title = row["title"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(&id)
                .to_owned();
            let running = active.contains(&id);
            Some(ChildSessionRow {
                id,
                project,
                directory,
                title,
                running,
            })
        })
        .collect()
}

pub fn parse_jobs(value: &Value) -> Vec<JobRow> {
    value["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let id = row["id"].as_str()?.to_owned();
            let kind = row["kind"].as_str().unwrap_or("job").to_owned();
            let status = row["status"].as_str().unwrap_or("running").to_owned();
            let title = row["title"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| row["description"].as_str().filter(|s| !s.is_empty()))
                .or_else(|| row["command"].as_str().filter(|s| !s.is_empty()))
                .unwrap_or(&id)
                .to_owned();
            let subtitle = match kind.as_str() {
                "subagent" => row["agent"].as_str().unwrap_or("subagent").to_owned(),
                "shell" => row["command"].as_str().unwrap_or("shell").to_owned(),
                "image" => row["path"].as_str().unwrap_or("image").to_owned(),
                _ => kind.clone(),
            };
            let child_session_id = row["childSessionID"].as_str().map(str::to_owned);
            Some(JobRow {
                id,
                kind,
                status,
                title,
                subtitle,
                child_session_id,
            })
        })
        .collect()
}

pub fn parse_artifacts(value: &Value) -> Vec<ArtifactRow> {
    value["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let id = row["id"].as_str()?.to_owned();
            let provider = row["provider"].as_str().unwrap_or("artifact").to_owned();
            let title = row["title"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(&id)
                .to_owned();
            let entry = row["entry"].as_str().unwrap_or_default().to_owned();
            Some(ArtifactRow {
                id,
                provider,
                title,
                entry,
            })
        })
        .collect()
}

pub fn parse_artifact_preview(value: &Value, preferred: Option<&str>) -> Preview {
    let data = &value["data"];
    let title = data
        .pointer("/info/title")
        .and_then(Value::as_str)
        .unwrap_or("Artifact")
        .to_owned();
    let entry = data
        .pointer("/info/entry")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let Some(files) = data["files"].as_object() else {
        return Preview {
            title,
            error: Some("No readable artifact files"),
            ..Default::default()
        };
    };
    let mut file_tabs: Vec<String> = files.keys().cloned().collect();
    file_tabs.sort();
    let active = preferred
        .filter(|p| files.contains_key(*p))
        .or_else(|| (!entry.is_empty() && files.contains_key(entry)).then_some(entry))
        .or_else(|| file_tabs.first().map(String::as_str))
        .unwrap_or_default()
        .to_owned();
    let raw = files
        .get(&active)
        .and_then(Value::as_str)
        .unwrap_or_default();
    bounded_preview(title, file_tabs, active, raw)
}

pub fn parse_fs_entries(value: &Value) -> Vec<FsEntry> {
    let mut out: Vec<FsEntry> = value["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let path = row["path"].as_str()?.to_owned();
            let is_dir = row["type"] == "directory";
            let name = path
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or(&path)
                .to_owned();
            Some(FsEntry { path, name, is_dir })
        })
        .collect();
    out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn validates_relative_paths_and_rejects_traversal() {
        assert_eq!(validate_rel_path("src/main.rs").unwrap(), "src/main.rs");
        assert_eq!(validate_rel_path("./src/lib.rs").unwrap(), "src/lib.rs");
        assert_eq!(validate_rel_path("").unwrap(), "");
        assert!(validate_rel_path("../secret").is_err());
        assert!(validate_rel_path("src/../../etc/passwd").is_err());
        assert!(validate_rel_path("/etc/passwd").is_err());
        assert_eq!(encode_path_segment("retry.rs"), "retry.rs");
        assert_eq!(encode_path_segment("a b?c#d"), "a%20b%3Fc%23d");
    }

    #[test]
    fn parses_jobs_artifacts_and_bounds_preview_lines() {
        let jobs = parse_jobs(&json!({
            "data": [
                {"id": "j1", "kind": "subagent", "status": "running", "agent": "research", "description": "Inspect API", "childSessionID": "ses_child"},
                {"id": "j2", "kind": "shell", "status": "completed", "command": "cargo test"}
            ]
        }));
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs[0].child_session_id.as_deref(), Some("ses_child"));
        assert_eq!(jobs[1].kind, "shell");

        let preview = parse_artifact_preview(
            &json!({
                "data": {
                    "info": {"title": "Plan", "entry": "plan.md"},
                    "files": {"plan.md": "# Title\n\u{001b}[31mLine\n", "notes.txt": "ok"}
                }
            }),
            None,
        );
        assert_eq!(preview.active_file, "plan.md");
        assert_eq!(preview.file_tabs.len(), 2);
        assert!(!preview.lines[1].contains('\u{001b}'));

        let big = (0..(MAX_PREVIEW_LINES + 20))
            .map(|i| format!("row {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let capped = bounded_preview("big.txt".into(), vec![], String::new(), &big);
        assert!(capped.truncated);
        assert_eq!(capped.lines.len(), MAX_PREVIEW_LINES);
    }
}
