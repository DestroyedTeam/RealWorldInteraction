//! Pure-Rust RGB raster comparison for read-only visual change/settle waits (`RWI-PROP-20261208-004`).
use crate::Raster;
use rwi_core::{Result, fault, operation::checkpoint};

/// Summary of pixel-level change between two decoded RGB8 rasters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VisualDiff {
    pub changed_pixels: usize,
    pub total_pixels: usize,
    pub changed_ratio: f64,
    pub dimensions_changed: bool,
}

/// Compare two decoded RGB8 rasters with a per-channel tolerance (`|a - b| > tolerance`).
/// When dimensions differ, reports `dimensions_changed: true` and `changed_ratio: 1.0`.
pub fn compare_rasters(prev: &Raster, curr: &Raster, channel_tolerance: u8) -> Result<VisualDiff> {
    let curr_total = (curr.size[0] as usize).saturating_mul(curr.size[1] as usize);
    let prev_total = (prev.size[0] as usize).saturating_mul(prev.size[1] as usize);
    if curr.rgb.len() != curr_total.saturating_mul(3)
        || prev.rgb.len() != prev_total.saturating_mul(3)
    {
        return Err(fault(
            "image_buffer_mismatch",
            "Decoded RGB raster byte length does not match reported dimensions.",
        ));
    }
    if curr_total == 0 || prev_total == 0 {
        return Err(fault(
            "invalid_image_dimensions",
            "Visual comparison requires non-empty images with positive width and height.",
        ));
    }
    if prev.size != curr.size {
        let total = curr_total.max(prev_total);
        return Ok(VisualDiff {
            changed_pixels: total,
            total_pixels: total,
            changed_ratio: 1.0,
            dimensions_changed: true,
        });
    }
    let mut changed_pixels = 0usize;
    for (idx, (p, c)) in prev
        .rgb
        .chunks_exact(3)
        .zip(curr.rgb.chunks_exact(3))
        .enumerate()
    {
        if idx & 0xffff == 0 {
            checkpoint("imaging_compare_rasters")?;
        }
        if p[0].abs_diff(c[0]) > channel_tolerance
            || p[1].abs_diff(c[1]) > channel_tolerance
            || p[2].abs_diff(c[2]) > channel_tolerance
        {
            changed_pixels += 1;
        }
    }
    Ok(VisualDiff {
        changed_pixels,
        total_pixels: curr_total,
        changed_ratio: changed_pixels as f64 / curr_total as f64,
        dimensions_changed: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32, rgb: [u8; 3]) -> Raster {
        let n = (w as usize) * (h as usize);
        let mut buf = Vec::with_capacity(n * 3);
        for _ in 0..n {
            buf.extend_from_slice(&rgb);
        }
        Raster {
            size: [w, h],
            rgb: buf,
        }
    }

    #[test]
    fn compare_rasters_measures_exact_change_ratio_jitter_and_resize() {
        let base = solid(10, 10, [100, 100, 100]);
        let same = solid(10, 10, [105, 96, 108]);
        let d_same = compare_rasters(&base, &same, 8).unwrap();
        assert!(!d_same.dimensions_changed);
        assert_eq!(d_same.changed_pixels, 0);
        assert_eq!(d_same.changed_ratio, 0.0);

        let mut modified = solid(10, 10, [100, 100, 100]);
        // Mutate 5 out of 100 pixels beyond tolerance.
        for px in 0..5 {
            modified.rgb[px * 3] = 200;
        }
        let d_mod = compare_rasters(&base, &modified, 8).unwrap();
        assert!(!d_mod.dimensions_changed);
        assert_eq!(d_mod.changed_pixels, 5);
        assert_eq!(d_mod.total_pixels, 100);
        assert!((d_mod.changed_ratio - 0.05).abs() < 1e-9);

        let resized = solid(12, 10, [100, 100, 100]);
        let d_resize = compare_rasters(&base, &resized, 8).unwrap();
        assert!(d_resize.dimensions_changed);
        assert_eq!(d_resize.changed_ratio, 1.0);
    }

    #[test]
    fn compare_rasters_rejects_zero_area_images_fail_closed() {
        let empty = Raster {
            size: [0, 0],
            rgb: vec![],
        };
        let zero_w = Raster {
            size: [0, 10],
            rgb: vec![],
        };
        let valid = solid(4, 4, [10, 20, 30]);
        for (a, b) in [(&empty, &empty), (&zero_w, &valid), (&valid, &empty)] {
            let err = compare_rasters(a, b, 8).expect_err("zero-area raster must fail closed");
            assert_eq!(err.code, "invalid_image_dimensions");
        }
    }
}
