use super::{Applied, Loaded, SavedPermission, parse};
use crate::connection::{Failure, Server, encode_query_value, validate};
use serde_json::{Value, json};

fn loc_query(directory: &str) -> String {
    if directory.is_empty() {
        String::new()
    } else {
        format!("?location%5Bdirectory%5D={}", encode_query_value(directory))
    }
}

pub(super) fn fetch_all(server: &Server, project_id: &str, directory: &str) -> Loaded {
    let mut out = Loaded::default();
    let loc = loc_query(directory);

    if let Ok(v) = server.get(&format!("/api/config{loc}")) {
        out.config = parse::parse_config_summary(&v);
    } else {
        out.unavailable.push("config");
    }
    if let Ok(v) = server.get("/api/config/shell") {
        out.shells = parse::parse_shells(&v);
    }
    if let Ok(v) = server.get(&format!("/api/provider{loc}")) {
        out.providers = parse::parse_providers(&v);
    }
    if let Ok(v) = server.get(&format!("/api/agent{loc}")) {
        out.agents = parse::parse_agents(&v);
    }
    let perm_url = if project_id.is_empty() {
        "/api/permission/saved".into()
    } else {
        format!(
            "/api/permission/saved?projectID={}",
            encode_query_value(project_id)
        )
    };
    if let Ok(v) = server.get(&perm_url) {
        out.saved_permissions = parse::parse_saved_permissions(&v);
    }
    if let Ok(v) = server.get(&format!("/api/mcp{loc}")) {
        out.mcp_servers = parse::parse_mcp_servers(&v);
    }
    if let Ok(v) = server.get(&format!("/api/plugin{loc}")) {
        out.plugins = parse::parse_plugins(&v);
    }
    if !project_id.is_empty()
        && let Ok(v) = server.get(&format!(
            "/api/worktree?projectID={}",
            encode_query_value(project_id)
        ))
    {
        out.worktrees = parse::parse_worktrees(&v);
    }
    let stats_url = if project_id.is_empty() {
        "/api/experimental/session/stats".into()
    } else {
        format!(
            "/api/experimental/session/stats?project={}",
            encode_query_value(project_id)
        )
    };
    let stats = server.get(&stats_url).ok();
    let limits = server
        .get(&format!("/api/experimental/usage/limits{loc}"))
        .ok();
    out.usage = parse::parse_usage(stats.as_ref(), limits.as_ref());
    out
}

pub fn set_shell(server: &Server, shell: Option<String>) -> Result<Applied, Failure> {
    server.patch("/api/experimental/config", json!({ "shell": shell }))?;
    Ok(Applied::Shell(shell))
}

pub fn reload_config(server: &Server) -> Result<Applied, Failure> {
    server.post("/api/location/reload", json!({}))?;
    Ok(Applied::Reloaded)
}

pub fn update_project(
    server: &Server,
    project_id: &str,
    name: Option<String>,
    start_command: Option<String>,
    icon_color: Option<String>,
) -> Result<Applied, Failure> {
    let mut body = serde_json::Map::new();
    if let Some(n) = &name {
        body.insert("name".into(), json!(n));
    }
    if let Some(cmd) = &start_command {
        body.insert("commands".into(), json!({ "start": cmd }));
    }
    if let Some(color) = &icon_color {
        body.insert("icon".into(), json!({ "color": color }));
    }
    server.patch(
        &format!("/api/project/{}", encode_query_value(project_id)),
        Value::Object(body),
    )?;
    Ok(Applied::ProjectUpdated {
        project_id: project_id.to_owned(),
        name,
        start_command,
        icon_color,
    })
}

pub fn refresh_worktrees(server: &Server, project_id: &str) -> Result<Applied, Failure> {
    let v = server.post("/api/worktree/refresh", json!({ "projectID": project_id }))?;
    Ok(Applied::WorktreesRefreshed(
        project_id.to_owned(),
        parse::parse_worktrees(&v),
    ))
}

pub fn create_worktree(
    server: &Server,
    project_id: &str,
    branch: Option<String>,
    name: Option<String>,
) -> Result<Applied, Failure> {
    let mut body = serde_json::Map::new();
    body.insert("projectID".into(), json!(project_id));
    if let Some(b) = branch.filter(|s| !s.trim().is_empty()) {
        body.insert("branch".into(), json!(b.trim()));
    }
    if let Some(n) = name.filter(|s| !s.trim().is_empty()) {
        body.insert("name".into(), json!(n.trim()));
    }
    let resp = server.post("/api/worktree", Value::Object(body))?;
    let dir = resp["directory"]
        .as_str()
        .or_else(|| resp.pointer("/data/directory").and_then(Value::as_str))
        .filter(|s| !s.is_empty())
        .ok_or(Failure::Incompatible)?
        .to_owned();
    Ok(Applied::WorktreeCreated(project_id.to_owned(), dir))
}

pub fn remove_worktree(
    server: &Server,
    project_id: &str,
    directory: &str,
) -> Result<Applied, Failure> {
    server.delete_json(
        "/api/worktree",
        json!({ "projectID": project_id, "directory": directory, "force": false }),
    )?;
    Ok(Applied::WorktreeRemoved(
        project_id.to_owned(),
        directory.to_owned(),
    ))
}

pub fn rename_session(
    server: &Server,
    session_id: &str,
    title: String,
) -> Result<Applied, Failure> {
    validate(session_id)?;
    server.patch(
        &format!("/api/session/{session_id}"),
        json!({ "title": title }),
    )?;
    Ok(Applied::SessionRenamed(session_id.to_owned(), title))
}

pub fn archive_session(
    server: &Server,
    session_id: &str,
    archived: bool,
) -> Result<Applied, Failure> {
    validate(session_id)?;
    server.patch(
        &format!("/api/session/{session_id}"),
        json!({ "archived": archived }),
    )?;
    Ok(Applied::SessionArchived(session_id.to_owned(), archived))
}

pub fn remove_saved_permission(server: &Server, id: &str) -> Result<Applied, Failure> {
    validate(id)?;
    server.delete(&format!("/api/permission/saved/{id}"))?;
    Ok(Applied::PermissionRemoved(id.to_owned()))
}

pub fn update_saved_permission(
    server: &Server,
    id: &str,
    project_id: String,
    action: String,
    resource: String,
) -> Result<Applied, Failure> {
    validate(id)?;
    let resp = server.patch(
        &format!("/api/permission/saved/{id}"),
        json!({ "action": action, "resource": resource }),
    )?;
    let row = &resp["data"];
    Ok(Applied::PermissionUpdated(SavedPermission {
        id: id.to_owned(),
        project_id: row["projectID"].as_str().unwrap_or(&project_id).to_owned(),
        action: row["action"].as_str().unwrap_or(&action).to_owned(),
        resource: row["resource"].as_str().unwrap_or(&resource).to_owned(),
    }))
}

pub fn mcp_action(
    server: &Server,
    name: &str,
    directory: &str,
    action: &'static str,
) -> Result<Applied, Failure> {
    let encoded = encode_query_value(name);
    let loc = loc_query(directory);
    match action {
        "connect" => {
            server.post(
                &format!("/api/experimental/mcp/{encoded}/connect{loc}"),
                json!({}),
            )?;
            Ok(Applied::McpChanged("MCP server connected"))
        }
        "disconnect" => {
            server.post(
                &format!("/api/experimental/mcp/{encoded}/disconnect{loc}"),
                json!({}),
            )?;
            Ok(Applied::McpChanged("MCP server disconnected"))
        }
        "remove" => {
            server.delete(&format!("/api/experimental/mcp/{encoded}{loc}"))?;
            Ok(Applied::McpChanged("MCP server removed"))
        }
        _ => Err(Failure::Incompatible),
    }
}

pub fn check_plugins(server: &Server, directory: &str) -> Result<Applied, Failure> {
    let v = server.post(
        &format!("/api/plugin/check{}", loc_query(directory)),
        json!({ "target": null }),
    )?;
    Ok(Applied::PluginsChecked(parse::parse_plugins(&v)))
}

pub fn update_plugins(
    server: &Server,
    directory: &str,
    targets: Vec<String>,
) -> Result<Applied, Failure> {
    server.post(
        &format!("/api/plugin/update{}", loc_query(directory)),
        json!({ "targets": targets }),
    )?;
    Ok(Applied::PluginsUpdated)
}
