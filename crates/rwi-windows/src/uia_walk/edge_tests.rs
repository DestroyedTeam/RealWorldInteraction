//! Edge-case regression tests for exact 256/257 sibling boundaries, raw_depth=96
//! discover+resolve parity, cancellation/deadline propagation, time-budget breaks,
//! and scoped-root focus fast-path.
use super::*;
use crate::uia_semantics::{
    UIA_ACTION_INVOKE, UIA_ACTION_SCROLL_INTO_VIEW, is_transparent_web_wrapper,
};
use std::collections::HashMap;

#[derive(Clone)]
struct EdgeNode {
    id: String,
    role: &'static str,
    name: Option<String>,
    actions: Vec<String>,
    parent: Option<usize>,
    children: Vec<usize>,
    omit_bounds: bool,
    abort_first_child: Option<&'static str>,
    abort_next_sibling: Option<&'static str>,
}

struct EdgeTree {
    nodes: Vec<EdgeNode>,
    focused_node: Option<usize>,
    foreign_nodes: HashSet<usize>,
    abort_focus_read: Option<&'static str>,
    abort_under_root: Option<&'static str>,
}

impl EdgeTree {
    fn new_root(id: &str) -> Self {
        Self {
            nodes: vec![EdgeNode {
                id: id.into(),
                role: "UIAWindow",
                name: Some("Window".into()),
                actions: vec![],
                parent: None,
                children: vec![],
                omit_bounds: false,
                abort_first_child: None,
                abort_next_sibling: None,
            }],
            focused_node: None,
            foreign_nodes: HashSet::new(),
            abort_focus_read: None,
            abort_under_root: None,
        }
    }

    fn add_child(
        &mut self,
        parent: usize,
        id: &str,
        role: &'static str,
        name: Option<&str>,
        actions: Vec<&str>,
    ) -> usize {
        let idx = self.nodes.len();
        self.nodes.push(EdgeNode {
            id: id.into(),
            role,
            name: name.map(ToOwned::to_owned),
            actions: actions.into_iter().map(ToOwned::to_owned).collect(),
            parent: Some(parent),
            children: vec![],
            omit_bounds: false,
            abort_first_child: None,
            abort_next_sibling: None,
        });
        self.nodes[parent].children.push(idx);
        idx
    }

    fn add_transparent(&mut self, parent: usize, id: &str) -> usize {
        self.add_child(
            parent,
            id,
            "UIAGroup",
            None,
            vec![UIA_ACTION_SCROLL_INTO_VIEW],
        )
    }

    fn is_descendant(&self, ancestor: usize, mut node: usize) -> bool {
        if self.foreign_nodes.contains(&node) {
            return false;
        }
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
        if let Some(code) = self.nodes[node].abort_first_child {
            return Err(fault(code, "mock abort"));
        }
        Ok(self.nodes[node].children.first().copied())
    }

    fn next_sibling(&self, node: usize) -> Result<Option<usize>> {
        if let Some(code) = self.nodes[node].abort_next_sibling {
            return Err(fault(code, "mock abort"));
        }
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

struct EdgeScopedHost<'a> {
    tree: &'a EdgeTree,
    window_root: usize,
}

impl ScopedRootHost for EdgeScopedHost<'_> {
    type Node = usize;

    fn checkpoint(&mut self, _stage: &'static str) -> Result<()> {
        Ok(())
    }

    fn elapsed(&self) -> Duration {
        Duration::from_millis(1)
    }

    fn focused_if_matches(&mut self, wanted: &str) -> Result<Option<usize>> {
        if let Some(code) = self.tree.abort_focus_read {
            return Err(fault(code, "mock focus abort"));
        }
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

    fn node_offscreen(&mut self, _node: &usize) -> Option<bool> {
        Some(false)
    }

    fn element_id(&mut self, node: &usize) -> Option<String> {
        Some(self.tree.nodes[*node].id.clone())
    }

    fn verify_under_root(&mut self, node: &usize) -> Result<()> {
        if let Some(code) = self.tree.abort_under_root {
            return Err(fault(code, "mock under_root abort"));
        }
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

struct EdgeWalkHost<'a> {
    tree: &'a EdgeTree,
    emitted: Vec<String>,
    details_count: usize,
    published: HashSet<String>,
    truncated_ids: HashSet<String>,
    id_to_idx: HashMap<String, usize>,
    elapsed_step_ms: u64,
    ticks: u64,
}

impl<'a> EdgeWalkHost<'a> {
    fn new(tree: &'a EdgeTree) -> Self {
        Self {
            tree,
            emitted: Vec::new(),
            details_count: 0,
            published: HashSet::new(),
            truncated_ids: HashSet::new(),
            id_to_idx: HashMap::new(),
            elapsed_step_ms: 0,
            ticks: 0,
        }
    }
}

impl UiaWalkHost for EdgeWalkHost<'_> {
    type Node = usize;
    type FocusSample = usize;

    fn checkpoint(&mut self, _stage: &'static str) -> Result<()> {
        self.ticks += 1;
        Ok(())
    }

    fn elapsed(&self) -> Duration {
        Duration::from_millis(self.ticks.saturating_mul(self.elapsed_step_ms))
    }

    fn read_window_focused(&mut self) -> Result<(Option<usize>, Option<String>)> {
        if let Some(code) = self.tree.abort_focus_read {
            return Err(fault(code, "mock focus abort"));
        }
        Ok((self.tree.focused_node, None))
    }

    fn record_window_focus(&mut self, _sample: &usize) {}

    fn focus_is_under_scope(&mut self, scope_root: &usize, sample: &usize) -> Result<bool> {
        if let Some(code) = self.tree.abort_under_root {
            return Err(fault(code, "mock under_root abort"));
        }
        Ok(self.tree.is_descendant(*scope_root, *sample))
    }

    fn append_focused(&mut self, sample: usize) -> Result<()> {
        let _ = self.append_node(&sample, None)?;
        Ok(())
    }

    fn append_node(&mut self, node: &usize, _depth: Option<usize>) -> Result<Option<usize>> {
        let n = &self.tree.nodes[*node];
        let id = n.id.clone();
        if self.published.insert(id.clone()) {
            self.details_count += 1;
            if n.omit_bounds {
                return Ok(None);
            }
            let idx = self.emitted.len();
            self.emitted.push(id.clone());
            self.id_to_idx.insert(id, idx);
            Ok(Some(idx))
        } else {
            Ok(self.id_to_idx.get(&id).copied())
        }
    }

    fn details_len(&self) -> usize {
        self.details_count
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

    fn node_offscreen(&mut self, _node: &usize) -> Option<bool> {
        Some(false)
    }

    fn first_child(&mut self, node: &usize) -> Result<Option<usize>> {
        self.tree.first_child(*node)
    }

    fn next_sibling(&mut self, node: &usize) -> Result<Option<usize>> {
        self.tree.next_sibling(*node)
    }
}

#[test]
fn exact_256_siblings_complete_cleanly_while_257_marks_truncated() {
    let mut exact = EdgeTree::new_root("win-root");
    let list = exact.add_child(0, "list-256", "UIAList", Some("Items"), vec![]);
    for i in 0..UIA_TREE_MAX_SIBLINGS_PER_NODE {
        exact.add_child(
            list,
            &format!("item-{i}"),
            "UIAListItem",
            Some("Row"),
            vec![],
        );
    }
    let mut host = EdgeWalkHost::new(&exact);
    let outcome = run_bounded_uia_walk(0, false, &mut host).unwrap();
    assert!(
        outcome.truncation.is_none(),
        "exact 256 siblings must not falsely truncate"
    );
    assert!(!host.truncated_ids.contains("list-256"));
    assert_eq!(host.emitted.len(), 2 + UIA_TREE_MAX_SIBLINGS_PER_NODE);

    exact.add_child(
        list,
        "item-256-overflow",
        "UIAListItem",
        Some("Row"),
        vec![],
    );
    let mut host2 = EdgeWalkHost::new(&exact);
    let outcome2 = run_bounded_uia_walk(0, false, &mut host2).unwrap();
    assert!(outcome2.truncation.is_some());
    assert!(host2.truncated_ids.contains("list-256"));
    assert!(!host2.emitted.contains(&"item-256-overflow".to_owned()));
}

#[test]
fn raw_depth_96_container_is_discoverable_and_resolvable_while_97_fails_closed() {
    let mut tree = EdgeTree::new_root("win-root");
    let mut cur = 0usize;
    // 95 transparent wrappers place `at-96` at exact raw_depth == 96 (96 hops to root).
    for i in 0..(UIA_TREE_RAW_MAX_DEPTH - 1) {
        cur = tree.add_transparent(cur, &format!("w-{i}"));
    }
    let at_96 = tree.add_child(
        cur,
        "at-96",
        "UIAGroup",
        Some("At96"),
        vec![UIA_ACTION_INVOKE],
    );
    tree.add_child(
        at_96,
        "at-97",
        "UIAButton",
        Some("At97"),
        vec![UIA_ACTION_INVOKE],
    );

    let mut walk_host = EdgeWalkHost::new(&tree);
    let outcome = run_bounded_uia_walk(0, false, &mut walk_host).unwrap();
    assert!(walk_host.emitted.contains(&"at-96".to_owned()));
    assert!(!walk_host.emitted.contains(&"at-97".to_owned()));
    assert!(walk_host.truncated_ids.contains("at-96"));
    assert!(outcome.truncation.is_some());

    let mut scoped = EdgeScopedHost {
        tree: &tree,
        window_root: 0,
    };
    assert_eq!(
        resolve_scoped_root_bfs(0, "at-96", &mut scoped).unwrap(),
        at_96
    );
    assert_eq!(
        resolve_scoped_root_bfs(0, "at-97", &mut scoped)
            .unwrap_err()
            .code,
        "stale_reference"
    );
}

#[test]
fn cancellation_and_deadline_faults_propagate_across_walk_and_scoped_root() {
    let mut tree = EdgeTree::new_root("win-root");
    let branch = tree.add_child(0, "branch", "UIAGroup", Some("Branch"), vec![]);
    let child = tree.add_child(branch, "child", "UIAButton", Some("Child"), vec![]);
    tree.add_child(branch, "sib", "UIAButton", Some("Sib"), vec![]);

    tree.nodes[branch].abort_first_child = Some("operation_cancelled");
    assert_eq!(
        run_bounded_uia_walk(0, false, &mut EdgeWalkHost::new(&tree))
            .unwrap_err()
            .code,
        "operation_cancelled"
    );
    assert_eq!(
        resolve_scoped_root_bfs(
            0,
            "sib",
            &mut EdgeScopedHost {
                tree: &tree,
                window_root: 0
            }
        )
        .unwrap_err()
        .code,
        "operation_cancelled"
    );

    tree.nodes[branch].abort_first_child = None;
    tree.nodes[child].abort_next_sibling = Some("operation_deadline");
    assert_eq!(
        run_bounded_uia_walk(0, false, &mut EdgeWalkHost::new(&tree))
            .unwrap_err()
            .code,
        "operation_deadline"
    );
    assert_eq!(
        resolve_scoped_root_bfs(
            0,
            "sib",
            &mut EdgeScopedHost {
                tree: &tree,
                window_root: 0
            }
        )
        .unwrap_err()
        .code,
        "operation_deadline"
    );

    tree.nodes[child].abort_next_sibling = None;
    tree.focused_node = Some(child);
    tree.abort_under_root = Some("operation_cancelled");
    assert_eq!(
        run_bounded_uia_walk(branch, true, &mut EdgeWalkHost::new(&tree))
            .unwrap_err()
            .code,
        "operation_cancelled"
    );
    assert_eq!(
        resolve_scoped_root_bfs(
            0,
            "child",
            &mut EdgeScopedHost {
                tree: &tree,
                window_root: 0
            }
        )
        .unwrap_err()
        .code,
        "operation_cancelled"
    );
}

#[test]
fn time_budget_expiry_breaks_and_marks_queued_parents_and_focus_fast_path_checks_root() {
    let mut tree = EdgeTree::new_root("win-root");
    let p1 = tree.add_child(0, "p1", "UIAGroup", Some("P1"), vec![]);
    for i in 0..8 {
        tree.add_child(p1, &format!("p1-c{i}"), "UIAButton", Some("B"), vec![]);
    }
    let p2 = tree.add_child(0, "p2", "UIAGroup", Some("P2"), vec![]);
    tree.add_child(p2, "p2-c0", "UIAButton", Some("B2"), vec![]);

    let mut host = EdgeWalkHost::new(&tree);
    host.elapsed_step_ms = 600; // exceeds 2500ms budget after 5 checkpoints
    let outcome = run_bounded_uia_walk(0, false, &mut host).unwrap();
    assert!(outcome.truncation.is_some());
    assert!(!host.truncated_ids.is_empty());

    // Scoped-root focus fast-path: accepts in-root focus, rejects foreign focus.
    tree.focused_node = Some(p2);
    assert_eq!(
        resolve_scoped_root_bfs(
            0,
            "p2",
            &mut EdgeScopedHost {
                tree: &tree,
                window_root: 0
            }
        )
        .unwrap(),
        p2
    );
    tree.foreign_nodes.insert(p2);
    assert_eq!(
        resolve_scoped_root_bfs(
            0,
            "p2",
            &mut EdgeScopedHost {
                tree: &tree,
                window_root: 0
            }
        )
        .unwrap_err()
        .code,
        "stale_reference"
    );
}

#[test]
fn bounds_less_container_at_depth_limit_marks_nearest_emitted_ancestor_truncated() {
    let mut tree = EdgeTree::new_root("win-root");
    let mut cur = 0usize;
    for i in 1..UIA_TREE_MAX_DEPTH {
        cur = tree.add_child(cur, &format!("lvl-{i}"), "UIAGroup", Some("L"), vec![]);
    }
    let emitted_parent_id = format!("lvl-{}", UIA_TREE_MAX_DEPTH - 1);
    let boundsless_at_32 =
        tree.add_child(cur, "boundsless-32", "UIAGroup", Some("NoBounds"), vec![]);
    tree.nodes[boundsless_at_32].omit_bounds = true;
    tree.add_child(
        boundsless_at_32,
        "hidden-33",
        "UIAButton",
        Some("Deep"),
        vec![],
    );

    let mut host = EdgeWalkHost::new(&tree);
    let outcome = run_bounded_uia_walk(0, false, &mut host).unwrap();
    assert!(outcome.truncation.is_some());
    assert!(host.truncated_ids.contains(&emitted_parent_id));
}
