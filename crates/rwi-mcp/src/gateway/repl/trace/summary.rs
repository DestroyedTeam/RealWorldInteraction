//! Model-facing cell summary; no native execution or lease cleanup.
use serde_json::{Value, json};

/// Copy nested `receipt.{dispatch,dispatch_error}` onto a REPL trace call entry
/// when top-level keys are absent or null.
pub(super) fn copy_nested_receipt_fields(call: &mut Value, data: &Value) {
    for key in ["dispatch", "dispatch_error"] {
        if call.get(key).is_none_or(Value::is_null)
            && let Some(v) = data.get("receipt").and_then(|r| r.get(key))
        {
            call[key] = v.clone();
        }
    }
}

fn is_mutation_tool(tool: &str) -> bool {
    // Structural derivation from the authoritative device catalog (`d.writes`)
    // instead of a hand-maintained whitelist; excludes `browser.session` which
    // also serves read-only `query` actions.
    tool != "browser.session"
        && rwi_core::device::catalog::definitions()
            .into_iter()
            .any(|def| def.writes && def.name == tool)
}

/// A failed cell is not a rollback. Summarize attempts separately from later
/// observation/local-JS failures without inventing application acceptance.
pub(super) fn execution_summary(calls: &[Value], failed: bool, cleanup_failed: bool) -> Value {
    let mut returned = 0;
    let mut rejected = 0;
    let mut unconfirmed = 0;
    for call in calls
        .iter()
        .filter(|c| c["tool"].as_str().is_some_and(is_mutation_tool))
    {
        if call["dispatch"] == "rejected_before_dispatch"
            && call["native_dispatch_entered"] == false
        {
            rejected += 1;
        } else if call["outcome"] == "returned"
            && call["is_error"] == false
            && call["dispatch"] == "returned"
            && call["dispatch_error"].is_null()
        {
            returned += 1;
        } else {
            // Missing/unknown evidence and preparation-only uncertainty remain
            // unconfirmed. Do not infer a no-effect outcome from an error flag.
            unconfirmed += 1;
        }
    }
    let failure = calls.iter().rev().find(|c| c["is_error"] == true);
    json!({
        "cell_status":if failed {"failed"} else {"returned"},
        "mutation_attempts":returned+rejected+unconfirmed,
        "dispatch_returned":returned,
        "rejected_before_dispatch":rejected,
        "dispatch_unconfirmed":unconfirmed,
        "last_failed_tool":failure.map(|c| &c["tool"]),
        "last_failed_code":failure.map(|c| &c["code"]),
        "cleanup_unconfirmed":cleanup_failed,
        "goal_verified":false,
        "replay_allowed":false,
        "next_step":if returned>0 || unconfirmed>0 {
            "Inspect original mutation call receipts and independently observe application state; a failed cell does not undo earlier dispatches. Never replay the cell."
        } else {
            "Inspect the error and obtain fresh observation/binding if needed; no automatic input retry."
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn execution_summary_classifies_window_geometry_returned_rejected_and_uncertain() {
        let mut c1 = json!({
            "tool": "computer.resize_window",
            "outcome": "returned",
            "is_error": false,
            "native_dispatch_entered": true
        });
        copy_nested_receipt_fields(
            &mut c1,
            &json!({
                "receipt": {"dispatch": "returned", "dispatch_error": null},
                "deduplicated": false
            }),
        );
        let mut c2 = json!({
            "tool": "computer.window_state",
            "outcome": "returned",
            "is_error": true,
            "code": "window_minimized",
            "native_dispatch_entered": false
        });
        copy_nested_receipt_fields(
            &mut c2,
            &json!({
                "receipt": {
                    "dispatch": "rejected_before_dispatch",
                    "dispatch_error": {"code": "window_minimized"}
                },
                "deduplicated": false
            }),
        );
        let mut c3 = json!({
            "tool": "computer.resize_window",
            "outcome": "returned",
            "is_error": true,
            "code": "window_resize_failed",
            "native_dispatch_entered": true
        });
        copy_nested_receipt_fields(
            &mut c3,
            &json!({
                "receipt": {
                    "dispatch": "uncertain",
                    "dispatch_error": {"code": "window_resize_failed"}
                },
                "deduplicated": false
            }),
        );
        let calls = vec![c1, c2, c3];
        let summary = execution_summary(&calls, true, false);
        assert_eq!(summary["mutation_attempts"], 3);
        assert_eq!(summary["dispatch_returned"], 1);
        assert_eq!(summary["rejected_before_dispatch"], 1);
        assert_eq!(summary["dispatch_unconfirmed"], 1);
        assert_eq!(summary["last_failed_tool"], "computer.resize_window");
        assert_eq!(summary["last_failed_code"], "window_resize_failed");

        for tool in [
            "computer.set_text",
            "computer.focus_element",
            "computer.select_window_local",
            "computer.hotkey",
            "computer.focus_window",
            "browser.act",
            "computer.resize_window",
            "computer.window_state",
        ] {
            assert!(
                is_mutation_tool(tool),
                "{tool} must be classified as a mutation tool"
            );
        }
        assert!(!is_mutation_tool("computer.observe"));
        assert!(!is_mutation_tool("computer.targets"));
    }
}
