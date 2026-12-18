use super::*;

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

    // PR61-R5-P3-1 & AUDIT-20261214-011 P3-2: `AXIdentifier` continuity during in-place resize:
    // `None -> None` succeeds; `Some("a") -> Some("b")`, `Some("a") -> None`, and `None -> Some("a")` fail closed.
    for (before_id, after_id, ok) in [
        (None, None, true),
        (Some("a"), Some("b"), false),
        (Some("a"), None, false),
        (None, Some("a"), false),
    ] {
        let mut fake = Fake::new();
        fake.hit_identifier = before_id.map(str::to_owned);
        let state = Rc::new(RefCell::new(fake));
        let proposal = state.borrow().proposal();
        let counter = AtomicU64::new(0);
        let mut sequence = Sequence::new(&Intent::Text);
        pair(&mut sequence, &state, &proposal, &counter, vec![65]).unwrap();
        {
            let mut s = state.borrow_mut();
            s.hit_rect.h += 18.;
            s.hit_id = "geometry-derived-expanded-id".into();
            s.hit_identifier = after_id.map(str::to_owned);
        }
        let res = pair(&mut sequence, &state, &proposal, &counter, vec![66]);
        assert_eq!(res.is_ok(), ok);
        assert_eq!(state.borrow().value, if ok { "AB" } else { "A" });
        if let Err(err) = res {
            assert_eq!(err.code, "input_anchor_changed");
            assert_eq!(
                err.diagnostic.as_deref().unwrap()["hit_identifier_changed"],
                true
            );
        }
    }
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
