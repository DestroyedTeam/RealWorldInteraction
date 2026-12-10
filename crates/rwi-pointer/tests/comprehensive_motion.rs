//! Offline pointer HUD, DPI and motion envelope contract matrix.
use rwi_pointer::coords::badge_offset;
use rwi_pointer::motion::Motion;
use rwi_pointer::{dwell_opacity, normalize_dpi, raster_size, scale_for_dpi};

#[test]
fn pointer_opacity_case_0() {
    let v = dwell_opacity(0.0, false);
    assert!(v.is_finite() && (0.0..=1.0).contains(&v));
}

#[test]
fn pointer_opacity_case_1() {
    let v = dwell_opacity(1.0, false);
    assert!(v.is_finite() && (0.0..=1.0).contains(&v));
}

#[test]
fn pointer_opacity_case_2() {
    let v = dwell_opacity(100.0, false);
    assert!(v.is_finite() && (0.0..=1.0).contains(&v));
}

#[test]
fn pointer_opacity_case_3() {
    let v = dwell_opacity(3199.0, false);
    assert!(v.is_finite() && (0.0..=1.0).contains(&v));
}

#[test]
fn pointer_opacity_case_4() {
    let v = dwell_opacity(3200.0, false);
    assert!(v.is_finite() && (0.0..=1.0).contains(&v));
}

#[test]
fn pointer_opacity_case_5() {
    let v = dwell_opacity(3201.0, false);
    assert!(v.is_finite() && (0.0..=1.0).contains(&v));
}

#[test]
fn pointer_opacity_case_6() {
    let v = dwell_opacity(3425.0, false);
    assert!(v.is_finite() && (0.0..=1.0).contains(&v));
}

#[test]
fn pointer_opacity_case_7() {
    let v = dwell_opacity(3650.0, false);
    assert!(v.is_finite() && (0.0..=1.0).contains(&v));
}

#[test]
fn pointer_opacity_case_8() {
    let v = dwell_opacity(4000.0, false);
    assert!(v.is_finite() && (0.0..=1.0).contains(&v));
}

#[test]
fn pointer_opacity_case_9() {
    let v = dwell_opacity(10000.0, false);
    assert!(v.is_finite() && (0.0..=1.0).contains(&v));
}

#[test]
fn pointer_opacity_case_10() {
    let v = dwell_opacity(f64::NAN, false);
    assert!(v.is_finite() && (0.0..=1.0).contains(&v));
}

#[test]
fn pointer_opacity_case_11() {
    let v = dwell_opacity(f64::INFINITY, false);
    assert!(v.is_finite() && (0.0..=1.0).contains(&v));
}

#[test]
fn pointer_opacity_case_12() {
    let v = dwell_opacity(-1.0, false);
    assert!(v.is_finite() && (0.0..=1.0).contains(&v));
}

#[test]
fn pointer_dpi_case_0() {
    assert_eq!(normalize_dpi(0), 96);
    assert!((scale_for_dpi(0) - (96.0 / 96.0)).abs() < 1e-9);
    assert!(raster_size(0) > 0);
}

#[test]
fn pointer_dpi_case_1() {
    assert_eq!(normalize_dpi(1), 96);
    assert!((scale_for_dpi(1) - (96.0 / 96.0)).abs() < 1e-9);
    assert!(raster_size(1) > 0);
}

#[test]
fn pointer_dpi_case_2() {
    assert_eq!(normalize_dpi(48), 96);
    assert!((scale_for_dpi(48) - (96.0 / 96.0)).abs() < 1e-9);
    assert!(raster_size(48) > 0);
}

#[test]
fn pointer_dpi_case_3() {
    assert_eq!(normalize_dpi(95), 96);
    assert!((scale_for_dpi(95) - (96.0 / 96.0)).abs() < 1e-9);
    assert!(raster_size(95) > 0);
}

#[test]
fn pointer_dpi_case_4() {
    assert_eq!(normalize_dpi(96), 96);
    assert!((scale_for_dpi(96) - (96.0 / 96.0)).abs() < 1e-9);
    assert!(raster_size(96) > 0);
}

#[test]
fn pointer_dpi_case_5() {
    assert_eq!(normalize_dpi(97), 97);
    assert!((scale_for_dpi(97) - (97.0 / 96.0)).abs() < 1e-9);
    assert!(raster_size(97) > 0);
}

#[test]
fn pointer_dpi_case_6() {
    assert_eq!(normalize_dpi(120), 120);
    assert!((scale_for_dpi(120) - (120.0 / 96.0)).abs() < 1e-9);
    assert!(raster_size(120) > 0);
}

#[test]
fn pointer_dpi_case_7() {
    assert_eq!(normalize_dpi(144), 144);
    assert!((scale_for_dpi(144) - (144.0 / 96.0)).abs() < 1e-9);
    assert!(raster_size(144) > 0);
}

#[test]
fn pointer_dpi_case_8() {
    assert_eq!(normalize_dpi(192), 192);
    assert!((scale_for_dpi(192) - (192.0 / 96.0)).abs() < 1e-9);
    assert!(raster_size(192) > 0);
}

#[test]
fn pointer_dpi_case_9() {
    assert_eq!(normalize_dpi(288), 288);
    assert!((scale_for_dpi(288) - (288.0 / 96.0)).abs() < 1e-9);
    assert!(raster_size(288) > 0);
}

#[test]
fn pointer_dpi_case_10() {
    assert_eq!(normalize_dpi(289), 288);
    assert!((scale_for_dpi(289) - (288.0 / 96.0)).abs() < 1e-9);
    assert!(raster_size(289) > 0);
}

#[test]
fn pointer_dpi_case_11() {
    assert_eq!(normalize_dpi(480), 288);
    assert!((scale_for_dpi(480) - (288.0 / 96.0)).abs() < 1e-9);
    assert!(raster_size(480) > 0);
}

#[test]
fn pointer_dpi_case_12() {
    assert_eq!(normalize_dpi(1000), 288);
    assert!((scale_for_dpi(1000) - (288.0 / 96.0)).abs() < 1e-9);
    assert!(raster_size(1000) > 0);
}

#[test]
fn pointer_badge_case_0() {
    assert_eq!(badge_offset([100., 100.], None, 1.0), [14, 14]);
}

#[test]
fn pointer_badge_case_1() {
    assert_eq!(
        badge_offset([100., 100.], Some([0., 0., 1920., 1080.]), 1.0),
        [14, 14]
    );
}

#[test]
fn pointer_badge_case_2() {
    assert_eq!(
        badge_offset([1900., 500.], Some([0., 0., 1920., 1080.]), 1.0),
        [-74, 14]
    );
}

#[test]
fn pointer_badge_case_3() {
    assert_eq!(
        badge_offset([100., 1060.], Some([0., 0., 1920., 1080.]), 1.0),
        [14, -42]
    );
}

#[test]
fn pointer_badge_case_4() {
    assert_eq!(
        badge_offset([2., 500.], Some([0., 0., 1920., 1080.]), 1.0),
        [18, 14]
    );
}

#[test]
fn pointer_badge_case_5() {
    assert_eq!(
        badge_offset([1900., 1060.], Some([0., 0., 1920., 1080.]), 1.0),
        [-74, -42]
    );
}

#[test]
fn pointer_badge_case_6() {
    assert_eq!(
        badge_offset([100., 100.], Some([0., 0., 1920., 1080.]), 0.0),
        [14, 14]
    );
}

#[test]
fn pointer_badge_case_7() {
    assert_eq!(
        badge_offset([100., 100.], Some([0., 0., 1920., 1080.]), -1.0),
        [14, 14]
    );
}

#[test]
fn pointer_badge_case_8() {
    assert_eq!(
        badge_offset([100., 100.], Some([0., 0., 0., 1080.]), 1.0),
        [14, 14]
    );
}

#[test]
fn pointer_badge_case_9() {
    assert_eq!(
        badge_offset([100., 100.], Some([0., 0., 1920., 1080.]), f64::NAN),
        [14, 14]
    );
}

#[test]
fn pointer_motion_case_0() {
    let mut m = Motion::default();
    m.sample([0.0, 0.0], 96, false, 0.);
    m.sample([10.0, 5.0], 96, true, 16.);
    let f = m.frame(16., true);
    assert!(f.scale_x.is_finite() && f.scale_y.is_finite() && f.pressure.is_finite());
    if true {
        assert_eq!(f.phase, rwi_pointer::Phase::Pressed);
    }
}

#[test]
fn pointer_motion_case_1() {
    let mut m = Motion::default();
    m.sample([1.0, 2.0], 96, false, 0.);
    m.sample([11.0, 7.0], 96, false, 16.);
    let f = m.frame(16., true);
    assert!(f.scale_x.is_finite() && f.scale_y.is_finite() && f.pressure.is_finite());
    if false {
        assert_eq!(f.phase, rwi_pointer::Phase::Pressed);
    }
}

#[test]
fn pointer_motion_case_2() {
    let mut m = Motion::default();
    m.sample([2.0, 4.0], 96, false, 0.);
    m.sample([12.0, 9.0], 96, true, 16.);
    let f = m.frame(16., true);
    assert!(f.scale_x.is_finite() && f.scale_y.is_finite() && f.pressure.is_finite());
    if true {
        assert_eq!(f.phase, rwi_pointer::Phase::Pressed);
    }
}

#[test]
fn pointer_motion_case_3() {
    let mut m = Motion::default();
    m.sample([3.0, 6.0], 96, false, 0.);
    m.sample([13.0, 11.0], 96, false, 16.);
    let f = m.frame(16., true);
    assert!(f.scale_x.is_finite() && f.scale_y.is_finite() && f.pressure.is_finite());
    if false {
        assert_eq!(f.phase, rwi_pointer::Phase::Pressed);
    }
}

#[test]
fn pointer_motion_case_4() {
    let mut m = Motion::default();
    m.sample([4.0, 8.0], 96, false, 0.);
    m.sample([14.0, 13.0], 96, true, 16.);
    let f = m.frame(16., true);
    assert!(f.scale_x.is_finite() && f.scale_y.is_finite() && f.pressure.is_finite());
    if true {
        assert_eq!(f.phase, rwi_pointer::Phase::Pressed);
    }
}

#[test]
fn pointer_motion_case_5() {
    let mut m = Motion::default();
    m.sample([5.0, 10.0], 96, false, 0.);
    m.sample([15.0, 15.0], 96, false, 16.);
    let f = m.frame(16., true);
    assert!(f.scale_x.is_finite() && f.scale_y.is_finite() && f.pressure.is_finite());
    if false {
        assert_eq!(f.phase, rwi_pointer::Phase::Pressed);
    }
}

#[test]
fn pointer_motion_case_6() {
    let mut m = Motion::default();
    m.sample([6.0, 12.0], 96, false, 0.);
    m.sample([16.0, 17.0], 96, true, 16.);
    let f = m.frame(16., true);
    assert!(f.scale_x.is_finite() && f.scale_y.is_finite() && f.pressure.is_finite());
    if true {
        assert_eq!(f.phase, rwi_pointer::Phase::Pressed);
    }
}

#[test]
fn pointer_motion_case_7() {
    let mut m = Motion::default();
    m.sample([7.0, 14.0], 96, false, 0.);
    m.sample([17.0, 19.0], 96, false, 16.);
    let f = m.frame(16., true);
    assert!(f.scale_x.is_finite() && f.scale_y.is_finite() && f.pressure.is_finite());
    if false {
        assert_eq!(f.phase, rwi_pointer::Phase::Pressed);
    }
}

#[test]
fn pointer_motion_case_8() {
    let mut m = Motion::default();
    m.sample([8.0, 16.0], 96, false, 0.);
    m.sample([18.0, 21.0], 96, true, 16.);
    let f = m.frame(16., true);
    assert!(f.scale_x.is_finite() && f.scale_y.is_finite() && f.pressure.is_finite());
    if true {
        assert_eq!(f.phase, rwi_pointer::Phase::Pressed);
    }
}

#[test]
fn pointer_motion_case_9() {
    let mut m = Motion::default();
    m.sample([9.0, 18.0], 96, false, 0.);
    m.sample([19.0, 23.0], 96, false, 16.);
    let f = m.frame(16., true);
    assert!(f.scale_x.is_finite() && f.scale_y.is_finite() && f.pressure.is_finite());
    if false {
        assert_eq!(f.phase, rwi_pointer::Phase::Pressed);
    }
}

#[test]
fn pointer_motion_case_10() {
    let mut m = Motion::default();
    m.sample([10.0, 20.0], 96, false, 0.);
    m.sample([20.0, 25.0], 96, true, 16.);
    let f = m.frame(16., true);
    assert!(f.scale_x.is_finite() && f.scale_y.is_finite() && f.pressure.is_finite());
    if true {
        assert_eq!(f.phase, rwi_pointer::Phase::Pressed);
    }
}

#[test]
fn pointer_motion_case_11() {
    let mut m = Motion::default();
    m.sample([11.0, 22.0], 96, false, 0.);
    m.sample([21.0, 27.0], 96, false, 16.);
    let f = m.frame(16., true);
    assert!(f.scale_x.is_finite() && f.scale_y.is_finite() && f.pressure.is_finite());
    if false {
        assert_eq!(f.phase, rwi_pointer::Phase::Pressed);
    }
}

#[test]
fn pointer_motion_invalid_sample_0() {
    let mut m = Motion::default();
    m.sample([f64::NAN, 0.0], 96, true, 0.);
    m.sample([f64::INFINITY, 0.], 96, true, 1.);
    let f = m.frame(1., true);
    assert_eq!(f, rwi_pointer::motion::Frame::idle());
}

#[test]
fn pointer_motion_invalid_sample_1() {
    let mut m = Motion::default();
    m.sample([f64::NAN, 1.0], 96, true, 0.);
    m.sample([f64::INFINITY, 0.], 96, true, 1.);
    let f = m.frame(1., true);
    assert_eq!(f, rwi_pointer::motion::Frame::idle());
}

#[test]
fn pointer_motion_invalid_sample_2() {
    let mut m = Motion::default();
    m.sample([f64::NAN, 2.0], 96, true, 0.);
    m.sample([f64::INFINITY, 0.], 96, true, 1.);
    let f = m.frame(1., true);
    assert_eq!(f, rwi_pointer::motion::Frame::idle());
}

#[test]
fn pointer_motion_invalid_sample_3() {
    let mut m = Motion::default();
    m.sample([f64::NAN, 3.0], 96, true, 0.);
    m.sample([f64::INFINITY, 0.], 96, true, 1.);
    let f = m.frame(1., true);
    assert_eq!(f, rwi_pointer::motion::Frame::idle());
}

#[test]
fn pointer_motion_invalid_sample_4() {
    let mut m = Motion::default();
    m.sample([f64::NAN, 4.0], 96, true, 0.);
    m.sample([f64::INFINITY, 0.], 96, true, 1.);
    let f = m.frame(1., true);
    assert_eq!(f, rwi_pointer::motion::Frame::idle());
}

#[test]
fn pointer_motion_invalid_sample_5() {
    let mut m = Motion::default();
    m.sample([f64::NAN, 5.0], 96, true, 0.);
    m.sample([f64::INFINITY, 0.], 96, true, 1.);
    let f = m.frame(1., true);
    assert_eq!(f, rwi_pointer::motion::Frame::idle());
}

#[test]
fn pointer_motion_invalid_sample_6() {
    let mut m = Motion::default();
    m.sample([f64::NAN, 6.0], 96, true, 0.);
    m.sample([f64::INFINITY, 0.], 96, true, 1.);
    let f = m.frame(1., true);
    assert_eq!(f, rwi_pointer::motion::Frame::idle());
}

#[test]
fn pointer_motion_invalid_sample_7() {
    let mut m = Motion::default();
    m.sample([f64::NAN, 7.0], 96, true, 0.);
    m.sample([f64::INFINITY, 0.], 96, true, 1.);
    let f = m.frame(1., true);
    assert_eq!(f, rwi_pointer::motion::Frame::idle());
}
