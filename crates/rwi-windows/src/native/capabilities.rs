//! Truthful Windows native capabilities payload.
use super::*;

impl NativeWindows {
    pub(super) fn capabilities_impl(&self) -> Value {
        let lifecycle_ready = self
            .lifecycle_grant
            .as_ref()
            .is_some_and(|g| g.validate(&self.identity, input::now_ms()).is_ok())
            && self.lifecycle_deadline.is_some_and(|d| Instant::now() < d);
        let current_foreground = desktop::activity::current_foreground_state()
            .ok()
            .and_then(|f| serde_json::to_value(f).ok())
            .unwrap_or(Value::Null);
        let user_input_recent_seconds = match desktop::activity::seconds_since_user_input() {
            Some(seconds) => json!(seconds),
            None => Value::Null,
        };
        let mut caps = json!({
            "checked_context_policy": if self.desktop_policy.is_some() { "native_element" } else { "whole_document" },
            "activation_authorization": if self.desktop_policy.is_some() { Some("selected-window") } else { None },
            "lifecycle_preflight": lifecycle_ready,
            "lifecycle_preflight_contract": "read-only bounded inventory, coverage failure counts/examples and explicit cleanup state; no reservation, launch, activation or input",
            "application_launch": lifecycle_ready && self.lifecycle_grant.as_ref().is_some_and(|g| !g.launches.is_empty()),
            "window_activation": lifecycle_ready && self.lifecycle_grant.as_ref().is_some_and(|g| !g.activations.is_empty()),
            "lifecycle_grant": self.lifecycle_grant,
            "lifecycle_contract": "exact argv/image/file SHA, native identity, monotonic deadline and lease; launch authorization once per run; complete bounded inventories and native events; no implicit input grants; explicit once-only activation; bind remains read-only",
            "lifecycle_epoch_assurance": "HWND/PID/process creation/class plus scoped WinEvent history; no persistent HWND generation counter; destroy/recreate ambiguity remains fail-closed",
            "backend": "windows-native-rust",
            "execution_arch": std::env::consts::ARCH,
            "observe": true,
            "capture_visual": visual::capability(),
            "discover_windows": true,
            "bind_owned_popup": !self.fixed_attachment,
            "semantic_source": "bounded UIA control-view plus authoritative GetFocusedElementBuildCache/root ancestry; cached focus flags diagnostic only",
            "input": self.input_grant.as_ref().is_some_and(|g| g.validate(&self.identity, input::now_ms()).is_ok()) && self.grant_deadline.is_some_and(|d| Instant::now() < d),
            "input_dispatch": self.input_counters,
            "revalidation_timings": self.revalidation_timings,
            "input_grant": self.input_grant,
            "input_contract": "authorized desktop selection or allocated root/owned dialogs + exact native identity + expiry + lease + foreground (selected window or proven native owner)/runtime-ID/UIPI checks; SendInput count is not goal verification; no auto-focus, clipboard or UIA mutation",
            "pointer_feedback": crate::pointer_feedback::status(),
            "pointer_drag": {
                "implemented": true,
                "button": "left",
                "coordinate_space": "offset_from_grounded_reference_in_device_physical_pixels",
                "max_waypoints": rwi_core::trajectory::MAX_WAYPOINTS,
                "max_duration_ms": rwi_core::trajectory::MAX_DURATION_MS,
                "sample_interval_ms": rwi_core::input_trajectory::NATIVE_SAMPLE_INTERVAL_MS,
                "sampling_policy": "bounded optional interpolation; all requested vertices and times retained",
                "max_lateness_ms": rwi_core::input_trajectory::MAX_LATENESS_MS,
                "scope": "same native element ancestry and fixed-geometry foreground window; not cross-window drag",
                "physical_motion_takeover_detection": false,
            },
        });
        let part2 = json!({
            "paired_pointer_drag": {
                "implemented": self.desktop_policy.is_some(),
                "endpoint_authority": "two independently resolved input targets; same native desktop/shared lease",
                "delivery": "win32_SendInput_MOUSEEVENTF_MOVE_ABSOLUTE_VIRTUALDESK",
                "fallback": false,
                "native_goal_attested": false,
                "required_destination_readback": true,
            },
            "window_attachment": {
                "implemented": !self.fixed_attachment,
                "fixed_binding": self.fixed_attachment,
                "selection": "fresh exact window/PID/process fingerprint",
                "activation": false,
                "placement": false,
                "independent_references": true,
                "physical_lease_shared": true,
            },
            "live": attachment::live_capability(),
            "text_limit_utf16": 1024,
            "text_control_characters": false,
            "scroll_units": "signed wheel units, multiples of 120, +/-1200",
            "verify": ["window_title", "focused_window", "element_value (ValuePattern or bounded TextPattern)", "modal"],
            "capture": "single-monitor-contained native window; GDI BitBlt when unoccluded, PrintWindow(PW_RENDERFULLCONTENT) with black-frame guard -> Windows.Graphics.Capture D3D11/WARP fallback when occluded, SDR RGB PNG",
            "wgc_capture_fallback": true,
            "spanning_capture": false,
            "capture_hdr": false,
            "monitor_effective_dpi": "unavailable; awareness-qualified window DPI only",
            "native_strong_cancellation": false,
            "native_provider_allocator_hard_limit": false,
            "cancellation": "cooperative per balanced gesture; no subsequent batch after observed cancel, lease expiry, grant expiry or focus loss; release-only cleanup may follow partial insertion; in-flight native call retains slot/resources",
            "uia_connection_timeout_ms": 250,
            "uia_transaction_timeout_ms": 250,
            "tree_budget": {
                "nodes": crate::uia_semantics::UIA_TREE_MAX_NODES,
                "depth": crate::uia_semantics::UIA_TREE_MAX_DEPTH,
                "cooperative_ms": crate::uia_semantics::UIA_TREE_MAX_DURATION_MS,
            },
            "artifact_limits": {
                "frame_bytes": rwi_core::MAX_FRAME_BYTES,
                "total_bytes": rwi_core::ARTIFACT_BUDGET,
                "inline_bytes": rwi_core::INLINE_BYTES,
            },
            "native_details": self.diagnostics,
        });
        if let (Some(dst), Value::Object(src)) = (caps.as_object_mut(), part2) {
            dst.extend(src);
        }
        if let Some(protected) = self
            .diagnostics
            .get("capture_protected")
            .and_then(Value::as_bool)
            && protected
        {
            caps["capture_protected"] = json!(true);
            if let Some(affinity) = self.diagnostics.get("display_affinity") {
                caps["display_affinity"] = affinity.clone();
            }
        }
        if let Some(window_occluded) = self
            .diagnostics
            .get("window_occluded")
            .and_then(Value::as_bool)
        {
            caps["window_occluded"] = json!(window_occluded);
            if let Some(rows) = self
                .diagnostics
                .get("occluding_windows")
                .and_then(Value::as_array)
            {
                caps["occluding_windows"] = json!(rows);
                if window_occluded {
                    let system_modal = rows.iter().any(|r| r["system_modal_likely"] == true);
                    caps["system_modal_present"] = json!(system_modal);
                    let primary = rows.iter().max_by_key(|r| {
                        let cls = r["interruption_class"]
                            .as_str()
                            .unwrap_or("ordinary_app_interruption");
                        crate::popup_policy::interruption_priority(cls)
                    });
                    if let Some(top) = primary {
                        let cls = top["interruption_class"]
                            .as_str()
                            .unwrap_or("ordinary_app_interruption");
                        let requires_human = top["requires_human_action"].as_bool().unwrap_or(
                            matches!(cls, "protected_security_modal" | "elevated_uipi_modal"),
                        );
                        let recommended = top["recommended_action"].as_str().unwrap_or(match cls {
                            "protected_security_modal" => "escalate_to_human_and_wait",
                            "elevated_uipi_modal" => "escalate_to_human_or_run_elevated",
                            "dismissible_os_dialog" => "inspect_or_dismiss_dialog",
                            "app_popup_overlay" => "inspect_close_or_dismiss_app_popup",
                            _ => "inspect_dismiss_or_reclaim_foreground",
                        });
                        caps["interruption"] = json!({
                            "primary_class": cls,
                            "popup_subtype": top["popup_subtype"],
                            "requires_human_action": requires_human,
                            "uipi_blocked": top["uipi_blocked"],
                            "capture_protected": top["capture_protected"],
                            "recommended_action": recommended,
                            "top_interrupter": top,
                        });
                    }
                }
            }
        }
        if let Some(channels) = self.diagnostics.get("control_channels") {
            caps["control_channels"] = channels.clone();
        }
        let semantic_available = self.semantic_mutation_available();
        caps["window_selected"] = json!(self.selected.is_some());
        caps["current_foreground"] = current_foreground;
        caps["user_input_recent_seconds"] = user_input_recent_seconds;
        caps["uipi_precheck"] = json!(true);
        caps["native_semantic_actions"] = json!(crate::uia_semantics::SUPPORTED_NATIVE_ACTIONS);
        caps["native_semantic_action_policy"] = json!("advertised_element_action");
        caps["focus_element"] = json!({
            "implemented": true,
            "available": semantic_available,
            "route": "uia_IUIAutomationElement_SetFocus",
            "background_first": true,
        });
        caps["set_text"] = json!({
            "implemented": true,
            "available": semantic_available,
            "route": "uia_IUIAutomationValuePattern_SetValue",
            "background_first": true,
        });
        caps["select_window_local"] = json!({
            "implemented": true,
            "available": semantic_available,
            "selected_window_required": true,
            "kinds": ["main", "key"],
            "kind_support": "fresh exact per-kind settable status required; Main is not a Key fallback",
            "route": "uia_IUIAutomationElement_SetFocus",
            "typing_authorized": false,
        });
        let desktop_input =
            !self.fixed_attachment && self.desktop_policy.as_ref().is_some_and(|p| p.input);
        caps["foreground_keyboard"] = json!({
            "implemented": desktop_input,
            "available": desktop_input,
            "route": "win32_SendInput_foreground_chord",
            "requires_desktop_policy": true,
        });
        caps["pointer_move"] = json!({
            "implemented": true,
            "route": "win32_SendInput_MOUSEEVENTF_MOVE_ABSOLUTE_VIRTUALDESK",
            "requires_foreground": true,
        });
        let input_grant_ready = self
            .input_grant
            .as_ref()
            .is_some_and(|g| g.validate(&self.identity, input::now_ms()).is_ok())
            && self.grant_deadline.is_some_and(|d| Instant::now() < d);
        caps["window_geometry"] = json!({
            "implemented": true,
            "available": self.desktop_policy.as_ref().is_some_and(|p| p.input) || input_grant_ready,
            "operations": ["resize_window", "minimize", "maximize", "restore"],
            "coordinate_space": "device_physical_pixels_pmv2",
        });
        caps["background_first_policy"] = json!({
            "observe_background_capture": "PrintWindow(PW_RENDERFULLCONTENT) -> Windows.Graphics.Capture D3D11/WARP fallback",
            "semantic_background_routes": ["UIAInvoke", "UIAToggle", "UIAExpandCollapse", "UIASelect", "UIAScrollIntoView", "UIAScroll", "focus_element", "set_text", "select_window_local"],
            "explicit_foreground_escalation": ["computer.focus_window", "computer.bring_to_front", "computer.hotkey"],
            "auto_focus_stealing": false,
        });
        caps
    }
}
