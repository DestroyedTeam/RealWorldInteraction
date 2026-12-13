//! Discriminating offline regression tests for `BUG-C1-03`
//! (`RWI-TICKET-20261214-007`): Obsidian File Explorer / Backlinks unnamed
//! `UIAGroup` row visible `UIAText` label protection + `resolve_scoped_root_bfs`
//! parity + bounded per-container & global caps.
use super::*;

#[derive(Clone)]
struct RowMockNode {
    id: String,
    role: String,
    name: Option<String>,
    offscreen: Option<bool>,
    transparent: bool,
    children: Vec<usize>,
}

impl RowMockNode {
    fn new(id: &str, role: &str, name: Option<&str>) -> Self {
        Self {
            id: id.into(),
            role: role.into(),
            name: name.map(str::to_owned),
            offscreen: Some(false),
            transparent: false,
            children: vec![],
        }
    }
}

struct RowMockHost {
    nodes: Vec<RowMockNode>,
    elements: Vec<String>,
    details: usize,
    truncated_parents: HashSet<String>,
}

impl RowMockHost {
    fn new(nodes: Vec<RowMockNode>) -> Self {
        Self {
            nodes,
            elements: vec![],
            details: 0,
            truncated_parents: HashSet::new(),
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
            automation_id: None,
            help_text: None,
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
        self.nodes[*node].transparent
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
        Duration::from_millis(1)
    }
    fn focused_if_matches(&mut self, _wanted: &str) -> Result<Option<usize>> {
        Ok(None)
    }
    fn is_transparent(&mut self, node: &usize) -> bool {
        self.nodes[*node].transparent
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
    for i in 0..29 {
        let row = host.push(
            sidebar,
            RowMockNode::new(&format!("row-{i}"), "UIAGroup", None),
        );
        // Even rows wrap the filename in a transparent UIAGroup just like Obsidian's DOM.
        let text_parent = if i % 2 == 0 {
            let mut wrap = RowMockNode::new(&format!("wrap-{i}"), "UIAGroup", None);
            wrap.transparent = true;
            host.push(row, wrap)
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
    // Offscreen and unknown-offscreen UIAText inside an unnamed row MUST NOT be protected.
    let off_row = host.push(sidebar, RowMockNode::new("row-off", "UIAGroup", None));
    let mut off_txt = RowMockNode::new("file-offscreen", "UIAText", Some("Hidden.md"));
    off_txt.offscreen = Some(true);
    host.push(off_row, off_txt);
    let mut unk_txt = RowMockNode::new("file-unknown-vis", "UIAText", Some("Unknown.md"));
    unk_txt.offscreen = None;
    host.push(off_row, unk_txt);

    let out = run_bounded_uia_walk(0, false, &mut host).unwrap();
    assert_eq!(out.passive_text_nodes_omitted, 22);
    for i in 0..29 {
        assert!(
            host.elements.contains(&format!("file-{i}")),
            "visible unnamed-row label file-{i} was pruned after prose budget exhaustion"
        );
    }
    assert!(!host.elements.contains(&"file-offscreen".into()));
    assert!(!host.elements.contains(&"file-unknown-vis".into()));

    // `resolve_scoped_root_bfs` parity: locates both an unnamed row container and a label leaf.
    let mut bfs_host = RowMockHost::new(host.nodes.clone());
    let row28 = resolve_scoped_root_bfs(0, "row-28", &mut bfs_host).unwrap();
    assert_eq!(bfs_host.nodes[row28].id, "row-28");
    let file28 = resolve_scoped_root_bfs(0, "file-28", &mut bfs_host).unwrap();
    assert_eq!(bfs_host.nodes[file28].id, "file-28");

    // Scoped `snapshot(root_element="explorer")` preserves all child labels without pruning.
    let mut scoped_host = RowMockHost::new(host.nodes.clone());
    let scoped_out = run_bounded_uia_walk(sidebar, true, &mut scoped_host).unwrap();
    assert_eq!(scoped_out.passive_text_nodes_omitted, 0);
    assert!(scoped_host.elements.contains(&"file-28".into()));
}

#[test]
fn unnamed_row_protection_enforces_per_container_and_global_caps_without_starving_controls() {
    // 1. Single unnamed UIAGroup flooded with 500 UIAText: at most 2 row labels + 48 prose kept.
    let mut flood = RowMockHost::new(vec![RowMockNode::new("win", "UIAWindow", Some("App"))]);
    let doc = flood.push(0, RowMockNode::new("doc", "UIADocument", Some("Doc")));
    let unnamed_prose = flood.push(doc, RowMockNode::new("unnamed-prose", "UIAGroup", None));
    for i in 0..500 {
        flood.push(
            unnamed_prose,
            RowMockNode::new(&format!("p-{i}"), "UIAText", Some(&format!("P {i}"))),
        );
    }
    let btn = flood.push(doc, RowMockNode::new("save-btn", "UIAButton", Some("Save")));
    let _ = btn;
    let flood_out = run_bounded_uia_walk(0, false, &mut flood).unwrap();
    let expected_kept = MAX_UNNAMED_ROW_LABELS_PER_CONTAINER + UIA_DOCUMENT_MAX_PASSIVE_TEXT_NODES;
    assert_eq!(flood_out.passive_text_nodes_omitted, 500 - expected_kept);
    assert!(flood.elements.contains(&"save-btn".into()));

    // 2. Global cap (`UIA_DOCUMENT_MAX_ROW_LABEL_TEXT_NODES = 128`) prevents huge unnamed-row
    //    lists from starving sibling buttons after prose exhaustion.
    let mut many = RowMockHost::new(vec![RowMockNode::new("win", "UIAWindow", Some("Obsidian"))]);
    let doc2 = many.push(0, RowMockNode::new("doc2", "UIADocument", Some("Vault")));
    let prose = many.push(doc2, RowMockNode::new("prose", "UIAGroup", Some("Body")));
    for i in 0..UIA_DOCUMENT_MAX_PASSIVE_TEXT_NODES {
        many.push(
            prose,
            RowMockNode::new(&format!("w-{i}"), "UIAText", Some(&format!("W {i}"))),
        );
    }
    let list = many.push(
        doc2,
        RowMockNode::new("list", "UIAGroup", Some("Backlinks")),
    );
    for i in 0..(UIA_DOCUMENT_MAX_ROW_LABEL_TEXT_NODES + 20) {
        let row = many.push(list, RowMockNode::new(&format!("r-{i}"), "UIAGroup", None));
        many.push(
            row,
            RowMockNode::new(&format!("lbl-{i}"), "UIAText", Some(&format!("Ref {i}"))),
        );
    }
    many.push(
        doc2,
        RowMockNode::new("footer-btn", "UIAButton", Some("Settings")),
    );
    let many_out = run_bounded_uia_walk(0, false, &mut many).unwrap();
    assert_eq!(many_out.passive_text_nodes_omitted, 20);
    assert!(many.elements.contains(&"lbl-0".into()));
    assert!(many.elements.contains(&format!(
        "lbl-{}",
        UIA_DOCUMENT_MAX_ROW_LABEL_TEXT_NODES - 1
    )));
    assert!(
        !many
            .elements
            .contains(&format!("lbl-{UIA_DOCUMENT_MAX_ROW_LABEL_TEXT_NODES}"))
    );
    assert!(many.elements.contains(&"footer-btn".into()));

    // Parity: `resolve_scoped_root_bfs` also finds `footer-btn` and `lbl-135` without starvation.
    let mut bfs = RowMockHost::new(many.nodes.clone());
    let footer_idx = resolve_scoped_root_bfs(0, "footer-btn", &mut bfs).unwrap();
    assert_eq!(bfs.nodes[footer_idx].id, "footer-btn");
    let lbl135_idx = resolve_scoped_root_bfs(0, "lbl-135", &mut bfs).unwrap();
    assert_eq!(bfs.nodes[lbl135_idx].id, "lbl-135");
}
