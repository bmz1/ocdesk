use crate::models::{Catalog, Model};
use base64::{Engine, engine::general_purpose::STANDARD};
use opencode_kit::model::{Transcript, parse_messages};
use serde_json::Value;
use std::{env, net::SocketAddr, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Offline,
    Unauthorized,
    Incompatible,
    InvalidAddress,
    TooLarge,
    Denied,
    RateLimited,
    Unavailable,
    Stale,
}

impl Failure {
    fn http(error: ureq::Error) -> Self {
        match error {
            ureq::Error::StatusCode(401) => Self::Unauthorized,
            ureq::Error::StatusCode(403) => Self::Denied,
            ureq::Error::StatusCode(429) => Self::RateLimited,
            ureq::Error::StatusCode(500..=599) => Self::Unavailable,
            ureq::Error::StatusCode(400 | 404 | 405) => Self::Incompatible,
            _ => Self::Offline,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Offline => "Offline · Check OpenCode",
            Self::Unauthorized => "Unauthorized · Check credentials",
            Self::Incompatible => "Incompatible OpenCode API",
            Self::InvalidAddress => "Use a loopback HTTP address",
            Self::Denied => "Access denied · Check model permissions",
            Self::RateLimited => "Rate limited · Try again later",
            Self::Unavailable => "Service unavailable · Try again later",
            Self::Stale => "Permission already resolved or expired",
            Self::TooLarge => "Session exceeds read limit",
        }
    }
}

pub struct Server {
    pub address: SocketAddr,
    stream_server: opencode_kit::client::Server,
    auth: Option<String>,
    agent: ureq::Agent,
}
pub struct Project {
    pub id: String,
    pub title: String,
    pub directory: String,
    pub directories: Vec<String>,
    pub start_command: String,
    pub icon_color: String,
}
pub struct Entry {
    pub id: String,
    pub title: String,
    pub project: String,
    pub directory: String,
}
pub struct Index {
    pub projects: Vec<Project>,
    pub sessions: Vec<Entry>,
}

pub fn norm_dir(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    let lexical = if trimmed.is_empty() && !path.is_empty() {
        "/"
    } else {
        trimmed
    };
    std::fs::canonicalize(lexical)
        .ok()
        .and_then(|p| p.to_str().map(str::to_owned))
        .unwrap_or_else(|| lexical.to_owned())
}

pub fn same_dir(a: &str, b: &str) -> bool {
    !a.is_empty() && !b.is_empty() && norm_dir(a) == norm_dir(b)
}

pub fn encode_query_value(value: &str) -> String {
    value.bytes().map(|b| format!("%{b:02X}")).collect()
}

fn address(base: &str) -> Result<SocketAddr, Failure> {
    base.trim_end_matches('/')
        .strip_prefix("http://")
        .and_then(|s| s.parse::<SocketAddr>().ok())
        .filter(|s| s.ip().is_loopback() && s.port() != 0)
        .ok_or(Failure::InvalidAddress)
}

fn required(v: &Value) -> Result<&str, Failure> {
    v.as_str()
        .filter(|s| !s.is_empty())
        .ok_or(Failure::Incompatible)
}

impl Server {
    pub fn connect(base: &str) -> Result<(Self, String), Failure> {
        let (addr, password) = if base == "discover" {
            let local =
                opencode_kit::local_service::read_local_service().ok_or(Failure::Offline)?;
            (address(&local.base)?, local.password)
        } else {
            (address(base)?, env::var("OPENCODE_SERVER_PASSWORD").ok())
        };
        let stream_server = opencode_kit::client::Server::anonymous(&format!("http://{addr}"))
            .with_password(password.as_deref().unwrap_or(""));
        let auth = password
            .filter(|p| !p.is_empty())
            .map(|p| format!("Basic {}", STANDARD.encode(format!("opencode:{p}"))));
        let agent = ureq::Agent::config_builder()
            .proxy(None)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(12)))
            .build()
            .into();
        let server = Self {
            address: addr,
            stream_server,
            auth,
            agent,
        };
        let info = server.get("/api/info")?;
        let version = required(&info["version"])?;
        if !version.starts_with("2.") {
            return Err(Failure::Incompatible);
        }
        Ok((server, version.to_owned()))
    }

    pub(crate) fn get(&self, path: &str) -> Result<Value, Failure> {
        let mut req = self.agent.get(format!("http://{}{path}", self.address));
        if let Some(auth) = &self.auth {
            req = req.header("Authorization", auth);
        }
        let mut res = req.call().map_err(Failure::http)?;
        if !res.status().is_success() {
            return Err(Failure::Incompatible);
        }
        let bytes = res
            .body_mut()
            .with_config()
            .limit(32 * 1024 * 1024)
            .read_to_vec()
            .map_err(|e| match e {
                ureq::Error::BodyExceedsLimit(_) => Failure::TooLarge,
                _ => Failure::Offline,
            })?;
        serde_json::from_slice(&bytes).map_err(|_| Failure::Incompatible)
    }

    pub(crate) fn get_text(&self, path: &str, max_bytes: usize) -> Result<String, Failure> {
        let mut req = self.agent.get(format!("http://{}{path}", self.address));
        if let Some(auth) = &self.auth {
            req = req.header("Authorization", auth);
        }
        let mut res = req.call().map_err(Failure::http)?;
        if !res.status().is_success() {
            return Err(Failure::Incompatible);
        }
        let bytes = res
            .body_mut()
            .with_config()
            .limit(max_bytes as u64)
            .read_to_vec()
            .map_err(|e| match e {
                ureq::Error::BodyExceedsLimit(_) => Failure::TooLarge,
                _ => Failure::Offline,
            })?;
        if bytes.contains(&0) {
            return Err(Failure::Incompatible);
        }
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn pages(
        &self,
        path: &str,
        query: &str,
        mut consume: impl FnMut(&Value) -> Result<(), Failure>,
    ) -> Result<(), Failure> {
        let mut url = format!("{path}?limit=100&{query}");
        let mut seen = std::collections::HashSet::new();
        for _ in 0..500 {
            let page = self.get(&url)?;
            let rows = page["data"].as_array().ok_or(Failure::Incompatible)?;
            if rows.is_empty() {
                return Ok(());
            }
            consume(&page)?;
            let next = &page["cursor"]["next"];
            if next.is_null() {
                return Ok(());
            }
            let cursor = required(next)?;
            if !seen.insert(cursor.to_owned()) {
                return Err(Failure::Incompatible);
            }
            let encoded = cursor
                .bytes()
                .map(|b| format!("%{b:02X}"))
                .collect::<String>();
            url = format!("{path}?limit=100&cursor={encoded}");
        }
        Err(Failure::TooLarge)
    }

    pub fn index(&self) -> Result<Index, Failure> {
        let mut projects = Vec::new();
        for p in self
            .get("/api/project")?
            .as_array()
            .ok_or(Failure::Incompatible)?
        {
            let id = required(&p["id"])?.to_owned();
            let title = p["name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| p["canonical"].as_str()?.rsplit('/').next())
                .filter(|s| !s.is_empty())
                .unwrap_or(&id)
                .to_owned();
            let directory = p["canonical"].as_str().unwrap_or_default().to_owned();
            let mut directories = Vec::new();
            if !directory.is_empty() {
                directories.push(directory.clone());
            }
            if let Some(sandboxes) = p["sandboxes"].as_array() {
                for s in sandboxes {
                    if let Some(dir) = s.as_str().filter(|d| !d.is_empty())
                        && !directories.iter().any(|existing| same_dir(existing, dir))
                    {
                        directories.push(dir.to_owned());
                    }
                }
            }
            let start_command = p
                .pointer("/commands/start")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let icon_color = p
                .pointer("/icon/color")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            projects.push(Project {
                id,
                title,
                directory,
                directories,
                start_command,
                icon_color,
            });
        }
        let mut sessions = Vec::new();
        self.pages(
            "/api/session",
            "parentID=null&archived=false&order=desc",
            |page| {
                for s in page["data"].as_array().unwrap() {
                    let id = required(&s["id"])?;
                    validate(id)?;
                    let project = required(&s["projectID"])?;
                    let directory = s
                        .pointer("/location/directory")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned();
                    sessions.push(Entry {
                        id: id.into(),
                        project: project.into(),
                        title: s["title"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .unwrap_or(id)
                            .to_owned(),
                        directory,
                    });
                }
                Ok(())
            },
        )?;
        // Surface distinct session directories (e.g. worktrees or global project paths)
        // so directory scoping never hides existing sessions from the sidebar.
        for s in &sessions {
            if !s.directory.is_empty()
                && let Some(p) = projects.iter_mut().find(|p| p.id == s.project)
                && !p
                    .directories
                    .iter()
                    .any(|existing| same_dir(existing, &s.directory))
            {
                p.directories.push(s.directory.clone());
            }
        }
        Ok(Index { projects, sessions })
    }

    #[cfg(test)]
    pub fn history(&self, id: &str) -> Result<Transcript, Failure> {
        Ok(self.history_with_tools(id)?.0)
    }

    fn history_with_tools(
        &self,
        id: &str,
    ) -> Result<(Transcript, Vec<crate::tools::ToolRow>), Failure> {
        validate(id)?;
        let mut messages = Vec::new();
        let mut tools = Vec::new();
        self.pages(&format!("/api/session/{id}/message"), "order=asc", |page| {
            crate::tools::extract_from_page(page, &mut tools);
            messages.extend(parse_messages(page));
            Ok(())
        })?;
        Ok((Transcript::new(id.to_owned(), messages), tools))
    }
}

pub(crate) fn validate(id: &str) -> Result<(), Failure> {
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        Err(Failure::Incompatible)
    } else {
        Ok(())
    }
}

pub struct Snapshot {
    pub catalog: Result<Catalog, Failure>,
    pub talk: Transcript,
    pub tools: Vec<crate::tools::ToolRow>,
    pub active: bool,
    pub active_sessions: std::collections::HashSet<String>,
    pub permissions: Vec<Value>,
    pub inbox: Vec<Value>,
}

impl Server {
    pub fn events(&self, wake: rune::Waker) -> crate::stream::Stream {
        crate::stream::Stream::new(self.stream_server.clone(), wake)
    }

    fn catalog(&self, id: &str) -> Result<Catalog, Failure> {
        let session = self.get(&format!("/api/session/{id}"))?;
        let info = &session["data"];
        if info["id"] != id {
            return Err(Failure::Incompatible);
        }
        let directory = required(&info["location"]["directory"])?;
        let encoded = encode_query_value(directory);
        let location = format!("location%5Bdirectory%5D={encoded}");
        let list = self.get(&format!("/api/model?{location}&types=chat"))?;
        let selected = if info["model"].is_null() {
            self.get(&format!("/api/model/default?{location}"))?["data"].take()
        } else {
            info["model"].clone()
        };
        Catalog::parse(
            &list["data"],
            &selected,
            std::env::var("WORKBENCH_PROVIDER").ok().as_deref(),
        )
    }

    pub fn switch_model(&self, id: &str, model: &Model) -> Result<(), Failure> {
        self.post(
            &format!("/api/session/{id}/model"),
            serde_json::json!({"model":{"providerID":model.provider,"id":model.id}}),
        )?;
        Ok(())
    }

    pub fn snapshot(&self, id: &str) -> Result<Snapshot, Failure> {
        let (talk, tools) = self.history_with_tools(id)?;
        let active_map = self.get("/api/session/active")?["data"]
            .as_object()
            .cloned()
            .ok_or(Failure::Incompatible)?;
        let active = active_map.contains_key(id);
        let active_sessions = active_map.into_iter().map(|(k, _)| k).collect();
        let list = |name: &str| {
            self.get(&format!("/api/session/{id}/{name}"))?["data"]
                .as_array()
                .cloned()
                .ok_or(Failure::Incompatible)
        };
        Ok(Snapshot {
            catalog: self.catalog(id),
            talk,
            tools,
            active,
            active_sessions,
            permissions: list("permission")?,
            inbox: list("inbox")?,
        })
    }

    pub fn list_archived_sessions(&self) -> Result<Vec<Entry>, Failure> {
        let mut sessions = Vec::new();
        self.pages(
            "/api/session",
            "parentID=null&archived=true&order=desc",
            |page| {
                for s in page["data"].as_array().unwrap() {
                    let id = required(&s["id"])?;
                    validate(id)?;
                    let project = required(&s["projectID"])?;
                    let directory = s
                        .pointer("/location/directory")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned();
                    sessions.push(Entry {
                        id: id.into(),
                        project: project.into(),
                        title: s["title"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .unwrap_or(id)
                            .to_owned(),
                        directory,
                    });
                }
                Ok(())
            },
        )?;
        Ok(sessions)
    }

    pub fn reply_permission(
        &self,
        session: &str,
        request_id: &str,
        decision: &str,
    ) -> Result<(), Failure> {
        validate(session)?;
        validate(request_id)?;
        if !crate::permissions::valid_decision(decision) {
            return Err(Failure::Incompatible);
        }
        let mut req = self
            .agent
            .post(format!(
                "http://{}/api/session/{session}/permission/{request_id}/reply",
                self.address
            ))
            .header("Content-Type", "application/json");
        if let Some(auth) = &self.auth {
            req = req.header("Authorization", auth);
        }
        let response = req
            .send(
                serde_json::json!({"decision": decision})
                    .to_string()
                    .as_bytes(),
            )
            .map_err(|error| match error {
                ureq::Error::StatusCode(404) => Failure::Stale,
                other => Failure::http(other),
            })?;
        if !response.status().is_success() {
            return Err(Failure::Incompatible);
        }
        Ok(())
    }

    pub(crate) fn post(&self, path: &str, body: Value) -> Result<Value, Failure> {
        let mut req = self
            .agent
            .post(format!("http://{}{path}", self.address))
            .header("Content-Type", "application/json");
        if let Some(auth) = &self.auth {
            req = req.header("Authorization", auth);
        }
        let response = req
            .send(body.to_string().as_bytes())
            .map_err(Failure::http)?;
        Self::decode_json_response(response)
    }

    pub(crate) fn patch(&self, path: &str, body: Value) -> Result<Value, Failure> {
        let mut req = self
            .agent
            .patch(format!("http://{}{path}", self.address))
            .header("Content-Type", "application/json");
        if let Some(auth) = &self.auth {
            req = req.header("Authorization", auth);
        }
        let response = req
            .send(body.to_string().as_bytes())
            .map_err(Failure::http)?;
        Self::decode_json_response(response)
    }

    pub(crate) fn delete(&self, path: &str) -> Result<(), Failure> {
        let mut req = self.agent.delete(format!("http://{}{path}", self.address));
        if let Some(auth) = &self.auth {
            req = req.header("Authorization", auth);
        }
        let response = req.call().map_err(Failure::http)?;
        if !response.status().is_success() {
            return Err(Failure::Incompatible);
        }
        Ok(())
    }

    pub(crate) fn delete_json(&self, path: &str, body: Value) -> Result<(), Failure> {
        let req = self
            .agent
            .delete(format!("http://{}{path}", self.address))
            .header("Content-Type", "application/json")
            .force_send_body();
        let req = if let Some(auth) = &self.auth {
            req.header("Authorization", auth)
        } else {
            req
        };
        let response = req
            .send(body.to_string().as_bytes())
            .map_err(Failure::http)?;
        if !response.status().is_success() {
            return Err(Failure::Incompatible);
        }
        Ok(())
    }

    fn decode_json_response(
        mut response: ureq::http::Response<ureq::Body>,
    ) -> Result<Value, Failure> {
        if !response.status().is_success() {
            return Err(Failure::Incompatible);
        }
        if response.status().as_u16() == 204 {
            return Ok(Value::Null);
        }
        let bytes = response
            .body_mut()
            .with_config()
            .limit(4 * 1024 * 1024)
            .read_to_vec()
            .map_err(|e| match e {
                ureq::Error::BodyExceedsLimit(_) => Failure::TooLarge,
                _ => Failure::Offline,
            })?;
        if bytes.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&bytes).map_err(|_| Failure::Incompatible)
    }

    pub fn create(&self, directory: &str) -> Result<Entry, Failure> {
        let response = self.post(
            "/api/session",
            serde_json::json!({"location":{"directory":directory}}),
        )?;
        let s = &response["data"];
        let id = required(&s["id"])?;
        validate(id)?;
        let dir = s
            .pointer("/location/directory")
            .and_then(Value::as_str)
            .filter(|d| !d.is_empty())
            .unwrap_or(directory)
            .to_owned();
        Ok(Entry {
            id: id.into(),
            project: required(&s["projectID"])?.into(),
            title: "New session".into(),
            directory: dir,
        })
    }

    pub fn prompt_rich(
        &self,
        session: &str,
        id: &str,
        text: &str,
        files: Vec<Value>,
        skills: Vec<Value>,
    ) -> Result<(), Failure> {
        validate(session)?;
        let mut body = serde_json::json!({ "id": id, "text": text });
        if !files.is_empty() {
            body["files"] = Value::Array(files);
        }
        if !skills.is_empty() {
            body["skills"] = Value::Array(skills);
        }
        let result = self.post(&format!("/api/session/{session}/prompt"), body)?;
        if result["data"]["id"] == id {
            Ok(())
        } else {
            Err(Failure::Incompatible)
        }
    }

    pub fn run_command(
        &self,
        session: &str,
        name: &str,
        text: &str,
        files: Vec<Value>,
    ) -> Result<(), Failure> {
        validate(session)?;
        let mut body = serde_json::json!({ "name": name, "text": text });
        if !files.is_empty() {
            body["files"] = Value::Array(files);
        }
        self.post(&format!("/api/session/{session}/command"), body)?;
        Ok(())
    }

    pub fn switch_agent(&self, session: &str, agent: &str) -> Result<(), Failure> {
        validate(session)?;
        self.post(
            &format!("/api/session/{session}/agent"),
            serde_json::json!({ "agent": agent }),
        )?;
        Ok(())
    }

    pub fn fork(&self, session: &str) -> Result<Entry, Failure> {
        validate(session)?;
        let response = self.post(
            &format!("/api/session/{session}/fork"),
            serde_json::json!({}),
        )?;
        let s = &response["data"];
        let id = required(&s["id"])?;
        validate(id)?;
        let dir = s
            .pointer("/location/directory")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        Ok(Entry {
            id: id.into(),
            project: required(&s["projectID"])?.into(),
            title: s["title"]
                .as_str()
                .filter(|t| !t.is_empty())
                .unwrap_or("Forked session")
                .to_owned(),
            directory: dir,
        })
    }

    pub fn compact(&self, session: &str) -> Result<(), Failure> {
        validate(session)?;
        self.post(
            &format!("/api/session/{session}/compact"),
            serde_json::json!({}),
        )?;
        Ok(())
    }
    pub fn prompt(&self, session: &str, id: &str, text: &str) -> Result<(), Failure> {
        let result = self.post(
            &format!("/api/session/{session}/prompt"),
            serde_json::json!({"id":id,"text":text}),
        )?;
        if result["data"]["id"] == id {
            Ok(())
        } else {
            Err(Failure::Incompatible)
        }
    }
    pub fn stop(&self, session: &str) -> Result<bool, Failure> {
        self.post(
            &format!("/api/session/{session}/interrupt"),
            serde_json::json!({}),
        )?["interrupted"]
            .as_bool()
            .ok_or(Failure::Incompatible)
    }
}
