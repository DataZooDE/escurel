//! Small result references in the existing call record. Never inspect a transcript or a summary.
use serde_json::{Value, json};

pub(super) fn arguments(tool: &str, args: Option<&Value>) -> Value {
    if !matches!(
        tool,
        "update_page" | "delete_page" | "create_draft" | "promote_draft" | "discard_draft"
    ) {
        return Value::Null;
    }
    let args = args.unwrap_or(&Value::Null);
    let mut page = args
        .get("page_id")
        .or_else(|| args.get("target_page_id"))
        .cloned()
        .unwrap_or(Value::Null);
    let base_page = page.clone();
    if let (Some(id), Some(branch)) = (page.as_str(), args["branch"].as_str()) {
        page = json!(super::tools_branches::overlay_page_id(id, branch));
    }
    json!({ "page_id": page, "draft_id": args.get("draft_id"), "branch": args.get("branch"), "base_page_id": base_page })
}

pub(super) fn record(tool: &str, args: &Value, result: Option<&Value>) -> Option<String> {
    if args.is_null() {
        return None;
    }
    let result = result.unwrap_or(&Value::Null);
    let mut out = json!({ "disposition": "unconfirmed" });
    if result["ok"] == true
        && let Some(draft) = result.get("draft")
    {
        out["draft_id"] = draft["draft_id"].clone();
        out["page_id"] = draft["target_page_id"].clone();
        out["disposition"] = json!("proposed");
    } else {
        if let Some(branch) = args["branch"].as_str() {
            out["branch"] = json!(branch);
            out["base_page_id"] = args["base_page_id"].clone();
        }
        if let Some(page) = args["page_id"].as_str() {
            out["page_id"] = json!(page);
        }
        if let Some(draft) = args["draft_id"].as_str() {
            out["draft_id"] = json!(draft);
        }
        if result["ok"] == true {
            out["disposition"] = json!(match tool {
                "update_page" | "delete_page" | "promote_draft" => "committed",
                "discard_draft" => "discarded",
                _ => "unconfirmed",
            });
            if let Some(version) = result["new_version"].as_str() {
                out["version"] = json!(version);
            }
        }
    }
    Some(out.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branch_and_delete_results_name_the_actual_write() {
        let args = arguments(
            "update_page",
            Some(&json!({"page_id":"markdown/instances/note/a.md", "branch":"trial"})),
        );
        let output: Value = serde_json::from_str(
            &record(
                "update_page",
                &args,
                Some(&json!({"ok":true,"new_version":"v2"})),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(output["page_id"], "markdown/instances/note/a@trial.md");
        let args = arguments(
            "delete_page",
            Some(&json!({"page_id":"markdown/instances/note/a.md"})),
        );
        let output: Value =
            serde_json::from_str(&record("delete_page", &args, Some(&json!({"ok":true}))).unwrap())
                .unwrap();
        assert_eq!(output["disposition"], "committed");
    }
}
