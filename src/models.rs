use crate::connection::Failure;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    pub provider: String,
    pub id: String,
}

impl Model {
    fn parse(value: &Value) -> Option<Self> {
        let field = |key: &str| {
            value[key]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(String::from)
        };
        Some(Self {
            provider: field("providerID")?,
            id: field("id")?,
        })
    }
    pub fn label(&self) -> String {
        format!("{}/{}", self.provider, self.id)
    }
}

#[derive(Clone, Default)]
pub struct Catalog {
    pub choices: Vec<Model>,
    pub selected: Option<Model>,
}

impl Catalog {
    pub fn parse(list: &Value, selected: &Value, provider: Option<&str>) -> Result<Self, Failure> {
        let mut choices = Vec::new();
        for row in list.as_array().ok_or(Failure::Incompatible)? {
            if row["enabled"] == false {
                continue;
            }
            let model = Model::parse(row).ok_or(Failure::Incompatible)?;
            if provider.is_none_or(|p| p == model.provider) && !choices.contains(&model) {
                choices.push(model);
            }
        }
        // A missing or revoked choice never resolves to the first catalog item.
        let selected = Model::parse(selected);
        Ok(Self { choices, selected })
    }
    pub fn available(&self) -> Option<&Model> {
        self.selected.as_ref().filter(|m| self.choices.contains(m))
    }
}

pub fn inference_error(error: &Value) -> &'static str {
    let status = error
        .get("statusCode")
        .or_else(|| error.pointer("/data/statusCode"))
        .or_else(|| error.get("status"))
        .and_then(Value::as_u64);
    match status {
        Some(401) => "Authentication expired · Sign in through OpenCode",
        Some(403 | 404) => "Model unavailable · Check access",
        Some(429) => "Rate limited · Try again later",
        Some(500..=599) => "Inference service unavailable",
        _ => match error.get("type").and_then(Value::as_str) {
            Some("provider.auth") => "Authentication failed · Check OpenCode",
            Some("provider.no-route") => "Model unavailable · Check access",
            Some("provider.rate-limit") => "Rate limited · Try again later",
            Some("provider.internal") => "Inference service unavailable",
            _ => "Inference failed · Check OpenCode",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn revoked_alias_cannot_resolve_to_identically_named_public_model() {
        let selected = json!({"providerID":"internal","id":"chat"});
        let list = json!([{"providerID":"public","id":"chat","enabled":true},
 {"providerID":"internal","id":"chat","enabled":false},
 {"providerID":"internal","id":"other","enabled":true}]);
        for scope in [None, Some("internal")] {
            let catalog = Catalog::parse(&list, &selected, scope).unwrap();
            assert!(catalog.available().is_none());
            if scope.is_some() {
                assert_eq!(catalog.choices.len(), 1);
            }
        }
    }
    #[test]
    fn inference_failures_are_sanitized_and_do_not_change_model() {
        let model = json!({"providerID":"internal","id":"chat"});
        let catalog = Catalog::parse(&json!([model]), &model, None).unwrap();
        for (code, expected) in [
            (401, "Authentication expired"),
            (403, "Model unavailable"),
            (429, "Rate limited"),
            (503, "Inference service unavailable"),
        ] {
            let mut turn = crate::turn::Turn {
                catalog: catalog.clone(),
                ..Default::default()
            };
            turn.event(
                "session.execution.failed",
                &json!({"error":{"data":{"statusCode":code},"message":"private diagnostic"}}),
            );
            let message = turn.model_error.unwrap();
            assert!(message.starts_with(expected));
            assert!(!message.contains("private"));
            assert_eq!(turn.catalog.available(), catalog.available());
            assert_eq!(turn.phase, crate::turn::Phase::Failed);
        }
    }
    #[test]
    fn retry_scheduled_surfaces_sanitized_status_without_leaving_running() {
        let model = json!({"providerID":"internal","id":"chat"});
        let catalog = Catalog::parse(&json!([model]), &model, None).unwrap();
        for (code, kind, expected) in [
            (429, "provider.rate-limit", "Rate limited"),
            (503, "provider.internal", "Inference service unavailable"),
        ] {
            let mut turn = crate::turn::Turn {
                catalog: catalog.clone(),
                phase: crate::turn::Phase::Running,
                ..Default::default()
            };
            turn.event(
                "session.retry.scheduled",
                &json!({"attempt":2,"at":1,"error":{"type":kind,"status":code,"message":"private diagnostic","response":{"body":"secret"}}}),
            );
            let message = turn.model_error.unwrap();
            assert!(message.starts_with(expected));
            assert!(!message.contains("private"));
            assert!(!message.contains("secret"));
            assert_eq!(turn.phase, crate::turn::Phase::Running);
            assert_eq!(turn.catalog.available(), catalog.available());
            turn.event("session.execution.succeeded", &json!({}));
            assert_eq!(turn.phase, crate::turn::Phase::Completed);
            assert!(turn.model_error.is_none());
        }
        // OpenCode 2.2.6 uses provider.auth for both 401 and 403; HTTP status wins.
        assert_eq!(
            inference_error(
                &json!({"type":"provider.auth","status":403,"message":"private diagnostic"})
            ),
            "Model unavailable · Check access"
        );
        assert_eq!(
            inference_error(&json!({"type":"provider.rate-limit","message":"private diagnostic"})),
            "Rate limited · Try again later"
        );
        assert_eq!(
            inference_error(
                &json!({"type":"provider.no-route","message":"Model unavailable: mock/fixture-denied"})
            ),
            "Model unavailable · Check access"
        );
    }
}
