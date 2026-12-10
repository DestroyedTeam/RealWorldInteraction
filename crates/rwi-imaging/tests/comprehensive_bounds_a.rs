//! Offline image dimensions, encoding and coordinate-view contract matrix.
use rwi_imaging::{Rect, decode_original, encode_rgb, view};

#[test]
fn imaging_rect_case_0() {
    let r = Rect {
        x: 0,
        y: 0,
        width: 1,
        height: 1,
    };
    assert!(r.checked().is_ok());
}

#[test]
fn imaging_rect_case_1() {
    let r = Rect {
        x: 0,
        y: 0,
        width: 64,
        height: 64,
    };
    assert!(r.checked().is_ok());
}

#[test]
fn imaging_rect_case_2() {
    let r = Rect {
        x: -10,
        y: -20,
        width: 10,
        height: 20,
    };
    assert!(r.checked().is_ok());
}

#[test]
fn imaging_rect_case_3() {
    let r = Rect {
        x: 2147483647,
        y: 0,
        width: 1,
        height: 1,
    };
    assert!(r.checked().is_err());
}

#[test]
fn imaging_rect_case_4() {
    let r = Rect {
        x: 2147483647,
        y: 0,
        width: 2,
        height: 1,
    };
    assert!(r.checked().is_err());
}

#[test]
fn imaging_rect_case_5() {
    let r = Rect {
        x: 0,
        y: 2147483647,
        width: 1,
        height: 2,
    };
    assert!(r.checked().is_err());
}

#[test]
fn imaging_rect_case_6() {
    let r = Rect {
        x: 0,
        y: 0,
        width: 0,
        height: 1,
    };
    assert!(r.checked().is_err());
}

#[test]
fn imaging_rect_case_7() {
    let r = Rect {
        x: 0,
        y: 0,
        width: 1,
        height: 0,
    };
    assert!(r.checked().is_err());
}

#[test]
fn imaging_rect_case_8() {
    let r = Rect {
        x: 0,
        y: 0,
        width: 4000,
        height: 4000,
    };
    assert!(r.checked().is_ok());
}

#[test]
fn imaging_rect_case_9() {
    let r = Rect {
        x: 0,
        y: 0,
        width: 4001,
        height: 4000,
    };
    assert!(r.checked().is_err());
}

#[test]
fn imaging_rect_case_10() {
    let r = Rect {
        x: 0,
        y: 0,
        width: 1,
        height: 16000000,
    };
    assert!(r.checked().is_ok());
}

#[test]
fn imaging_rect_case_11() {
    let r = Rect {
        x: 0,
        y: 0,
        width: 1,
        height: 16000001,
    };
    assert!(r.checked().is_err());
}

#[test]
fn imaging_contains_case_0() {
    let outer = Rect {
        x: 0,
        y: 0,
        width: 10,
        height: 10,
    };
    let inner = Rect {
        x: 1,
        y: 1,
        width: 2,
        height: 2,
    };
    assert!(outer.contains(inner));
}

#[test]
fn imaging_contains_case_1() {
    let outer = Rect {
        x: 0,
        y: 0,
        width: 10,
        height: 10,
    };
    let inner = Rect {
        x: 0,
        y: 0,
        width: 10,
        height: 10,
    };
    assert!(outer.contains(inner));
}

#[test]
fn imaging_contains_case_2() {
    let outer = Rect {
        x: 0,
        y: 0,
        width: 10,
        height: 10,
    };
    let inner = Rect {
        x: 9,
        y: 9,
        width: 1,
        height: 1,
    };
    assert!(outer.contains(inner));
}

#[test]
fn imaging_contains_case_3() {
    let outer = Rect {
        x: 0,
        y: 0,
        width: 10,
        height: 10,
    };
    let inner = Rect {
        x: 10,
        y: 10,
        width: 1,
        height: 1,
    };
    assert!(!outer.contains(inner));
}

#[test]
fn imaging_contains_case_4() {
    let outer = Rect {
        x: 0,
        y: 0,
        width: 10,
        height: 10,
    };
    let inner = Rect {
        x: -1,
        y: 0,
        width: 2,
        height: 2,
    };
    assert!(!outer.contains(inner));
}

#[test]
fn imaging_contains_case_5() {
    let outer = Rect {
        x: -5,
        y: -5,
        width: 10,
        height: 10,
    };
    let inner = Rect {
        x: -4,
        y: -4,
        width: 2,
        height: 2,
    };
    assert!(outer.contains(inner));
}

#[test]
fn imaging_contains_case_6() {
    let outer = Rect {
        x: -5,
        y: -5,
        width: 10,
        height: 10,
    };
    let inner = Rect {
        x: 0,
        y: 0,
        width: 6,
        height: 6,
    };
    assert!(!outer.contains(inner));
}

#[test]
fn imaging_contains_case_7() {
    let outer = Rect {
        x: 0,
        y: 0,
        width: 10,
        height: 10,
    };
    let inner = Rect {
        x: 1,
        y: 1,
        width: 0,
        height: 1,
    };
    assert!(outer.contains(inner));
}

#[test]
fn imaging_encode_case_0() {
    let rgb = vec![1, 2, 3];
    let out = encode_rgb([1, 1], &rgb);
    assert!(out.is_ok());
    if let Ok(png) = out {
        assert!(decode_original(&png).is_ok());
    }
}

#[test]
fn imaging_encode_case_1() {
    let rgb = vec![1, 2, 3, 4, 5, 6];
    let out = encode_rgb([2, 1], &rgb);
    assert!(out.is_ok());
    if let Ok(png) = out {
        assert!(decode_original(&png).is_ok());
    }
}

#[test]
fn imaging_encode_case_2() {
    let rgb = vec![1, 2, 3, 4, 5, 6];
    let out = encode_rgb([1, 2], &rgb);
    assert!(out.is_ok());
    if let Ok(png) = out {
        assert!(decode_original(&png).is_ok());
    }
}

#[test]
fn imaging_encode_case_3() {
    let rgb = vec![];
    let out = encode_rgb([1, 1], &rgb);
    assert!(out.is_err());
    if let Ok(png) = out {
        assert!(decode_original(&png).is_ok());
    }
}

#[test]
fn imaging_encode_case_4() {
    let rgb = vec![0, 0, 0];
    let out = encode_rgb([2, 2], &rgb);
    assert!(out.is_err());
    if let Ok(png) = out {
        assert!(decode_original(&png).is_ok());
    }
}

#[test]
fn imaging_encode_case_5() {
    let rgb = vec![];
    let out = encode_rgb([0, 1], &rgb);
    assert!(out.is_err());
    if let Ok(png) = out {
        assert!(decode_original(&png).is_ok());
    }
}

#[test]
fn imaging_encode_case_6() {
    let rgb = vec![];
    let out = encode_rgb([1, 0], &rgb);
    assert!(out.is_err());
    if let Ok(png) = out {
        assert!(decode_original(&png).is_ok());
    }
}

#[test]
fn imaging_encode_case_7() {
    let rgb = vec![0, 0, 0, 0, 0, 0, 0, 0, 0];
    let out = encode_rgb([3, 1], &rgb);
    assert!(out.is_ok());
    if let Ok(png) = out {
        assert!(decode_original(&png).is_ok());
    }
}

#[test]
fn imaging_encode_case_8() {
    let rgb = vec![
        255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
        255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
        255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    ];
    let out = encode_rgb([4, 4], &rgb);
    assert!(out.is_ok());
    if let Ok(png) = out {
        assert!(decode_original(&png).is_ok());
    }
}

#[test]
fn imaging_encode_case_9() {
    let rgb = vec![
        255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
        255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
        255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    ];
    let out = encode_rgb([4, 4], &rgb);
    assert!(out.is_err());
    if let Ok(png) = out {
        assert!(decode_original(&png).is_ok());
    }
}

#[test]
fn imaging_decode_bad_case_0() {
    assert!(decode_original("".as_bytes()).is_err());
}

#[test]
fn imaging_decode_bad_case_1() {
    assert!(decode_original("not-png".as_bytes()).is_err());
}

#[test]
fn imaging_decode_bad_case_2() {
    assert!(decode_original("PNG".as_bytes()).is_err());
}

#[test]
fn imaging_decode_bad_case_3() {
    assert!(decode_original("{}".as_bytes()).is_err());
}

#[test]
fn imaging_decode_bad_case_4() {
    assert!(decode_original("PNG\n".as_bytes()).is_err());
}

#[test]
fn imaging_decode_bad_case_5() {
    assert!(decode_original("corrupted-png-data".as_bytes()).is_err());
}

#[test]
fn imaging_decode_bad_case_6() {
    assert!(decode_original("definitely-invalid".as_bytes()).is_err());
}

fn sample_png() -> Vec<u8> {
    encode_rgb([2, 2], &[255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255]).unwrap()
}

#[test]
fn imaging_view_edge_case_0() {
    let out = view(&sample_png(), None, 64, None);
    assert!(out.is_ok());
    if let Ok((png, m)) = out {
        assert!(!png.is_empty());
        assert_eq!(m.original_size, [2, 2]);
    }
}

#[test]
fn imaging_view_edge_case_1() {
    let out = view(&sample_png(), None, 65, None);
    assert!(out.is_ok());
    if let Ok((png, m)) = out {
        assert!(!png.is_empty());
        assert_eq!(m.original_size, [2, 2]);
    }
}

#[test]
fn imaging_view_edge_case_2() {
    let out = view(&sample_png(), None, 2048, None);
    assert!(out.is_ok());
    if let Ok((png, m)) = out {
        assert!(!png.is_empty());
        assert_eq!(m.original_size, [2, 2]);
    }
}

#[test]
fn imaging_view_edge_case_3() {
    let out = view(&sample_png(), None, 63, None);
    assert!(out.is_err());
    if let Ok((png, m)) = out {
        assert!(!png.is_empty());
        assert_eq!(m.original_size, [2, 2]);
    }
}

#[test]
fn imaging_view_edge_case_4() {
    let out = view(&sample_png(), None, 2049, None);
    assert!(out.is_err());
    if let Ok((png, m)) = out {
        assert!(!png.is_empty());
        assert_eq!(m.original_size, [2, 2]);
    }
}

#[test]
fn imaging_view_edge_case_5() {
    let out = view(&sample_png(), None, 0, None);
    assert!(out.is_err());
    if let Ok((png, m)) = out {
        assert!(!png.is_empty());
        assert_eq!(m.original_size, [2, 2]);
    }
}

#[test]
fn imaging_view_edge_case_6() {
    let out = view(&sample_png(), None, 100, None);
    assert!(out.is_ok());
    if let Ok((png, m)) = out {
        assert!(!png.is_empty());
        assert_eq!(m.original_size, [2, 2]);
    }
}

#[test]
fn imaging_view_edge_case_7() {
    let out = view(&sample_png(), None, 512, None);
    assert!(out.is_ok());
    if let Ok((png, m)) = out {
        assert!(!png.is_empty());
        assert_eq!(m.original_size, [2, 2]);
    }
}
