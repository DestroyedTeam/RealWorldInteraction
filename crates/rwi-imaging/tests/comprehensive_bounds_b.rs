//! Offline image dimensions, encoding and coordinate-view contract matrix.
use rwi_imaging::{Rect, bgra_to_rgb, encode_rgb, view};

fn sample_png() -> Vec<u8> {
    encode_rgb([2, 2], &[255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255]).unwrap()
}

#[test]
fn imaging_view_point_case_0() {
    let (_, m) = view(&sample_png(), None, 64, None).unwrap();
    let q = m.original_point([0., 0.]);
    assert!(q.is_ok());
}

#[test]
fn imaging_view_point_case_1() {
    let (_, m) = view(&sample_png(), None, 64, None).unwrap();
    let q = m.original_point([1., 0.]);
    assert!(q.is_ok());
}

#[test]
fn imaging_view_point_case_2() {
    let (_, m) = view(&sample_png(), None, 64, None).unwrap();
    let q = m.original_point([0., 1.]);
    assert!(q.is_ok());
}

#[test]
fn imaging_view_point_case_3() {
    let (_, m) = view(&sample_png(), None, 64, None).unwrap();
    let q = m.original_point([1., 1.]);
    assert!(q.is_ok());
}

#[test]
fn imaging_view_point_case_4() {
    let (_, m) = view(&sample_png(), None, 64, None).unwrap();
    let q = m.original_point([-1., 0.]);
    assert!(q.is_err());
}

#[test]
fn imaging_view_point_case_5() {
    let (_, m) = view(&sample_png(), None, 64, None).unwrap();
    let q = m.original_point([2., 0.]);
    assert!(q.is_err());
}

#[test]
fn imaging_view_point_case_6() {
    let (_, m) = view(&sample_png(), None, 64, None).unwrap();
    let q = m.original_point([0., 2.]);
    assert!(q.is_err());
}

#[test]
fn imaging_view_point_case_7() {
    let (_, m) = view(&sample_png(), None, 64, None).unwrap();
    let q = m.original_point([f64::NAN, 0.]);
    assert!(q.is_err());
}

#[test]
fn imaging_view_point_case_8() {
    let (_, m) = view(&sample_png(), None, 64, None).unwrap();
    let q = m.original_point([0., f64::INFINITY]);
    assert!(q.is_err());
}

#[test]
fn imaging_crop_case_0() {
    let c = Rect {
        x: 0,
        y: 0,
        width: 1,
        height: 1,
    };
    let out = view(&sample_png(), Some(c), 64, None);
    assert!(out.is_ok());
}

#[test]
fn imaging_crop_case_1() {
    let c = Rect {
        x: 1,
        y: 1,
        width: 1,
        height: 1,
    };
    let out = view(&sample_png(), Some(c), 64, None);
    assert!(out.is_ok());
}

#[test]
fn imaging_crop_case_2() {
    let c = Rect {
        x: 0,
        y: 0,
        width: 2,
        height: 2,
    };
    let out = view(&sample_png(), Some(c), 64, None);
    assert!(out.is_ok());
}

#[test]
fn imaging_crop_case_3() {
    let c = Rect {
        x: 1,
        y: 0,
        width: 2,
        height: 1,
    };
    let out = view(&sample_png(), Some(c), 64, None);
    assert!(out.is_err());
}

#[test]
fn imaging_crop_case_4() {
    let c = Rect {
        x: 0,
        y: 1,
        width: 2,
        height: 1,
    };
    let out = view(&sample_png(), Some(c), 64, None);
    assert!(out.is_ok());
}

#[test]
fn imaging_crop_case_5() {
    let c = Rect {
        x: 2,
        y: 0,
        width: 1,
        height: 1,
    };
    let out = view(&sample_png(), Some(c), 64, None);
    assert!(out.is_err());
}

#[test]
fn imaging_crop_case_6() {
    let c = Rect {
        x: 0,
        y: 0,
        width: 3,
        height: 1,
    };
    let out = view(&sample_png(), Some(c), 64, None);
    assert!(out.is_err());
}

#[test]
fn imaging_crop_case_7() {
    let c = Rect {
        x: 0,
        y: 1,
        width: 1,
        height: 2,
    };
    let out = view(&sample_png(), Some(c), 64, None);
    assert!(out.is_err());
}

#[test]
fn imaging_bgra_case_0() {
    let b = vec![1, 2, 3, 4];
    let out = bgra_to_rgb([1, 1], 4, &b);
    assert!(out.is_ok());
}

#[test]
fn imaging_bgra_case_1() {
    let b = vec![1, 2, 3, 4, 0, 0, 0, 0];
    let out = bgra_to_rgb([1, 1], 8, &b);
    assert!(out.is_ok());
}

#[test]
fn imaging_bgra_case_2() {
    let b = vec![1, 2, 3];
    let out = bgra_to_rgb([1, 1], 3, &b);
    assert!(out.is_err());
}

#[test]
fn imaging_bgra_case_3() {
    let b = vec![1, 2, 3];
    let out = bgra_to_rgb([1, 1], 4, &b);
    assert!(out.is_err());
}

#[test]
fn imaging_bgra_case_4() {
    let b = vec![1, 2, 3, 4];
    let out = bgra_to_rgb([1, 1], 8, &b);
    assert!(out.is_err());
}
