use crate::connection::{Server, encode_query_value};
use crate::settings::AgentSummary;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
    mpsc,
};

#[derive(Clone, Debug)]
pub struct SlashEntry {
    pub name: String,
    pub description: String,
    pub is_skill: bool,
    pub id: String,
}

#[derive(Clone, Debug)]
pub struct StagedFile {
    pub name: String,
    pub uri: String,
}

#[derive(Clone, Debug)]
pub struct MentionHit {
    pub path: String,
    pub is_dir: bool,
}

enum Event {
    Catalog {
        agents: Vec<AgentSummary>,
        slash: Vec<SlashEntry>,
    },
    Files(Vec<MentionHit>),
}

pub struct ComposerExtras {
    pub show_agents: bool,
    pub agents: Vec<AgentSummary>,
    pub slash_items: Vec<SlashEntry>,
    pub mentions: Vec<MentionHit>,
    pub mention_query: String,
    pub staged_files: Vec<StagedFile>,
    pub staged_skills: Vec<String>,
    pub pending_command: Option<String>,
    loaded_dir: String,
    generation: Arc<AtomicU64>,
    mention_gen: Arc<AtomicU64>,
    ticket: u64,
    mention_ticket: u64,
    tx: mpsc::Sender<(u64, Event)>,
    rx: mpsc::Receiver<(u64, Event)>,
}

impl Default for ComposerExtras {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            show_agents: false,
            agents: Vec::new(),
            slash_items: Vec::new(),
            mentions: Vec::new(),
            mention_query: String::new(),
            staged_files: Vec::new(),
            staged_skills: Vec::new(),
            pending_command: None,
            loaded_dir: String::new(),
            generation: Arc::new(AtomicU64::new(0)),
            mention_gen: Arc::new(AtomicU64::new(0)),
            ticket: 0,
            mention_ticket: 0,
            tx,
            rx,
        }
    }
}

impl ComposerExtras {
    pub fn ensure_catalog(&mut self, server: Arc<Server>, directory: &str, wake: rune::Waker) {
        if self.loaded_dir == directory && !self.agents.is_empty() {
            return;
        }
        self.loaded_dir = directory.to_owned();
        self.ticket += 1;
        let ticket = self.ticket;
        self.generation.store(ticket, Ordering::Release);
        let dir = directory.to_owned();
        let current = self.generation.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let loc = if dir.is_empty() {
                String::new()
            } else {
                format!("?location%5Bdirectory%5D={}", encode_query_value(&dir))
            };
            let agents = server
                .get(&format!("/api/agent{loc}"))
                .map(|v| parse_agents(&v))
                .unwrap_or_default();
            let mut slash = server
                .get(&format!("/api/command{loc}"))
                .map(|v| parse_commands(&v))
                .unwrap_or_default();
            if let Ok(skills) = server.get(&format!("/api/skill{loc}")) {
                slash.extend(parse_skills(&skills));
            }
            if current.load(Ordering::Acquire) == ticket
                && tx.send((ticket, Event::Catalog { agents, slash })).is_ok()
            {
                wake();
            }
        });
    }

    pub fn search_files(
        &mut self,
        server: Arc<Server>,
        directory: &str,
        query: &str,
        wake: rune::Waker,
    ) {
        if self.mention_query == query {
            return;
        }
        self.mention_query = query.to_owned();
        self.mention_ticket += 1;
        let ticket = self.mention_ticket;
        self.mention_gen.store(ticket, Ordering::Release);
        let dir = directory.to_owned();
        let q = query.to_owned();
        let current = self.mention_gen.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let encoded_q = encode_query_value(&q);
            let url = if dir.is_empty() {
                format!("/api/fs/find?query={encoded_q}&limit=8")
            } else {
                format!(
                    "/api/fs/find?location%5Bdirectory%5D={}&query={encoded_q}&limit=8",
                    encode_query_value(&dir)
                )
            };
            let files = server
                .get(&url)
                .map(|v| parse_mentions(&v))
                .unwrap_or_default();
            if current.load(Ordering::Acquire) == ticket
                && tx.send((ticket, Event::Files(files))).is_ok()
            {
                wake();
            }
        });
    }

    pub fn stage_paths(&mut self, paths: Vec<PathBuf>) {
        for p in paths {
            let Some(path_str) = p.to_str() else {
                continue;
            };
            let name = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(path_str)
                .to_owned();
            let uri = format!("file://{path_str}");
            if !self.staged_files.iter().any(|f| f.uri == uri) {
                self.staged_files.push(StagedFile { name, uri });
            }
        }
    }

    pub fn take_payload(&mut self) -> (Option<String>, Vec<Value>, Vec<Value>) {
        let cmd = self.pending_command.take();
        let files = self
            .staged_files
            .drain(..)
            .map(|f| {
                json!({
                    "uri": f.uri,
                    "name": f.name,
                    "source": { "type": "uri", "uri": f.uri },
                })
            })
            .collect();
        let skills = self
            .staged_skills
            .drain(..)
            .map(|id| json!({ "id": id }))
            .collect();
        (cmd, files, skills)
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok((ticket, ev)) = self.rx.try_recv() {
            match ev {
                Event::Catalog { agents, slash } if ticket == self.ticket => {
                    self.agents = agents;
                    self.slash_items = slash;
                    changed = true;
                }
                Event::Files(files) if ticket == self.mention_ticket => {
                    self.mentions = files;
                    changed = true;
                }
                _ => {}
            }
        }
        changed
    }
}

pub fn active_mention_query(text: &str) -> Option<&str> {
    let idx = text.rfind('@')?;
    let before_ok = idx == 0
        || text[..idx]
            .chars()
            .next_back()
            .is_some_and(char::is_whitespace);
    if !before_ok {
        return None;
    }
    let query = &text[idx + 1..];
    (!query.contains(char::is_whitespace)).then_some(query)
}

pub fn active_slash_query(text: &str) -> Option<&str> {
    let rest = text.strip_prefix('/')?;
    (!rest.contains(char::is_whitespace)).then_some(rest)
}

fn parse_agents(v: &Value) -> Vec<AgentSummary> {
    v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| row["hidden"] != true)
        .filter_map(|row| {
            let id = row["id"].as_str()?.to_owned();
            let name = row["name"].as_str().unwrap_or(&id).to_owned();
            let mode = row["mode"].as_str().unwrap_or("all").to_owned();
            let description = row["description"].as_str().unwrap_or_default().to_owned();
            Some(AgentSummary {
                id,
                name,
                mode,
                description,
            })
        })
        .collect()
}

fn parse_commands(v: &Value) -> Vec<SlashEntry> {
    v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let name = row["name"].as_str()?.to_owned();
            Some(SlashEntry {
                id: name.clone(),
                name,
                description: row["description"].as_str().unwrap_or_default().to_owned(),
                is_skill: false,
            })
        })
        .collect()
}

fn parse_skills(v: &Value) -> Vec<SlashEntry> {
    v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let id = row["id"].as_str()?.to_owned();
            let name = row["name"].as_str().unwrap_or(&id).to_owned();
            Some(SlashEntry {
                id,
                name,
                description: row["description"].as_str().unwrap_or_default().to_owned(),
                is_skill: true,
            })
        })
        .collect()
}

fn parse_mentions(v: &Value) -> Vec<MentionHit> {
    v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let path = row["path"].as_str()?.to_owned();
            let is_dir = row["type"] == "directory";
            Some(MentionHit { path, is_dir })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_slash_and_at_mention_queries() {
        assert_eq!(active_slash_query("/rev"), Some("rev"));
        assert_eq!(active_slash_query("/review now"), None);
        assert_eq!(active_slash_query("hello /rev"), None);
        assert_eq!(active_mention_query("check @src/ma"), Some("src/ma"));
        assert_eq!(active_mention_query("email@domain.com"), None);
        assert_eq!(active_mention_query("done @file "), None);
    }
}
