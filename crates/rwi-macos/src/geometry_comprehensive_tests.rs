use super::Rect;

fn r(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

#[test]
fn macos_rect_rejects_nan_origin() {
    assert!(!r(f64::NAN, 0., 10., 10.).valid());
}
#[test]
fn macos_rect_rejects_infinite_extent() {
    assert!(!r(0., 0., f64::INFINITY, 10.).valid());
}
#[test]
fn macos_rect_rejects_zero_width() {
    assert!(!r(0., 0., 0., 10.).valid());
}
#[test]
fn macos_rect_rejects_negative_height() {
    assert!(!r(0., 0., 10., -1.).valid());
}
#[test]
fn macos_rect_contains_top_left_edge() {
    assert!(r(10., 20., 30., 40.).contains([10., 20.]));
}
#[test]
fn macos_rect_excludes_right_edge() {
    assert!(!r(10., 20., 30., 40.).contains([40., 20.]));
}
#[test]
fn macos_rect_excludes_bottom_edge() {
    assert!(!r(10., 20., 30., 40.).contains([10., 60.]));
}
#[test]
fn macos_rect_rejects_nonfinite_point() {
    assert!(!r(0., 0., 10., 10.).contains([f64::INFINITY, 1.]));
}
#[test]
fn macos_rect_contains_exact_child() {
    assert!(r(0., 0., 100., 100.).contains_rect(r(10., 20., 30., 40.)));
}
#[test]
fn macos_rect_rejects_child_crossing_right() {
    assert!(!r(0., 0., 100., 100.).contains_rect(r(90., 20., 11., 40.)));
}
#[test]
fn macos_rect_rejects_invalid_child() {
    assert!(!r(0., 0., 100., 100.).contains_rect(r(0., 0., 0., 1.)));
}
#[test]
fn macos_rect_intersects_negative_display() {
    assert_eq!(
        r(-20., -20., 30., 30.).intersect(r(-5., -5., 20., 20.)),
        Some(r(-5., -5., 15., 15.))
    );
}
#[test]
fn macos_rect_touching_edges_do_not_intersect() {
    assert_eq!(r(0., 0., 10., 10.).intersect(r(10., 0., 2., 2.)), None);
}
#[test]
fn macos_rect_disjoint_rects_do_not_intersect() {
    assert_eq!(r(0., 0., 10., 10.).intersect(r(20., 20., 2., 2.)), None);
}
#[test]
fn macos_rect_same_allows_subpixel_noise() {
    assert!(r(1., 2., 3., 4.).same(r(1.009, 1.991, 3.001, 3.999)));
}
#[test]
fn macos_rect_same_rejects_tenth_pixel_drift() {
    assert!(!r(1., 2., 3., 4.).same(r(1.011, 2., 3., 4.)));
}
#[test]
fn macos_rect_map_preserves_negative_origin() {
    assert_eq!(
        r(-100., -50., 200., 100.).map([400, 200]),
        Some([0.5, 0., 0., 0.5, -100., -50.])
    );
}
#[test]
fn macos_rect_map_rejects_zero_pixels() {
    assert_eq!(r(0., 0., 10., 10.).map([0, 100]), None);
}
#[test]
fn macos_rect_map_rejects_invalid_rect() {
    assert_eq!(r(0., 0., f64::NAN, 10.).map([10, 10]), None);
}
#[test]
fn macos_rect_map_handles_extreme_aspect_ratio() {
    assert_eq!(
        r(0., 0., 1., 1000.).map([1, 1000]),
        Some([1., 0., 0., 1., 0., 0.])
    );
}
