use super::*;
use crate::uia_semantics::{
    UIA_ACTION_INVOKE, UIA_ACTION_SCROLL_INTO_VIEW, is_transparent_web_wrapper,
};
use std::collections::HashMap;

#[derive(Clone)]
struct MockNode {
    id: String,
    role: &'static str,
    name: Option<String>,
    actions: Vec<String>,
    parent: Option<usize>,
    children: Vec<usize>,
    fail_first_child: bool,
    fail_next_sibling: bool,
}

struct MockTree {
    nodes: Vec<MockNode>,
    focused_node: Option<usize>,
    foreign_nodes: HashSet<usize>,
}

impl MockTree {
    fn new_root(id: &str) -> Self {
        Self {
            nodes: vec![MockNode {
                id: id.into(),
                role: "UIAWindow",
                name: Some("Window".into()),
                actions: vec![],
                parent: None,
                children: vec![],
                fail_first_child: false,
                fail_next_sibling: false,
            }],
            focused_node: None,
            foreign_nodes: HashSet::new(),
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
        self.nodes.push(MockNode {
            id: id.into(),
            role,
            name: name.map(ToOwned::to_owned),
            actions: actions.into_iter().map(ToOwned::to_owned).collect(),
            parent: Some(parent),
            children: vec![],
            fail_first_child: false,
            fail_next_sibling: false,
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
        // Match production Client::under_root (0..=UIA_TREE_RAW_MAX_DEPTH = 97 checks / 96 hops).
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
        if self.nodes[node].fail_first_child {
            return Err(fault("uia_walk_failed", "mock first_child provider error"));
        }
        Ok(self.nodes[node].children.first().copied())
    }

    fn next_sibling(&self, node: usize) -> Result<Option<usize>> {
        if self.nodes[node].fail_next_sibling {
            return Err(fault("uia_walk_failed", "mock next_sibling provider error"));
        }
        let Some(parent) = self.nodes[node].parent else {
            return Ok(None);
        };
        let siblings = &self.nodes[parent].children;
        let pos = siblings.iter().position(|&child| child == node).unwrap();
        Ok(siblings.get(pos + 1).copied())
    }

    fn node_is_transparent(&self, node: usize) -> bool {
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

struct MockScopedHost<'a> {
    tree: &'a MockTree,
    window_root: usize,
}

impl ScopedRootHost for MockScopedHost<'_> {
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
        self.tree.node_is_transparent(*node)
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
        if self.tree.is_descendant(self.window_root, *node) {
            Ok(())
        } else {
            Err(fault("uia_wrong_root", "node not under window root"))
        }
    }

    fn first_child(&mut self, node: &usize) -> Result<Option<usize>> {
        self.tree.first_child(*node)
    }

    fn next_sibling(&mut self, node: &usize) -> Result<Option<usize>> {
        self.tree.next_sibling(*node)
    }
}

struct MockWalkHost<'a> {
    tree: &'a MockTree,
    emitted: Vec<String>,
    published: HashSet<String>,
    truncated_ids: HashSet<String>,
    id_to_idx: HashMap<String, usize>,
    recorded_focus: Option<String>,
    focused_appended: bool,
}

impl<'a> MockWalkHost<'a> {
    fn new(tree: &'a MockTree) -> Self {
        Self {
            tree,
            emitted: Vec::new(),
            published: HashSet::new(),
            truncated_ids: HashSet::new(),
            id_to_idx: HashMap::new(),
            recorded_focus: None,
            focused_appended: false,
        }
    }
}

impl UiaWalkHost for MockWalkHost<'_> {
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

    fn record_window_focus(&mut self, sample: &usize) {
        self.recorded_focus = Some(self.tree.nodes[*sample].id.clone());
    }

    fn focus_is_under_scope(&mut self, scope_root: &usize, sample: &usize) -> Result<bool> {
        Ok(self.tree.is_descendant(*scope_root, *sample))
    }

    fn append_focused(&mut self, sample: usize) -> Result<()> {
        self.focused_appended = true;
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
        self.tree.node_is_transparent(*node)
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
fn scoped_root_resolves_deep_container_past_600_transparent_wrappers() {
    let mut tree = MockTree::new_root("win-root");
    let mut target_node = 0usize;
    for chain in 0..12 {
        let mut cur = 0usize;
        for step in 0..50 {
            cur = tree.add_transparent(cur, &format!("wrap-{chain}-{step}"));
        }
        if chain == 11 {
            target_node = tree.add_child(
                cur,
                "deep-container",
                "UIAGroup",
                Some("SettingsCard"),
                vec![],
            );
            tree.add_child(
                target_node,
                "deep-button",
                "UIAButton",
                Some("Apply"),
                vec![UIA_ACTION_INVOKE],
            );
        }
    }

    let mut full_host = MockWalkHost::new(&tree);
    let full = run_bounded_uia_walk(0, false, &mut full_host).unwrap();
    assert_eq!(full.skipped_transparent_wrappers, 600);
    assert!(full_host.emitted.contains(&"deep-container".to_owned()));

    let mut scoped_host = MockScopedHost {
        tree: &tree,
        window_root: 0,
    };
    let resolved = resolve_scoped_root_bfs(0, "deep-container", &mut scoped_host).unwrap();
    assert_eq!(resolved, target_node);
}

#[test]
fn scoped_root_skips_provider_error_branch_and_rejects_foreign_or_blank_ids() {
    let mut tree = MockTree::new_root("win-root");
    let broken = tree.add_child(0, "broken-branch", "UIAGroup", Some("Broken"), vec![]);
    tree.nodes[broken].fail_first_child = true;
    let good = tree.add_child(0, "good-branch", "UIAGroup", Some("Good"), vec![]);
    let target = tree.add_child(good, "target-pane", "UIAPane", Some("Target"), vec![]);
    let foreign = tree.add_child(good, "foreign-node", "UIAButton", Some("Foreign"), vec![]);
    tree.foreign_nodes.insert(foreign);

    let mut host = MockScopedHost {
        tree: &tree,
        window_root: 0,
    };
    assert_eq!(
        resolve_scoped_root_bfs(0, "target-pane", &mut host).unwrap(),
        target
    );
    assert_eq!(
        resolve_scoped_root_bfs(0, "foreign-node", &mut host)
            .unwrap_err()
            .code,
        "stale_reference"
    );
    assert_eq!(
        resolve_scoped_root_bfs(0, "   ", &mut host)
            .unwrap_err()
            .code,
        "stale_reference"
    );
}

#[test]
fn transparent_wrapper_raw_depth_limit_continues_and_preserves_siblings() {
    let mut tree = MockTree::new_root("win-root");
    let deep_parent = tree.add_child(0, "deep-parent", "UIAGroup", Some("DeepParent"), vec![]);
    let mut cur = deep_parent;
    for i in 0..98 {
        cur = tree.add_transparent(cur, &format!("deep-wrap-{i}"));
    }
    tree.add_child(
        cur,
        "unreachable-leaf",
        "UIAButton",
        Some("TooDeep"),
        vec![],
    );

    let sib_parent = tree.add_child(0, "sib-parent", "UIAGroup", Some("SiblingParent"), vec![]);
    tree.add_child(
        sib_parent,
        "sibling-ok",
        "UIAButton",
        Some("SiblingOK"),
        vec![UIA_ACTION_INVOKE],
    );

    let mut host = MockWalkHost::new(&tree);
    let outcome = run_bounded_uia_walk(0, false, &mut host).unwrap();
    assert!(outcome.truncation.is_some());
    assert!(host.truncated_ids.contains("deep-parent"));
    assert!(host.emitted.contains(&"sibling-ok".to_owned()));
    assert!(!host.emitted.contains(&"unreachable-leaf".to_owned()));
}

#[test]
fn provider_errors_on_transparent_and_regular_nodes_mark_truncated_and_preserve_siblings() {
    let mut tree = MockTree::new_root("win-root");
    let wrap_owner = tree.add_child(0, "wrap-owner", "UIAGroup", Some("WrapOwner"), vec![]);
    let bad_wrap = tree.add_transparent(wrap_owner, "bad-wrap");
    tree.nodes[bad_wrap].fail_first_child = true;

    let wrap_sib_owner = tree.add_child(
        0,
        "wrap-sib-owner",
        "UIAGroup",
        Some("WrapSibOwner"),
        vec![],
    );
    let bad_sib_wrap = tree.add_transparent(wrap_sib_owner, "bad-sib-wrap");
    let wrap_child1 = tree.add_child(
        bad_sib_wrap,
        "wrap-child1",
        "UIAButton",
        Some("WrapChild1"),
        vec![],
    );
    tree.nodes[wrap_child1].fail_next_sibling = true;
    tree.add_child(
        bad_sib_wrap,
        "wrap-child2-lost",
        "UIAButton",
        Some("WrapChild2"),
        vec![],
    );

    let err_first = tree.add_child(0, "err-first", "UIAGroup", Some("ErrFirst"), vec![]);
    tree.nodes[err_first].fail_first_child = true;

    let err_sib = tree.add_child(0, "err-sib", "UIAGroup", Some("ErrSib"), vec![]);
    let first_ok = tree.add_child(err_sib, "first-ok", "UIAButton", Some("FirstOk"), vec![]);
    tree.nodes[first_ok].fail_next_sibling = true;
    tree.add_child(
        err_sib,
        "lost-second",
        "UIAButton",
        Some("LostSecond"),
        vec![],
    );

    let healthy = tree.add_child(0, "healthy", "UIAGroup", Some("Healthy"), vec![]);
    tree.add_child(
        healthy,
        "alive-btn",
        "UIAButton",
        Some("Alive"),
        vec![UIA_ACTION_INVOKE],
    );

    let mut host = MockWalkHost::new(&tree);
    let outcome = run_bounded_uia_walk(0, false, &mut host).unwrap();
    assert!(outcome.truncation.is_some());
    assert!(host.truncated_ids.contains("wrap-owner"));
    assert!(host.truncated_ids.contains("wrap-sib-owner"));
    assert!(host.emitted.contains(&"wrap-child1".to_owned()));
    assert!(host.truncated_ids.contains("err-first"));
    assert!(host.truncated_ids.contains("err-sib"));
    assert!(host.emitted.contains(&"first-ok".to_owned()));
    assert!(host.emitted.contains(&"alive-btn".to_owned()));
}

#[test]
fn scoped_walk_only_appends_focused_element_when_inside_traversal_root() {
    let mut tree = MockTree::new_root("win-root");
    let panel_a = tree.add_child(0, "panel-a", "UIAGroup", Some("PanelA"), vec![]);
    let _input_a = tree.add_child(panel_a, "input-a", "UIAEdit", Some("InputA"), vec![]);
    let panel_b = tree.add_child(0, "panel-b", "UIAGroup", Some("PanelB"), vec![]);
    let input_b = tree.add_child(panel_b, "input-b", "UIAEdit", Some("InputB"), vec![]);
    tree.focused_node = Some(input_b);

    let mut host_a = MockWalkHost::new(&tree);
    run_bounded_uia_walk(panel_a, true, &mut host_a).unwrap();
    assert_eq!(host_a.recorded_focus.as_deref(), Some("input-b"));
    assert!(!host_a.focused_appended);
    assert_eq!(host_a.emitted, vec!["panel-a", "input-a"]);

    let mut host_b = MockWalkHost::new(&tree);
    run_bounded_uia_walk(panel_b, true, &mut host_b).unwrap();
    assert!(host_b.focused_appended);
    assert!(host_b.emitted.contains(&"input-b".to_owned()));
    assert!(!host_b.emitted.contains(&"panel-a".to_owned()));

    let mut host_full = MockWalkHost::new(&tree);
    run_bounded_uia_walk(0, false, &mut host_full).unwrap();
    assert!(host_full.focused_appended);
    assert!(host_full.emitted.contains(&"input-b".to_owned()));
}

#[test]
fn walk_scoped_validates_root_before_reading_window_state() {
    use std::cell::RefCell;

    let order = RefCell::new(Vec::new());
    let err = run_scoped_walk_sequence(
        0usize,
        Some("missing-root"),
        |_, _| {
            order.borrow_mut().push("resolve_root");
            Err(stale_root_fault())
        },
        || {
            order.borrow_mut().push("read_window_state");
            (None::<bool>, None::<String>, None::<bool>)
        },
        |_, _| -> Result<()> {
            order.borrow_mut().push("execute_walk");
            Ok(())
        },
    )
    .unwrap_err();
    assert_eq!(err.code, "stale_reference");
    assert_eq!(*order.borrow(), vec!["resolve_root"]);

    let ok_order = RefCell::new(Vec::new());
    let result = run_scoped_walk_sequence(
        0usize,
        Some("valid-root"),
        |_, _| {
            ok_order.borrow_mut().push("resolve_root");
            Ok(42usize)
        },
        || {
            ok_order.borrow_mut().push("read_window_state");
            "state-ok"
        },
        |root, state| {
            ok_order.borrow_mut().push("execute_walk");
            Ok((root, state))
        },
    )
    .unwrap();
    assert_eq!(result, (42, "state-ok"));
    assert_eq!(
        *ok_order.borrow(),
        vec!["resolve_root", "read_window_state", "execute_walk"]
    );
}
