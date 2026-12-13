//! Stateful fake AX reads change when fake posts mutate value/focus/title.
use super::*;
use std::{cell::RefCell, rc::Rc, sync::atomic::Ordering};

#[derive(Clone)]
struct Fake {
    identity: Identity,
    process: String,
    scope: Scope,
    window: u64,
    hit: u64,
    hit_id: String,
    hit_identifier: Option<String>,
    focused: Option<u64>,
    window_rect: Rect,
    hit_rect: Rect,
    point: [f64; 2],
    layout: String,
    permissions: bool,
    modal: Option<bool>,
    occluded: bool,
    enabled: Option<bool>,
    writable: Option<bool>,
    class: TextClass,
    mapping_ready: bool,
    value: String,
    title: String,
    posts: Vec<bool>,
    first_reads: usize,
    continuation_reads: usize,
}
impl Fake {
    fn new() -> Self {
        Self {
            identity: Identity {
                host: "native-fake-host".into(),
                guest: None,
                session: "uid:501:security:1:boot:1".into(),
                seat: "logical-console".into(),
                desktop: "quartz-console".into(),
            },
            process: "20:100:1".into(),
            scope: Scope {
                window: "cgwindow:10".into(),
                pid: 20,
                element: Some("original-element".into()),
            },
            window: 10,
            hit: 20,
            hit_id: "original-element".into(),
            hit_identifier: Some("composer-input".into()),
            focused: Some(20),
            window_rect: Rect {
                x: 0.,
                y: 0.,
                w: 200.,
                h: 100.,
            },
            hit_rect: Rect {
                x: 0.,
                y: 0.,
                w: 100.,
                h: 20.,
            },
            point: [50., 10.],
            layout: "original-layout".into(),
            permissions: true,
            modal: Some(false),
            occluded: false,
            enabled: Some(true),
            writable: Some(true),
            class: TextClass::Plain,
            mapping_ready: true,
            value: String::new(),
            title: "Document".into(),
            posts: vec![],
            first_reads: 0,
            continuation_reads: 0,
        }
    }
    fn scene(&self) -> Scene {
        Scene {
            identity: self.identity.clone(),
            assurance: "native-attested".into(),
            binding: Some(Binding {
                scope: Scope {
                    element: None,
                    ..self.scope.clone()
                },
                focus_window: self.scope.window.clone(),
                layout: self.layout.clone(),
                native_epoch: digest(format!("{}:{:?}", self.title, self.focused).as_bytes()),
                content: digest(format!("{}:{}", self.value, self.title).as_bytes()),
                mutation_context: None,
            }),
            mutation_ready: true,
            blocked: Some(false),
            image_size: [0, 0],
            pixel_to_desktop: None,
            elements: vec![Element {
                enabled: None,
                actions: vec![],
                role: None,
                id: self.hit_id.clone(),
                name: "Input".into(),
                point: self.point,
                visible: Some(true),
                occluded: Some(false),
                state_revision: Some(digest(self.value.as_bytes())),
                selected: None,
                expanded: None,
                focused: None,
                value: None,
                value_truncated: false,
                children_truncated: false,
                description: None,
            }],
            captured_unix_ms: 1,
            atomicity: "stateful fake".into(),
            image_normalization: "no image".into(),
            png: vec![],
        }
    }
    fn proposal(&self) -> (Identity, Binding, Resolved) {
        let scene = self.scene();
        (
            self.identity.clone(),
            scene.binding.clone().unwrap(),
            Resolved {
                native_action: None,
                reference: "original-ref".into(),
                target: "target".into(),
                frame: "original-frame".into(),
                point: self.point,
                placement_only: false,
                scope: self.scope.clone(),
                element_revision: self
                    .scope
                    .element
                    .as_ref()
                    .map(|_| scene.elements[0].revision()),
                source_region: None,
                pixel_anchor: None,
                red_marker_anchor: None,
                pixel_anchor_used: false,
            },
        )
    }
    fn read(
        &mut self,
        first: bool,
        identity: &Identity,
        binding: &Binding,
        target: &Resolved,
    ) -> Result<Facts<u64>> {
        if first {
            self.first_reads += 1;
            validate_batch_scene(identity, binding, target, &self.scene())?;
        } else {
            self.continuation_reads += 1;
        }
        Ok(Facts {
            identity: self.identity.clone(),
            process: self.process.clone(),
            scope: self.scope.clone(),
            window: self.window,
            window_rect: self.window_rect,
            hit: self.hit,
            hit_rect: self.hit_rect,
            hit_id: self.hit_id.clone(),
            hit_identifier: self.hit_identifier.clone(),
            focused: self.focused,
            point: self.point,
            layout: self.layout.clone(),
            mapping_ready: self.mapping_ready,
            permissions: self.permissions,
            modal: self.modal,
            occluded: self.occluded,
            enabled: self.enabled,
            writable: self.writable,
            class: self.class,
        })
    }
    fn post(&mut self, event: &Event) {
        self.posts.push(event.down);
        if event.down {
            self.value
                .push_str(&String::from_utf16(&event.units).unwrap());
            self.title = "Document — Edited".into();
            self.focused = Some(self.hit);
        }
    }
    fn mutate(&mut self, case: usize) {
        match case {
            0 => self.identity.session = "different-native-login".into(),
            1 => self.process = "20:101:1".into(),
            2 => self.scope.window = "cgwindow:11".into(),
            3 => self.window = 999,
            4 => self.hit = 999,
            5 => self.hit_id = "replacement-element".into(),
            6 => self.window_rect.x += 1.,
            7 => self.hit_rect.x += 1.,
            8 => self.layout = "changed-display-layout".into(),
            9 => self.point[0] += 1.,
            10 => self.permissions = false,
            11 => self.class = TextClass::Secure,
            12 => self.class = TextClass::Unknown,
            13 => self.writable = Some(false),
            14 => self.writable = None,
            15 => self.modal = Some(true),
            16 => self.modal = None,
            17 => self.enabled = Some(false),
            18 => self.enabled = None,
            19 => self.occluded = true,
            20 => self.focused = Some(999),
            21 => self.mapping_ready = false,
            _ => self.class = TextClass::NotText,
        }
    }
}
#[derive(Clone)]
struct Event {
    down: bool,
    units: Vec<u16>,
}
fn events(units: Vec<u16>) -> (Event, Event) {
    (
        Event { down: true, units },
        Event {
            down: false,
            units: vec![],
        },
    )
}
type Proposal = (Identity, Binding, Resolved);
fn pair(
    sequence: &mut Sequence<u64>,
    state: &Rc<RefCell<Fake>>,
    proposal: &Proposal,
    counter: &AtomicU64,
    units: Vec<u16>,
) -> Result<()> {
    sequence.pair(
        &proposal.1,
        &proposal.2,
        counter,
        events(units),
        |continuing_hit| {
            state.borrow_mut().read(
                continuing_hit.is_none(),
                &proposal.0,
                &proposal.1,
                &proposal.2,
            )
        },
        |event| state.borrow_mut().post(event),
    )
}

#[test]
fn text_over_twenty_utf16_units_continues_after_its_own_ax_value_and_title_changes() {
    let state = Rc::new(RefCell::new(Fake::new()));
    let proposal = state.borrow().proposal();
    let counter = AtomicU64::new(0);
    let mut sequence = Sequence::new(&Intent::Text);
    let text = "中文🙂 repeated text beyond twenty UTF16 units — second and third chunks 🙂";
    let chunks = utf16_chunks(text, 20);
    assert!(chunks.len() > 2);
    for chunk in &chunks {
        pair(&mut sequence, &state, &proposal, &counter, chunk.clone()).unwrap();
    }
    let fake = state.borrow();
    assert_eq!(fake.value, text);
    assert_eq!(counter.load(Ordering::Acquire), 2 * chunks.len() as u64);
    assert_eq!(fake.posts, [true, false].repeat(chunks.len()));
    assert_eq!(
        (fake.first_reads, fake.continuation_reads),
        (1, chunks.len() - 1)
    );
    assert_ne!(
        fake.scene().elements[0].revision(),
        proposal.2.element_revision.as_ref().unwrap().as_str()
    );
    assert_ne!(
        fake.scene().binding.unwrap().native_epoch,
        proposal.1.native_epoch
    );
}
#[test]
fn double_click_allows_only_its_original_focus_to_original_native_hit_transition() {
    for pixel in [false, true] {
        let mut fake = Fake::new();
        fake.focused = Some(30);
        fake.class = TextClass::NotText;
        if pixel {
            fake.scope.element = None;
        }
        let proposal = fake.proposal();
        let state = Rc::new(RefCell::new(fake));
        let counter = AtomicU64::new(0);
        let mut sequence = Sequence::new(&Intent::DoubleClick);
        pair(&mut sequence, &state, &proposal, &counter, vec![]).unwrap();
        assert_eq!(state.borrow().focused, Some(20));
        assert_ne!(
            state.borrow().scene().binding.unwrap().native_epoch,
            proposal.1.native_epoch
        );
        pair(&mut sequence, &state, &proposal, &counter, vec![]).unwrap();
        assert_eq!(state.borrow().posts, [true, false, true, false]);
        assert_eq!(counter.load(Ordering::Acquire), 4);
    }
}
#[test]
fn changed_initial_revision_is_still_zero_posts_and_creates_no_continuation_authority() {
    let mut fake = Fake::new();
    let proposal = fake.proposal();
    fake.value = "external edit before first post".into();
    let state = Rc::new(RefCell::new(fake));
    let counter = AtomicU64::new(0);
    let mut sequence = Sequence::new(&Intent::Text);
    assert_eq!(
        pair(&mut sequence, &state, &proposal, &counter, vec![65])
            .unwrap_err()
            .code,
        "stale_reference"
    );
    assert_eq!(counter.load(Ordering::Acquire), 0);
    assert!(sequence.anchor.is_none());
}
#[test]
fn unknown_enabled_is_allowed_while_explicit_disabled_still_stops() {
    let state = Rc::new(RefCell::new(Fake::new()));
    let proposal = state.borrow().proposal();
    let counter = AtomicU64::new(0);
    let mut sequence = Sequence::new(&Intent::Text);
    pair(&mut sequence, &state, &proposal, &counter, vec![65]).unwrap();
    state.borrow_mut().mutate(18);
    pair(&mut sequence, &state, &proposal, &counter, vec![66]).unwrap();
    assert_eq!(state.borrow().value, "AB");
    assert_eq!(state.borrow().posts, [true, false, true, false]);
}
#[test]
fn each_native_boundary_change_stops_text_after_exactly_the_already_returned_pair() {
    for case in (0..23).filter(|case| *case != 18) {
        let state = Rc::new(RefCell::new(Fake::new()));
        let proposal = state.borrow().proposal();
        let counter = AtomicU64::new(0);
        let mut sequence = Sequence::new(&Intent::Text);
        pair(&mut sequence, &state, &proposal, &counter, vec![65]).unwrap();
        state.borrow_mut().mutate(case);
        assert!(
            pair(&mut sequence, &state, &proposal, &counter, vec![66]).is_err(),
            "case {case}"
        );
        assert_eq!(state.borrow().value, "A", "case {case}");
        assert_eq!(state.borrow().posts, [true, false]);
        assert_eq!(counter.load(Ordering::Acquire), 2);
    }
}
#[test]
fn pixel_double_click_cannot_switch_ax_objects_at_the_same_pid_and_point() {
    for case in [3, 4, 5, 8, 10, 11, 15, 17, 19, 20] {
        let mut fake = Fake::new();
        fake.focused = Some(30);
        fake.scope.element = None;
        let proposal = fake.proposal();
        let state = Rc::new(RefCell::new(fake));
        let counter = AtomicU64::new(0);
        let mut sequence = Sequence::new(&Intent::DoubleClick);
        pair(&mut sequence, &state, &proposal, &counter, vec![]).unwrap();
        state.borrow_mut().mutate(case);
        assert!(
            pair(&mut sequence, &state, &proposal, &counter, vec![]).is_err(),
            "case {case}"
        );
        assert_eq!(counter.load(Ordering::Acquire), 2);
        assert_eq!(state.borrow().posts, [true, false]);
    }
}
#[test]
fn cancellation_after_down_preserves_up_and_prevents_any_remaining_pair() {
    let state = Rc::new(RefCell::new(Fake::new()));
    let proposal = state.borrow().proposal();
    let counter = AtomicU64::new(0);
    let mut sequence = Sequence::new(&Intent::Text);
    let op = operation::Registry::default().begin(None).unwrap();
    operation::run(&op, || {
        sequence
            .pair(
                &proposal.1,
                &proposal.2,
                &counter,
                events(vec![65]),
                |continuing_hit| {
                    state.borrow_mut().read(
                        continuing_hit.is_none(),
                        &proposal.0,
                        &proposal.1,
                        &proposal.2,
                    )
                },
                |event| {
                    state.borrow_mut().post(event);
                    if event.down {
                        op.cancel();
                    }
                },
            )
            .unwrap();
        assert!(pair(&mut sequence, &state, &proposal, &counter, vec![66]).is_err());
    });
    assert_eq!(counter.load(Ordering::Acquire), 2);
    assert_eq!(state.borrow().posts, [true, false]);
    op.finish();
    assert!(op.status().resources_released);
}
#[test]
fn lease_expiration_stops_continuation_and_a_new_invocation_does_not_inherit_anchor() {
    let state = Rc::new(RefCell::new(Fake::new()));
    let proposal = state.borrow().proposal();
    let counter = AtomicU64::new(0);
    let mut sequence = Sequence::new(&Intent::Text);
    pair(&mut sequence, &state, &proposal, &counter, vec![65]).unwrap();
    operation::with_dispatch_deadline(Instant::now() - Duration::from_millis(1), || {
        assert!(pair(&mut sequence, &state, &proposal, &counter, vec![66]).is_err())
    });
    let mut another = Sequence::new(&Intent::Text);
    assert_eq!(
        pair(&mut another, &state, &proposal, &counter, vec![66])
            .unwrap_err()
            .code,
        "stale_reference"
    );
    assert!(another.anchor.is_none());
    assert_eq!(counter.load(Ordering::Acquire), 2);
}

#[test]
fn text_resize_allows_only_same_native_editor_at_original_origin() {
    for replacement in [false, true] {
        let state = Rc::new(RefCell::new(Fake::new()));
        let proposal = state.borrow().proposal();
        let counter = AtomicU64::new(0);
        let mut sequence = Sequence::new(&Intent::Text);
        let initial_id = proposal.2.scope.element.clone().unwrap();
        let observed_continuing_hits = Rc::new(RefCell::new(Vec::<Option<u64>>::new()));
        let initial_id_lookups = Rc::new(RefCell::new(0usize));

        let run_chunk = |seq: &mut Sequence<u64>, units: Vec<u16>| {
            let hits = observed_continuing_hits.clone();
            let lookups = initial_id_lookups.clone();
            let expected_initial_id = initial_id.clone();
            seq.pair(
                &proposal.1,
                &proposal.2,
                &counter,
                events(units),
                |continuing_hit| {
                    hits.borrow_mut().push(continuing_hit.copied());
                    if continuing_hit.is_none() {
                        *lookups.borrow_mut() += 1;
                        assert_eq!(state.borrow().hit_id, expected_initial_id);
                    } else {
                        // Continuing text batches revalidate the retained anchor hit
                        // directly and must NOT fail when geometry-derived `hit_id` changed.
                        assert_eq!(continuing_hit, Some(&20));
                    }
                    state.borrow_mut().read(
                        continuing_hit.is_none(),
                        &proposal.0,
                        &proposal.1,
                        &proposal.2,
                    )
                },
                |event| state.borrow_mut().post(event),
            )
        };

        run_chunk(&mut sequence, vec![65]).unwrap();
        {
            let mut s = state.borrow_mut();
            s.hit_rect.w += 10.;
            s.hit_rect.h += 18.;
            s.hit_id = "geometry-derived-expanded-id-1".into();
            if replacement {
                s.hit = 999;
                s.focused = Some(999);
            }
        }
        let result = run_chunk(&mut sequence, vec![66]);
        assert_eq!(result.is_ok(), !replacement);
        if !replacement {
            {
                let mut s = state.borrow_mut();
                s.hit_rect.h += 18.;
                s.hit_id = "geometry-derived-expanded-id-2".into();
            }
            run_chunk(&mut sequence, vec![67]).unwrap();
            assert_eq!(state.borrow().value, "ABC");
            assert_eq!(
                *observed_continuing_hits.borrow(),
                vec![None, Some(20), Some(20)]
            );
            assert_eq!(*initial_id_lookups.borrow(), 1);
        } else {
            assert_eq!(state.borrow().value, "A");
            assert_eq!(*observed_continuing_hits.borrow(), vec![None, Some(20)]);
            assert_eq!(*initial_id_lookups.borrow(), 1);
        }
    }

    // PR61-R5-P3-1: Non-geometric `AXIdentifier` change during in-place resize fails closed.
    let state = Rc::new(RefCell::new(Fake::new()));
    let proposal = state.borrow().proposal();
    let counter = AtomicU64::new(0);
    let mut sequence = Sequence::new(&Intent::Text);
    pair(&mut sequence, &state, &proposal, &counter, vec![65]).unwrap();
    {
        let mut s = state.borrow_mut();
        s.hit_rect.h += 18.;
        s.hit_id = "geometry-derived-expanded-id".into();
        s.hit_identifier = Some("different-editor-id".into());
    }
    let err = pair(&mut sequence, &state, &proposal, &counter, vec![66]).unwrap_err();
    assert_eq!(err.code, "input_anchor_changed");
    assert_eq!(
        err.diagnostic.as_deref().unwrap()["hit_identifier_changed"],
        true
    );
    assert_eq!(state.borrow().value, "A");
}

#[test]
fn pair_with_final_guard_runs_final_guard_after_read_and_aborts_before_posting() {
    let mut fake = Fake::new();
    let (identity, binding, target) = fake.proposal();
    let counter = AtomicU64::new(0);
    let mut sequence = Sequence::with_kind(Kind::DoubleClick);
    let trace = RefCell::new(Vec::<&'static str>::new());
    sequence
        .pair_with_final_guard(
            &binding,
            &target,
            &counter,
            ("down", "up"),
            &mut fake,
            |fake, continuing_hit| {
                assert!(continuing_hit.is_none());
                trace.borrow_mut().push("read");
                fake.read(continuing_hit.is_none(), &identity, &binding, &target)
            },
            |_, completed| {
                assert_eq!(completed, 0);
                trace.borrow_mut().push("final_guard");
                Ok(())
            },
            |ev| trace.borrow_mut().push(*ev),
        )
        .unwrap();
    assert_eq!(*trace.borrow(), vec!["read", "final_guard", "down", "up"]);
    assert_eq!(sequence.completed_pairs(), 1);
    assert_eq!(counter.load(Ordering::Acquire), 2);

    let second_trace = RefCell::new(Vec::<&'static str>::new());
    let err = sequence
        .pair_with_final_guard(
            &binding,
            &target,
            &counter,
            ("down2", "up2"),
            &mut fake,
            |fake, continuing_hit| {
                assert_eq!(continuing_hit, Some(&20));
                second_trace.borrow_mut().push("read2");
                fake.read(continuing_hit.is_none(), &identity, &binding, &target)
            },
            |_, completed| {
                assert_eq!(completed, 1);
                second_trace.borrow_mut().push("final_guard2");
                Err(fault("foreground_changed", "switched mid-click"))
            },
            |_| panic!("must not post when final_guard fails"),
        )
        .unwrap_err();
    assert_eq!(err.code, "foreground_changed");
    assert_eq!(*second_trace.borrow(), vec!["read2", "final_guard2"]);
    assert_eq!(sequence.completed_pairs(), 1);
    assert_eq!(counter.load(Ordering::Acquire), 2);
}
