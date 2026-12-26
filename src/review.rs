use crate::connection::{Failure, Server, encode_query_value, validate};
use serde_json::Value;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
    mpsc,
};

pub const MAX_PATCH_LINES: usize = 1200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    WorkingTree,
    SessionChanges,
}

#[derive(Clone, Debug)]
pub struct DiffFile {
    pub file: String,
    pub status: &'static str,
    pub additions: u64,
    pub deletions: u64,
    pub lines: Vec<DiffLine>,
    pub truncated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Meta,
    Hunk,
    Add,
    Del,
    Context,
}

#[derive(Clone, Debug)]
pub struct DiffLine {
    pub kind: LineKind,
    pub text: String,
}

#[derive(Clone, Debug, Default)]
pub struct ReviewData {
    pub branch: String,
    pub files: Vec<DiffFile>,
}

pub struct ReviewState {
    pub open: bool,
    pub mode: Mode,
    pub loading: bool,
    pub error: Option<&'static str>,
    pub selected_file: Option<String>,
    pub data: ReviewData,
    generation: Arc<AtomicU64>,
    ticket: u64,
    tx: mpsc::Sender<(u64, Result<ReviewData, Failure>)>,
    rx: mpsc::Receiver<(u64, Result<ReviewData, Failure>)>,
}

impl Default for ReviewState {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            open: false,
            mode: Mode::WorkingTree,
            loading: false,
            error: None,
            selected_file: None,
            data: ReviewData::default(),
            generation: Arc::new(AtomicU64::new(0)),
            ticket: 0,
            tx,
            rx,
        }
    }
}

impl ReviewState {
    pub fn load(
        &mut self,
        server: Arc<Server>,
        directory: String,
        session_id: String,
        wake: rune::Waker,
    ) {
        self.ticket += 1;
        let ticket = self.ticket;
        self.generation.store(ticket, Ordering::Release);
        self.loading = true;
        self.error = None;
        let mode = self.mode;
        let current = self.generation.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let result = fetch_review(&server, &directory, &session_id, mode);
            if current.load(Ordering::Acquire) == ticket && tx.send((ticket, result)).is_ok() {
                wake();
            }
        });
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok((ticket, res)) = self.rx.try_recv() {
            if ticket != self.ticket {
                continue;
            }
            self.loading = false;
            changed = true;
            match res {
                Ok(data) => {
                    self.error = None;
                    let keep = self
                        .selected_file
                        .as_deref()
                        .is_some_and(|sel| data.files.iter().any(|f| f.file == sel));
                    if !keep {
                        self.selected_file = data.files.first().map(|f| f.file.clone());
                    }
                    self.data = data;
                }
                Err(err) => {
                    self.error = Some(err.label());
                    self.data = ReviewData::default();
                    self.selected_file = None;
                }
            }
        }
        changed
    }
}

fn fetch_review(
    server: &Server,
    directory: &str,
    session_id: &str,
    mode: Mode,
) -> Result<ReviewData, Failure> {
    let loc = if directory.is_empty() {
        String::new()
    } else {
        format!("location%5Bdirectory%5D={}", encode_query_value(directory))
    };
    let branch = if loc.is_empty() {
        String::new()
    } else {
        server
            .get(&format!("/api/vcs?{loc}"))
            .ok()
            .and_then(|v| {
                v.pointer("/data/branch")
                    .or_else(|| v.get("branch"))
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .unwrap_or_default()
    };
    let diff_json = match mode {
        Mode::WorkingTree => {
            let q = if loc.is_empty() {
                "mode=working&untracked=files".into()
            } else {
                format!("{loc}&mode=working&untracked=files")
            };
            server.get(&format!("/api/vcs/diff?{q}"))?
        }
        Mode::SessionChanges => {
            validate(session_id)?;
            server.get(&format!("/api/session/{session_id}/diff"))?
        }
    };
    Ok(ReviewData {
        branch,
        files: parse_diff_files(&diff_json),
    })
}

pub fn parse_diff_files(value: &Value) -> Vec<DiffFile> {
    value["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let file = row["file"].as_str()?.to_owned();
            let status = match row["status"].as_str() {
                Some("added") => "A",
                Some("deleted") => "D",
                _ => "M",
            };
            let additions = row["additions"].as_u64().unwrap_or(0);
            let deletions = row["deletions"].as_u64().unwrap_or(0);
            let patch = row["patch"].as_str().unwrap_or_default();
            let mut lines = Vec::new();
            let mut truncated = false;
            for raw in patch.lines() {
                if lines.len() >= MAX_PATCH_LINES {
                    truncated = true;
                    break;
                }
                let kind = if raw.starts_with("@@") {
                    LineKind::Hunk
                } else if raw.starts_with("+++")
                    || raw.starts_with("---")
                    || raw.starts_with("diff ")
                    || raw.starts_with("index ")
                {
                    LineKind::Meta
                } else if raw.starts_with('+') {
                    LineKind::Add
                } else if raw.starts_with('-') {
                    LineKind::Del
                } else {
                    LineKind::Context
                };
                let sanitized = raw
                    .chars()
                    .filter(|c| !c.is_control() || *c == '\t')
                    .collect();
                lines.push(DiffLine {
                    kind,
                    text: sanitized,
                });
            }
            Some(DiffFile {
                file,
                status,
                additions,
                deletions,
                lines,
                truncated,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_diff_lines_and_caps_oversized_patch() {
        let mut big = String::new();
        for i in 0..(MAX_PATCH_LINES + 50) {
            big.push_str(&format!("+line {i}\n"));
        }
        let v = json!({
            "data": [{
                "file": "src/lib.rs",
                "status": "modified",
                "additions": 3,
                "deletions": 1,
                "patch": format!("@@ -1,2 +1,3 @@\n-old\n+new\n{big}"),
            }]
        });
        let files = parse_diff_files(&v);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].status, "M");
        assert!(files[0].truncated);
        assert_eq!(files[0].lines.len(), MAX_PATCH_LINES);
        assert_eq!(files[0].lines[0].kind, LineKind::Hunk);
        assert_eq!(files[0].lines[1].kind, LineKind::Del);
        assert_eq!(files[0].lines[2].kind, LineKind::Add);
    }
}
