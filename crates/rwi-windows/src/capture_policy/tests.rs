use super::*;

#[test]
fn black_frame_guard_flags_all_black_and_accepts_ui_content() {
    let black = vec![0u8; 64 * 64 * 3];
    assert!(is_mostly_black_rgb([64, 64], &black));
    let mut mostly_black_with_ui = vec![0u8; 64 * 64 * 3];
    for px in 0..200 {
        mostly_black_with_ui[px * 3] = 240;
        mostly_black_with_ui[px * 3 + 1] = 240;
        mostly_black_with_ui[px * 3 + 2] = 240;
    }
    assert!(!is_mostly_black_rgb([64, 64], &mostly_black_with_ui));
    // Tiny 4x4 images are never falsely flagged.
    assert!(!is_mostly_black_rgb([4, 4], &[0u8; 4 * 4 * 3]));
}

#[test]
fn crop_bgra_aligns_dwm_frame_inside_window_rect() {
    let win = Rect {
        x: 100,
        y: 50,
        width: 4,
        height: 4,
    };
    let dwm = Rect {
        x: 101,
        y: 51,
        width: 2,
        height: 2,
    };
    let mut bgra = vec![0u8; 4 * 4 * 4];
    // Pixel (1,1) in 4x4 window = index 5 -> BGRA (10, 20, 30, 255) -> RGB (30, 20, 10)
    let idx = 5 * 4;
    bgra[idx..idx + 4].copy_from_slice(&[10, 20, 30, 255]);
    let rgb = crop_bgra_window_to_rgb(win, dwm, &bgra).unwrap();
    assert_eq!(&rgb[..3], &[30, 20, 10]);
    assert_eq!(rgb.len(), 2 * 2 * 3);
}

#[test]
fn occlusion_probe_points_lie_strictly_inside_rect() {
    let r = Rect {
        x: -500,
        y: 100,
        width: 400,
        height: 300,
    };
    let pts = occlusion_probe_points(r);
    assert_eq!(pts.len(), 5);
    for [x, y] in pts {
        assert!(x >= f64::from(r.x) && x < f64::from(r.x) + f64::from(r.width));
        assert!(y >= f64::from(r.y) && y < f64::from(r.y) + f64::from(r.height));
    }
}

#[test]
fn centered_origin_places_window_inside_display_and_rejects_oversize() {
    let display = Rect {
        x: -1920,
        y: 0,
        width: 1920,
        height: 1080,
    };
    let win = Rect {
        x: 100,
        y: 100,
        width: 800,
        height: 600,
    };
    assert_eq!(
        centered_origin_in_display(display, win).unwrap(),
        [-1360, 240]
    );
    let oversize = Rect {
        x: 0,
        y: 0,
        width: 2560,
        height: 600,
    };
    assert_eq!(
        centered_origin_in_display(display, oversize)
            .unwrap_err()
            .code,
        "window_exceeds_display"
    );
}

#[test]
fn dpi_virtualized_detection_and_scale_crop_cover_hidpi_legacy_windows() {
    // DPI-unaware (0) at 96 DPI on a 192 DPI (200%) monitor is virtualized.
    assert!(is_dpi_virtualized_window(0, 96, 192));
    // System-aware (1) on mismatched monitor DPI is virtualized.
    assert!(is_dpi_virtualized_window(1, 96, 144));
    // Same DPI (100% display) or Per-Monitor-Aware (2) is not virtualized.
    assert!(!is_dpi_virtualized_window(0, 96, 96));
    assert!(!is_dpi_virtualized_window(2, 192, 192));
    assert!(!is_dpi_virtualized_window(2, 96, 192));
    assert!(!is_dpi_virtualized_window(0, 0, 192));

    // 2x2 logical BGRA upscaled into 4x4 physical window and cropped to bottom-right 2x2.
    let mut bgra = vec![0u8; 2 * 2 * 4];
    // Logical pixel (1,1) = index 3 -> BGRA (11, 22, 33, 255) -> RGB (33, 22, 11)
    bgra[12..16].copy_from_slice(&[11, 22, 33, 255]);
    let win = Rect {
        x: 10,
        y: 20,
        width: 4,
        height: 4,
    };
    let crop = Rect {
        x: 12,
        y: 22,
        width: 2,
        height: 2,
    };
    let rgb = scale_and_crop_bgra_to_rgb([2, 2], win, crop, &bgra).unwrap();
    assert_eq!(rgb.len(), 2 * 2 * 3);
    assert_eq!(&rgb[..3], &[33, 22, 11]);
    assert_eq!(&rgb[9..12], &[33, 22, 11]);
}

#[test]
fn maximized_dwm_border_overhang_clamps_to_owning_monitor_while_non_maximized_and_spanning_fail() {
    let primary = Rect {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    let secondary = Rect {
        x: 1920,
        y: 0,
        width: 2560,
        height: 1440,
    };
    // Exact BUG-WINPHYS-01 repro: 125% DPI maximized 360ChromeX.exe on 1920x1080.
    let winphys_repro = Rect {
        x: -9,
        y: -9,
        width: 1938,
        height: 1038,
    };
    let (idx, clamped) =
        resolve_single_monitor_capture_rect(winphys_repro, true, &[primary]).unwrap();
    assert_eq!(idx, 0);
    assert_eq!(
        clamped,
        Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1029,
        }
    );
    assert!(primary.contains(clamped));
    assert!(winphys_repro.contains(clamped));

    // Same overhang on a non-maximized window MUST still fail closed.
    assert!(resolve_single_monitor_capture_rect(winphys_repro, false, &[primary]).is_none());

    // Multi-monitor maximized window on secondary monitor with 9px border bleeding onto primary.
    let sec_max = Rect {
        x: 1911,
        y: -9,
        width: 2578,
        height: 1408,
    };
    let (sec_idx, sec_clamped) =
        resolve_single_monitor_capture_rect(sec_max, true, &[primary, secondary]).unwrap();
    assert_eq!(sec_idx, 1);
    assert_eq!(
        sec_clamped,
        Rect {
            x: 1920,
            y: 0,
            width: 2560,
            height: 1399,
        }
    );

    // Overhang > MAX_MAXIMIZED_BORDER_OVERHANG_PX (33px) or genuine spanning MUST fail closed.
    let too_wide = Rect {
        x: -33,
        y: 0,
        width: 1986,
        height: 1040,
    };
    assert!(resolve_single_monitor_capture_rect(too_wide, true, &[primary]).is_none());
    let spanning = Rect {
        x: 0,
        y: 0,
        width: 3000,
        height: 1040,
    };
    assert!(resolve_single_monitor_capture_rect(spanning, true, &[primary, secondary]).is_none());
    // Small window (<50% monitor width/height) with WS_MAXIMIZE overhanging an edge MUST fail closed.
    let small_ws_max = Rect {
        x: -9,
        y: 100,
        width: 400,
        height: 300,
    };
    assert!(resolve_single_monitor_capture_rect(small_ws_max, true, &[primary]).is_none());
    assert!(resolve_single_monitor_capture_rect(winphys_repro, true, &[]).is_none());
}

#[test]
fn wgc_dpi_virtualized_conversion_scales_cross_dpi_secondary_and_partial_roi() {
    // 1) System-DPI 144 window on 96-DPI secondary monitor: logical WGC texture (6x6)
    // is LARGER than physical window/crop (4x4); dpi_virtualized=true must scale down
    // rather than taking an unscaled top-left 4x4 crop.
    let mut big_tex = vec![0u8; 6 * 6 * 4];
    // Logical pixel (4,4) -> BGRA (9, 88, 77, 255) -> RGB (77, 88, 9).
    // For 4x4 physical -> 6x6 logical, physical (3,3) maps via (3*6)/4 = 4.
    // An unscaled 4x4 top-left crop would only ever read logical pixels 0..4,
    // never reaching (4,4)!
    let idx44 = (4 * 6 + 4) * 4;
    big_tex[idx44..idx44 + 4].copy_from_slice(&[9, 88, 77, 255]);
    let phys_win = Rect {
        x: 1920,
        y: 0,
        width: 4,
        height: 4,
    };
    let rgb_scaled = convert_or_crop_wgc_bgra_with_policy(
        phys_win,
        Some(phys_win),
        Some(phys_win),
        phys_win,
        6,
        6,
        true,
        &big_tex,
    )
    .unwrap();
    assert_eq!(rgb_scaled.len(), 4 * 4 * 3);
    assert_eq!(&rgb_scaled[(3 * 4 + 3) * 3..], &[77, 88, 9]);

    // 2) High-DPI virtualized window (physical 8x8, WGC logical 4x4) with partial 2x2 ROI at bottom-right (6,6):
    // tex_w (4) >= crop_rect.width (2), so without dpi_virtualized it would crop unscaled;
    // with dpi_virtualized=true it must map physical (6,6)->logical (3,3).
    let mut logical_tex = vec![0u8; 4 * 4 * 4];
    let l_idx = (3 * 4 + 3) * 4;
    logical_tex[l_idx..l_idx + 4].copy_from_slice(&[11, 22, 33, 255]);
    let hi_win = Rect {
        x: 100,
        y: 200,
        width: 8,
        height: 8,
    };
    let roi = Rect {
        x: 106,
        y: 206,
        width: 2,
        height: 2,
    };
    let roi_rgb = convert_or_crop_wgc_bgra_with_policy(
        hi_win,
        Some(hi_win),
        Some(hi_win),
        roi,
        4,
        4,
        true,
        &logical_tex,
    )
    .unwrap();
    assert_eq!(roi_rgb.len(), 2 * 2 * 3);
    assert_eq!(&roi_rgb[..3], &[33, 22, 11]);
}

#[test]
fn maximized_overhang_wgc_full_frame_and_partial_roi_match_pixel_for_pixel() {
    // Maximized window overhanging by 9px on left/top/right/bottom -> clamped to (0,0,16,12).
    let raw_win = Rect {
        x: -9,
        y: -9,
        width: 34,
        height: 21,
    };
    let clamped = Rect {
        x: 0,
        y: 0,
        width: 16,
        height: 12,
    };
    let roi = Rect {
        x: 4,
        y: 3,
        width: 6,
        height: 5,
    };

    let slice_from_full = |full: &[u8]| -> Vec<u8> {
        let mut out = Vec::with_capacity((roi.width * roi.height * 3) as usize);
        for row in 0..roi.height as usize {
            let y = (roi.y - clamped.y) as usize + row;
            let x = (roi.x - clamped.x) as usize;
            let off = (y * clamped.width as usize + x) * 3;
            out.extend_from_slice(&full[off..off + roi.width as usize * 3]);
        }
        out
    };

    // Case 1: WGC texture equals the clamped monitor-visible dimensions (16x12).
    let mut clamped_tex = vec![0u8; (clamped.width * clamped.height * 4) as usize];
    for y in 0..clamped.height as usize {
        for x in 0..clamped.width as usize {
            let idx = (y * clamped.width as usize + x) * 4;
            clamped_tex[idx] = (x * 13) as u8;
            clamped_tex[idx + 1] = (y * 17) as u8;
            clamped_tex[idx + 2] = ((x + y) * 7) as u8;
            clamped_tex[idx + 3] = 255;
        }
    }
    let full_clamped = convert_or_crop_wgc_bgra_with_policy(
        raw_win,
        Some(raw_win),
        Some(clamped),
        clamped,
        clamped.width,
        clamped.height,
        false,
        &clamped_tex,
    )
    .unwrap();
    let roi_clamped = convert_or_crop_wgc_bgra_with_policy(
        raw_win,
        Some(raw_win),
        Some(clamped),
        roi,
        clamped.width,
        clamped.height,
        false,
        &clamped_tex,
    )
    .unwrap();
    assert_eq!(roi_clamped, slice_from_full(&full_clamped));

    // Case 2: WGC texture equals the full unclamped DWM dimensions (34x21).
    let mut full_dwm_tex = vec![0u8; (raw_win.width * raw_win.height * 4) as usize];
    for y in 0..raw_win.height as usize {
        for x in 0..raw_win.width as usize {
            let idx = (y * raw_win.width as usize + x) * 4;
            full_dwm_tex[idx] = (x * 5) as u8;
            full_dwm_tex[idx + 1] = (y * 11) as u8;
            full_dwm_tex[idx + 2] = ((x * 3 + y) % 251) as u8;
            full_dwm_tex[idx + 3] = 255;
        }
    }
    let full_unclamped = convert_or_crop_wgc_bgra_with_policy(
        raw_win,
        Some(raw_win),
        Some(clamped),
        clamped,
        raw_win.width,
        raw_win.height,
        false,
        &full_dwm_tex,
    )
    .unwrap();
    let roi_unclamped = convert_or_crop_wgc_bgra_with_policy(
        raw_win,
        Some(raw_win),
        Some(clamped),
        roi,
        raw_win.width,
        raw_win.height,
        false,
        &full_dwm_tex,
    )
    .unwrap();
    assert_eq!(roi_unclamped, slice_from_full(&full_unclamped));
}
