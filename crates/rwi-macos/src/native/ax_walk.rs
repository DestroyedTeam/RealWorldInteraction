//! Bounded macOS AX tree traversal with transparent web-wrapper logical-depth
//! skipping, parent `children_truncated` signaling, `AXVisibleRows` virtual
//! table/outline pruning, and scoped `root_element` subtree drill-down.
pub(super) mod passive_text;
mod table_rows;
use super::*;

/// Hard raw nesting ceiling for transparent anonymous web wrappers so pathological
/// or cyclic trees still fail closed with `complete: false`.
pub(super) const AX_TREE_RAW_MAX_DEPTH: usize = 96;
/// Maximum transparent wrapper nodes skipped per observation before falling back
/// to ordinary counted traversal.
pub(super) const AX_TREE_MAX_TRANSPARENT_WRAPPERS: usize = 1024;

/// Returns true only for anonymous, non-interactive web/DOM layout containers
/// (`AXGroup` / `AXGenericElement` with no title/description/value/identifier
/// and no actions beyond `AXScrollToVisible`). Skipping them preserves logical
/// depth and node budget for real controls without losing descendants.
pub(super) fn is_transparent_web_wrapper(
    role: Option<&str>,
    name: Option<&str>,
    description: Option<&str>,
    value: Option<&str>,
    identifier: Option<&str>,
    actions: &[String],
) -> bool {
    let Some(role) = role else {
        return false;
    };
    if !matches!(role, "AXGroup" | "AXGenericElement") {
        return false;
    }
    let blank = |s: Option<&str>| s.is_none_or(|v| v.trim().is_empty());
    if !blank(name) || !blank(description) || !blank(value) || !blank(identifier) {
        return false;
    }
    actions.iter().all(|a| a == "AXScrollToVisible")
}

fn node_is_transparent_wrapper(node: &Cf, role: Option<&str>) -> bool {
    if !matches!(role, Some("AXGroup" | "AXGenericElement")) {
        return false;
    }
    let name = node.attr("AXTitle").ok().and_then(|v| v.string().ok());
    let description = node
        .attr("AXDescription")
        .ok()
        .and_then(|v| v.string().ok())
        .or_else(|| node.attr("AXHelp").ok().and_then(|v| v.string().ok()));
    let value = node.attr("AXValue").ok().and_then(|v| v.string().ok());
    let identifier = node.attr("AXIdentifier").ok().and_then(|v| v.string().ok());
    let (actions, actions_known) = passive_text::action_names_checked(node);
    if !actions_known {
        return false;
    }
    is_transparent_web_wrapper(
        role,
        name.as_deref(),
        description.as_deref(),
        value.as_deref(),
        identifier.as_deref(),
        &actions,
    )
}

fn is_absent_ax_children(err: &rwi_core::Fault) -> bool {
    ffi::attribute_is_absent(err, "AXChildren")
}

#[allow(clippy::too_many_arguments)]
pub(super) fn ax_tree(
    root: &Cf,
    window: &Cf,
    application: &Cf,
    bounds: Rect,
    blocked: Option<bool>,
    diagnostics: &mut Vec<serde_json::Value>,
    objects: &std::sync::Mutex<objects::Objects<objects::Ax>>,
    scoped_root_id: Option<&str>,
) -> Result<(Vec<AxElement>, serde_json::Value)> {
    let start = Instant::now();
    // Single read-only application-scoped focus snapshot for `computer.batch` parity.
    // Exact keyboard/text dispatch revalidates AXFocusedUIElement independently; we
    // only emit IDs of visited elements matching this pinned window/subtree via CFEqual.
    let focused_ax = application.attr("AXFocusedUIElement").ok();
    let mut focused_ids: Vec<String> = Vec::new();
    // Queue entries: (node, logical_depth, raw_depth, parent_out_idx, in_web_area)
    let mut pending: VecDeque<(Cf, usize, usize, Option<usize>, bool)> = VecDeque::new();
    let mut coverage = coverage::Coverage::default();
    let mut focus_budget = focus_availability::Budget::default();
    let mut web_passive_text_kept: usize = 0;
    let root_role = root.attr("AXRole").ok().and_then(|v| v.string().ok());
    let root_in_web = root_role.as_deref() == Some("AXWebArea");
    if let Some(tbl) = table_rows::read_table_or_outline_children(root, root_role.as_deref()) {
        coverage.offscreen_rows_omitted += tbl.offscreen_rows_omitted;
        coverage.dropped_queue_nodes += tbl.dropped_children;
        coverage.child_reads_failed += tbl.read_errors;
        let capacity = AX_TREE_MAX_QUEUE.saturating_sub(pending.len());
        coverage.dropped_queue_nodes += tbl.children.len().saturating_sub(capacity);
        pending.extend(
            tbl.children
                .into_iter()
                .take(capacity)
                .map(|child| (child, 1, 1, None, root_in_web)),
        );
    } else {
        match root.children() {
            Ok(children) => {
                let capacity = AX_TREE_MAX_QUEUE.saturating_sub(pending.len());
                coverage.dropped_queue_nodes += children.len().saturating_sub(capacity);
                pending.extend(
                    children
                        .into_iter()
                        .take(capacity)
                        .map(|child| (child, 1, 1, None, root_in_web)),
                );
            }
            Err(ref err) if is_absent_ax_children(err) => {}
            Err(_) => coverage.child_reads_failed += 1,
        }
    }
    let mut out: Vec<AxElement> = Vec::new();
    while !pending.is_empty() {
        operation::checkpoint("macos_ax_tree")?;
        if coverage.visited >= AX_TREE_MAX_NODES {
            coverage.node_budget_reached = true;
            break;
        }
        if start.elapsed() > Duration::from_millis(3000) {
            coverage.time_budget_reached = true;
            break;
        }
        let (node, depth, raw_depth, parent_out_idx, in_web_area) =
            pending.pop_front().expect("nonempty queue");
        let pre_role = node.attr("AXRole").ok().and_then(|v| v.string().ok());
        if coverage.skipped_transparent_wrappers < AX_TREE_MAX_TRANSPARENT_WRAPPERS
            && node_is_transparent_wrapper(&node, pre_role.as_deref())
        {
            coverage.skipped_transparent_wrappers += 1;
            coverage.maximum_depth_seen = coverage.maximum_depth_seen.max(depth);
            if raw_depth >= AX_TREE_RAW_MAX_DEPTH {
                coverage.unexpanded_depth_nodes += 1;
                if let Some(pidx) = parent_out_idx {
                    out[pidx].element.children_truncated = true;
                }
                continue;
            }
            match node.children() {
                Ok(children) => {
                    let capacity = AX_TREE_MAX_QUEUE.saturating_sub(pending.len());
                    let dropped = children.len().saturating_sub(capacity);
                    coverage.dropped_queue_nodes += dropped;
                    if dropped > 0
                        && let Some(pidx) = parent_out_idx
                    {
                        out[pidx].element.children_truncated = true;
                    }
                    pending.extend(
                        children.into_iter().take(capacity).map(|child| {
                            (child, depth, raw_depth + 1, parent_out_idx, in_web_area)
                        }),
                    );
                }
                Err(ref err) if is_absent_ax_children(err) => {}
                Err(_) => {
                    coverage.child_reads_failed += 1;
                    if let Some(pidx) = parent_out_idx {
                        out[pidx].element.children_truncated = true;
                    }
                }
            }
            continue;
        }
        let is_focused = focused_ax
            .as_ref()
            .is_some_and(|f| unsafe { ffi::CFEqual(f.0, node.0) != 0 });
        if in_web_area {
            match passive_text::classify_web_node(
                &node,
                pre_role.as_deref(),
                parent_out_idx.map(|i| &out[i].element),
                is_focused,
                scoped_root_id.is_some(),
                web_passive_text_kept,
            ) {
                passive_text::WebPassiveTextDecision::Omit => {
                    coverage.passive_text_nodes_omitted += 1;
                    if let Some(pidx) = parent_out_idx {
                        out[pidx].element.children_truncated = true;
                    }
                    continue;
                }
                passive_text::WebPassiveTextDecision::Keep => web_passive_text_kept += 1,
                passive_text::WebPassiveTextDecision::NotPassive => {}
            }
        }

        coverage.visited += 1;
        coverage.maximum_depth_seen = coverage.maximum_depth_seen.max(depth);
        let my_out_idx = match observed_element_for_walk(
            &node,
            window,
            application,
            bounds,
            blocked,
            is_focused,
            diagnostics,
            objects,
        ) {
            Ok(mut e) => {
                // Observation-only sidecar: at most four classified plain-text probes.
                // Exact input revalidation does not walk this tree or read this field.
                e.focus_availability = focus_budget
                    .observe(e.text_class, || node.attribute_settable_status("AXFocused"));
                if is_focused {
                    e.element.focused = Some(true);
                    if !focused_ids.contains(&e.element.id) {
                        focused_ids.push(e.element.id.clone());
                    }
                }
                coverage.described += 1;
                out.push(e);
                Some(out.len() - 1)
            }
            Err(_) => {
                coverage.descriptions_failed += 1;
                None
            }
        };
        if depth >= AX_TREE_MAX_DEPTH || raw_depth >= AX_TREE_RAW_MAX_DEPTH {
            // Preserve the same native read budget; do not add a boundary read
            // merely to manufacture 'complete'. Descendants are unknown.
            coverage.unexpanded_depth_nodes += 1;
            if let Some(idx) = my_out_idx {
                out[idx].element.children_truncated = true;
            }
            continue;
        }
        let node_role = my_out_idx.and_then(|idx| out[idx].element.role.as_deref());
        let child_in_web = in_web_area || node_role == Some("AXWebArea");
        let child_batch = if let Some(tbl) =
            table_rows::read_table_or_outline_children(&node, node_role)
        {
            coverage.offscreen_rows_omitted += tbl.offscreen_rows_omitted;
            coverage.dropped_queue_nodes += tbl.dropped_children;
            coverage.child_reads_failed += tbl.read_errors;
            if (tbl.offscreen_rows_omitted > 0 || tbl.dropped_children > 0 || tbl.read_errors > 0)
                && let Some(idx) = my_out_idx
            {
                out[idx].element.children_truncated = true;
            }
            Ok(tbl.children)
        } else {
            node.children()
        };
        match child_batch {
            Ok(children) => {
                let capacity = AX_TREE_MAX_QUEUE.saturating_sub(pending.len());
                let dropped = children.len().saturating_sub(capacity);
                coverage.dropped_queue_nodes += dropped;
                if dropped > 0
                    && let Some(idx) = my_out_idx
                {
                    out[idx].element.children_truncated = true;
                }
                pending.extend(
                    children
                        .into_iter()
                        .take(capacity)
                        .map(|child| (child, depth + 1, raw_depth + 1, my_out_idx, child_in_web)),
                );
            }
            Err(ref err) if is_absent_ax_children(err) => {}
            Err(_) => {
                coverage.child_reads_failed += 1;
                if let Some(idx) = my_out_idx {
                    out[idx].element.children_truncated = true;
                }
            }
        }
    }
    // Zero extra native reads: mark parents whose queued children were left unvisited
    // when node or time budget stopped the walk.
    for (_, _, _, parent_out_idx, _) in &pending {
        if let Some(pidx) = *parent_out_idx {
            out[pidx].element.children_truncated = true;
        }
    }
    let mut evidence = coverage.evidence(pending.len());
    if let Some(root_id) = scoped_root_id {
        evidence["scope"] = serde_json::json!("scoped_root_element_AXChildren_at_read_time");
        evidence["root_element"] = serde_json::json!(root_id);
    }
    if let Some(availability) = focus_availability::project(&out) {
        evidence["editable_focus_availability"] = availability;
    }
    record_focused_evidence(&mut evidence, &focused_ids);
    Ok((out, evidence))
}

pub(super) fn record_focused_evidence(evidence: &mut serde_json::Value, focused_ids: &[String]) {
    if !focused_ids.is_empty() {
        evidence["focused_element_ids"] = serde_json::json!(focused_ids);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockNode {
        role: &'static str,
        name: Option<&'static str>,
        identifier: Option<&'static str>,
        actions: Vec<String>,
        children: Vec<MockNode>,
    }

    struct WalkSummary {
        names: Vec<String>,
        truncated_names: Vec<String>,
        complete: bool,
        skipped_wrappers: usize,
        max_logical_depth: usize,
    }

    fn walk_mock(
        roots: &[MockNode],
        max_nodes: usize,
        max_depth: usize,
        raw_max_depth: usize,
    ) -> WalkSummary {
        let mut pending: VecDeque<(&MockNode, usize, usize, Option<usize>)> =
            roots.iter().map(|c| (c, 1usize, 1usize, None)).collect();
        let mut coverage = coverage::Coverage::default();
        let mut out: Vec<(String, bool)> = Vec::new();
        while !pending.is_empty() {
            if coverage.visited >= max_nodes {
                coverage.node_budget_reached = true;
                break;
            }
            let (node, depth, raw_depth, parent_idx) = pending.pop_front().unwrap();
            if coverage.skipped_transparent_wrappers < AX_TREE_MAX_TRANSPARENT_WRAPPERS
                && is_transparent_web_wrapper(
                    Some(node.role),
                    node.name,
                    None,
                    None,
                    node.identifier,
                    &node.actions,
                )
            {
                coverage.skipped_transparent_wrappers += 1;
                coverage.maximum_depth_seen = coverage.maximum_depth_seen.max(depth);
                if raw_depth >= raw_max_depth {
                    coverage.unexpanded_depth_nodes += 1;
                    if let Some(pidx) = parent_idx {
                        out[pidx].1 = true;
                    }
                    continue;
                }
                for child in &node.children {
                    pending.push_back((child, depth, raw_depth + 1, parent_idx));
                }
                continue;
            }
            coverage.visited += 1;
            coverage.maximum_depth_seen = coverage.maximum_depth_seen.max(depth);
            out.push((node.name.unwrap_or(node.role).to_owned(), false));
            let my_idx = Some(out.len() - 1);
            if depth >= max_depth || raw_depth >= raw_max_depth {
                coverage.unexpanded_depth_nodes += 1;
                let last = out.len() - 1;
                out[last].1 = true;
                continue;
            }
            for child in &node.children {
                pending.push_back((child, depth + 1, raw_depth + 1, my_idx));
            }
        }
        for (_, _, _, parent_idx) in &pending {
            if let Some(pidx) = *parent_idx {
                out[pidx].1 = true;
            }
        }
        let evidence = coverage.evidence(pending.len());
        WalkSummary {
            names: out.iter().map(|(n, _)| n.clone()).collect(),
            truncated_names: out
                .iter()
                .filter(|(_, t)| *t)
                .map(|(n, _)| n.clone())
                .collect(),
            complete: evidence["complete"] == true,
            skipped_wrappers: coverage.skipped_transparent_wrappers,
            max_logical_depth: coverage.maximum_depth_seen,
        }
    }

    fn nested_wrappers(depth: usize, leaf: MockNode) -> MockNode {
        let mut cur = leaf;
        for _ in 0..depth {
            cur = MockNode {
                role: "AXGroup",
                name: None,
                identifier: None,
                actions: vec!["AXScrollToVisible".into()],
                children: vec![cur],
            };
        }
        cur
    }

    #[test]
    fn transparent_wrapper_classifier_protects_named_identified_and_actionable_containers() {
        assert!(is_transparent_web_wrapper(
            Some("AXGroup"),
            None,
            None,
            None,
            None,
            &[]
        ));
        assert!(is_transparent_web_wrapper(
            Some("AXGenericElement"),
            Some("   "),
            None,
            None,
            None,
            &["AXScrollToVisible".into()]
        ));
        assert!(!is_transparent_web_wrapper(
            Some("AXGroup"),
            Some("Toolbar"),
            None,
            None,
            None,
            &[]
        ));
        assert!(!is_transparent_web_wrapper(
            Some("AXGroup"),
            None,
            None,
            None,
            Some("sidebar-id"),
            &[]
        ));
        assert!(!is_transparent_web_wrapper(
            Some("AXGroup"),
            None,
            None,
            None,
            None,
            &["AXPress".into()]
        ));
        assert!(!is_transparent_web_wrapper(
            Some("AXButton"),
            None,
            None,
            None,
            None,
            &[]
        ));
    }

    #[test]
    fn deep_50_layer_anonymous_web_wrappers_preserve_logical_depth_and_find_leaf() {
        let leaf = MockNode {
            role: "AXButton",
            name: Some("Submit"),
            identifier: None,
            actions: vec!["AXPress".into()],
            children: vec![],
        };
        let tree = nested_wrappers(50, leaf);
        let summary = walk_mock(
            &[tree],
            AX_TREE_MAX_NODES,
            AX_TREE_MAX_DEPTH,
            AX_TREE_RAW_MAX_DEPTH,
        );
        assert!(summary.complete);
        assert_eq!(summary.names, vec!["Submit"]);
        assert_eq!(summary.skipped_wrappers, 50);
        assert_eq!(summary.max_logical_depth, 1);
        assert!(summary.truncated_names.is_empty());
    }

    #[test]
    fn wrappers_exceeding_raw_depth_limit_fail_closed_and_mark_parent_truncated() {
        let leaf = MockNode {
            role: "AXButton",
            name: Some("TooDeep"),
            identifier: None,
            actions: vec!["AXPress".into()],
            children: vec![],
        };
        let parent = MockNode {
            role: "AXGroup",
            name: Some("MainContainer"),
            identifier: None,
            actions: vec![],
            children: vec![nested_wrappers(100, leaf)],
        };
        let summary = walk_mock(
            &[parent],
            AX_TREE_MAX_NODES,
            AX_TREE_MAX_DEPTH,
            AX_TREE_RAW_MAX_DEPTH,
        );
        assert!(!summary.complete);
        assert_eq!(summary.names, vec!["MainContainer"]);
        assert_eq!(summary.truncated_names, vec!["MainContainer"]);
    }

    #[test]
    fn node_budget_marks_parent_container_children_truncated() {
        let parent = MockNode {
            role: "AXGroup",
            name: Some("Sidebar"),
            identifier: None,
            actions: vec![],
            children: vec![
                MockNode {
                    role: "AXButton",
                    name: Some("Item 1"),
                    identifier: None,
                    actions: vec!["AXPress".into()],
                    children: vec![],
                },
                MockNode {
                    role: "AXButton",
                    name: Some("Item 2"),
                    identifier: None,
                    actions: vec!["AXPress".into()],
                    children: vec![],
                },
            ],
        };
        let summary = walk_mock(&[parent], 2, AX_TREE_MAX_DEPTH, AX_TREE_RAW_MAX_DEPTH);
        assert!(!summary.complete);
        assert_eq!(summary.names, vec!["Sidebar", "Item 1"]);
        assert_eq!(summary.truncated_names, vec!["Sidebar"]);
    }

    #[test]
    fn leaf_absent_ax_children_is_distinct_from_real_ax_child_read_errors() {
        let mut absent_unsupported = rwi_core::fault("ax_attribute_unavailable", "unsupported");
        absent_unsupported.diagnostic = Some(Box::new(serde_json::json!({
            "api": "AXUIElementCopyAttributeValue",
            "attribute": "AXChildren",
            "ax_error": -25205
        })));
        let mut absent_no_value = rwi_core::fault("ax_attribute_unavailable", "no value");
        absent_no_value.diagnostic = Some(Box::new(serde_json::json!({
            "api": "AXUIElementCopyAttributeValue",
            "attribute": "AXChildren",
            "ax_error": -25212
        })));
        let mut real_cannot_complete = rwi_core::fault("ax_attribute_unavailable", "timeout");
        real_cannot_complete.diagnostic = Some(Box::new(serde_json::json!({
            "api": "AXUIElementCopyAttributeValue",
            "attribute": "AXChildren",
            "ax_error": -25204
        })));
        let array_budget = rwi_core::fault("native_array_budget", "over 256");

        assert!(is_absent_ax_children(&absent_unsupported));
        assert!(is_absent_ax_children(&absent_no_value));
        assert!(!is_absent_ax_children(&real_cannot_complete));
        assert!(!is_absent_ax_children(&array_budget));
    }

    #[test]
    fn record_focused_evidence_emits_only_nonempty_focused_element_ids() {
        let mut empty = serde_json::json!({"complete": true});
        record_focused_evidence(&mut empty, &[]);
        assert!(empty.get("focused_element_ids").is_none());

        let mut single = serde_json::json!({"complete": true});
        record_focused_evidence(&mut single, &["el-focus-1".to_owned()]);
        assert_eq!(
            single["focused_element_ids"],
            serde_json::json!(["el-focus-1"])
        );
    }
}

#[cfg(test)]
#[path = "ax_walk_comprehensive_tests.rs"]
mod ax_walk_comprehensive_tests;
