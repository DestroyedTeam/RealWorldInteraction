#[test]
fn window_geometry_fences_post_dispatch_uncertainty_and_allows_clean_or_pre_dispatch_reject() {
    use super::*;

    for tool in [
        "computer.resize_window",
        "computer.window_state",
        "computer.hotkey",
        "computer.focus_window",
        "computer.move_window",
    ] {
        // Post-dispatch uncertain failure inside nested receipt (is_error == false)
        // MUST trigger the input domain fence.
        let uncertain = DeviceResult::value(json!({
            "receipt": {
                "dispatch": "uncertain",
                "replay": "forbidden",
                "goal_verified": false,
                "dispatch_error": {
                    "code": "window_resize_failed",
                    "next_step": "Inspect window state before taking further action."
                }
            },
            "deduplicated": false
        }));
        assert!(
            needs_execution_input_fence(tool, true, true, true, false, &uncertain),
            "{tool} post-dispatch uncertain receipt must fence input domain"
        );

        // Pre-dispatch rejection (entered == false, dispatch == rejected_before_dispatch)
        // must NOT fence the input domain.
        let rejected = DeviceResult::value(json!({
            "receipt": {
                "dispatch": "rejected_before_dispatch",
                "replay": "forbidden",
                "goal_verified": false,
                "dispatch_error": {
                    "code": "window_maximized",
                    "next_step": "Restore before resizing."
                }
            },
            "deduplicated": false
        }));
        assert!(
            !needs_execution_input_fence(tool, true, false, true, false, &rejected),
            "{tool} rejected_before_dispatch with entered=false must not fence"
        );

        // Clean returned dispatch (entered == true, dispatch == returned) must NOT fence.
        let returned = DeviceResult::value(json!({
            "receipt": {
                "dispatch": "returned",
                "replay": "forbidden",
                "goal_verified": false,
                "dispatch_error": null
            },
            "deduplicated": false,
            "window_geometry": {"native_api": "AXSize"}
        }));
        assert!(
            !needs_execution_input_fence(tool, true, true, true, false, &returned),
            "{tool} clean returned dispatch must not fence"
        );

        // Pending native call or unreleased resources always fence.
        assert!(needs_execution_input_fence(
            tool, true, true, true, true, &returned
        ));
        assert!(needs_execution_input_fence(
            tool, true, false, false, false, &rejected
        ));
    }
}
