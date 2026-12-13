use super::*;

#[test]
fn fenced_snapshot_is_never_advertised_as_mutation_ready() {
    assert_eq!(
        snapshot_mutation_ready(
            &json!({"input_domain_fenced":true,"scene":{"mutation_ready":true}})
        ),
        false
    );
    assert_eq!(
        snapshot_mutation_ready(
            &json!({"input_domain_fenced":false,"scene":{"mutation_ready":true}})
        ),
        true
    );
    assert!(snapshot_mutation_ready(&json!({})).is_null());
}

#[test]
fn visual_only_snapshot_hides_even_a_legacy_agent_view_id() {
    let legacy_image = json!({"view_id":"old-agent-view"});
    let visual_only = json!({"binding":null,"pixel_to_desktop":null});
    assert_eq!(
        snapshot_input_view(&visual_only, &legacy_image),
        (Value::Null, false)
    );
    let semantic_only = json!({"binding":{"scope":{}},"pixel_to_desktop":null});
    assert_eq!(
        snapshot_input_view(&semantic_only, &legacy_image),
        (Value::Null, false)
    );
    let grounded = json!({"binding":{"scope":{}},"pixel_to_desktop":[1,0,0,1,0,0]});
    assert_eq!(
        snapshot_input_view(&grounded, &legacy_image),
        (json!("old-agent-view"), true)
    );
    assert_eq!(
        snapshot_input_view(
            &grounded,
            &json!({"view_id":null,"input_reference_available":false})
        ),
        (Value::Null, false)
    );
}

#[test]
fn snapshot_budget_keeps_anonymous_close_ahead_of_hidden_row_noise() {
    let rows = vec![
        json!({"id":"offscreen-row","role":"AXRow","name":"","actions":["AXShowDefaultUI"],"point":[10,10000],"visible":false,"occluded":true}),
        json!({"id":"close","role":"AXButton","name":"","actions":["AXPress"],"point":[17,19],"enabled":true}),
    ];
    let (out, total) = compact_controls(&rows, 1);
    assert_eq!(total, 2);
    assert_eq!(out[0]["id"], "close");
    assert_eq!(out[0]["point"], json!([17, 19]));
    assert_eq!(out[0]["actions"], json!(["AXPress"]));
}
#[test]
fn snapshot_removes_non_native_action_noise_without_inventing_state() {
    let rows = vec![
        json!({"id":"x","name":"","description":"Undo","actions":["AXPress","Name:Move next\nTarget:0x0\nSelector:(null)"],"visible":true,"enabled":false,"occluded":false}),
        json!({"id":"noise","actions":["Name:Move next"]}),
    ];
    let (out, total) = compact_controls(&rows, 64);
    assert_eq!(total, 1);
    assert_eq!(out[0]["name"], "Undo");
    assert_eq!(out[0]["actions"], json!(["AXPress"]));
    assert_eq!(out[0]["enabled"], false);
    assert!(out[0].get("visible").is_none());
    assert!(out[0].get("selected").is_none());
}

#[test]
fn native_plain_display_candidate_missing_secure_unknown_and_foreign_context_stay_unknown() {
    let source = super::controls::native_plain_observation_fixture(0, json!(true));
    for (pointer, value) in [
        ("/adapter_status/adapter", json!("rust-windows-native")),
        ("/scene/binding", Value::Null),
        ("/scene/assurance", json!("unknown")),
        (
            "/adapter_status/observation_consistency/ax_coverage_after/editable_focus_availability/scope",
            json!("unknown"),
        ),
        (
            "/adapter_status/observation_consistency/ax_coverage_after/editable_focus_availability/input_authority",
            Value::Null,
        ),
        (
            "/adapter_status/observation_consistency/ax_coverage_after/editable_focus_availability/elements/0/element",
            json!("secure-or-unclassified-id"),
        ),
        (
            "/adapter_status/observation_consistency/ax_coverage_after/editable_focus_availability/elements/0/native_status",
            Value::Null,
        ),
    ] {
        let mut unknown = source.clone();
        *unknown.pointer_mut(pointer).unwrap() = value;
        assert!(native_plain_display_candidates(&unknown).is_empty());
    }
    let mut missing = source.clone();
    missing["adapter_status"]["observation_consistency"]["ax_coverage_after"]
        .as_object_mut()
        .unwrap()
        .remove("editable_focus_availability");
    assert!(native_plain_display_candidates(&missing).is_empty());
    let mut omitted = source.clone();
    omitted["adapter_status"]["observation_consistency"]["ax_coverage_after"]["editable_focus_availability"]
        ["elements"] = json!([]);
    assert!(native_plain_display_candidates(&omitted).is_empty());
    // An unlisted secure/unknown row with the same generic AXTextField role
    // never obtains this display eligibility from the role alone.
    assert!(!eligible_control(&source["scene"]["elements"][0]));
}

#[test]
fn native_plain_display_candidate_legacy_pages_and_budget_omissions_are_preserved() {
    let mut observation = super::controls::native_plain_observation_fixture(0, json!(true));
    let field = observation["scene"]["elements"][0].clone();
    let rows = observation["scene"]["elements"].as_array_mut().unwrap();
    rows.push(
        json!({"id":"AX","name":"Undo","actions":["AXPress"],"point":[1,2],"future_state":null}),
    );
    rows.push(json!({"id":"UIA","name":"Windows button","control_type":50000}));
    let mut unprobed = field;
    unprobed["id"] = json!("budget-omitted-plain");
    rows.push(unprobed);
    observation["adapter_status"]["observation_consistency"]["ax_coverage_after"]["editable_focus_availability"]
        ["budget_omitted"] = json!(1);
    let original = observation.clone();
    let candidates = native_plain_display_candidates(&observation);
    assert_eq!(candidates.len(), 1);
    let rows = observation["scene"]["elements"].as_array().unwrap();
    let (legacy, count) = compact_controls(rows, 64);
    assert_eq!(count, 2);
    let (unchanged, n) = compact_controls_with_candidates(rows, 64, &Default::default());
    assert_eq!((unchanged, n), (legacy, count));
    let args = |offset| ControlsArgs {
        observation_ref: "same-ref".into(),
        frame: "plain-frame".into(),
        query: String::new(),
        offset,
        limit: 1,
    };
    for (offset, id) in ["plain", "AX", "UIA"].into_iter().enumerate() {
        let page = control_page_with_candidates(rows, &args(offset), &candidates);
        assert_eq!(page.data["elements"][0]["id"], id);
        assert_eq!(page.data["matches"], 3);
        assert_eq!(page.data["frame_refreshed"], false);
    }
    assert_eq!(observation, original);
}

#[test]
fn promote_snapshot_occlusion_promotes_desktop_system_modals_across_macos_and_windows_paths() {
    let mac_advisory = json!({
        "window": "cgwindow:404",
        "pid": 512,
        "owner_name": "CoreServicesUIAgent",
        "title": "Blender",
        "interruption_class": "dismissible_os_dialog",
        "requires_human_action": false,
        "recommended_action": "inspect_or_dismiss_dialog",
        "semantic_only": true
    });
    let win_blocking = json!({
        "window": "hwnd:0x9999",
        "pid": 4120,
        "owner_name": "consent.exe",
        "title": "User Account Control",
        "interruption_class": "elevated_uipi_modal",
        "requires_human_action": true,
        "recommended_action": "escalate_to_human_or_run_elevated",
        "display": {"id": 1, "built_in": true},
        "rectangle": [420.0, 260.0, 520.0, 310.0]
    });

    // 1. macOS advisory modal (requires_human_action: false) surfaces `desktop_system_modals`
    //    WITHOUT raising `system_modal_present`, so `wait_for(unblocked)` on an unoccluded window succeeds.
    let mac_observed = json!({
        "frame": "f-mac-1",
        "scene": {"blocked": false},
        "adapter_status": {
            "observation_consistency": {
                "window_occluded": false,
                "desktop_system_modals": [mac_advisory.clone()]
            }
        }
    });
    let mut mac_snap = json!({});
    promote_snapshot_occlusion(&mut mac_snap, &mac_observed);
    assert_eq!(
        mac_snap["desktop_system_modals"],
        json!([mac_advisory.clone()])
    );
    assert!(mac_snap.get("system_modal_present").is_none());
    assert!(matches!(
        super::super::wait_for::eval_unblocked(DeviceResult::value(mac_observed), false),
        super::super::wait_for::PollEval::Matched(_)
    ));

    // 2. Windows realistic blocking modal (`hwnd:`, `elevated_uipi_modal`, `requires_human_action: true`)
    //    raises `system_modal_present: true` and keeps `wait_for(unblocked)` Pending.
    let win_observed = json!({
        "frame": "f-win-1",
        "scene": {"blocked": false},
        "adapter_status": {
            "window_occluded": false,
            "desktop_system_modals": [win_blocking.clone()]
        }
    });
    let mut win_snap = json!({});
    promote_snapshot_occlusion(&mut win_snap, &win_observed);
    assert_eq!(
        win_snap["desktop_system_modals"],
        json!([win_blocking.clone()])
    );
    assert_eq!(win_snap["system_modal_present"], true);
    assert!(matches!(
        super::super::wait_for::eval_unblocked(DeviceResult::value(win_observed), false),
        super::super::wait_for::PollEval::Pending(_)
    ));

    // 3. Monotonic multi-layer scan (AUDIT-20261209-001 / AUDIT-20261213-024 P2-1):
    //    earlier empty `[]` MUST NOT shadow a non-empty `native_details.desktop_system_modals`.
    let mut win_nested_snap = json!({});
    promote_snapshot_occlusion(
        &mut win_nested_snap,
        &json!({
            "adapter_status": {
                "observation_consistency": { "desktop_system_modals": [] },
                "desktop_system_modals": [],
                "native_details": {
                    "desktop_system_modals": [win_blocking.clone()]
                }
            }
        }),
    );
    assert_eq!(
        win_nested_snap["desktop_system_modals"],
        json!([win_blocking.clone()])
    );
    assert_eq!(win_nested_snap["system_modal_present"], true);

    // 3b. Cross-layer monotonic escalation (AUDIT-20261213-026 P1-3): earlier advisory
    //     `dismissible_os_dialog` MUST NOT shadow a later-layer `requires_human_action: true` modal.
    let shadowed_observed = json!({
        "frame": "f-cross-1",
        "scene": {"blocked": false},
        "adapter_status": {
            "window_occluded": false,
            "observation_consistency": {
                "window_occluded": false,
                "desktop_system_modals": [mac_advisory.clone()]
            },
            "native_details": {
                "desktop_system_modals": [win_blocking.clone()]
            }
        }
    });
    let mut cross_snap = json!({});
    promote_snapshot_occlusion(&mut cross_snap, &shadowed_observed);
    assert_eq!(cross_snap["system_modal_present"], true);
    assert_eq!(cross_snap["desktop_system_modals"][0], win_blocking);
    assert_eq!(cross_snap["desktop_system_modals"][1], mac_advisory);
    assert!(matches!(
        super::super::wait_for::eval_unblocked(DeviceResult::value(shadowed_observed), false),
        super::super::wait_for::PollEval::Pending(_)
    ));

    // 4. Empty or absent desktop_system_modals must stay strictly omitted (0 B).
    let mut clean_snap = json!({});
    promote_snapshot_occlusion(
        &mut clean_snap,
        &json!({
            "adapter_status": {
                "observation_consistency": {
                    "window_occluded": false,
                    "desktop_system_modals": []
                }
            }
        }),
    );
    assert!(clean_snap.get("desktop_system_modals").is_none());
    assert!(clean_snap.get("system_modal_present").is_none());
}

#[test]
fn promote_snapshot_occlusion_surfaces_capture_protected_and_uipi_priority() {
    let mut snap = json!({});
    promote_snapshot_occlusion(
        &mut snap,
        &json!({
            "adapter_status": {
                "capture_protected": true,
                "display_affinity": "exclude_from_capture",
                "window_occluded": true,
                "occluding_windows": [
                    {"window": "hwnd:1", "interruption_class": "app_popup_overlay", "popup_subtype": "borderless_topmost_ad_or_promo", "requires_human_action": false},
                    {"window": "hwnd:2", "interruption_class": "elevated_uipi_modal", "popup_subtype": "elevated_uipi_dialog", "uipi_blocked": true, "requires_human_action": true, "recommended_action": "escalate_to_human_or_run_elevated"}
                ]
            }
        }),
    );
    assert_eq!(snap["capture_protected"], true);
    assert_eq!(snap["display_affinity"], "exclude_from_capture");
    assert_eq!(snap["interruption"]["primary_class"], "elevated_uipi_modal");
    assert_eq!(snap["interruption"]["requires_human_action"], true);
    assert_eq!(snap["interruption"]["uipi_blocked"], true);
}
