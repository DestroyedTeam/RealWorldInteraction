//! Read-only pixel change and settle evaluation for `WaitCondition::Visual` (`RWI-PROP-20261208-004`).
//! Decodes `computer.capture_visual(feedback="exclude")` PNGs locally via `rwi-imaging`
//! and never attaches intermediate PNG frames to the MCP reply.
use super::*;
use base64::Engine;
use rwi_imaging::{Raster, compare_rasters, decode_original};

const CHANNEL_TOLERANCE: u8 = 8;

#[derive(Default)]
pub(super) struct VisualWaitState {
    anchor: Option<Raster>,
    stable_since: Option<Instant>,
    max_drift_ratio: f64,
}

fn decode_capture_png(reply: &DeviceResult) -> Result<Raster, DeviceResult> {
    let Some(img) = reply.images.first().filter(|i| i.mime == "image/png") else {
        return Err(DeviceResult::error(
            "visual_capture_invalid",
            "computer.capture_visual returned no PNG frame for visual wait.",
        ));
    };
    let png = base64::engine::general_purpose::STANDARD
        .decode(&img.base64)
        .map_err(|_| {
            DeviceResult::error(
                "visual_capture_invalid",
                "computer.capture_visual returned invalid base64 image payload.",
            )
        })?;
    decode_original(&png).map_err(|e| {
        DeviceResult::error(
            "visual_capture_invalid",
            &format!("Failed to decode visual capture PNG: {}", e.next_step),
        )
    })
}

pub(super) fn eval_visual(
    reply: DeviceResult,
    mode: VisualWaitMode,
    min_changed_ratio: f64,
    settle_ms: u64,
    state: &mut VisualWaitState,
    now: Instant,
) -> PollEval {
    if reply.is_error {
        return PollEval::Fatal(reply);
    }
    let curr = match decode_capture_png(&reply) {
        Ok(raster) => raster,
        Err(err) => return PollEval::Fatal(err),
    };
    let captured_unix_ms = reply.data["captured_unix_ms"].clone();
    let Some(anchor) = state.anchor.as_ref() else {
        state.anchor = Some(curr);
        state.stable_since = Some(now);
        state.max_drift_ratio = 0.0;
        let size = state.anchor.as_ref().unwrap().size;
        return PollEval::Pending(json!({
            "phase": "baseline_captured",
            "image_size": size,
            "captured_unix_ms": captured_unix_ms
        }));
    };
    let diff = match compare_rasters(anchor, &curr, CHANNEL_TOLERANCE) {
        Ok(d) => d,
        Err(e) => {
            return PollEval::Fatal(DeviceResult::error(
                "visual_compare_failed",
                &format!("Failed to compare visual frames: {}", e.next_step),
            ));
        }
    };
    let changed = diff.dimensions_changed || diff.changed_ratio >= min_changed_ratio;
    match mode {
        VisualWaitMode::Changed => {
            if changed {
                PollEval::Matched(json!({
                    "mode": "changed",
                    "changed_ratio": diff.changed_ratio,
                    "changed_pixels": diff.changed_pixels,
                    "total_pixels": diff.total_pixels,
                    "dimensions_changed": diff.dimensions_changed,
                    "image_size": curr.size,
                    "captured_unix_ms": captured_unix_ms
                }))
            } else {
                PollEval::Pending(json!({
                    "phase": "unchanged",
                    "changed_ratio": diff.changed_ratio,
                    "image_size": curr.size,
                    "captured_unix_ms": captured_unix_ms
                }))
            }
        }
        VisualWaitMode::Settled => {
            if changed {
                state.anchor = Some(curr);
                state.stable_since = Some(now);
                state.max_drift_ratio = 0.0;
                PollEval::Pending(json!({
                    "phase": "changing",
                    "changed_ratio": diff.changed_ratio,
                    "dimensions_changed": diff.dimensions_changed,
                    "stable_ms": 0,
                    "image_size": state.anchor.as_ref().unwrap().size,
                    "captured_unix_ms": captured_unix_ms
                }))
            } else {
                state.max_drift_ratio = state.max_drift_ratio.max(diff.changed_ratio);
                let stable_ms = state.stable_since.map_or(0, |since| {
                    now.saturating_duration_since(since).as_millis() as u64
                });
                if stable_ms >= settle_ms {
                    PollEval::Matched(json!({
                        "mode": "settled",
                        "stable_ms": stable_ms,
                        "max_drift_ratio": state.max_drift_ratio,
                        "image_size": curr.size,
                        "captured_unix_ms": captured_unix_ms
                    }))
                } else {
                    PollEval::Pending(json!({
                        "phase": "settling",
                        "stable_ms": stable_ms,
                        "changed_ratio": diff.changed_ratio,
                        "image_size": curr.size,
                        "captured_unix_ms": captured_unix_ms
                    }))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::VecDeque, future::ready};

    fn visual_reply(w: u32, h: u32, rgb: [u8; 3], mutate_pixels: usize) -> DeviceResult {
        let mut buf = Vec::with_capacity((w as usize) * (h as usize) * 3);
        for i in 0..((w as usize) * (h as usize)) {
            if i < mutate_pixels {
                buf.extend_from_slice(&[255 - rgb[0], rgb[1], rgb[2]]);
            } else {
                buf.extend_from_slice(&rgb);
            }
        }
        let png = rwi_imaging::encode_rgb([w, h], &buf).expect("encode png");
        let b64 = base64::engine::general_purpose::STANDARD.encode(png);
        DeviceResult {
            is_error: false,
            data: json!({"image_size": [w, h], "captured_unix_ms": 12345}),
            images: vec![rwi_core::device::DeviceImage {
                mime: "image/png".into(),
                base64: b64,
            }],
        }
    }

    #[tokio::test]
    async fn visual_changed_ignores_subthreshold_noise_and_matches_real_paint_without_returning_pngs()
     {
        // 100x100 = 10,000 pixels. 10 pixels = 0.001 < 0.002 (ignored); 50 pixels = 0.005 >= 0.002 (matches).
        let mut replies = VecDeque::from([
            visual_reply(100, 100, [40, 40, 40], 0),
            visual_reply(100, 100, [40, 40, 40], 10),
            visual_reply(100, 100, [40, 40, 40], 50),
        ]);
        let mut seen_args = Vec::new();
        let args = WaitForArgs {
            target: Some("mac:w7".into()),
            device_id: None,
            condition: WaitCondition::Visual {
                mode: VisualWaitMode::Changed,
                min_changed_ratio: 0.002,
                settle_ms: 500,
                max_edge: 512,
            },
            timeout_ms: 5_000,
            poll_interval_ms: 50,
        };
        let out = wait_for(
            args,
            None,
            |tool, a, _| {
                seen_args.push((tool, a));
                ready(replies.pop_front().expect("reply"))
            },
            |_| ready(true),
        )
        .await;
        assert!(!out.is_error, "unexpected error: {}", out.data);
        assert!(out.images.is_empty(), "must never return intermediate PNGs");
        assert_eq!(out.data["matched"], true);
        assert_eq!(out.data["condition"], "visual");
        assert_eq!(out.data["polls"], 3);
        assert_eq!(out.data["match"]["mode"], "changed");
        assert_eq!(out.data["match"]["changed_pixels"], 50);
        assert!(
            seen_args
                .iter()
                .all(|(t, a)| *t == "computer.capture_visual" && a["feedback"] == "exclude")
        );
    }

    #[test]
    fn visual_settled_resets_clock_on_change_and_matches_after_settle_ms() {
        let mut state = VisualWaitState::default();
        let t0 = Instant::now();
        // Poll 1: baseline
        assert!(matches!(
            eval_visual(
                visual_reply(40, 40, [10, 10, 10], 0),
                VisualWaitMode::Settled,
                0.002,
                300,
                &mut state,
                t0
            ),
            PollEval::Pending(_)
        ));
        // Poll 2 (+200ms): visual change resets settle timer
        assert!(matches!(
            eval_visual(
                visual_reply(40, 40, [10, 10, 10], 100),
                VisualWaitMode::Settled,
                0.002,
                300,
                &mut state,
                t0 + Duration::from_millis(200)
            ),
            PollEval::Pending(_)
        ));
        // Poll 3 (+400ms, only 200ms since reset): still settling
        assert!(matches!(
            eval_visual(
                visual_reply(40, 40, [10, 10, 10], 100),
                VisualWaitMode::Settled,
                0.002,
                300,
                &mut state,
                t0 + Duration::from_millis(400)
            ),
            PollEval::Pending(_)
        ));
        // Poll 4 (+550ms, 350ms since reset >= 300ms): matched!
        match eval_visual(
            visual_reply(40, 40, [10, 10, 10], 100),
            VisualWaitMode::Settled,
            0.002,
            300,
            &mut state,
            t0 + Duration::from_millis(550),
        ) {
            PollEval::Matched(m) => {
                assert_eq!(m["mode"], "settled");
                assert_eq!(m["stable_ms"], 350);
            }
            _ => panic!("expected settled match"),
        }
    }

    #[test]
    fn visual_wait_validation_rejects_impossible_settle_ms_and_corrupt_png_fails_closed() {
        let bad = WaitForArgs {
            target: Some("mac:w7".into()),
            device_id: None,
            condition: WaitCondition::Visual {
                mode: VisualWaitMode::Settled,
                min_changed_ratio: 0.002,
                settle_ms: 1000,
                max_edge: 512,
            },
            timeout_ms: 500,
            poll_interval_ms: 50,
        };
        assert_eq!(
            validate_wait_for(&bad).unwrap_err().data["code"],
            "invalid_arguments"
        );

        let mut state = VisualWaitState::default();
        let corrupt = DeviceResult {
            is_error: false,
            data: json!({}),
            images: vec![],
        };
        match eval_visual(
            corrupt,
            VisualWaitMode::Changed,
            0.002,
            500,
            &mut state,
            Instant::now(),
        ) {
            PollEval::Fatal(err) => assert_eq!(err.data["code"], "visual_capture_invalid"),
            _ => panic!("missing PNG must fail closed"),
        }
    }
}
