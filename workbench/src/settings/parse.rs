use super::{
    AgentSummary, ConfigSummary, McpServerRow, PluginRow, ProviderSummary, SavedPermission,
    ShellOption, UsageSummary,
};
use crate::connection::same_dir;
use serde_json::Value;

/// Strictly allowlists non-secret scalar fields and config file paths; raw config JSON
/// (which may include provider keys, MCP headers, or env maps) is never retained.
pub fn parse_config_summary(value: &Value) -> ConfigSummary {
    let mut summary = ConfigSummary::default();
    let Some(entries) = value.as_array() else {
        return summary;
    };
    let mut share = None;
    let mut update = None;
    let mut snapshots = None;
    let mut timezone = None;
    let mut username = None;
    let mut default_agent = None;
    let mut auto_compact = None;
    let mut max_bytes = None;
    let mut max_lines = None;
    let mut auto_resize = None;
    let mut warming = None;

    for entry in entries {
        if let Some(path) = entry["path"].as_str().filter(|s| !s.is_empty()) {
            summary.sources.push(path.to_owned());
        }
        if entry["type"] != "document" {
            continue;
        }
        let info = &entry["info"];
        if let Some(s) = info["shell"].as_str().filter(|s| !s.is_empty()) {
            summary.shell = Some(s.to_owned());
        }
        if let Some(s) = info["share"].as_str() {
            share = Some(s.to_owned());
        }
        if let Some(s) = info["update"].as_str() {
            update = Some(s.to_owned());
        }
        if let Some(b) = info["snapshots"].as_bool() {
            snapshots = Some(b.to_string());
        }
        if let Some(s) = info["timezone"].as_str().filter(|s| !s.is_empty()) {
            timezone = Some(s.to_owned());
        }
        if let Some(s) = info["username"].as_str().filter(|s| !s.is_empty()) {
            username = Some(s.to_owned());
        }
        if let Some(s) = info["default_agent"].as_str().filter(|s| !s.is_empty()) {
            default_agent = Some(s.to_owned());
        }
        if let Some(b) = info.pointer("/compaction/auto").and_then(Value::as_bool) {
            auto_compact = Some(b.to_string());
        }
        if let Some(n) = info
            .pointer("/tool_output/max_bytes")
            .and_then(Value::as_u64)
        {
            max_bytes = Some(format!("{n} bytes"));
        }
        if let Some(n) = info
            .pointer("/tool_output/max_lines")
            .and_then(Value::as_u64)
        {
            max_lines = Some(format!("{n} lines"));
        }
        if let Some(b) = info
            .pointer("/media/image/auto_resize")
            .and_then(Value::as_bool)
        {
            auto_resize = Some(b.to_string());
        }
        if let Some(b) = info["warming"].as_bool() {
            warming = Some(b.to_string());
        }
    }

    for (label, val) in [
        ("Share", share),
        ("Updates", update),
        ("Snapshots", snapshots),
        ("Default agent", default_agent),
        ("Timezone", timezone),
        ("Username", username),
        ("Auto compaction", auto_compact),
        ("Tool output max bytes", max_bytes),
        ("Tool output max lines", max_lines),
        ("Image auto-resize", auto_resize),
        ("Warming", warming),
    ] {
        if let Some(v) = val {
            summary.flags.push((label, v));
        }
    }
    summary
}

pub(super) fn parse_shells(value: &Value) -> Vec<ShellOption> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let path = row["path"].as_str()?.to_owned();
            let name = row["name"].as_str().unwrap_or(&path).to_owned();
            let acceptable = row["acceptable"].as_bool().unwrap_or(true);
            Some(ShellOption {
                path,
                name,
                acceptable,
            })
        })
        .collect()
}

/// Keeps only non-secret provider metadata (never reads `settings`, `headers`, or `body`).
pub fn parse_providers(value: &Value) -> Vec<ProviderSummary> {
    value["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let id = row["id"].as_str()?.to_owned();
            let name = row["name"].as_str().unwrap_or(&id).to_owned();
            let activation = row["activation"].as_str().unwrap_or("auto").to_owned();
            Some(ProviderSummary {
                id,
                name,
                activation,
            })
        })
        .collect()
}

pub(super) fn parse_agents(value: &Value) -> Vec<AgentSummary> {
    value["data"]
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

pub(super) fn parse_saved_permissions(value: &Value) -> Vec<SavedPermission> {
    value["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            Some(SavedPermission {
                id: row["id"].as_str()?.to_owned(),
                project_id: row["projectID"].as_str().unwrap_or_default().to_owned(),
                action: row["action"].as_str()?.to_owned(),
                resource: row["resource"].as_str().unwrap_or("*").to_owned(),
            })
        })
        .collect()
}

pub(super) fn parse_mcp_servers(value: &Value) -> Vec<McpServerRow> {
    value["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let name = row["name"].as_str()?.to_owned();
            let status = match row.pointer("/status/status").and_then(Value::as_str) {
                Some("connected") => "Connected",
                Some("pending") => "Pending",
                Some("disabled") => "Disabled",
                Some("needs_auth") => "Needs auth",
                Some("failed") => "Failed",
                _ => "Unknown",
            };
            Some(McpServerRow { name, status })
        })
        .collect()
}

pub(super) fn parse_plugins(value: &Value) -> Vec<PluginRow> {
    value["data"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|row| {
            let id = row["id"]
                .as_str()
                .or_else(|| row.pointer("/source/spec").and_then(Value::as_str))
                .or_else(|| row.pointer("/source/package").and_then(Value::as_str))
                .unwrap_or("plugin")
                .to_owned();
            let state = row["state"]
                .as_str()
                .or_else(|| row.pointer("/state/status").and_then(Value::as_str))
                .unwrap_or("loaded")
                .to_owned();
            let updatable = row
                .pointer("/state/updateAvailable")
                .and_then(Value::as_bool)
                == Some(true)
                || row["updateAvailable"].as_bool() == Some(true);
            PluginRow {
                id,
                state,
                updatable,
            }
        })
        .collect()
}

pub(super) fn parse_worktrees(value: &Value) -> Vec<String> {
    let mut dirs = Vec::new();
    for item in value.as_array().into_iter().flatten() {
        let path = item
            .as_str()
            .or_else(|| item["directory"].as_str())
            .filter(|s| !s.is_empty());
        if let Some(dir) = path
            && !dirs.iter().any(|existing: &String| same_dir(existing, dir))
        {
            dirs.push(dir.to_owned());
        }
    }
    dirs
}

pub(super) fn parse_usage(stats: Option<&Value>, limits: Option<&Value>) -> Option<UsageSummary> {
    if stats.is_none() && limits.is_none() {
        return None;
    }
    let mut summary = UsageSummary::default();
    if let Some(d) = stats.map(|v| &v["data"]) {
        summary.prompts = d["prompts"].as_u64().unwrap_or(0);
        summary.active_days = d["activeDays"].as_u64().unwrap_or(0);
        summary.cost_usd = d["cost"].as_f64();
    }
    if let Some(d) = limits.map(|v| &v["data"]).filter(|v| !v.is_null()) {
        summary.workspace_name = d
            .pointer("/workspace/name")
            .and_then(Value::as_str)
            .map(str::to_owned);
        for b in d["budgets"].as_array().into_iter().flatten() {
            let label = b["name"]
                .as_str()
                .or_else(|| b["id"].as_str())
                .unwrap_or("Budget")
                .to_owned();
            let used = b
                .pointer("/meter/used")
                .or_else(|| b.get("used"))
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            let limit = b
                .pointer("/meter/limit")
                .or_else(|| b.get("limit"))
                .and_then(Value::as_f64);
            let text = match limit {
                Some(max) => format!("${used:.2} / ${max:.2}"),
                None => format!("${used:.2}"),
            };
            summary.budgets.push((label, text));
        }
    }
    Some(summary)
}
