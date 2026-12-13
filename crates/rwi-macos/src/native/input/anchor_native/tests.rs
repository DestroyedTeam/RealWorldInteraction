use super::*;

#[test]
fn empty_exact_window_canvas_supports_local_pixels_without_scroll_area() {
    let window_proof = WindowCanvasProof {
        application_hit: true,
        exact_window_object: true,
        same_pid: true,
        exact_window_number: true,
        children_count: Some(0),
        system_window_hit: None,
    };
    assert!(local_pixel_canvas(Some("AXWindow"), window_proof));
    assert!(local_pixel_canvas(
        Some("AXScrollArea"),
        WindowCanvasProof::default()
    ));
    for role in [None, Some("AXGroup"), Some("AXButton"), Some("AXTextField")] {
        assert!(!local_pixel_canvas(role, window_proof));
    }
}

#[test]
fn empty_snapshot_or_geometry_fallback_cannot_prove_a_window_canvas() {
    let window_proof = WindowCanvasProof {
        application_hit: true,
        exact_window_object: true,
        same_pid: true,
        exact_window_number: true,
        children_count: Some(0),
        system_window_hit: None,
    };
    for proof in [
        WindowCanvasProof {
            application_hit: false,
            ..window_proof
        },
        WindowCanvasProof {
            exact_window_object: false,
            ..window_proof
        },
        WindowCanvasProof {
            same_pid: false,
            ..window_proof
        },
        WindowCanvasProof {
            exact_window_number: false,
            ..window_proof
        },
        WindowCanvasProof {
            children_count: None,
            ..window_proof
        },
        WindowCanvasProof {
            children_count: Some(1),
            ..window_proof
        },
    ] {
        assert!(!local_pixel_canvas(Some("AXWindow"), proof), "{proof:?}");
    }
}

#[test]
fn offdisplay_application_hit_cannot_bypass_its_own_point_geometry() {
    let source = include_str!("../anchor_native.rs");
    let production = source.split("#[cfg(test)]").next().unwrap();
    assert!(
        production.contains("application_hit_geometry") && production.contains("ax_rect(&hit)"),
        "same-PID alone must not accept an application hit whose rectangle misses the actual point"
    );
}

#[test]
fn application_hit_geometry_keeps_actual_point_and_rejects_invalid_bounds() {
    let bounds = Rect {
        x: 3225.,
        y: 504.,
        w: 660.,
        h: 552.,
    };
    assert!(application_hit_geometry(bounds, [3745., 844.]));
    assert!(!application_hit_geometry(bounds, [4000., 844.]));
    assert!(!application_hit_geometry(bounds, [f64::NAN, 844.]));
    assert!(!application_hit_geometry(
        Rect { w: 0., ..bounds },
        [3745., 844.]
    ));
    assert!(!application_hit_geometry(
        Rect {
            x: f64::INFINITY,
            ..bounds
        },
        [3745., 844.]
    ));
    let source = include_str!("../anchor_native.rs");
    let production = source.split("#[cfg(test)]").next().unwrap();
    assert!(production.contains(".attr(\"AXWindow\")"));
    assert!(production.contains("ffi::CFEqual(owner.0, window.0)"));
    assert!(production.contains("element_at_point(window, point)?"));
    assert!(production.contains("return Ok((candidate, false))"));
}

#[test]
fn partial_window_offdisplay_point_is_not_a_system_cursor_coordinate() {
    let display = Display {
        id: 4,
        uuid: None,
        built_in: false,
        rect: Rect {
            x: 1800.,
            y: 0.,
            w: 1920.,
            h: 1080.,
        },
        pixels: [1920, 1080],
        rotation: 0.,
    };
    let window = Rect {
        x: 3225.,
        y: 504.,
        w: 660.,
        h: 552.,
    };
    let screens = std::slice::from_ref(&display);
    assert!(window_local_offdisplay_point(
        screens,
        window,
        [3745., 844.]
    ));
    assert!(!window_local_offdisplay_point(
        screens,
        window,
        [3600., 844.]
    ));
    assert!(!window_local_offdisplay_point(
        screens,
        window,
        [4000., 844.]
    ));
    assert!(!window_local_offdisplay_point(
        screens,
        window,
        [f64::NAN, 844.]
    ));
    assert!(!window_local_offdisplay_point(&[], window, [3745., 844.]));
    assert!(!window_local_offdisplay_point(
        screens,
        Rect { x: 4000., ..window },
        [4100., 844.]
    ));
    assert!(!window_local_offdisplay_point(
        &[Display {
            rotation: 90.,
            ..display
        }],
        window,
        [3745., 844.]
    ));
}

#[test]
fn addressed_window_metadata_never_substitutes_for_a_foreground_physical_hit() {
    let bounds = Rect {
        x: 3400.,
        y: 750.,
        w: 300.,
        h: 200.,
    };
    assert!(foreground_hit_matches(true, true, bounds, [3600., 829.]));
    for (owner, window, point) in [
        (false, true, [3600., 829.]),
        (true, false, [3600., 829.]),
        (true, true, [3701., 829.]),
        (true, true, [f64::NAN, 829.]),
    ] {
        assert!(!foreground_hit_matches(owner, window, bounds, point));
    }
    let source = include_str!("../anchor_native.rs");
    let point_element = source
        .split("fn point_element(")
        .nth(1)
        .unwrap()
        .split("#[derive")
        .next()
        .unwrap();
    assert!(point_element.contains("if same_window && application_hit_geometry(bounds, point)"));
    assert!(point_element.contains("element_at_point(window, point)?"));
    assert!(point_element.contains("return Ok((candidate, false))"));
    assert!(
        include_str!("../foreground_move.rs")
            .contains("anchor_native::require_foreground_pointer_hit(native, expected, point)?")
    );
}

#[test]
fn hosted_xpc_panel_anchor_wires_hosted_hit_test_label_window_and_focus_delegation() {
    let source = include_str!("../anchor_native.rs");
    let prod = source.split("#[cfg(test)]").next().unwrap();
    assert!(prod.contains("delegation::hosted_panel_hit_test("));
    assert!(prod.contains("delegation::label_window_for_hit("));
    assert!(prod.contains("delegation::validate_hosted_descendant(self.pid, focused_pid)"));
}

#[test]
fn continuing_text_revalidates_retained_anchor_without_initial_id_exact_lookup() {
    let anchor_src = include_str!("../anchor_native.rs");
    let anchor_prod = anchor_src.split("#[cfg(test)]").next().unwrap();
    assert!(anchor_prod.contains("continuing_text_hit: Option<&AxObject>"));
    assert!(anchor_prod.contains("objects::revalidate_retained_element("));
    assert!(anchor_prod.contains("let original = resolve_original(id)?;"));
    assert!(anchor_prod.contains("None => resolve_original(id)?"));

    let objects_src = include_str!("../../objects/native.rs");
    let reval = objects_src
        .split("pub(in crate::native) fn revalidate_retained_element(")
        .nth(1)
        .expect("revalidate_retained_element missing")
        .split("pub(in crate::native) fn exact(")
        .next()
        .unwrap();
    assert!(reval.contains("AXUIElementSetMessagingTimeout(element.0, 0.05)"));
    assert!(reval.contains("delegation::validate_hosted_descendant(pid, owner)?"));
    assert!(reval.contains("AXHidden"));
    assert!(reval.contains("require_ancestor("));
    assert!(reval.contains("process_epoch(owner)? != epoch"));
    assert!(
        !reval.contains("expected_attrs") && !reval.contains("describe_observed"),
        "revalidate_retained_element must skip initial geometry-hash ID comparison so text_resized_in_place stays reachable"
    );
}

#[test]
fn continuing_text_three_batch_resolver_calls_exact_once_and_retained_on_continuations() {
    let anchor = 42u64;
    let mut exact_calls = 0usize;
    let mut retained_calls = 0usize;

    // Batch 1 (first text chunk): continuing_text_hit = None -> exact lookup.
    let r1 = resolve_anchor_original::<u64, &'static str>(
        None,
        Kind::Text,
        "initial-geom-id",
        |_| {
            retained_calls += 1;
            Ok("retained")
        },
        |id| {
            assert_eq!(id, "initial-geom-id");
            exact_calls += 1;
            Ok("exact")
        },
    )
    .unwrap();
    assert_eq!((r1, exact_calls, retained_calls), ("exact", 1, 0));

    // Batches 2 & 3 (continuing text after in-place resize): retained handle only, 0 exact lookups.
    for expected_retained in [1usize, 2usize] {
        let r = resolve_anchor_original(
            Some(&anchor),
            Kind::Text,
            "stale-initial-geom-id",
            |hit| {
                assert_eq!(*hit, 42);
                retained_calls += 1;
                Ok("retained")
            },
            |_| {
                exact_calls += 1;
                Ok("exact")
            },
        )
        .unwrap();
        assert_eq!(
            (r, exact_calls, retained_calls),
            ("retained", 1, expected_retained)
        );
    }

    // Non-Text continuation (e.g. DoubleClick) still uses exact lookup.
    let r_click = resolve_anchor_original(
        Some(&anchor),
        Kind::DoubleClick,
        "button-id",
        |_| {
            retained_calls += 1;
            Ok("retained")
        },
        |id| {
            assert_eq!(id, "button-id");
            exact_calls += 1;
            Ok("exact")
        },
    )
    .unwrap();
    assert_eq!((r_click, exact_calls, retained_calls), ("exact", 2, 2));
}
