//! Multi-waypoint drag point validation, arc-length pacing, and `computer.drag` execution.
use super::*;
use crate::gateway::presentation::ViewGeometry;

pub(super) fn parse_point(value: &Value) -> Option<[f64; 2]> {
    serde_json::from_value::<[f64; 2]>(value.clone())
        .ok()
        .filter(|p| p[0].is_finite() && p[1].is_finite())
}

pub(super) fn extract_drag_points(
    from: Option<[f64; 2]>,
    to: Option<[f64; 2]>,
    points: Option<Vec<[f64; 2]>>,
    duration_ms: u64,
) -> Result<Vec<[f64; 2]>, DeviceResult> {
    let pts = match (from, to, points) {
        (Some(start), Some(end), None) => vec![start, end],
        (None, None, Some(pts)) => pts,
        (Some(_), _, Some(_)) | (_, Some(_), Some(_)) => {
            return Err(invalid("Provide either from/to OR points, not both."));
        }
        _ => {
            return Err(invalid(
                "Provide both from and to, or points (2..=128 view coordinates).",
            ));
        }
    };
    if !(2..=rwi_core::trajectory::MAX_WAYPOINTS).contains(&pts.len()) {
        return Err(invalid("Drag requires 2..=128 view coordinate points."));
    }
    if !pts.iter().all(|p| p[0].is_finite() && p[1].is_finite()) {
        return Err(invalid("Drag coordinates must be finite view pixels."));
    }
    let min_duration = ((pts.len() - 1) as u64).max(16);
    if !(min_duration..=rwi_core::trajectory::MAX_DURATION_MS).contains(&duration_ms) {
        return Err(invalid(
            "duration_ms must be within 16..=5000 and at least points.len() - 1.",
        ));
    }
    Ok(pts)
}

/// Pace desktop coordinates smoothly by cumulative arc length across `0..=duration_ms`,
/// guaranteeing strictly increasing integer timestamps and exact `[0, 0]` origin.
pub(super) fn build_drag_waypoints(desktop_points: &[[f64; 2]], duration_ms: u64) -> Vec<Value> {
    let n = desktop_points.len();
    debug_assert!(n >= 2 && duration_ms >= (n - 1) as u64);
    let origin = desktop_points[0];
    let mut cum = Vec::with_capacity(n);
    cum.push(0.0_f64);
    for pair in desktop_points.windows(2) {
        let dx = pair[1][0] - pair[0][0];
        let dy = pair[1][1] - pair[0][1];
        cum.push(cum.last().copied().unwrap_or(0.0) + dx.hypot(dy));
    }
    let total = *cum.last().unwrap_or(&0.0);
    let mut times = vec![0_u64; n];
    times[n - 1] = duration_ms;
    for i in 1..(n - 1) {
        let ideal = if total > 1e-6 {
            (cum[i] / total) * duration_ms as f64
        } else {
            (i as f64 / (n - 1) as f64) * duration_ms as f64
        };
        let min_t = times[i - 1] + 1;
        let max_t = duration_ms - (n - 1 - i) as u64;
        times[i] = (ideal.round() as u64).clamp(min_t, max_t);
    }
    desktop_points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let offset = if i == 0 {
                [0.0, 0.0]
            } else {
                [p[0] - origin[0], p[1] - origin[1]]
            };
            json!({"at_ms": times[i], "offset": offset})
        })
        .collect()
}

pub(super) async fn drag<F, Fut>(
    args: DragArgs,
    geometry: Option<ViewGeometry>,
    mut call: F,
) -> DeviceResult
where
    F: FnMut(&'static str, Value, bool) -> Fut,
    Fut: Future<Output = DeviceResult>,
{
    if args.target.is_empty() || args.view_id.is_empty() || !device::valid_id(&args.request_id) {
        return invalid("Supply exact target, view_id and stable request_id.");
    }
    let pts = match extract_drag_points(args.from, args.to, args.points, args.duration_ms) {
        Ok(pts) => pts,
        Err(error) => return error,
    };
    let delivery_value = match args.delivery {
        None => None,
        Some(options) => {
            let encoded = match serde_json::to_string(&options) {
                Ok(value) => value,
                Err(_) => {
                    return DeviceResult::error("encoding_failed", "No drag options encoded.");
                }
            };
            if let Err(error) = rwi_core::DragDeliveryOptions::parse(Some(&encoded)) {
                return DeviceResult::error(&error.code, &error.next_step);
            }
            Some(encoded)
        }
    };
    let first = call(
        "computer.resolve_view",
        json!({"target":args.target,"view_id":args.view_id,"x":pts[0][0],"y":pts[0][1]}),
        false,
    )
    .await;
    if first.is_error {
        return first;
    }
    let reference = first.data["reference"].clone();
    let Some(p0) = parse_point(&first.data["point"]) else {
        return DeviceResult::error("invalid_mapping_reply", "No input dispatched.");
    };
    let mut desktop_points = Vec::with_capacity(pts.len());
    desktop_points.push(p0);
    let fast_geom = geometry.filter(|geom| {
        pts.len() > 2
            && geom.desktop_point(pts[0]).is_ok_and(|mapped| {
                (mapped[0] - p0[0]).abs() < 0.05 && (mapped[1] - p0[1]).abs() < 0.05
            })
    });
    if let Some(geom) = fast_geom {
        for &pt in &pts[1..] {
            match geom.desktop_point(pt) {
                Ok(p) => desktop_points.push(p),
                Err(error) => return error,
            }
        }
    } else {
        for &pt in &pts[1..] {
            let r = call(
                "computer.resolve_view",
                json!({"target":args.target,"view_id":args.view_id,"x":pt[0],"y":pt[1]}),
                false,
            )
            .await;
            if r.is_error {
                return r;
            }
            let Some(p) = parse_point(&r.data["point"]) else {
                return DeviceResult::error("invalid_mapping_reply", "No input dispatched.");
            };
            desktop_points.push(p);
        }
    }
    let waypoints = build_drag_waypoints(&desktop_points, args.duration_ms);
    let mut action = json!({"reference":reference,"intent":{"drag":{"waypoints":waypoints}}});
    if let Some(value) = delivery_value {
        action["value"] = json!(value);
    }
    leased(&args.target, &args.request_id, "computer.act", action, call).await
}

#[cfg(test)]
mod drag_delivery_tests {
    use super::*;
    use std::cell::RefCell;

    #[tokio::test]
    async fn drag_omits_value_by_default_and_forwards_explicit_foreground_delivery() {
        let calls = RefCell::new(Vec::<Value>::new());
        let default_args: DragArgs = serde_json::from_value(json!({
            "target": "mac-w1",
            "request_id": "drag-default-1",
            "view_id": "v1",
            "from": [10.0, 10.0],
            "to": [40.0, 10.0],
            "duration_ms": 100
        }))
        .unwrap();
        let res = drag(default_args, None, |tool, args, cleanup| {
            calls
                .borrow_mut()
                .push(json!({"tool": tool, "args": args, "cleanup": cleanup}));
            std::future::ready(match tool {
                "computer.resolve_view" => {
                    DeviceResult::value(json!({"reference": "ref-1", "point": [100.0, 200.0]}))
                }
                "computer.claim" => DeviceResult::value(json!({"lease": "lease-1"})),
                "computer.release" => DeviceResult::value(json!({"released": true})),
                _ => DeviceResult::value(json!({"dispatch": "returned", "goal_verified": false})),
            })
        })
        .await;
        assert!(!res.is_error);
        let recorded = calls.into_inner();
        let act = recorded
            .iter()
            .find(|c| c["tool"] == "computer.act")
            .unwrap();
        assert!(
            act["args"].get("value").is_none(),
            "default drag must omit value for backward wire compatibility"
        );

        let fg_calls = RefCell::new(Vec::<Value>::new());
        let delivery = json!({
            "delivery": "foreground_system",
            "expected_foreground": {
                "pid": 42,
                "window": "cgwindow:7",
                "process_start": "42:1:2",
                "native_epoch": "a".repeat(64)
            }
        });
        let fg_args: DragArgs = serde_json::from_value(json!({
            "target": "mac-w1",
            "request_id": "drag-fg-1",
            "view_id": "v1",
            "from": [10.0, 10.0],
            "to": [40.0, 10.0],
            "duration_ms": 100,
            "delivery": delivery
        }))
        .unwrap();
        let fg_res = drag(fg_args, None, |tool, args, cleanup| {
            fg_calls
                .borrow_mut()
                .push(json!({"tool": tool, "args": args, "cleanup": cleanup}));
            std::future::ready(match tool {
                "computer.resolve_view" => {
                    DeviceResult::value(json!({"reference": "ref-1", "point": [100.0, 200.0]}))
                }
                "computer.claim" => DeviceResult::value(json!({"lease": "lease-1"})),
                "computer.release" => DeviceResult::value(json!({"released": true})),
                _ => DeviceResult::value(json!({"dispatch": "returned", "goal_verified": false})),
            })
        })
        .await;
        assert!(!fg_res.is_error);
        let fg_recorded = fg_calls.into_inner();
        let fg_act = fg_recorded
            .iter()
            .find(|c| c["tool"] == "computer.act")
            .unwrap();
        let parsed: Value =
            serde_json::from_str(fg_act["args"]["value"].as_str().unwrap()).unwrap();
        assert_eq!(parsed, delivery);

        // Invalid expected_foreground (pid=0) rejects BEFORE any resolve_view or lease claim.
        let bad_calls = RefCell::new(Vec::<Value>::new());
        let bad_args: DragArgs = serde_json::from_value(json!({
            "target": "mac-w1",
            "request_id": "drag-bad-1",
            "view_id": "v1",
            "from": [10.0, 10.0],
            "to": [40.0, 10.0],
            "delivery": {
                "delivery": "foreground_system",
                "expected_foreground": {
                    "pid": 0,
                    "window": "cgwindow:7",
                    "process_start": "42:1:2",
                    "native_epoch": "a".repeat(64)
                }
            }
        }))
        .unwrap();
        let bad_res = drag(bad_args, None, |tool, args, cleanup| {
            bad_calls
                .borrow_mut()
                .push(json!({"tool": tool, "args": args, "cleanup": cleanup}));
            std::future::ready(DeviceResult::value(json!({})))
        })
        .await;
        assert!(bad_res.is_error);
        assert!(bad_calls.into_inner().is_empty());
    }
}
