//! Discriminating offline regression tests for `BUG-C1-03`
//! (`RWI-TICKET-20261214-007` & `AUDIT-20261214-010` P1-2 / P2-1): Obsidian
//! transparent `<div class="tree-item-self">` unnamed `UIAGroup` row visible
//! `UIAText` label protection (using real `is_transparent_web_wrapper`),
//! `resolve_scoped_root_bfs` parity, per-container/global caps, and reserved
//! interactive headroom so trailing buttons after row labels are never starved.
use super::*;
use crate::uia_semantics::is_transparent_web_wrapper;

#[derive(Clone)]
struct RowMockNode {
    id: String,
    role: String,
    name: Option<String>,
    automation_id: Option<String>,
    help_text: Option<String>,
    actions: Vec<String>,
    offscreen: Option<bool>,
    children: Vec<usize>,
}

impl RowMockNode {
    fn new(id: &str, role: &str, name: Option<&str>) -> Self {
        Self {
            id: id.into(),
            role: role.into(),
            name: name.map(str::to_owned),
            automation_id: None,
            help_text: None,
            actions: vec![],
            offscreen: Some(false),
            children: vec![],
        }
    }

    fn with_automation_id(mut self, automation_id: &str) -> Self {
        self.automation_id = Some(automation_id.into());
        self
    }

    fn is_transparent_prod(&self) -> bool {
        is_transparent_web_wrapper(
            Some(self.role.as_str()),
            self.name.as_deref(),
            self.automation_id.as_deref(),
            self.help_text.as_deref(),
            None,
            &self.actions,
        )
    }
}

struct RowMockHost {
    nodes: Vec<RowMockNode>,
    elements: Vec<String>,
    details: usize,
    truncated_parents: HashSet<String>,
    elapsed: Duration,
    scoped_budget: Duration,
}

impl RowMockHost {
    fn new(nodes: Vec<RowMockNode>) -> Self {
        Self {
            nodes,
            elements: vec![],
            details: 0,
            truncated_parents: HashSet::new(),
            elapsed: Duration::from_millis(1),
            scoped_budget: Duration::from_millis(UIA_TREE_MAX_DURATION_MS),
        }
    }

    fn push(&mut self, parent: usize, node: RowMockNode) -> usize {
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
            focused: false,
            password: Some(false),
            actions_known: true,
            has_non_scroll_action: false,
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

impl UiaWalkHost for RowMockHost {
    type Node = usize;
    type FocusSample = usize;

    fn checkpoint(&mut self, _stage: &'static str) -> Result<()> {
        Ok(())
    }
    fn elapsed(&self) -> Duration {
        Duration::from_millis(1)
    }
    fn read_window_focused(&mut self) -> Result<(Option<Self::FocusSample>, Option<String>)> {
        Ok((None, None))
    }
    fn record_window_focus(&mut self, _sample: &Self::FocusSample) {}
    fn focus_is_under_scope(&mut self, _scope: &usize, _sample: &usize) -> Result<bool> {
        Ok(true)
    }
    fn append_focused(&mut self, _sample: usize) -> Result<()> {
        Ok(())
    }
    fn append_node(&mut self, node: &usize, _depth: Option<usize>) -> Result<Option<usize>> {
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
    fn is_transparent(&mut self, node: &usize) -> bool {
        self.nodes[*node].is_transparent_prod()
    }
    fn node_role(&mut self, node: &usize) -> Option<String> {
        Some(self.nodes[*node].role.clone())
    }
    fn node_name(&mut self, node: &usize) -> Option<String> {
        self.nodes[*node].name.clone()
    }
    fn node_offscreen(&mut self, node: &usize) -> Option<bool> {
        self.nodes[*node].offscreen
    }
    fn node_passive_text_facts(&mut self, node: &usize) -> PassiveTextNodeFacts {
        self.facts(*node)
    }
    fn first_child(&mut self, node: &usize) -> Result<Option<usize>> {
        Ok(self.nodes[*node].children.first().copied())
    }
    fn next_sibling(&mut self, node: &usize) -> Result<Option<usize>> {
        Ok(self.sibling_of(*node))
    }
}

impl ScopedRootHost for RowMockHost {
    type Node = usize;

    fn checkpoint(&mut self, _stage: &'static str) -> Result<()> {
        Ok(())
    }
    fn elapsed(&self) -> Duration {
        self.elapsed
    }
    fn budget(&self) -> Duration {
        self.scoped_budget
    }
    fn focused_if_matches(&mut self, _wanted: &str) -> Result<Option<usize>> {
        Ok(None)
    }
    fn is_transparent(&mut self, node: &usize) -> bool {
        self.nodes[*node].is_transparent_prod()
    }
    fn node_role(&mut self, node: &usize) -> Option<String> {
        Some(self.nodes[*node].role.clone())
    }
    fn node_name(&mut self, node: &usize) -> Option<String> {
        self.nodes[*node].name.clone()
    }
    fn node_offscreen(&mut self, node: &usize) -> Option<bool> {
        self.nodes[*node].offscreen
    }
    fn node_passive_text_facts(&mut self, node: &usize) -> PassiveTextNodeFacts {
        self.facts(*node)
    }
    fn element_id(&mut self, node: &usize) -> Option<String> {
        Some(self.nodes[*node].id.clone())
    }
    fn verify_under_root(&mut self, _node: &usize) -> Result<()> {
        Ok(())
    }
    fn first_child(&mut self, node: &usize) -> Result<Option<usize>> {
        Ok(self.nodes[*node].children.first().copied())
    }
    fn next_sibling(&mut self, node: &usize) -> Result<Option<usize>> {
        Ok(self.sibling_of(*node))
    }
}

#[test]
fn obsidian_unnamed_row_labels_survive_prose_exhaustion_through_transparent_wrappers() {
    let mut host = RowMockHost::new(vec![RowMockNode::new("win", "UIAWindow", Some("Obsidian"))]);
    let doc = host.push(0, RowMockNode::new("doc", "UIADocument", Some("Vault")));
    let editor = host.push(doc, RowMockNode::new("editor", "UIAGroup", Some("Editor")));
    for i in 0..(UIA_DOCUMENT_MAX_PASSIVE_TEXT_NODES + 20) {
        host.push(
            editor,
            RowMockNode::new(&format!("prose-{i}"), "UIAText", Some(&format!("Line {i}"))),
        );
    }
    let sidebar = host.push(
        doc,
        RowMockNode::new("explorer", "UIAGroup", Some("File Explorer")),
    );
    // Real Obsidian wraps all sibling rows inside an UNNAMED transparent outer wrapper
    // (`.nav-files-container`, `UIAGroup` with `name: None` and no actions/automation_id),
    // which MUST NOT collapse the 29 sibling rows into a single 2-label allowance.
    let nav_files = host.push(sidebar, RowMockNode::new("nav-files", "UIAGroup", None));
    assert!(host.nodes[nav_files].is_transparent_prod());
    // Real Obsidian `<div class="tree-item-self">` is an unnamed UIAGroup with no
    // automation_id/help_text/actions, so production `is_transparent_web_wrapper(...) == true`.
    for i in 0..29 {
        let row = host.push(
            nav_files,
            RowMockNode::new(&format!("row-{i}"), "UIAGroup", None),
        );
        assert!(host.nodes[row].is_transparent_prod());
        // Even rows wrap the filename in a nested transparent UIAGroup (`tree-item-inner`).
        let text_parent = if i % 2 == 0 {
            let wrap = host.push(
                row,
                RowMockNode::new(&format!("wrap-{i}"), "UIAGroup", None),
            );
            assert!(host.nodes[wrap].is_transparent_prod());
            wrap
        } else {
            row
        };
        host.push(
            text_parent,
            RowMockNode::new(
                &format!("file-{i}"),
                "UIAText",
                Some(&format!("Note-{i}.md")),
            ),
        );
    }
    // Nested transparent divs inside a row that already emitted a direct `UIAText` label
    // MUST reuse the same container ID so a single row cannot bypass
    // `MAX_UNNAMED_ROW_LABELS_PER_CONTAINER = 2`.
    let multi_row = host.push(nav_files, RowMockNode::new("row-multi", "UIAGroup", None));
    host.push(
        multi_row,
        RowMockNode::new("multi-lbl-0", "UIAText", Some("Primary.md")),
    );
    let inner_wrap = host.push(multi_row, RowMockNode::new("wrap-multi", "UIAGroup", None));
    host.push(
        inner_wrap,
        RowMockNode::new("multi-lbl-1", "UIAText", Some("Badge")),
    );
    host.push(
        inner_wrap,
        RowMockNode::new("multi-lbl-2", "UIAText", Some("Overflow")),
    );
    // An emitted unnamed UIATreeItem folder row (non-transparent) with its own direct label
    // AND nested emitted UIATreeItem child rows MUST give each child row its own allowance!
    let tree_row = host.push(sidebar, RowMockNode::new("tree-row-0", "UIATreeItem", None));
    assert!(!host.nodes[tree_row].is_transparent_prod());
    host.push(
        tree_row,
        RowMockNode::new("tree-file-0", "UIAText", Some("Folder")),
    );
    for c in 0..4 {
        let child_row = host.push(
            tree_row,
            RowMockNode::new(&format!("tree-child-row-{c}"), "UIATreeItem", None),
        );
        assert!(!host.nodes[child_row].is_transparent_prod());
        host.push(
            child_row,
            RowMockNode::new(
                &format!("tree-child-file-{c}"),
                "UIAText",
                Some(&format!("Nested-{c}.md")),
            ),
        );
    }
    // Offscreen and unknown-offscreen UIAText inside an unnamed row MUST NOT be protected.
    let off_row = host.push(sidebar, RowMockNode::new("row-off", "UIAGroup", None));
    let mut off_txt = RowMockNode::new("file-offscreen", "UIAText", Some("Hidden.md"));
    off_txt.offscreen = Some(true);
    host.push(off_row, off_txt);
    let mut unk_txt = RowMockNode::new("file-unknown-vis", "UIAText", Some("Unknown.md"));
    unk_txt.offscreen = None;
    host.push(off_row, unk_txt);

    let out = run_bounded_uia_walk(0, false, &mut host).unwrap();
    // 20 prose overflow + 1 multi-lbl-2 overflow + 2 offscreen/unknown-vis = 23 omitted.
    assert_eq!(out.passive_text_nodes_omitted, 23);
    assert!(
        out.skipped_transparent_wrappers >= 29,
        "real Obsidian transparent UIAGroup rows must be skipped while still protecting labels"
    );
    for i in 0..29 {
        assert!(
            host.elements.contains(&format!("file-{i}")),
            "visible unnamed-row label file-{i} was pruned after prose exhaustion"
        );
    }
    assert!(host.elements.contains(&"multi-lbl-0".into()));
    assert!(host.elements.contains(&"multi-lbl-1".into()));
    assert!(!host.elements.contains(&"multi-lbl-2".into()));
    assert!(host.elements.contains(&"tree-file-0".into()));
    for c in 0..4 {
        assert!(
            host.elements.contains(&format!("tree-child-file-{c}")),
            "nested emitted UIATreeItem child label tree-child-file-{c} must get independent allowance"
        );
    }
    assert!(!host.elements.contains(&"file-offscreen".into()));
    assert!(!host.elements.contains(&"file-unknown-vis".into()));

    // `resolve_scoped_root_bfs` parity: locates both an emitted row and a label inside
    // nested transparent wrappers.
    let mut bfs_host = RowMockHost::new(host.nodes.clone());
    let tree_idx = resolve_scoped_root_bfs(0, "tree-row-0", &mut bfs_host).unwrap();
    assert_eq!(bfs_host.nodes[tree_idx].id, "tree-row-0");
    let file28 = resolve_scoped_root_bfs(0, "file-28", &mut bfs_host).unwrap();
    assert_eq!(bfs_host.nodes[file28].id, "file-28");

    // Scoped `snapshot(root_element="explorer")` preserves all child labels without pruning.
    let mut scoped_host = RowMockHost::new(host.nodes.clone());
    let scoped_out = run_bounded_uia_walk(sidebar, true, &mut scoped_host).unwrap();
    assert_eq!(scoped_out.passive_text_nodes_omitted, 0);
    assert!(scoped_host.elements.contains(&"file-28".into()));
}

#[test]
fn unnamed_row_protection_enforces_caps_and_reserves_headroom_for_trailing_buttons() {
    // 1. Single transparent unnamed UIAGroup flooded with 500 UIAText: at most 2 row labels + 48 prose.
    let mut flood = RowMockHost::new(vec![RowMockNode::new("win", "UIAWindow", Some("App"))]);
    let doc = flood.push(0, RowMockNode::new("doc", "UIADocument", Some("Doc")));
    let unnamed_prose = flood.push(doc, RowMockNode::new("unnamed-prose", "UIAGroup", None));
    assert!(flood.nodes[unnamed_prose].is_transparent_prod());
    for i in 0..500 {
        flood.push(
            unnamed_prose,
            RowMockNode::new(&format!("p-{i}"), "UIAText", Some(&format!("P {i}"))),
        );
    }
    flood.push(doc, RowMockNode::new("save-btn", "UIAButton", Some("Save")));
    let flood_out = run_bounded_uia_walk(0, false, &mut flood).unwrap();
    let expected_kept = MAX_UNNAMED_ROW_LABELS_PER_CONTAINER + UIA_DOCUMENT_MAX_PASSIVE_TEXT_NODES;
    assert_eq!(flood_out.passive_text_nodes_omitted, 500 - expected_kept);
    assert!(flood.elements.contains(&"save-btn".into()));

    // 2. AUDIT-20261214-010 P2-1 exact scenario: 48 prose + 208 non-transparent emitted rows +
    //    208 row labels followed by trailing footer buttons at a DEEPER BFS level than the labels!
    //    Row labels MUST yield cleanly before `UIA_TREE_MAX_ELEMENTS - UIA_TREE_ROW_LABEL_ELEMENT_RESERVE`
    //    (and global `UIA_DOCUMENT_MAX_ROW_LABEL_TEXT_NODES = 64`) so EVERY trailing footer button survives.
    let mut heavy = RowMockHost::new(vec![RowMockNode::new("win", "UIAWindow", Some("Obsidian"))]);
    let doc2 = heavy.push(0, RowMockNode::new("doc2", "UIADocument", Some("Vault")));
    let prose = heavy.push(doc2, RowMockNode::new("prose", "UIAGroup", Some("Body")));
    for i in 0..UIA_DOCUMENT_MAX_PASSIVE_TEXT_NODES {
        heavy.push(
            prose,
            RowMockNode::new(&format!("w-{i}"), "UIAText", Some(&format!("W {i}"))),
        );
    }
    let list = heavy.push(
        doc2,
        RowMockNode::new("list", "UIAGroup", Some("Backlinks")),
    );
    for i in 0..208 {
        let row = heavy.push(
            list,
            RowMockNode::new(&format!("r-{i}"), "UIAGroup", None)
                .with_automation_id(&format!("row-aid-{i}")),
        );
        assert!(!heavy.nodes[row].is_transparent_prod());
        heavy.push(
            row,
            RowMockNode::new(&format!("lbl-{i}"), "UIAText", Some(&format!("Ref {i}"))),
        );
    }
    // Deep nested footer toolbar strictly AFTER all 208 rows & their `lbl-*` in BFS order with
    // extra named wrappers (`footer-l1 -> footer-l2 -> footer-l3`) PLUS 64 trailing buttons.
    let footer_l1 = heavy.push(
        doc2,
        RowMockNode::new("footer-l1", "UIAGroup", Some("Shell")),
    );
    let footer_l2 = heavy.push(
        footer_l1,
        RowMockNode::new("footer-l2", "UIAGroup", Some("StatusBar")),
    );
    let footer_l3 = heavy.push(
        footer_l2,
        RowMockNode::new("footer-l3", "UIAGroup", Some("Toolbar")),
    );
    for b in 0..64 {
        heavy.push(
            footer_l3,
            RowMockNode::new(
                &format!("footer-btn-{b}"),
                "UIAButton",
                Some(&format!("Footer Action {b}")),
            ),
        );
    }

    let heavy_out = run_bounded_uia_walk(0, false, &mut heavy).unwrap();
    assert!(
        heavy.elements.len() <= UIA_TREE_MAX_ELEMENTS,
        "walk must stay within 384 element cap: got {}",
        heavy.elements.len()
    );
    assert_eq!(
        heavy_out.truncation.as_deref(),
        Some("passive_text_nodes_omitted"),
        "expected clean pruning-only truncation, got {:?}",
        heavy_out.truncation
    );
    assert!(heavy.elements.contains(&"lbl-0".into()));
    let kept_labels = (0..208)
        .filter(|i| heavy.elements.contains(&format!("lbl-{i}")))
        .count();
    assert!(
        kept_labels > 0 && kept_labels < UIA_DOCUMENT_MAX_ROW_LABEL_TEXT_NODES,
        "headroom guard must yield before global cap when 208 rows are queued; got kept_labels={kept_labels}"
    );
    assert_eq!(heavy_out.passive_text_nodes_omitted, 208 - kept_labels);
    for b in 0..64 {
        assert!(
            heavy.elements.contains(&format!("footer-btn-{b}")),
            "trailing footer button footer-btn-{b} was starved by protected row labels"
        );
    }

    // Parity: `resolve_scoped_root_bfs` resolves BOTH trailing `footer-btn-63` and explicit
    // `lbl-199`, and respects caller-propagated tighter budgets (e.g. 1500 ms pointer deadline).
    let mut bfs = RowMockHost::new(heavy.nodes.clone());
    let footer_idx = resolve_scoped_root_bfs(0, "footer-btn-63", &mut bfs).unwrap();
    assert_eq!(bfs.nodes[footer_idx].id, "footer-btn-63");
    let lbl199_idx = resolve_scoped_root_bfs(0, "lbl-199", &mut bfs).unwrap();
    assert_eq!(bfs.nodes[lbl199_idx].id, "lbl-199");

    let mut expired_bfs = RowMockHost::new(heavy.nodes.clone());
    expired_bfs.elapsed = Duration::from_millis(1501);
    expired_bfs.scoped_budget = Duration::from_millis(1500);
    assert_eq!(
        resolve_scoped_root_bfs(0, "footer-btn-63", &mut expired_bfs)
            .unwrap_err()
            .code,
        "stale_reference"
    );
}
