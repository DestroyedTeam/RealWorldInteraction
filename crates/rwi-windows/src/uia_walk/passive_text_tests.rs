//! Discriminating offline regression tests for `RWI-PROP-20261208-006`:
//! passive `UIAText` hit-test skipping, redundant interactive-parent child text
//! pruning, bounded `UIADocument` passive-text budget, honest truncation
//! (`passive_text_nodes_omitted`, `children_truncated`, `complete=false`),
//! focused/scoped/non-leaf preservation, `resolve_scoped_root_bfs` parity, and
//! post-wake adoption.
use super::*;
use crate::uia_semantics::{UIA_ACTION_INVOKE, UIA_ACTION_SCROLL, UIA_ACTION_SCROLL_INTO_VIEW};
use std::collections::HashMap;

#[derive(Clone)]
struct TextMockNode {
    id: String,
    role: String,
    name: Option<String>,
    automation_id: Option<String>,
    help_text: Option<String>,
    transparent: bool,
    focused: bool,
    password: Option<bool>,
    actions_known: bool,
    has_non_scroll_action: bool,
    children: Vec<usize>,
}

impl TextMockNode {
    fn new(id: &str, role: &str, name: Option<&str>) -> Self {
        Self {
            id: id.into(),
            role: role.into(),
            name: name.map(str::to_owned),
            automation_id: None,
            help_text: None,
            transparent: false,
            focused: false,
            password: Some(false),
            actions_known: true,
            has_non_scroll_action: false,
            children: vec![],
        }
    }
}

struct TextMockHost {
    nodes: Vec<TextMockNode>,
    elements: Vec<String>,
    details: usize,
    truncated_parents: HashSet<String>,
    focused_idx: Option<usize>,
}

impl TextMockHost {
    fn new(nodes: Vec<TextMockNode>) -> Self {
        Self {
            nodes,
            elements: vec![],
            details: 0,
            truncated_parents: HashSet::new(),
            focused_idx: None,
        }
    }

    fn push(&mut self, parent: usize, node: TextMockNode) -> usize {
        let idx = self.nodes.len();
        self.nodes.push(node);
        self.nodes[parent].children.push(idx);
        idx
    }

    fn facts(&self, idx: usize) -> PassiveTextNodeFacts {
        let n = &self.nodes[idx];
        PassiveTextNodeFacts {
            role: Some(n.role.clone()),
            name: n.name.clone(),
            automation_id: n.automation_id.clone(),
            help_text: n.help_text.clone(),
            focused: n.focused || self.focused_idx == Some(idx),
            password: n.password,
            actions_known: n.actions_known,
            has_non_scroll_action: n.has_non_scroll_action,
        }
    }

    fn sibling_of(&self, target: usize) -> Option<usize> {
        for n in &self.nodes {
            if let Some(pos) = n.children.iter().position(|&c| c == target) {
                return n.children.get(pos + 1).copied();
            }
        }
        None
    }
}

impl UiaWalkHost for TextMockHost {
    type Node = usize;
    type FocusSample = usize;

    fn checkpoint(&mut self, _stage: &'static str) -> Result<()> {
        Ok(())
    }
    fn elapsed(&self) -> Duration {
        Duration::from_millis(1)
    }
    fn read_window_focused(&mut self) -> Result<(Option<Self::FocusSample>, Option<String>)> {
        Ok((self.focused_idx, None))
    }
    fn record_window_focus(&mut self, _sample: &Self::FocusSample) {}
    fn focus_is_under_scope(
        &mut self,
        _scope: &Self::Node,
        _sample: &Self::FocusSample,
    ) -> Result<bool> {
        Ok(true)
    }
    fn append_focused(&mut self, sample: Self::FocusSample) -> Result<()> {
        let id = self.nodes[sample].id.clone();
        if !self.elements.contains(&id) {
            self.elements.push(id);
            self.details += 1;
        }
        Ok(())
    }
    fn append_node(&mut self, node: &Self::Node, _depth: Option<usize>) -> Result<Option<usize>> {
        let id = self.nodes[*node].id.clone();
        if let Some(pos) = self.elements.iter().position(|e| e == &id) {
            return Ok(Some(pos));
        }
        let idx = self.elements.len();
        self.elements.push(id);
        self.details += 1;
        Ok(Some(idx))
    }
    fn details_len(&self) -> usize {
        self.details
    }
    fn elements_len(&self) -> usize {
        self.elements.len()
    }
    fn mark_children_truncated(&mut self, idx: usize) {
        if let Some(id) = self.elements.get(idx) {
            self.truncated_parents.insert(id.clone());
        }
    }
    fn is_transparent(&mut self, node: &Self::Node) -> bool {
        self.nodes[*node].transparent
    }
    fn node_role(&mut self, node: &Self::Node) -> Option<String> {
        Some(self.nodes[*node].role.clone())
    }
    fn node_name(&mut self, node: &Self::Node) -> Option<String> {
        self.nodes[*node].name.clone()
    }
    fn node_offscreen(&mut self, _node: &Self::Node) -> Option<bool> {
        Some(false)
    }
    fn node_passive_text_facts(&mut self, node: &Self::Node) -> PassiveTextNodeFacts {
        self.facts(*node)
    }
    fn first_child(&mut self, node: &Self::Node) -> Result<Option<Self::Node>> {
        Ok(self.nodes[*node].children.first().copied())
    }
    fn next_sibling(&mut self, node: &Self::Node) -> Result<Option<Self::Node>> {
        Ok(self.sibling_of(*node))
    }
}

impl ScopedRootHost for TextMockHost {
    type Node = usize;

    fn checkpoint(&mut self, _stage: &'static str) -> Result<()> {
        Ok(())
    }
    fn elapsed(&self) -> Duration {
        Duration::from_millis(1)
    }
    fn focused_if_matches(&mut self, wanted: &str) -> Result<Option<Self::Node>> {
        Ok(self.focused_idx.filter(|&idx| self.nodes[idx].id == wanted))
    }
    fn is_transparent(&mut self, node: &Self::Node) -> bool {
        self.nodes[*node].transparent
    }
    fn node_role(&mut self, node: &Self::Node) -> Option<String> {
        Some(self.nodes[*node].role.clone())
    }
    fn node_name(&mut self, node: &Self::Node) -> Option<String> {
        self.nodes[*node].name.clone()
    }
    fn node_offscreen(&mut self, _node: &Self::Node) -> Option<bool> {
        Some(false)
    }
    fn node_passive_text_facts(&mut self, node: &Self::Node) -> PassiveTextNodeFacts {
        self.facts(*node)
    }
    fn element_id(&mut self, node: &Self::Node) -> Option<String> {
        Some(self.nodes[*node].id.clone())
    }
    fn verify_under_root(&mut self, _node: &Self::Node) -> Result<()> {
        Ok(())
    }
    fn first_child(&mut self, node: &Self::Node) -> Result<Option<Self::Node>> {
        Ok(self.nodes[*node].children.first().copied())
    }
    fn next_sibling(&mut self, node: &Self::Node) -> Result<Option<Self::Node>> {
        Ok(self.sibling_of(*node))
    }
}

#[test]
fn hit_test_skip_and_conservative_occlusion_rules_are_fail_closed() {
    let scroll_only = vec![
        UIA_ACTION_SCROLL_INTO_VIEW.to_owned(),
        UIA_ACTION_SCROLL.to_owned(),
    ];
    let clickable = vec![UIA_ACTION_INVOKE.to_owned()];
    // Passive UIAText during BFS tree walk skips COM hit-test only when actions are known.
    assert!(skip_hit_test_for_passive_text(
        Some(2),
        Some("UIAText"),
        false,
        Some(false),
        Some(false),
        true,
        &[],
    ));
    assert!(skip_hit_test_for_passive_text(
        Some(2),
        Some("UIAText"),
        false,
        None,
        Some(false),
        true,
        &scroll_only,
    ));
    // Unknown action-cache state (!actions_known) MUST fail closed and keep COM hit-testing.
    assert!(!skip_hit_test_for_passive_text(
        Some(2),
        Some("UIAText"),
        false,
        Some(false),
        Some(false),
        false,
        &[],
    ));
    // Targeted revalidation (depth == None), focused text, password/unknown password,
    // interactive UIAText, and buttons MUST keep full COM hit-testing.
    assert!(!skip_hit_test_for_passive_text(
        None,
        Some("UIAText"),
        false,
        Some(false),
        Some(false),
        true,
        &[],
    ));
    assert!(!skip_hit_test_for_passive_text(
        Some(2),
        Some("UIAText"),
        true,
        Some(false),
        Some(false),
        true,
        &[],
    ));
    assert!(!skip_hit_test_for_passive_text(
        Some(2),
        Some("UIAText"),
        false,
        Some(true),
        Some(false),
        true,
        &[],
    ));
    assert!(!skip_hit_test_for_passive_text(
        Some(2),
        Some("UIAText"),
        false,
        Some(false),
        None,
        true,
        &[],
    ));
    assert!(!skip_hit_test_for_passive_text(
        Some(2),
        Some("UIAText"),
        false,
        Some(false),
        Some(false),
        true,
        &clickable,
    ));
    assert!(!skip_hit_test_for_passive_text(
        Some(2),
        Some("UIAButton"),
        false,
        Some(false),
        Some(false),
        true,
        &[],
    ));
    // Conservative occluded never fabricates Some(false), and missing window bounds (None)
    // yield unknown (None) rather than false proven occlusion (Some(true)).
    assert_eq!(passive_text_occluded(false, Some(false), Some(true)), None);
    assert_eq!(passive_text_occluded(false, None, Some(true)), None);
    assert_eq!(passive_text_occluded(false, Some(false), None), None);
    assert_eq!(passive_text_occluded(true, Some(false), None), Some(true));
    assert_eq!(passive_text_occluded(false, Some(true), None), Some(true));
    assert_eq!(
        passive_text_occluded(false, Some(false), Some(false)),
        Some(true)
    );
}

#[test]
fn redundant_interactive_parent_text_pruned_while_distinct_status_and_non_leaf_preserved() {
    let mut host = TextMockHost::new(vec![TextMockNode::new("win", "UIAWindow", Some("Edge"))]);
    let doc = host.push(0, TextMockNode::new("doc", "UIADocument", Some("App")));

    // 1. Button with transparent wrapper around duplicate child UIAText -> pruned.
    let btn = host.push(
        doc,
        TextMockNode::new("btn-save", "UIAButton", Some("Save Changes")),
    );
    let mut wrap = TextMockNode::new("wrap", "UIAGroup", None);
    wrap.transparent = true;
    let wrap_idx = host.push(btn, wrap);
    host.push(
        wrap_idx,
        TextMockNode::new("txt-save", "UIAText", Some("Save  Changes")),
    );

    // 2. Hyperlink with word-split child UIAText runs -> all pruned.
    let link = host.push(
        doc,
        TextMockNode::new("lnk-docs", "UIAHyperlink", Some("Read the docs")),
    );
    host.push(link, TextMockNode::new("txt-w1", "UIAText", Some("Read")));
    host.push(link, TextMockNode::new("txt-w2", "UIAText", Some("docs")));

    // 3. ListItem with distinct status badge UIAText not in parent name -> preserved!
    let item = host.push(
        doc,
        TextMockNode::new("row-1", "UIAListItem", Some("Order #123")),
    );
    host.push(
        item,
        TextMockNode::new("txt-order", "UIAText", Some("Order #123")),
    );
    host.push(
        item,
        TextMockNode::new("txt-badge", "UIAText", Some("Failed")),
    );

    // 4. Non-leaf UIAText containing inline UIAHyperlink -> MUST NOT be pruned!
    let rich_txt = host.push(
        btn,
        TextMockNode::new("txt-nonleaf", "UIAText", Some("Save Changes")),
    );
    host.push(
        rich_txt,
        TextMockNode::new("inline-lnk", "UIAHyperlink", Some("Details")),
    );
    // 5. UIAText with unknown cached action availability -> MUST fail closed and NOT be pruned!
    let mut unknown_act = TextMockNode::new("txt-unknown-act", "UIAText", Some("Save Changes"));
    unknown_act.actions_known = false;
    host.push(btn, unknown_act);

    let out = run_bounded_uia_walk(0, false, &mut host).unwrap();
    assert_eq!(out.passive_text_nodes_omitted, 4);
    assert_eq!(
        out.truncation.as_deref(),
        Some("passive_text_nodes_omitted")
    );
    assert!(!host.elements.contains(&"txt-save".into()));
    assert!(!host.elements.contains(&"txt-w1".into()));
    assert!(!host.elements.contains(&"txt-w2".into()));
    assert!(!host.elements.contains(&"txt-order".into()));
    assert!(host.elements.contains(&"txt-badge".into()));
    assert!(host.elements.contains(&"txt-nonleaf".into()));
    assert!(host.elements.contains(&"inline-lnk".into()));
    assert!(host.elements.contains(&"txt-unknown-act".into()));
    assert!(host.truncated_parents.contains("btn-save"));
    assert!(host.truncated_parents.contains("lnk-docs"));
    assert!(host.truncated_parents.contains("row-1"));
}

#[test]
fn document_passive_text_budget_prevents_button_starvation_and_preserves_focus_scoped_and_bfs() {
    let mut host = TextMockHost::new(vec![TextMockNode::new("win", "UIAWindow", Some("Edge"))]);
    let doc = host.push(0, TextMockNode::new("doc", "UIADocument", Some("Article")));
    let article = host.push(doc, TextMockNode::new("article", "UIAGroup", Some("Body")));

    // 300 word-fragmented passive UIAText leaves followed by 60 real buttons!
    let mut focused_word_idx = 0usize;
    for i in 0..300 {
        let mut t = TextMockNode::new(&format!("word-{i}"), "UIAText", Some(&format!("Word {i}")));
        if i == 250 {
            t.focused = true;
            focused_word_idx = host.push(article, t);
        } else {
            host.push(article, t);
        }
    }
    host.focused_idx = Some(focused_word_idx);
    for b in 0..60 {
        host.push(
            article,
            TextMockNode::new(
                &format!("btn-{b}"),
                "UIAButton",
                Some(&format!("Action {b}")),
            ),
        );
    }

    // 1. Full unscoped walk: caps standalone UIAText at 48 (+ focused word-250), discovers ALL 60 buttons!
    let out = run_bounded_uia_walk(0, false, &mut host).unwrap();
    assert_eq!(
        out.passive_text_nodes_omitted,
        299 - UIA_DOCUMENT_MAX_PASSIVE_TEXT_NODES
    );
    assert_eq!(
        out.truncation.as_deref(),
        Some("passive_text_nodes_omitted")
    );
    assert!(host.truncated_parents.contains("article"));
    assert!(host.elements.contains(&"word-0".into()));
    assert!(host.elements.contains(&"word-47".into()));
    assert!(!host.elements.contains(&"word-48".into()));
    assert!(host.elements.contains(&"word-250".into()));
    for b in 0..60 {
        assert!(
            host.elements.contains(&format!("btn-{b}")),
            "button {b} was starved by passive UIAText"
        );
    }

    // 2. Scoped root_element drill-down (`scoped = true`) preserves passive UIAText leaves!
    let mut scoped_host = TextMockHost::new(host.nodes.clone());
    scoped_host.focused_idx = Some(focused_word_idx);
    let scoped_out = run_bounded_uia_walk(article, true, &mut scoped_host).unwrap();
    assert_eq!(scoped_out.passive_text_nodes_omitted, 0);
    assert!(scoped_host.elements.contains(&"word-100".into()));

    // 3. `resolve_scoped_root_bfs` parity: finds btn-59 past 300 words AND finds explicit word-200!
    let mut bfs_host = TextMockHost::new(host.nodes.clone());
    let btn59 = resolve_scoped_root_bfs(0, "btn-59", &mut bfs_host).unwrap();
    assert_eq!(bfs_host.nodes[btn59].id, "btn-59");
    let word200 = resolve_scoped_root_bfs(0, "word-200", &mut bfs_host).unwrap();
    assert_eq!(bfs_host.nodes[word200].id, "word-200");
}

#[test]
fn non_document_trees_untouched_and_scan_cap_preserves_siblings_and_wake_retry() {
    // Non-UIADocument window (e.g. UWP Calculator / Win32 dialog): passive UIAText never pruned.
    let mut calc = TextMockHost::new(vec![TextMockNode::new(
        "calc",
        "UIAWindow",
        Some("Calculator"),
    )]);
    for i in 0..80 {
        calc.push(
            0,
            TextMockNode::new(&format!("lbl-{i}"), "UIAText", Some(&format!("Label {i}"))),
        );
    }
    let calc_out = run_bounded_uia_walk(0, false, &mut calc).unwrap();
    assert_eq!(calc_out.passive_text_nodes_omitted, 0);
    assert_eq!(calc_out.truncation, None);
    assert_eq!(calc.elements.len(), 81);

    // Pathological >2048 passive UIAText inside one container hits scan cap and continues to sibling panel!
    let mut flood = TextMockHost::new(vec![TextMockNode::new("win", "UIAWindow", Some("Edge"))]);
    let doc = flood.push(0, TextMockNode::new("doc", "UIADocument", Some("Doc")));
    let p1 = flood.push(
        doc,
        TextMockNode::new("flood-panel", "UIAGroup", Some("Flood")),
    );
    let p2 = flood.push(
        doc,
        TextMockNode::new("sibling-panel", "UIAGroup", Some("Controls")),
    );
    for i in 0..(UIA_DOCUMENT_MAX_PASSIVE_TEXT_NODES + UIA_TREE_MAX_PASSIVE_TEXT_SCANNED + 5) {
        flood.push(
            p1,
            TextMockNode::new(&format!("t-{i}"), "UIAText", Some(&format!("T {i}"))),
        );
    }
    flood.push(
        p2,
        TextMockNode::new("safe-btn", "UIAButton", Some("Confirm")),
    );
    let flood_out = run_bounded_uia_walk(0, false, &mut flood).unwrap();
    assert_eq!(
        flood_out.passive_text_nodes_omitted,
        UIA_TREE_MAX_PASSIVE_TEXT_SCANNED
    );
    assert_eq!(
        flood_out.truncation.as_deref(),
        Some(passive_text_scan_budget_message().as_str())
    );
    assert!(flood.truncated_parents.contains("flood-panel"));
    assert!(flood.elements.contains(&"safe-btn".into()));

    // Wake retry with passive_text_nodes_omitted is treated as pruning-only (not budget error) and adopted.
    let mut dummy: HashMap<&str, rwi_core::Element> = HashMap::new();
    for (id, role) in [("w", "UIAWindow"), ("d", "UIADocument"), ("b", "UIAButton")] {
        dummy.insert(
            id,
            rwi_core::Element {
                id: id.into(),
                name: id.into(),
                role: Some(role.into()),
                enabled: Some(true),
                actions: vec![],
                point: [1.0, 1.0],
                visible: Some(true),
                occluded: Some(false),
                state_revision: None,
                selected: None,
                expanded: None,
                focused: None,
                value: None,
                value_truncated: false,
                children_truncated: false,
                description: None,
            },
        );
    }
    let init_el = vec![dummy["w"].clone()];
    let retry_el = vec![dummy["w"].clone(), dummy["d"].clone(), dummy["b"].clone()];
    let init_out = WalkOutcome {
        truncation: None,
        focus_unavailable: None,
        skipped_transparent_wrappers: 0,
        offscreen_rows_omitted: 0,
        passive_text_nodes_omitted: 0,
    };
    let retry_out = WalkOutcome {
        truncation: Some("passive_text_nodes_omitted".into()),
        focus_unavailable: None,
        skipped_transparent_wrappers: 0,
        offscreen_rows_omitted: 0,
        passive_text_nodes_omitted: 12,
    };
    assert!(should_adopt_wake_retry(
        &init_el, &init_out, &retry_el, &retry_out
    ));
    assert!(is_pruning_only_truncation(Some(
        "passive_text_nodes_omitted"
    )));
    assert!(is_pruning_only_truncation(Some(
        "offscreen_rows_and_passive_text_omitted"
    )));
}
