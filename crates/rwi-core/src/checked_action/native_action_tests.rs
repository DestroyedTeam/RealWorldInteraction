use super::*;
use crate::fixture::Fixture;
struct VisiblePointerOnly(Fixture);
impl Backend for VisiblePointerOnly {
    fn identity(&self) -> Identity {
        self.0.identity()
    }
    fn capabilities(&self) -> serde_json::Value {
        serde_json::json!({"checked_context_policy":"native_element","native_semantic_actions":[]})
    }
    fn observe(&mut self) -> Result<Scene> {
        let mut s = self.0.observe()?;
        for e in &mut s.elements {
            e.visible = Some(true);
            e.occluded = Some(false);
            e.enabled = Some(true);
            e.actions = vec!["AXShowMenu".into()];
        }
        Ok(s)
    }
    fn act(
        &mut self,
        b: &Binding,
        r: &Resolved,
        i: &Intent,
        v: Option<&str>,
    ) -> Result<Option<bool>> {
        self.0.act(b, r, i, v)
    }
    fn inspect(&mut self, s: &Scope, p: &Predicate, e: &str) -> Result<Oracle> {
        self.0.inspect(s, p, e)
    }
}
#[test]
fn explicit_native_action_never_uses_a_pointer_reference_on_pointer_only_backend() {
    for value in [
        None,
        Some("AXShowMenu"),
        Some("AXUnknown"),
        Some("unknown_action"),
    ] {
        let d = tempfile::tempdir().unwrap();
        let f = Fixture::default();
        let mut e = Engine::new(d.path().into()).unwrap();
        e.register("t".into(), Box::new(VisiblePointerOnly(f.clone())))
            .unwrap();
        let frame = e.observe("t").unwrap().frame;
        let lease = e.claim("t", 60000).unwrap();
        let result = e.act_checked(CheckedAction {
            target: "t",
            frame: &frame,
            element: "Input",
            lease: &lease,
            request: "one-explicit-action",
            intent: Intent::Click,
            value: value.map(str::to_owned),
        });
        if value.is_none() {
            assert!(result.is_ok());
            assert_eq!(f.0.lock().unwrap().calls, 1);
        } else {
            assert_eq!(result.unwrap_err().code, "native_action_unavailable");
            assert_eq!(f.0.lock().unwrap().calls, 0);
        }
    }
}
struct AdvertisedNative(VisiblePointerOnly, bool, bool);
impl Backend for AdvertisedNative {
    fn identity(&self) -> Identity {
        self.0.identity()
    }
    fn capabilities(&self) -> serde_json::Value {
        serde_json::json!({"checked_context_policy":"native_element","native_semantic_action_policy":"advertised_element_action"})
    }
    fn observe(&mut self) -> Result<Scene> {
        let mut s = self.0.observe()?;
        for e in &mut s.elements {
            e.visible = Some(self.1);
            e.occluded = Some(!self.1);
            e.enabled = Some(self.2);
        }
        Ok(s)
    }
    fn act(
        &mut self,
        b: &Binding,
        r: &Resolved,
        i: &Intent,
        v: Option<&str>,
    ) -> Result<Option<bool>> {
        assert_eq!(r.native_action.as_deref(), Some("AXShowMenu"));
        self.0.act(b, r, i, v)
    }
    fn inspect(&mut self, s: &Scope, p: &Predicate, e: &str) -> Result<Oracle> {
        self.0.inspect(s, p, e)
    }
}
#[test]
fn explicit_native_action_policy_requires_the_exact_advertised_element_action() {
    for visible in [false, true] {
        for enabled in [false, true] {
            for action in ["AXShowMenu", "AXUnknown"] {
                let pass = enabled && action == "AXShowMenu";
                let d = tempfile::tempdir().unwrap();
                let f = Fixture::default();
                let mut e = Engine::new(d.path().into()).unwrap();
                e.register(
                    "t".into(),
                    Box::new(AdvertisedNative(
                        VisiblePointerOnly(f.clone()),
                        visible,
                        enabled,
                    )),
                )
                .unwrap();
                let frame = e.observe("t").unwrap().frame;
                let lease = e.claim("t", 60000).unwrap();
                let result = e.act_checked(CheckedAction {
                    target: "t",
                    frame: &frame,
                    element: "Input",
                    lease: &lease,
                    request: "one-advertised-action",
                    intent: Intent::Click,
                    value: Some(action.into()),
                });
                assert_eq!(result.is_ok(), pass);
                if !pass {
                    assert_eq!(
                        result.unwrap_err().code,
                        if action == "AXUnknown" {
                            "unsupported_action"
                        } else {
                            "element_disabled"
                        }
                    );
                }
                assert_eq!(f.0.lock().unwrap().calls, u64::from(pass));
                e.release(&lease).unwrap();
            }
        }
    }
}
struct SemanticFixture {
    base: Fixture,
    advertised: bool,
    action: &'static str,
    disabled: bool,
    changed: bool,
    reads: usize,
}

#[test]
fn explicit_menu_actions_require_backend_and_element_advertisement_and_never_replay() {
    for action in ["AXShowMenu", "AXCancel", "AXPick"] {
        for advertised in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let mut engine = Engine::new(dir.path().into()).unwrap();
            let f = Fixture::default();
            engine
                .register(
                    "menu".into(),
                    Box::new(SemanticFixture {
                        base: f.clone(),
                        advertised,
                        action,
                        disabled: false,
                        changed: false,
                        reads: 0,
                    }),
                )
                .unwrap();
            let frame = engine.observe("menu").unwrap().frame;
            let lease = engine.claim("menu", 60000).unwrap();
            let call = |engine: &mut Engine, value: &str| {
                engine.act_checked(CheckedAction {
                    target: "menu",
                    frame: &frame,
                    element: "Input",
                    lease: &lease,
                    request: "one-explicit-menu-action",
                    intent: Intent::Click,
                    value: Some(value.into()),
                })
            };
            let receipt = call(&mut engine, action);
            assert_eq!(receipt.is_ok(), advertised);
            assert_eq!(f.0.lock().unwrap().calls, u64::from(advertised));
            if advertised {
                assert!(!receipt.unwrap().goal_verified);
                assert!(call(&mut engine, action).unwrap().deduplicated);
                assert!(call(&mut engine, "AXPress").is_err());
                assert_eq!(f.0.lock().unwrap().calls, 1);
            }
            engine.release(&lease).unwrap();
        }
    }
}
impl Backend for SemanticFixture {
    fn identity(&self) -> Identity {
        self.base.identity()
    }
    fn capabilities(&self) -> serde_json::Value {
        serde_json::json!({"checked_context_policy":"native_element", "native_semantic_actions":if self.advertised {vec![self.action]} else {vec![]}})
    }
    fn observe(&mut self) -> Result<Scene> {
        self.reads += 1;
        let mut s = self.base.observe()?;
        for e in &mut s.elements {
            e.visible = Some(self.reads.is_multiple_of(2));
            e.occluded = Some(!self.reads.is_multiple_of(2));
            e.actions = vec![self.action.into()];
            e.enabled = Some(!self.disabled);
            if self.changed && self.reads > 1 {
                e.state_revision = Some("changed".into());
            }
        }
        Ok(s)
    }
    fn act(
        &mut self,
        b: &Binding,
        r: &Resolved,
        i: &Intent,
        v: Option<&str>,
    ) -> Result<Option<bool>> {
        assert_eq!(r.native_action.as_deref(), Some(self.action));
        self.base.act(b, r, i, v)
    }
    fn inspect(&mut self, s: &Scope, p: &Predicate, e: &str) -> Result<Oracle> {
        self.base.inspect(s, p, e)
    }
}
#[test]
fn native_actions_are_explicit_capability_gated_and_never_pointer_references() {
    for (advertised, disabled, changed, value, pass) in [
        (true, false, false, Some("AXPress"), true),
        (false, false, false, Some("AXPress"), false),
        (true, true, false, Some("AXPress"), false),
        (true, false, true, Some("AXPress"), false),
        (true, false, false, None, false),
        (true, false, false, Some("AXUnknown"), false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = Engine::new(dir.path().into()).unwrap();
        let f = Fixture::default();
        engine
            .register(
                "t".into(),
                Box::new(SemanticFixture {
                    base: f.clone(),
                    advertised,
                    action: "AXPress",
                    disabled,
                    changed,
                    reads: 0,
                }),
            )
            .unwrap();
        let frame = engine.observe("t").unwrap().frame;
        assert!(
            engine
                .resolve("t", &frame, Locator::Element { id: "Input".into() })
                .is_err()
        );
        let lease = engine.claim("t", 60000).unwrap();
        let call = |e: &mut Engine| {
            e.act_checked(CheckedAction {
                target: "t",
                frame: &frame,
                element: "Input",
                lease: &lease,
                request: "one",
                intent: Intent::Click,
                value: value.map(str::to_owned),
            })
        };
        let result = call(&mut engine);
        assert_eq!(result.is_ok(), pass);
        assert_eq!(f.0.lock().unwrap().calls, u64::from(pass));
        if pass {
            assert!(call(&mut engine).unwrap().deduplicated);
            assert_eq!(f.0.lock().unwrap().calls, 1);
            let latest = engine.observe("t").unwrap().frame;
            let r = engine
                .resolve_action(
                    "t",
                    &latest,
                    Locator::Element { id: "Input".into() },
                    Some("AXPress"),
                )
                .unwrap();
            assert_eq!(
                engine
                    .act("t", &r.reference, &lease, "pointer", Intent::Click, None)
                    .unwrap_err()
                    .code,
                "native_action_mismatch"
            );
        }
    }
}

struct ScrollPatternFixture {
    base: Fixture,
    backend_advertises: bool,
    element_advertises: bool,
    disabled: bool,
    drop_action_on_revalidate: bool,
    reads: usize,
    seen_native_actions: std::sync::Arc<std::sync::Mutex<Vec<Option<String>>>>,
}

impl Backend for ScrollPatternFixture {
    fn identity(&self) -> Identity {
        self.base.identity()
    }
    fn capabilities(&self) -> serde_json::Value {
        serde_json::json!({
            "checked_context_policy": "native_element",
            "native_semantic_actions": if self.backend_advertises { vec![NATIVE_SCROLL_ACTION] } else { vec![] }
        })
    }
    fn observe(&mut self) -> Result<Scene> {
        self.reads += 1;
        let mut s = self.base.observe()?;
        for e in &mut s.elements {
            // Simulate an occluded background window whose visibility flips across reads.
            e.visible = Some(self.reads.is_multiple_of(2));
            e.occluded = Some(!self.reads.is_multiple_of(2));
            e.enabled = Some(!self.disabled);
            e.actions =
                if self.element_advertises && !(self.drop_action_on_revalidate && self.reads > 1) {
                    vec![NATIVE_SCROLL_ACTION.into()]
                } else {
                    vec![]
                };
        }
        Ok(s)
    }
    fn act(
        &mut self,
        b: &Binding,
        r: &Resolved,
        i: &Intent,
        v: Option<&str>,
    ) -> Result<Option<bool>> {
        self.seen_native_actions
            .lock()
            .unwrap()
            .push(r.native_action.clone());
        self.base.act(b, r, i, v)
    }
    fn inspect(&mut self, s: &Scope, p: &Predicate, e: &str) -> Result<Oracle> {
        self.base.inspect(s, p, e)
    }
}

#[test]
fn uia_scroll_native_action_binds_occluded_elements_and_forbids_cross_intent_substitution() {
    // 1. Both backend and element advertise UIAScroll: occluded element scrolls cleanly
    //    (vertical scalar + horizontal JSON), ignores pointer visibility/occlusion drift,
    //    and deduplicates without replay.
    for delta in ["-120", r#"{"delta_x":120,"delta_y":-240}"#] {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = Engine::new(dir.path().into()).unwrap();
        let f = Fixture::default();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        engine
            .register(
                "win".into(),
                Box::new(ScrollPatternFixture {
                    base: f.clone(),
                    backend_advertises: true,
                    element_advertises: true,
                    disabled: false,
                    drop_action_on_revalidate: false,
                    reads: 0,
                    seen_native_actions: seen.clone(),
                }),
            )
            .unwrap();
        let frame = engine.observe("win").unwrap().frame;
        let lease = engine.claim("win", 60000).unwrap();
        let receipt = engine
            .act_checked(CheckedAction {
                target: "win",
                frame: &frame,
                element: "Input",
                lease: &lease,
                request: "scroll-bg",
                intent: Intent::Scroll,
                value: Some(delta.into()),
            })
            .unwrap();
        assert_eq!(receipt.dispatch, "returned");
        assert!(!receipt.goal_verified);
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            &[Some(NATIVE_SCROLL_ACTION.to_owned())]
        );
        // Same request_id deduplicates without replaying native scroll.
        assert!(
            engine
                .act_checked(CheckedAction {
                    target: "win",
                    frame: &frame,
                    element: "Input",
                    lease: &lease,
                    request: "scroll-bg",
                    intent: Intent::Scroll,
                    value: Some(delta.into()),
                })
                .unwrap()
                .deduplicated
        );
        assert_eq!(f.0.lock().unwrap().calls, 1);

        // Intent::Click with value "UIAScroll" must always fail closed.
        assert_eq!(
            engine
                .act_checked(CheckedAction {
                    target: "win",
                    frame: &frame,
                    element: "Input",
                    lease: &lease,
                    request: "click-with-uia-scroll",
                    intent: Intent::Click,
                    value: Some(NATIVE_SCROLL_ACTION.into()),
                })
                .unwrap_err()
                .code,
            "native_action_mismatch"
        );

        // Invalid ScrollDelta payloads must fail before dispatch.
        for (bad_req, bad_val, expected_code) in [
            ("bad-none", None, "value_required"),
            ("bad-zero", Some("0"), "invalid_scroll"),
            (
                "bad-action-str",
                Some(NATIVE_SCROLL_ACTION),
                "invalid_scroll",
            ),
            ("bad-range", Some("2001"), "invalid_scroll"),
        ] {
            assert_eq!(
                engine
                    .act_checked(CheckedAction {
                        target: "win",
                        frame: &frame,
                        element: "Input",
                        lease: &lease,
                        request: bad_req,
                        intent: Intent::Scroll,
                        value: bad_val.map(str::to_owned),
                    })
                    .unwrap_err()
                    .code,
                expected_code,
                "{bad_req}"
            );
        }

        // Direct act() cross-intent substitution on a UIAScroll reference must fail closed.
        let latest = engine.observe("win").unwrap().frame;
        let scroll_ref = engine
            .resolve_action(
                "win",
                &latest,
                Locator::Element { id: "Input".into() },
                Some(NATIVE_SCROLL_ACTION),
            )
            .unwrap();
        assert_eq!(
            engine
                .act(
                    "win",
                    &scroll_ref.reference,
                    &lease,
                    "sub-click",
                    Intent::Click,
                    Some(NATIVE_SCROLL_ACTION.into()),
                )
                .unwrap_err()
                .code,
            "native_action_mismatch"
        );
        assert_eq!(
            engine
                .act(
                    "win",
                    &scroll_ref.reference,
                    &lease,
                    "sub-text",
                    Intent::Text,
                    Some("hi".into()),
                )
                .unwrap_err()
                .code,
            "native_action_mismatch"
        );
        assert_eq!(
            engine
                .act(
                    "win",
                    &scroll_ref.reference,
                    &lease,
                    "sub-bad-delta",
                    Intent::Scroll,
                    Some("0".into()),
                )
                .unwrap_err()
                .code,
            "invalid_scroll"
        );
        assert_eq!(f.0.lock().unwrap().calls, 1);
    }

    // 2. Guard matrix: missing backend cap, missing element action, disabled element,
    //    or action dropped before revalidate must fail closed with zero dispatch.
    for (backend_adv, elem_adv, disabled, drop_reval, expected_code) in [
        (false, true, false, false, "visibility_unknown"),
        (true, false, false, false, "visibility_unknown"),
        (true, true, true, false, "element_disabled"),
        (true, true, false, true, "checked_precondition_changed"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = Engine::new(dir.path().into()).unwrap();
        let f = Fixture::default();
        engine
            .register(
                "win".into(),
                Box::new(ScrollPatternFixture {
                    base: f.clone(),
                    backend_advertises: backend_adv,
                    element_advertises: elem_adv,
                    disabled,
                    drop_action_on_revalidate: drop_reval,
                    reads: 0,
                    seen_native_actions: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
                }),
            )
            .unwrap();
        let frame = engine.observe("win").unwrap().frame;
        let lease = engine.claim("win", 60000).unwrap();
        let err = engine
            .act_checked(CheckedAction {
                target: "win",
                frame: &frame,
                element: "Input",
                lease: &lease,
                request: "guard-case",
                intent: Intent::Scroll,
                value: Some("-120".into()),
            })
            .unwrap_err();
        assert_eq!(err.code, expected_code);
        assert_eq!(f.0.lock().unwrap().calls, 0);
    }

    // 3. Visible pointer-only backend (macOS / non-ScrollPattern Windows) keeps native_action=None.
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::new(dir.path().into()).unwrap();
    let f = Fixture::default();
    engine
        .register("mac".into(), Box::new(VisiblePointerOnly(f.clone())))
        .unwrap();
    let frame = engine.observe("mac").unwrap().frame;
    let lease = engine.claim("mac", 60000).unwrap();
    let receipt = engine
        .act_checked(CheckedAction {
            target: "mac",
            frame: &frame,
            element: "Input",
            lease: &lease,
            request: "ptr-scroll",
            intent: Intent::Scroll,
            value: Some("-120".into()),
        })
        .unwrap();
    assert_eq!(receipt.dispatch, "returned");
    assert_eq!(f.0.lock().unwrap().calls, 1);
}
