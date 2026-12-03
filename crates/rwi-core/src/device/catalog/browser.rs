//! Browser-content tool descriptions remain separate from native tool contracts.
use super::ToolDefinition;

/// MCP-compliant flat object schema for `browser.session`; strict per-variant
/// validation stays in `crate::device::browser::SessionArgs`.
#[derive(schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)]
enum BrowserSessionAction {
    Create,
    Close,
    Query,
}

#[derive(schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
struct BrowserSessionSchema {
    /// Lifecycle action: "create", "close", or "query".
    action: BrowserSessionAction,
    /// Exact paired macOS device ID.
    device_id: String,
    /// Stable request ID (for "query", the original durable lifecycle request ID).
    request_id: String,
    /// Initial URL for action="create" (default "about:blank").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    /// Exact browser session reference ("browser:...") required for action="close".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    session_ref: Option<String>,
}

pub(super) fn definitions() -> Vec<ToolDefinition> {
    vec![
        ToolDefinition {
            name: "browser.act",
            description: "Hover or single left click within one Agent-owned page. Requires an explicit input grant plus a fresh browser.snapshot observation_ref and element_ref; consumes that observation. Stable request_id, query the ORIGINAL via browser.session after uncertainty. Rechecks exact document, viewport, node, disabled state and hit target before CDP input. No JS, native lease/frame, OS cursor, activation, scrolling, user browser attach, fallback or replay. Receipt is not a verified page effect; take a new snapshot. Not Native hover, browser toolbar or OS dialogs.",
            input_schema: serde_json::to_value(schemars::schema_for!(
                crate::device::browser::ActArgs
            ))
            .unwrap(),
            writes: true,
        },
        ToolDefinition {
            name: "browser.snapshot",
            description: "Read bounded main-document content and original viewport PNG from an exact owned browser.session. Requires separate explicit snapshot grant, not Native TCC or lifecycle-only permission. Returns AX nodes, CSS-document rectangles, document identity and honest partial/nonatomic coverage. No activation, user browser attach, JS, native frame or input authority; not browser chrome/OS dialogs or hover/click. A screenshot is not proof an action succeeded.",
            input_schema: serde_json::to_value(schemars::schema_for!(
                crate::device::browser::SnapshotArgs
            ))
            .unwrap(),
            writes: false,
        },
        ToolDefinition {
            name: "browser.session",
            description: "Explicit owned browser-content lifecycle on an authorized macOS Agent: create a NEW isolated Chrome/profile, close one exact session, or query a durable request. Separate browser policy; no existing profile/port attach, native window/TCC binding, automatic activation, fallback or replay. request_id is stable; query uses the ORIGINAL request_id. Content reads use browser.snapshot with its own grant; lifecycle does not authorize hover/click, browser toolbar or OS dialogs. Background creation is requested, not OS focus proof. Sessions expire after 600s; close invalidates browser references even when cleanup is uncertain.",
            input_schema: serde_json::to_value(schemars::schema_for!(BrowserSessionSchema))
                .unwrap(),
            writes: true,
        },
    ]
}

#[cfg(test)]
mod schema_tests {
    #[test]
    fn every_catalog_tool_declares_flat_object_root_schema() {
        let defs = super::super::definitions();
        assert!(!defs.is_empty());
        for def in defs {
            let schema = def
                .input_schema
                .as_object()
                .unwrap_or_else(|| panic!("{} schema must be a JSON object", def.name));
            assert_eq!(
                schema.get("type").and_then(serde_json::Value::as_str),
                Some("object"),
                "{} must declare root type=object for strict MCP hosts",
                def.name
            );
            assert!(
                schema
                    .get("properties")
                    .is_some_and(serde_json::Value::is_object),
                "{} must declare root properties object",
                def.name
            );
            for forbidden in ["oneOf", "anyOf", "allOf"] {
                assert!(
                    !schema.contains_key(forbidden),
                    "{} must not use top-level {forbidden}",
                    def.name
                );
            }
        }
        assert!(
            super::super::validate(
                "browser.session",
                &serde_json::json!({"action":"create","device_id":"mac","request_id":"r1","url":"about:blank"})
            )
            .is_ok()
        );
        assert!(
            super::super::validate(
                "browser.session",
                &serde_json::json!({"action":"close","device_id":"mac","request_id":"r2"})
            )
            .is_err()
        );
        assert!(
            super::super::validate(
                "browser.session",
                &serde_json::json!({"action":"query","device_id":"mac","request_id":"r3","url":"about:blank"})
            )
            .is_err()
        );
    }
}
