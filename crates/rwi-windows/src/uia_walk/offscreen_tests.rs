//! Regression tests for RWI-PROP-20261207-006: cached offscreen virtual-row pruning
//! inside `UIAList`/`UIATable`/`UIADataGrid`/`UIATree`/`UIATreeItem` containers with
//! honest `offscreen_rows_omitted`, `children_truncated`, `complete=false`, sibling
//! preservation, and discover <-> `resolve_scoped_root_bfs` parity.
use super::*;
use crate::uia_semantics::{
    RowContainerScope, UIA_ACTION_INVOKE, UIA_ACTION_SCROLL_INTO_VIEW, is_prunable_offscreen_row,
    is_transparent_web_wrapper, row_container_scope,
};
use std::collections::HashMap;

#[derive(Clone)]
struct RowNode {
    id: String,
    role: &'static str,
    name: Option<String>,
    actions: Vec<String>,
    offscreen: Option<bool>,
    parent: Option<usize>,
    children: Vec<usize>,
}

struct RowTree {
    nodes: Vec<RowNode>,
    focused_node: Option<usize>,
}

impl RowTree {
    fn new_root(id: &str) -> Self {
        Self {
            nodes: vec![RowNode {
                id: id.into(),
                role: "UIAWindow",
                name: Some("Window".into()),
                actions: vec![],
                offscreen: Some(false),
                parent: None,
                children: vec![],
            }],
            focused_node: None,
        }
    }

    fn add_child(
        &mut self,
        parent: usize,
        id: &str,
        role: &'static str,
        name: Option<&str>,
        actions: Vec<&str>,
        offscreen: Option<bool>,
    ) -> usize {
        let idx = self.nodes.len();
        self.nodes.push(RowNode {
            id: id.into(),
            role,
            name: name.map(ToOwned::to_owned),
            actions: actions.into_iter().map(ToOwned::to_owned).collect(),
            offscreen,
            parent: Some(parent),
            children: vec![],
        });
        self.nodes[parent].children.push(idx);
        idx
    }

    fn is_descendant(&self, ancestor: usize, mut node: usize) -> bool {
        for _ in 0..=UIA_TREE_RAW_MAX_DEPTH {
            if node == ancestor {
                return true;
            }
            match self.nodes[node].parent {
                Some(parent) => node = parent,
                None => return false,
            }
        }
        false
    }

    fn first_child(&self, node: usize) -> Result<Option<usize>> {
        Ok(self.nodes[node].children.first().copied())
    }

    fn next_sibling(&self, node: usize) -> Result<Option<usize>> {
        let Some(parent) = self.nodes[node].parent else {
            return Ok(None);
        };
        let siblings = &self.nodes[parent].children;
        let pos = siblings.iter().position(|&c| c == node).unwrap();
        Ok(siblings.get(pos + 1).copied())
    }

    fn is_transparent(&self, node: usize) -> bool {
        let n = &self.nodes[node];
        is_transparent_web_wrapper(
            Some(n.role),
            n.name.as_deref(),
            None,
            None,
            None,
            &n.actions,
        )
    }
}

struct RowScopedHost<'a> {
    tree: &'a RowTree,
    window_root: usize,
}

impl ScopedRootHost for RowScopedHost<'_> {
    type Node = usize;

    fn checkpoint(&mut self, _stage: &'static str) -> Result<()> {
        Ok(())
    }

    fn elapsed(&self) -> Duration {
        Duration::from_millis(1)
    }

    fn focused_if_matches(&mut self, wanted: &str) -> Result<Option<usize>> {
        Ok(self
            .tree
            .focused_node
            .filter(|&idx| self.tree.nodes[idx].id == wanted))
    }

    fn is_transparent(&mut self, node: &usize) -> bool {
        self.tree.is_transparent(*node)
    }

    fn node_role(&mut self, node: &usize) -> Option<String> {
        Some(self.tree.nodes[*node].role.to_owned())
    }

    fn node_offscreen(&mut self, node: &usize) -> Option<bool> {
        self.tree.nodes[*node].offscreen
    }

    fn element_id(&mut self, node: &usize) -> Option<String> {
        Some(self.tree.nodes[*node].id.clone())
    }

    fn verify_under_root(&mut self, node: &usize) -> Result<()> {
        if self.tree.is_descendant(self.window_root, *node) {
            Ok(())
        } else {
            Err(fault("uia_wrong_root", "not under root"))
        }
    }

    fn first_child(&mut self, node: &usize) -> Result<Option<usize>> {
        self.tree.first_child(*node)
    }

    fn next_sibling(&mut self, node: &usize) -> Result<Option<usize>> {
        self.tree.next_sibling(*node)
    }
}

struct RowWalkHost<'a> {
    tree: &'a RowTree,
    emitted: Vec<String>,
    published: HashSet<String>,
    truncated_ids: HashSet<String>,
    id_to_idx: HashMap<String, usize>,
}

impl<'a> RowWalkHost<'a> {
    fn new(tree: &'a RowTree) -> Self {
        Self {
            tree,
            emitted: Vec::new(),
            published: HashSet::new(),
            truncated_ids: HashSet::new(),
            id_to_idx: HashMap::new(),
        }
    }
}

impl UiaWalkHost for RowWalkHost<'_> {
    type Node = usize;
    type FocusSample = usize;

    fn checkpoint(&mut self, _stage: &'static str) -> Result<()> {
        Ok(())
    }

    fn elapsed(&self) -> Duration {
        Duration::from_millis(1)
    }

    fn read_window_focused(&mut self) -> Result<(Option<usize>, Option<String>)> {
        Ok((self.tree.focused_node, None))
    }

    fn record_window_focus(&mut self, _sample: &usize) {}

    fn focus_is_under_scope(&mut self, scope_root: &usize, sample: &usize) -> Result<bool> {
        Ok(self.tree.is_descendant(*scope_root, *sample))
    }

    fn append_focused(&mut self, sample: usize) -> Result<()> {
        let _ = self.append_node(&sample, None)?;
        Ok(())
    }

    fn append_node(&mut self, node: &usize, _depth: Option<usize>) -> Result<Option<usize>> {
        let id = self.tree.nodes[*node].id.clone();
        if self.published.insert(id.clone()) {
            let idx = self.emitted.len();
            self.emitted.push(id.clone());
            self.id_to_idx.insert(id, idx);
            Ok(Some(idx))
        } else {
            Ok(self.id_to_idx.get(&id).copied())
        }
    }

    fn details_len(&self) -> usize {
        self.emitted.len()
    }

    fn elements_len(&self) -> usize {
        self.emitted.len()
    }

    fn mark_children_truncated(&mut self, idx: usize) {
        if let Some(id) = self.emitted.get(idx) {
            self.truncated_ids.insert(id.clone());
        }
    }

    fn is_transparent(&mut self, node: &usize) -> bool {
        self.tree.is_transparent(*node)
    }

    fn node_role(&mut self, node: &usize) -> Option<String> {
        Some(self.tree.nodes[*node].role.to_owned())
    }

    fn node_offscreen(&mut self, node: &usize) -> Option<bool> {
        self.tree.nodes[*node].offscreen
    }

    fn first_child(&mut self, node: &usize) -> Result<Option<usize>> {
        self.tree.first_child(*node)
    }

    fn next_sibling(&mut self, node: &usize) -> Result<Option<usize>> {
        self.tree.next_sibling(*node)
    }
}

#[test]
fn offscreen_row_pruning_surfaces_scrolled_rows_past_256_without_starving_toolbar_and_matches_scoped_root()
 {
    // 500-row virtual list scrolled to rows 300..312 (past the 256 sibling cap)
    // plus a sibling toolbar that would previously be starved by 512-node exhaustion.
    let mut tree = RowTree::new_root("win");
    let list = tree.add_child(
        0,
        "file-list",
        "UIAList",
        Some("Files"),
        vec![],
        Some(false),
    );
    for i in 0..500 {
        let visible = (300..312).contains(&i);
        let row = tree.add_child(
            list,
            &format!("row-{i}"),
            "UIAListItem",
            Some(&format!("file_{i}.txt")),
            vec![UIA_ACTION_INVOKE],
            Some(!visible),
        );
        // Each row has a child cell so unpruned offscreen rows would blow through 512 nodes.
        tree.add_child(
            row,
            &format!("cell-{i}"),
            "UIAText",
            Some(&format!("cell_{i}")),
            vec![],
            Some(!visible),
        );
    }
    let toolbar = tree.add_child(
        0,
        "toolbar",
        "UIAToolBar",
        Some("Actions"),
        vec![],
        Some(false),
    );
    tree.add_child(
        toolbar,
        "new-folder-btn",
        "UIAButton",
        Some("New Folder"),
        vec![UIA_ACTION_INVOKE],
        Some(false),
    );

    let mut host = RowWalkHost::new(&tree);
    let outcome = run_bounded_uia_walk(0, false, &mut host).unwrap();

    // All 12 visible scrolled rows (300..312) and their child cells are discovered!
    for i in 300..312 {
        assert!(
            host.emitted.contains(&format!("row-{i}")),
            "missing visible row-{i}"
        );
        assert!(
            host.emitted.contains(&format!("cell-{i}")),
            "missing visible cell-{i}"
        );
    }
    // Offscreen rows and their descendants were never expanded.
    assert!(!host.emitted.contains(&"row-0".to_string()));
    assert!(!host.emitted.contains(&"cell-0".to_string()));
    assert!(!host.emitted.contains(&"row-499".to_string()));
    // Sibling toolbar survived with zero starvation!
    assert!(host.emitted.contains(&"new-folder-btn".to_string()));
    // Honest completeness & truncation metadata.
    assert_eq!(outcome.offscreen_rows_omitted, 488);
    assert_eq!(
        outcome.truncation.as_deref(),
        Some("offscreen_rows_omitted")
    );
    assert!(host.truncated_ids.contains("file-list"));
    assert!(!host.truncated_ids.contains("toolbar"));

    // Discover <-> resolve_scoped_root_bfs / actions::find_by_bfs parity:
    // Row 305 (past index 255!) must resolve cleanly for root_element drill-down & click.
    let mut scoped_host = RowScopedHost {
        tree: &tree,
        window_root: 0,
    };
    let resolved = resolve_scoped_root_bfs(0, "row-305", &mut scoped_host).unwrap();
    assert_eq!(tree.nodes[resolved].id, "row-305");
}

#[test]
fn table_datagrid_tree_prune_only_confirmed_offscreen_rows_and_preserve_headers_unknown_and_wrappers()
 {
    let mut tree = RowTree::new_root("win");
    let grid = tree.add_child(
        0,
        "grid",
        "UIADataGrid",
        Some("Ledger"),
        vec![],
        Some(false),
    );
    // Structural header reported offscreen must NEVER be pruned.
    tree.add_child(
        grid,
        "hdr",
        "UIAHeader",
        Some("Columns"),
        vec![],
        Some(true),
    );
    // Transparent Web wrapper inside DataGrid inherits ListOrTable scope.
    let wrap = tree.add_child(
        grid,
        "wrap",
        "UIAGroup",
        None,
        vec![UIA_ACTION_SCROLL_INTO_VIEW],
        Some(false),
    );
    tree.add_child(
        wrap,
        "d-off",
        "UIADataItem",
        Some("Off"),
        vec![],
        Some(true),
    );
    tree.add_child(
        wrap,
        "d-vis",
        "UIADataItem",
        Some("Vis"),
        vec![],
        Some(false),
    );
    // Unknown offscreen (`None`) must NEVER be pruned (fail-safe).
    tree.add_child(wrap, "d-unk", "UIADataItem", Some("Unk"), vec![], None);

    // Tree with nested TreeItem container.
    let nav = tree.add_child(0, "nav", "UIATree", Some("Folders"), vec![], Some(false));
    let folder = tree.add_child(
        nav,
        "folder",
        "UIATreeItem",
        Some("Root"),
        vec![],
        Some(false),
    );
    tree.add_child(
        folder,
        "leaf-off",
        "UIATreeItem",
        Some("HiddenLeaf"),
        vec![],
        Some(true),
    );
    tree.add_child(
        folder,
        "leaf-vis",
        "UIATreeItem",
        Some("ShownLeaf"),
        vec![],
        Some(false),
    );

    let mut host = RowWalkHost::new(&tree);
    let outcome = run_bounded_uia_walk(0, false, &mut host).unwrap();

    assert!(host.emitted.contains(&"hdr".to_string()));
    assert!(host.emitted.contains(&"d-vis".to_string()));
    assert!(host.emitted.contains(&"d-unk".to_string()));
    assert!(!host.emitted.contains(&"d-off".to_string()));
    assert!(host.emitted.contains(&"leaf-vis".to_string()));
    assert!(!host.emitted.contains(&"leaf-off".to_string()));
    assert_eq!(outcome.offscreen_rows_omitted, 2);
    assert_eq!(
        outcome.truncation.as_deref(),
        Some("offscreen_rows_omitted")
    );
    assert!(host.truncated_ids.contains("grid"));
    assert!(host.truncated_ids.contains("folder"));
}

#[test]
fn offscreen_scan_cap_bounds_giant_virtual_list_and_preserves_sibling_controls() {
    let mut tree = RowTree::new_root("win");
    let giant = tree.add_child(
        0,
        "giant",
        "UIATable",
        Some("HugeTable"),
        vec![],
        Some(false),
    );
    for i in 0..(UIA_TREE_MAX_OFFSCREEN_ROWS_SCANNED + 200) {
        tree.add_child(
            giant,
            &format!("r-{i}"),
            "UIADataItem",
            Some("off"),
            vec![],
            Some(true),
        );
    }
    tree.add_child(
        0,
        "save-btn",
        "UIAButton",
        Some("Save"),
        vec![UIA_ACTION_INVOKE],
        Some(false),
    );

    let mut host = RowWalkHost::new(&tree);
    let outcome = run_bounded_uia_walk(0, false, &mut host).unwrap();

    assert_eq!(
        outcome.offscreen_rows_omitted,
        UIA_TREE_MAX_OFFSCREEN_ROWS_SCANNED
    );
    assert!(host.truncated_ids.contains("giant"));
    assert_ne!(offscreen_row_scan_budget_message(), budget_message());
    assert_eq!(
        outcome.truncation,
        Some(offscreen_row_scan_budget_message())
    );
    // Sibling button outside giant table is still visited via `continue`.
    assert!(host.emitted.contains(&"save-btn".to_string()));
}

#[test]
fn focused_row_inside_virtual_list_remains_observable_even_when_offscreen_siblings_pruned() {
    let mut tree = RowTree::new_root("win");
    let list = tree.add_child(0, "list", "UIAList", Some("Items"), vec![], Some(false));
    let focused_row = tree.add_child(
        list,
        "row-foc",
        "UIAListItem",
        Some("Focused"),
        vec![],
        Some(true),
    );
    tree.add_child(
        list,
        "row-off",
        "UIAListItem",
        Some("OtherOff"),
        vec![],
        Some(true),
    );
    tree.add_child(
        list,
        "row-vis",
        "UIAListItem",
        Some("Visible"),
        vec![],
        Some(false),
    );
    tree.focused_node = Some(focused_row);

    let mut host = RowWalkHost::new(&tree);
    let outcome = run_bounded_uia_walk(0, false, &mut host).unwrap();

    assert!(host.emitted.contains(&"row-foc".to_string()));
    assert!(host.emitted.contains(&"row-vis".to_string()));
    assert!(!host.emitted.contains(&"row-off".to_string()));
    assert_eq!(outcome.offscreen_rows_omitted, 2);
}

#[test]
fn row_container_and_prunable_offscreen_row_truth_table() {
    assert_eq!(
        row_container_scope(Some("UIAList")),
        Some(RowContainerScope::ListOrTable)
    );
    assert_eq!(
        row_container_scope(Some("UIATable")),
        Some(RowContainerScope::ListOrTable)
    );
    assert_eq!(
        row_container_scope(Some("UIADataGrid")),
        Some(RowContainerScope::ListOrTable)
    );
    assert_eq!(
        row_container_scope(Some("UIATree")),
        Some(RowContainerScope::Tree)
    );
    assert_eq!(
        row_container_scope(Some("UIATreeItem")),
        Some(RowContainerScope::Tree)
    );
    assert_eq!(row_container_scope(Some("UIAPane")), None);

    assert!(is_prunable_offscreen_row(
        Some(RowContainerScope::ListOrTable),
        Some("UIAListItem"),
        Some(true)
    ));
    assert!(is_prunable_offscreen_row(
        Some(RowContainerScope::ListOrTable),
        Some("UIADataItem"),
        Some(true)
    ));
    assert!(is_prunable_offscreen_row(
        Some(RowContainerScope::Tree),
        Some("UIATreeItem"),
        Some(true)
    ));
    assert!(!is_prunable_offscreen_row(
        Some(RowContainerScope::Tree),
        Some("UIAListItem"),
        Some(true)
    ));
    assert!(!is_prunable_offscreen_row(
        Some(RowContainerScope::ListOrTable),
        Some("UIAHeader"),
        Some(true)
    ));
    assert!(!is_prunable_offscreen_row(
        Some(RowContainerScope::ListOrTable),
        Some("UIAListItem"),
        Some(false)
    ));
    assert!(!is_prunable_offscreen_row(
        Some(RowContainerScope::ListOrTable),
        Some("UIAListItem"),
        None
    ));
    assert!(!is_prunable_offscreen_row(
        None,
        Some("UIAListItem"),
        Some(true)
    ));
}
