use super::*;
use std::time::Duration;

#[test]
fn idle_seconds_from_ticks_guards_forward_skew_future_clocks_and_wraparound() {
    // Exact zero & small forward skew (1..=250ms, e.g. timeBeginPeriod(1) vs 15.6ms ticks)
    // MUST clamp to 0.0s (fail-closed < 10.0s) instead of wrapping to ~49.7 days!
    assert_eq!(idle_seconds_from_ticks(100_000, 100_000), Some(0.0));
    assert_eq!(idle_seconds_from_ticks(100_000, 100_001), Some(0.0));
    assert_eq!(idle_seconds_from_ticks(100_000, 100_015), Some(0.0));
    assert_eq!(idle_seconds_from_ticks(100_000, 100_250), Some(0.0));
    // Forward skew across u32::MAX -> 0 wraparound also clamps to 0.0s.
    assert_eq!(idle_seconds_from_ticks(u32::MAX - 2, 5), Some(0.0));

    // Anomalous future timestamps (251ms..=1 hour ahead) fail closed as None.
    assert_eq!(idle_seconds_from_ticks(100_000, 100_251), None);
    assert_eq!(idle_seconds_from_ticks(100_000, 105_000), None);
    assert_eq!(idle_seconds_from_ticks(100_000, 100_000 + 3_600_000), None);

    // Normal elapsed and 49.7-day u32 wraparound compute exact idle seconds.
    assert_eq!(idle_seconds_from_ticks(110_000, 100_000), Some(10.0));
    assert_eq!(
        idle_seconds_from_ticks(10_000, u32::MAX - 19_999),
        Some(30.0)
    );
}

#[test]
fn exhaustive_virtual_key_partition_and_boundary_idle_classification() {
    let idle_fresh = WindowsIdleSample {
        raw_idle_secs: Some(697.0),
        last_input_matches_own_send_input: false,
        prior_proven_stale_vk: None,
    };

    // Exhaustive -1..=256 partition: every non-ordinary VK MUST fail closed even at 1h idle + carry-over.
    for vk in -1..=256 {
        let decision = classify_held_virtual_keys(
            &[vk],
            WindowsIdleSample {
                raw_idle_secs: Some(3600.0),
                last_input_matches_own_send_input: true,
                prior_proven_stale_vk: Some(vk),
            },
        );
        if is_ordinary_virtual_key(vk) {
            assert_eq!(decision, HeldKeysDecision::StaleLatched(vk));
        } else {
            assert_eq!(
                decision,
                HeldKeysDecision::Blocked {
                    clear_prior_stale: true
                },
                "non-ordinary vk {vk} (0x{vk:02x}) must always block"
            );
        }
    }

    // Spot-check critical disallowed keys explicitly.
    for forbidden in [
        0x01, 0x02, 0x03, 0x04, 0x05, 0x06, // mouse buttons
        0x10, 0x11, 0x12, // Shift/Ctrl/Alt
        0x14, 0x90, 0x91, // Caps/Num/Scroll Lock
        0x1B, // VK_ESCAPE local stop signal
        0x5B, 0x5C, // LWin/RWin
        0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, // L/R modifiers
        0x13, 0x2C, 0x5D, 0x5F, // Pause/PrintScreen/Apps/Sleep
    ] {
        assert!(!is_ordinary_virtual_key(forbidden));
    }

    // Exact Issue #63 case (VK_SPACE = 0x20), Clear, multi-key, 9.999s vs 10.0s, unreadable idle.
    assert_eq!(
        classify_held_virtual_keys(&[0x20], idle_fresh),
        HeldKeysDecision::StaleLatched(0x20)
    );
    assert_eq!(
        classify_held_virtual_keys(&[], idle_fresh),
        HeldKeysDecision::Clear
    );
    assert_eq!(
        classify_held_virtual_keys(&[0x20, 0x41], idle_fresh),
        HeldKeysDecision::Blocked {
            clear_prior_stale: true
        }
    );
    assert_eq!(
        classify_held_virtual_keys(
            &[0x20],
            WindowsIdleSample {
                raw_idle_secs: Some(9.999),
                last_input_matches_own_send_input: false,
                prior_proven_stale_vk: None,
            }
        ),
        HeldKeysDecision::Blocked {
            clear_prior_stale: true
        }
    );
    assert_eq!(
        classify_held_virtual_keys(
            &[0x20],
            WindowsIdleSample {
                raw_idle_secs: Some(10.0),
                last_input_matches_own_send_input: false,
                prior_proven_stale_vk: None,
            }
        ),
        HeldKeysDecision::StaleLatched(0x20)
    );
    for bad in [None, Some(f64::NAN), Some(-1.0), Some(f64::INFINITY)] {
        assert_eq!(
            classify_held_virtual_keys(
                &[0x20],
                WindowsIdleSample {
                    raw_idle_secs: bad,
                    last_input_matches_own_send_input: true,
                    prior_proven_stale_vk: Some(0x20),
                }
            ),
            HeldKeysDecision::Blocked {
                clear_prior_stale: true
            }
        );
    }

    assert_eq!(virtual_key_name(0x20), "space");
    assert_eq!(virtual_key_name(0x41), "a");
    assert_eq!(virtual_key_name(0x1B), "escape");
    assert_eq!(virtual_key_name(0x01), "lbutton");
    assert_eq!(virtual_key_name(0x7B), "f12");
    assert_eq!(virtual_key_name(0xFE), "vk_0xfe");
}

#[test]
fn own_send_input_requires_exact_post_tick_and_bounded_span_and_age() {
    let win = OwnSendInputWindow {
        start_tick: 1_000,
        end_tick: 1_005,
        post_last_input_tick: Some(1_003),
    };
    assert!(own_send_input_matches_last_input(1_003, win, 1));
    // Even a 1ms or 20ms later human mouse move / keypress MUST NOT match!
    assert!(!own_send_input_matches_last_input(1_004, win, 1));
    assert!(!own_send_input_matches_last_input(1_023, win, 1));
    // Expired window (>= 15s) NEVER matches.
    assert!(!own_send_input_matches_last_input(1_003, win, 15));

    // Oversized span (> 5000ms) NEVER matches EVEN when post_last_input_tick equals dw_time!
    let stalled = OwnSendInputWindow {
        start_tick: 100,
        end_tick: 10_000,
        post_last_input_tick: Some(10_000),
    };
    assert!(!own_send_input_matches_last_input(10_000, stalled, 1));

    // Missing post_last_input_tick always fails closed.
    let missing = OwnSendInputWindow {
        start_tick: 1_000,
        end_tick: 1_005,
        post_last_input_tick: None,
    };
    assert!(!own_send_input_matches_last_input(1_003, missing, 1));
}

#[test]
fn stale_latch_state_machine_enforces_continuity_aborts_unicode_and_session_isolation() {
    let t0 = Instant::now();
    let mut state = StaleLatchState::default();

    // 1. Fresh >= 10s idle proves VK_SPACE (0x20) stale in session "s1".
    let (dec, _) = state.evaluate(Some("s1"), &[0x20], Some((1_000, 500.0)), t0);
    assert_eq!(dec, HeldKeysDecision::StaleLatched(0x20));
    assert!(state.has_proven_stale_vk());

    // 2. Clean RWI press_hotkey("right") carries over exact post_tick = 501_002.
    let pre = state.prepare_own_send_input(Some("s1"), Some((1_000, 500.0)), &[0x27], true, t0);
    assert_eq!(pre, Some(1_000));
    state.finish_own_send_input(pre, true, 501_000, 501_004, Some(501_002), t0);

    // 3. Follow-up 200ms later with unchanged dwTime == 501_002 succeeds for VK_SPACE.
    let t1 = t0 + Duration::from_millis(200);
    let (dec2, _) = state.evaluate(Some("s1"), &[0x20], Some((501_002, 0.2)), t1);
    assert_eq!(dec2, HeldKeysDecision::StaleLatched(0x20));

    // 4. KEYEVENTF_UNICODE (touched_vks = []) preserves carry-over (e.g. type_text("hello world")).
    let pre_uni = state.prepare_own_send_input(Some("s1"), Some((501_002, 0.2)), &[], true, t1);
    assert_eq!(pre_uni, Some(501_002));
    state.finish_own_send_input(pre_uni, true, 501_200, 501_205, Some(501_203), t1);

    // 5. Zero-delta MOUSEEVENTF_MOVE leaving dwTime unchanged (post_tick == pre_dw_time) stays valid.
    let t2 = t1 + Duration::from_millis(50);
    let pre_move = state.prepare_own_send_input(Some("s1"), Some((501_203, 0.05)), &[], true, t2);
    assert_eq!(pre_move, Some(501_203));
    state.finish_own_send_input(pre_move, true, 501_250, 501_252, Some(501_203), t2);
    let (dec_move, _) = state.evaluate(Some("s1"), &[0x20], Some((501_203, 0.06)), t2);
    assert_eq!(dec_move, HeldKeysDecision::StaleLatched(0x20));

    // 6. P1-2: Intervening human input BEFORE SendInput (dwTime moved to 501_300) MUST clear state
    //    so a subsequent SendInput / release_left can NEVER launder human input!
    let t3 = t2 + Duration::from_millis(100);
    let pre_human = state.prepare_own_send_input(Some("s1"), Some((501_300, 0.05)), &[], true, t3);
    assert_eq!(pre_human, None);
    assert!(!state.has_proven_stale_vk());
    state.finish_own_send_input(pre_human, true, 501_350, 501_352, Some(501_351), t3);
    let (dec_after_human, _) = state.evaluate(Some("s1"), &[0x20], Some((501_351, 0.01)), t3);
    assert_eq!(
        dec_after_human,
        HeldKeysDecision::Blocked {
            clear_prior_stale: true
        }
    );

    // 7. Re-arm, then aborted drag release_left (allow_carry_over = false) clears state completely.
    let (rearm, _) = state.evaluate(Some("s1"), &[0x20], Some((1_000, 500.0)), t3);
    assert_eq!(rearm, HeldKeysDecision::StaleLatched(0x20));
    let pre_abort = state.prepare_own_send_input(Some("s1"), Some((1_000, 500.0)), &[], false, t3);
    assert_eq!(pre_abort, None);
    assert!(!state.has_proven_stale_vk());

    // 8. Re-arm, then touching VK_SPACE directly (touched_vks = [0x20]) clears carry-over.
    let (rearm2, _) = state.evaluate(Some("s1"), &[0x20], Some((1_000, 500.0)), t3);
    assert_eq!(rearm2, HeldKeysDecision::StaleLatched(0x20));
    assert_eq!(
        state.prepare_own_send_input(Some("s1"), Some((1_000, 500.0)), &[0x20], true, t3),
        None
    );
    assert!(!state.has_proven_stale_vk());

    // 9. Re-arm, then partial SendInput (complete = false) clears carry-over.
    let (rearm3, _) = state.evaluate(Some("s1"), &[0x20], Some((1_000, 500.0)), t3);
    assert_eq!(rearm3, HeldKeysDecision::StaleLatched(0x20));
    let pre_partial =
        state.prepare_own_send_input(Some("s1"), Some((1_000, 500.0)), &[0x27], true, t3);
    assert_eq!(pre_partial, Some(1_000));
    state.finish_own_send_input(pre_partial, false, 600_000, 600_005, Some(600_002), t3);
    assert!(!state.has_proven_stale_vk());

    // 10. Session change ("s1" -> "s2") clears carry-over even when dwTime matches!
    let (rearm4, _) = state.evaluate(Some("s1"), &[0x20], Some((1_000, 500.0)), t3);
    assert_eq!(rearm4, HeldKeysDecision::StaleLatched(0x20));
    let pre_s1 = state.prepare_own_send_input(Some("s1"), Some((1_000, 500.0)), &[0x27], true, t3);
    state.finish_own_send_input(pre_s1, true, 700_000, 700_003, Some(700_002), t3);
    let (dec_s2, _) = state.evaluate(Some("s2"), &[0x20], Some((700_002, 0.1)), t3);
    assert_eq!(
        dec_s2,
        HeldKeysDecision::Blocked {
            clear_prior_stale: true
        }
    );

    // 11. Empty held clears proven stale VK immediately.
    let (rearm5, _) = state.evaluate(Some("s2"), &[0x20], Some((1_000, 500.0)), t3);
    assert_eq!(rearm5, HeldKeysDecision::StaleLatched(0x20));
    let (clr, _) = state.evaluate(Some("s2"), &[], Some((1_000, 500.0)), t3);
    assert_eq!(clr, HeldKeysDecision::Clear);
    assert!(!state.has_proven_stale_vk());

    // 12. PR64-P3-2: Out-of-window post_last_input_tick (beyond +16ms quantization skew)
    //     and over-span (> 5_000ms OWN_SEND_INPUT_MAX_SPAN_MS) both clear carry-over cleanly.
    let (rearm6, _) = state.evaluate(Some("s2"), &[0x20], Some((1_000, 500.0)), t3);
    assert_eq!(rearm6, HeldKeysDecision::StaleLatched(0x20));
    let pre_oob = state.prepare_own_send_input(Some("s2"), Some((1_000, 500.0)), &[0x27], true, t3);
    assert_eq!(pre_oob, Some(1_000));
    state.finish_own_send_input(pre_oob, true, 800_000, 800_010, Some(800_120), t3);
    assert!(!state.has_proven_stale_vk());
    let (dec_oob, sample_oob) = state.evaluate(Some("s2"), &[0x20], Some((800_120, 0.05)), t3);
    assert_eq!(
        dec_oob,
        HeldKeysDecision::Blocked {
            clear_prior_stale: true
        }
    );
    assert!(!sample_oob.last_input_matches_own_send_input);

    let (rearm_span, _) = state.evaluate(Some("s2"), &[0x20], Some((1_000, 500.0)), t3);
    assert_eq!(rearm_span, HeldKeysDecision::StaleLatched(0x20));
    let pre_span =
        state.prepare_own_send_input(Some("s2"), Some((1_000, 500.0)), &[0x27], true, t3);
    assert_eq!(pre_span, Some(1_000));
    state.finish_own_send_input(pre_span, true, 810_000, 815_001, Some(812_000), t3);
    assert!(!state.has_proven_stale_vk());

    // 13. PR64-P3-2: u32::MAX -> 0 tick wraparound in finish_own_send_input preserves
    //     carry-over across the 49.7-day rollover and matches exact wrapped post_tick.
    let wrap_pre = u32::MAX.wrapping_sub(60_000);
    let (rearm7, _) = state.evaluate(Some("s2"), &[0x20], Some((wrap_pre, 60.0)), t3);
    assert_eq!(rearm7, HeldKeysDecision::StaleLatched(0x20));
    let pre_wrap =
        state.prepare_own_send_input(Some("s2"), Some((wrap_pre, 60.0)), &[0x27], true, t3);
    assert_eq!(pre_wrap, Some(wrap_pre));
    let start_wrap = u32::MAX.wrapping_sub(5);
    let end_wrap = 5u32;
    let post_wrap = 2u32;
    state.finish_own_send_input(pre_wrap, true, start_wrap, end_wrap, Some(post_wrap), t3);
    assert!(state.has_proven_stale_vk());
    let t4 = t3 + Duration::from_millis(20);
    let (dec_wrap, sample_wrap) = state.evaluate(Some("s2"), &[0x20], Some((post_wrap, 0.02)), t4);
    assert_eq!(dec_wrap, HeldKeysDecision::StaleLatched(0x20));
    assert!(sample_wrap.last_input_matches_own_send_input);
}
