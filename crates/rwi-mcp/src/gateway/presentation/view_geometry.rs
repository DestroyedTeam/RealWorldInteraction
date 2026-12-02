//! Read-only delivered-view affine coordinate cache for multi-waypoint drag and batch geometry guards.
use rwi_core::device::DeviceResult;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub(in crate::gateway) struct ViewGeometry {
    pub(in crate::gateway) view_size: [u32; 2],
    pub(in crate::gateway) original_size: [u32; 2],
    pub(in crate::gateway) view_to_original: [f64; 6],
    pub(in crate::gateway) original_to_desktop: [f64; 6],
}

impl ViewGeometry {
    pub(in crate::gateway) fn from_mapping(mapping: &Value) -> Option<Self> {
        let view_size: [u32; 2] = serde_json::from_value(mapping.get("view_size")?.clone()).ok()?;
        let original_size: [u32; 2] =
            serde_json::from_value(mapping.get("original_size")?.clone()).ok()?;
        let view_to_original: [f64; 6] =
            serde_json::from_value(mapping.get("view_to_original")?.clone()).ok()?;
        let original_to_desktop: [f64; 6] =
            serde_json::from_value(mapping.get("original_to_desktop")?.clone()).ok()?;
        if view_size.contains(&0)
            || original_size.contains(&0)
            || !view_to_original.iter().all(|v| v.is_finite())
            || !original_to_desktop.iter().all(|v| v.is_finite())
        {
            return None;
        }
        Some(Self {
            view_size,
            original_size,
            view_to_original,
            original_to_desktop,
        })
    }

    pub(in crate::gateway) fn original_point(&self, p: [f64; 2]) -> Result<[f64; 2], DeviceResult> {
        if !p.iter().all(|v| v.is_finite())
            || p[0] < 0.0
            || p[1] < 0.0
            || p[0] >= f64::from(self.view_size[0])
            || p[1] >= f64::from(self.view_size[1])
        {
            return Err(DeviceResult::error(
                "outside_view",
                "Use coordinates in this exact image view.",
            ));
        }
        let m = self.view_to_original;
        let q = [
            m[0] * p[0] + m[2] * p[1] + m[4],
            m[1] * p[0] + m[3] * p[1] + m[5],
        ];
        if !q.iter().all(|v| v.is_finite())
            || q[0] < 0.0
            || q[1] < 0.0
            || q[0] >= f64::from(self.original_size[0])
            || q[1] >= f64::from(self.original_size[1])
        {
            return Err(DeviceResult::error(
                "outside_frame",
                "Mapped point exceeds the original frame.",
            ));
        }
        Ok(q)
    }

    pub(in crate::gateway) fn desktop_point(&self, p: [f64; 2]) -> Result<[f64; 2], DeviceResult> {
        let [ox, oy] = self.original_point(p)?;
        let [a, b, c, d, e, f] = self.original_to_desktop;
        let desktop = [a * ox + c * oy + e, b * ox + d * oy + f];
        if !desktop.iter().all(|v| v.is_finite()) {
            return Err(DeviceResult::error(
                "invalid_transform",
                "Mapped desktop point is not finite.",
            ));
        }
        Ok(desktop)
    }

    pub(in crate::gateway) fn matches_scene(&self, scene: &Value) -> bool {
        let Ok(size) = serde_json::from_value::<[u32; 2]>(scene["image_size"].clone()) else {
            return false;
        };
        let Ok(transform) = serde_json::from_value::<[f64; 6]>(scene["pixel_to_desktop"].clone())
        else {
            return false;
        };
        size == self.original_size
            && transform
                .iter()
                .zip(self.original_to_desktop.iter())
                .all(|(a, b)| a.is_finite() && (a - b).abs() < 1e-4)
    }
}
