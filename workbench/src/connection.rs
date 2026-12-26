use base64::{Engine, engine::general_purpose::STANDARD};
use opencode_kit::model::{Transcript, parse_messages};
use serde_json::Value;
use std::{env, net::SocketAddr, time::Duration};

#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    Offline,
    Unauthorized,
    Incompatible,
    InvalidAddress,
    TooLarge,
}

impl Failure {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Offline => "Offline · Check OpenCode",
            Self::Unauthorized => "Unauthorized · Check credentials",
            Self::Incompatible => "Incompatible OpenCode API",
            Self::InvalidAddress => "Use a loopback HTTP address",
            Self::TooLarge => "Session exceeds read limit",
        }
    }
}

pub struct Server {
    address: SocketAddr,
    auth: Option<String>,
    agent: ureq::Agent,
}
pub struct Entry {
    pub id: String,
    pub title: String,
    pub project: String,
}
pub struct Index {
    pub projects: Vec<Entry>,
    pub sessions: Vec<Entry>,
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

    fn get(&self, path: &str) -> Result<Value, Failure> {
        let mut req = self.agent.get(format!("http://{}{path}", self.address));
        if let Some(auth) = &self.auth {
            req = req.header("Authorization", auth);
        }
        let mut res = req.call().map_err(|e| match e {
            ureq::Error::StatusCode(401 | 403) => Failure::Unauthorized,
            ureq::Error::StatusCode(400 | 404 | 405) => Failure::Incompatible,
            _ => Failure::Offline,
        })?;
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
            projects.push(Entry {
                id,
                title,
                project: String::new(),
            });
        }
        let mut sessions = Vec::new();
        self.pages(
            "/api/session",
            "parentID=null&archived=false&order=desc",
            |page| {
                for s in page["data"].as_array().unwrap() {
                    let id = required(&s["id"])?;
                    let project = required(&s["projectID"])?;
                    sessions.push(Entry {
                        id: id.into(),
                        project: project.into(),
                        title: s["title"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .unwrap_or(id)
                            .to_owned(),
                    });
                }
                Ok(())
            },
        )?;
        Ok(Index { projects, sessions })
    }

    pub fn history(&self, id: &str) -> Result<Transcript, Failure> {
        if id.is_empty()
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err(Failure::Incompatible);
        }
        let mut messages = Vec::new();
        self.pages(&format!("/api/session/{id}/message"), "order=asc", |page| {
            messages.extend(parse_messages(page));
            Ok(())
        })?;
        Ok(Transcript::new(id.to_owned(), messages))
    }
}
