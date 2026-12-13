use super::super::probes::classify_enabled_attr_read;
use super::super::semantic_focus_element_facts_match;
use rwi_core::{Element, Resolved, Scope};

fn text_area_element(enabled: Option<bool>) -> Element {
    Element {
        id: "ax-textarea-1".into(),
        name: "Document".into(),
        role: Some("AXTextArea".into()),
        actions: vec![],
        enabled,
        selected: None,
        description: None,
        value: Some("hello".into()),
        value_truncated: false,
        expanded: None,
        focused: Some(true),
        children_truncated: false,
        point: [220.0, 180.0],
        visible: Some(true),
        occluded: Some(false),
        state_revision: None,
    }
}

fn resolved_for(element: &Element) -> Resolved {
    Resolved {
        reference: "ref-1".into(),
        target: "mac-host:desktop".into(),
        frame: "frame-1".into(),
        scope: Scope {
            window: "cgwindow:42".into(),
            pid: 42,
            element: Some(element.id.clone()),
        },
        point: element.point,
        element_revision: Some(element.revision()),
        placement_only: false,
        native_action: None,
        source_region: None,
        pixel_anchor: None,
        red_marker_anchor: None,
        pixel_anchor_used: false,
    }
}

#[test]
fn textedit_ax_text_area_without_ax_enabled_matches_while_disabled_and_drift_reject() {
    // RWI-TICKET-20261213-022(a): AppKit NSTextView omits AXEnabled (`None`).
    let omitted = text_area_element(None);
    let target = resolved_for(&omitted);
    assert!(semantic_focus_element_facts_match(&omitted, &target));

    let explicitly_enabled = text_area_element(Some(true));
    assert!(semantic_focus_element_facts_match(
        &explicitly_enabled,
        &resolved_for(&explicitly_enabled)
    ));

    // Explicitly disabled MUST still fail closed.
    let disabled = text_area_element(Some(false));
    assert!(!semantic_focus_element_facts_match(
        &disabled,
        &resolved_for(&disabled)
    ));

    // Occluded, invisible, point drift, or revision drift MUST still fail closed.
    let mut occluded = omitted.clone();
    occluded.occluded = Some(true);
    assert!(!semantic_focus_element_facts_match(&occluded, &target));

    let mut drifted = omitted.clone();
    drifted.value = Some("mutated".into());
    assert!(!semantic_focus_element_facts_match(&drifted, &target));

    // AUDIT-20261213-020 P1-5: distinguish genuine AXEnabled absence (-25205/-25212)
    // from AX IPC timeouts (-25204), non-boolean values, and explicit false.
    assert!(classify_enabled_attr_read(Ok(Some(true))).is_ok());
    assert!(
        classify_enabled_attr_read(Err(crate::ffi::attribute_read_fault("AXEnabled", -25205)))
            .is_ok()
    );
    assert!(
        classify_enabled_attr_read(Err(crate::ffi::attribute_read_fault("AXEnabled", -25212)))
            .is_ok()
    );
    assert_eq!(
        classify_enabled_attr_read(Ok(Some(false)))
            .unwrap_err()
            .code,
        "focus_element_changed"
    );
    assert_eq!(
        classify_enabled_attr_read(Ok(None)).unwrap_err().code,
        "focus_element_changed"
    );
    assert_eq!(
        classify_enabled_attr_read(Err(crate::ffi::attribute_read_fault("AXEnabled", -25204)))
            .unwrap_err()
            .code,
        "focus_element_changed"
    );
}
