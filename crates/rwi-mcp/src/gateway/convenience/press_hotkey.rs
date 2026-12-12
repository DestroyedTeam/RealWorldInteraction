//! Typed foreground/system hotkey convenience wrapper over computer.hotkey.
//! Resolves fresh foreground identity when omitted and handles short lease/release,
//! never bypassing native foreground checks, durable no-replay, or failure evidence.
use super::*;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct PressHotkeyArgs {
    /// Original authorized desktop target handle (not an attached child window).
    pub(super) target: String,
    /// Stable caller request ID for durable no-replay deduplication.
    pub(super) request_id: String,
    /// One physical key or chord: a-z, 0-9, backspace, enter/return, tab, space, escape/esc,
    /// delete/del, insert/ins (Windows), home, end, page_up/page_down, up/down/left/right,
    /// f1..f20 (f21..f24 Windows), plus (keypad); modifiers: cmd/ctrl/shift/alt/win (Windows).
    pub(super) key: String,
    /// Optional exact current foreground tuple. Omit to read a fresh sample from
    /// computer.targets immediately before claiming a short lease; missing or
    /// inconsistent foreground identity still refuses without sending input.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) expected_foreground: Option<rwi_core::ForegroundState>,
}

pub(super) fn press_hotkey_tool() -> Tool {
    let schema = input_schema::<PressHotkeyArgs>();
    Tool::new(
        "computer.press_hotkey",
        "Send one foreground/system physical key or shortcut to the currently focused application on an authorized ORIGINAL desktop target (macOS or Windows; for an attached child window target, use computer.press_key instead). Supply desktop target, stable request_id, and physical key (a-z, 0-9, backspace, enter/return, tab, space, escape/esc, delete/del, insert/ins (Windows), home, end, page_up/page_down, up/down/left/right, f1..f20 (f21..f24 Windows), plus (keypad); modifiers cmd/ctrl/shift/alt/win (Windows)). Omit expected_foreground to fetch a fresh read-only foreground tuple from computer.targets immediately before acquiring a short lease and invoking computer.hotkey once; unknown or inconsistent foreground identity still refuses before any lease or input. Read diagnostic.classification on transient occupancy (wait retry_after_ms) or external modal dialogs before giving up. No auto-activation, text typing, shell command, fallback, or retry. Receipt is not goal proof; inspect fresh state afterward.",
        Arc::new(schema.as_object().unwrap().clone()),
    )
    .with_title("Press foreground shortcut")
    .with_annotations(ToolAnnotations::new().read_only(false))
}

pub(super) fn press_hotkey_returned(result: &DeviceResult) -> bool {
    !result.is_error
        && result.data["receipt"]["dispatch"] == "returned"
        && result.data["receipt"]["dispatch_error"].is_null()
        && result.data["input_domain_fenced"] == false
        && result.data["operation"]["terminal"] == true
        && result.data["operation"]["native_call_pending"] == false
        && result.data["operation"]["resources_released"] == true
        && result.data["operation"]["resource_release_uncertain"] == false
}

pub(super) fn compact_press_hotkey_reply(
    result: &DeviceResult,
    details_ref: Option<String>,
) -> Value {
    if !press_hotkey_returned(result) {
        let mut data = result.data.clone();
        data["details_ref"] = json!(details_ref);
        return data;
    }
    let mut reply = compact_action_reply(&result.data["receipt"], details_ref);
    for key in [
        "keyboard",
        "grounding_invalidated",
        "operation_ref",
        "input_domain_fenced",
        "stage_timings",
        "elapsed_ms",
    ] {
        if let Some(value) = result.data.get(key) {
            reply[key] = value.clone();
        }
    }
    reply
}

fn parse_foreground(value: &Value) -> Option<rwi_core::ForegroundState> {
    let fg: rwi_core::ForegroundState = serde_json::from_value(value.clone()).ok()?;
    fg.validate().ok()?;
    Some(fg)
}

pub(super) fn extract_fresh_foreground(
    catalog: &DeviceResult,
    device_id: Option<&str>,
    target: &str,
) -> Option<rwi_core::ForegroundState> {
    if catalog.is_error {
        return None;
    }
    let matching_targets: Vec<_> = catalog.data["targets"]
        .as_array()?
        .iter()
        .filter(|entry| entry["target"] == target)
        .collect();
    if matching_targets.len() != 1 {
        return None;
    }
    let target_fg = parse_foreground(&matching_targets[0]["capabilities"]["current_foreground"])?;
    if let Some(devices) = catalog.data["devices"].as_array() {
        let matched: Vec<_> = match device_id {
            Some(id) => devices.iter().filter(|d| d["device_id"] == id).collect(),
            None if devices.len() == 1 => devices.iter().collect(),
            None => Vec::new(),
        };
        if let Some(device) = (matched.len() == 1).then(|| matched[0]) {
            if device["is_error"] != false || device["state"]["context_valid"] != true {
                return None;
            }
            let live_fg_val =
                &device["state"]["live_desktop_facts"]["values"]["current_foreground"];
            if !live_fg_val.is_null() {
                let live_fg = parse_foreground(live_fg_val)?;
                if live_fg != target_fg {
                    return None;
                }
            }
        }
    }
    Some(target_fg)
}

pub(super) fn validate_press_hotkey(args: &PressHotkeyArgs) -> Result<(), DeviceResult> {
    if args.target.is_empty()
        || !device::valid_id(&args.request_id)
        || args.key.is_empty()
        || args.key.len() > 64
        || !args.key.is_ascii()
        || args.key.bytes().any(|b| b.is_ascii_control())
    {
        return Err(invalid(
            "Supply desktop target, stable request_id, and one bounded physical key/chord.",
        ));
    }
    if let Some(fg) = &args.expected_foreground
        && let Err(error) = fg.validate()
    {
        return Err(DeviceResult::error(&error.code, &error.next_step));
    }
    Ok(())
}

pub(super) async fn press_hotkey<F, Fut>(
    args: PressHotkeyArgs,
    device_id: Option<String>,
    mut call: F,
) -> DeviceResult
where
    F: FnMut(&'static str, Value, bool) -> Fut,
    Fut: Future<Output = DeviceResult>,
{
    if let Err(error) = validate_press_hotkey(&args) {
        return error;
    }
    let foreground = match args.expected_foreground {
        Some(fg) => fg,
        None => {
            let query = match &device_id {
                Some(id) => json!({"device_id": id}),
                None => json!({}),
            };
            let catalog = call("computer.targets", query, false).await;
            if catalog.is_error {
                return catalog;
            }
            let Some(fg) = extract_fresh_foreground(&catalog, device_id.as_deref(), &args.target)
            else {
                let diag = catalog.data["targets"]
                    .as_array()
                    .and_then(|rows| rows.iter().find(|entry| entry["target"] == args.target))
                    .and_then(|entry| entry["capabilities"].get("foreground_diagnostics"));
                return foreground_unavailable_error(
                    "Fresh complete native foreground identity is required; no hotkey sent.",
                    diag,
                );
            };
            fg
        }
    };
    leased(
        &args.target,
        &args.request_id,
        "computer.hotkey",
        json!({"key": args.key, "expected_foreground": foreground}),
        call,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::VecDeque, future::ready};

    fn fg() -> Value {
        json!({
            "pid": 42,
            "window": "cgwindow:7",
            "process_start": "42:1:2",
            "native_epoch": "a".repeat(64)
        })
    }

    fn targets_reply() -> DeviceResult {
        DeviceResult::value(json!({
            "devices": [{
                "device_id": "mac-host",
                "is_error": false,
                "state": {
                    "context_valid": true,
                    "live_desktop_facts": {"values": {"current_foreground": fg()}}
                }
            }],
            "targets": [{
                "target": "mac-host:inst:desktop",
                "capabilities": {"current_foreground": fg()}
            }]
        }))
    }

    fn returned_hotkey() -> DeviceResult {
        DeviceResult::value(json!({
            "receipt": {
                "request_id": "hk-1",
                "dispatch": "returned",
                "dispatch_error": null,
                "system_accepted": null,
                "replay": "forbidden",
                "goal_verified": false
            },
            "keyboard": {"route": "CGEventPost(HID)", "posted_events": 2, "goal_verified": false},
            "grounding_invalidated": {"scope": "same_native_desktop", "target_count": 1},
            "input_domain_fenced": false,
            "operation": {
                "terminal": true,
                "native_call_pending": false,
                "resources_released": true,
                "resource_release_uncertain": false
            }
        }))
    }

    async fn run(
        args: PressHotkeyArgs,
        device_id: Option<&str>,
        replies: Vec<DeviceResult>,
    ) -> (DeviceResult, Vec<(&'static str, Value, bool)>) {
        let mut queue: VecDeque<_> = replies.into();
        let mut calls = Vec::new();
        let result = press_hotkey(
            args,
            device_id.map(str::to_owned),
            |tool, arguments, cleanup| {
                calls.push((tool, arguments, cleanup));
                ready(queue.pop_front().expect("unexpected extra RPC"))
            },
        )
        .await;
        assert!(queue.is_empty(), "all planned replies must be consumed");
        (result, calls)
    }

    #[tokio::test]
    async fn resolves_fresh_foreground_claims_dispatches_once_and_releases() {
        let args = PressHotkeyArgs {
            target: "mac-host:inst:desktop".into(),
            request_id: "hk-1".into(),
            key: "right".into(),
            expected_foreground: None,
        };
        let (result, calls) = run(
            args,
            Some("mac-host"),
            vec![
                targets_reply(),
                DeviceResult::value(json!({"lease": "short-lease"})),
                returned_hotkey(),
                DeviceResult::value(json!({"released": true})),
            ],
        )
        .await;
        assert!(!result.is_error);
        assert_eq!(
            calls.iter().map(|c| c.0).collect::<Vec<_>>(),
            [
                "computer.targets",
                "computer.claim",
                "computer.hotkey",
                "computer.release"
            ]
        );
        assert_eq!(calls[0].1, json!({"device_id": "mac-host"}));
        assert_eq!(
            calls[2].1,
            json!({
                "target": "mac-host:inst:desktop",
                "request_id": "hk-1",
                "lease": "short-lease",
                "key": "right",
                "expected_foreground": fg()
            })
        );
        assert!(calls[3].2);
    }

    #[tokio::test]
    async fn explicit_expected_foreground_skips_targets_probe() {
        let parsed: rwi_core::ForegroundState = serde_json::from_value(fg()).unwrap();
        let args = PressHotkeyArgs {
            target: "mac-host:inst:desktop".into(),
            request_id: "hk-2".into(),
            key: "escape".into(),
            expected_foreground: Some(parsed),
        };
        let (result, calls) = run(
            args,
            Some("mac-host"),
            vec![
                DeviceResult::value(json!({"lease": "short-lease"})),
                returned_hotkey(),
                DeviceResult::value(json!({"released": true})),
            ],
        )
        .await;
        assert!(!result.is_error);
        assert_eq!(
            calls.iter().map(|c| c.0).collect::<Vec<_>>(),
            ["computer.claim", "computer.hotkey", "computer.release"]
        );
    }

    #[tokio::test]
    async fn missing_or_mismatched_foreground_refuses_before_lease() {
        let mut mismatched = targets_reply();
        mismatched.data["devices"][0]["state"]["live_desktop_facts"]["values"]["current_foreground"]
            ["pid"] = json!(99);
        for reply in [
            DeviceResult::value(json!({"devices": [], "targets": []})),
            mismatched,
        ] {
            let args = PressHotkeyArgs {
                target: "mac-host:inst:desktop".into(),
                request_id: "hk-3".into(),
                key: "right".into(),
                expected_foreground: None,
            };
            let (result, calls) = run(args, Some("mac-host"), vec![reply]).await;
            assert!(result.is_error);
            assert_eq!(result.data["code"], "foreground_identity_unavailable");
            assert_eq!(calls.len(), 1);
        }
    }

    #[test]
    fn compact_reply_preserves_keyboard_and_keeps_errors_intact() {
        let ok = returned_hotkey();
        let compact = compact_press_hotkey_reply(&ok, Some("det-1".into()));
        assert_eq!(compact["dispatch"], "returned");
        assert_eq!(compact["keyboard"]["route"], "CGEventPost(HID)");
        assert_eq!(compact["goal_verified"], false);
        assert_eq!(compact["details_ref"], "det-1");

        let mut fenced = returned_hotkey();
        fenced.data["input_domain_fenced"] = json!(true);
        assert!(!press_hotkey_returned(&fenced));
        let full = compact_press_hotkey_reply(&fenced, Some("det-2".into()));
        assert_eq!(full["input_domain_fenced"], true);
        assert_eq!(full["details_ref"], "det-2");
    }
}
