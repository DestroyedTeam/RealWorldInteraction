//! Visible-row pruning for macOS `AXTable` / `AXOutline` containers (PROP-006).
//!
//! Large tables/lists (Finder, Notes, Mail, Xcode) can expose hundreds or
//! thousands of offscreen `AXRow` children via `AXChildren`, exhausting the
//! 256-child array budget and 512-node walk budget before visible rows or
//! sibling toolbars are seen. Reading `AXVisibleRows` + structural columns/
//! header while querying `AXRows` length via `CFArrayGetCount` keeps visible
//! rows grounded and honestly records `offscreen_rows_omitted` (`complete: false`).
use super::*;

pub(super) struct TableChildren {
    pub children: Vec<Cf>,
    pub offscreen_rows_omitted: usize,
}

pub(super) fn is_virtual_row_container(role: Option<&str>) -> bool {
    matches!(role, Some("AXTable" | "AXOutline"))
}

pub(super) fn compute_offscreen_omitted(
    total_rows: Option<usize>,
    total_children: Option<usize>,
    visible_rows: usize,
    structural_children: usize,
) -> usize {
    if let Some(rows) = total_rows {
        rows.saturating_sub(visible_rows)
    } else if let Some(children) = total_children {
        children.saturating_sub(visible_rows.saturating_add(structural_children))
    } else {
        0
    }
}

/// Attempt visible-row child selection for `AXTable` / `AXOutline`.
/// Returns `None` for non-table roles or when `AXVisibleRows` is absent/empty,
/// allowing the caller to fall back cleanly to ordinary `AXChildren`.
pub(super) fn read_table_or_outline_children(
    node: &Cf,
    role: Option<&str>,
) -> Option<TableChildren> {
    if !is_virtual_row_container(role) {
        return None;
    }
    let visible_val = node.attr("AXVisibleRows").ok()?;
    let visible_rows = unsafe { ffi::array(visible_val.0, 256) }.ok()?;
    if visible_rows.is_empty() {
        return None;
    }
    let visible_count = visible_rows.len();
    let total_rows = node.attr("AXRows").ok().and_then(|v| v.array_len().ok());
    let total_children = if total_rows.is_none() {
        node.attr("AXChildren")
            .ok()
            .and_then(|v| v.array_len().ok())
    } else {
        None
    };

    // Preserve non-row structural children (header + columns) without forcing
    // materialization of a >256-entry `AXChildren` array.
    let mut structural: Vec<Cf> = Vec::new();
    if let Ok(header) = node.attr("AXHeader") {
        structural.push(header);
    }
    if let Ok(cols_val) = node.attr("AXColumns")
        && let Ok(cols) = unsafe { ffi::array(cols_val.0, 256) }
    {
        structural.extend(cols);
    }

    let mut children = visible_rows;
    let mut structural_added = 0usize;
    for item in structural {
        if children.len() >= 256 {
            break;
        }
        let dup = children
            .iter()
            .any(|existing| unsafe { ffi::CFEqual(existing.0, item.0) != 0 });
        if !dup {
            children.push(item);
            structural_added += 1;
        }
    }

    let offscreen_rows_omitted =
        compute_offscreen_omitted(total_rows, total_children, visible_count, structural_added);
    Some(TableChildren {
        children,
        offscreen_rows_omitted,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_foundation::base::TCFType;
    use core_foundation::string::CFString;

    #[test]
    fn virtual_row_container_role_and_omitted_count_math() {
        assert!(is_virtual_row_container(Some("AXTable")));
        assert!(is_virtual_row_container(Some("AXOutline")));
        assert!(!is_virtual_row_container(Some("AXGroup")));
        assert!(!is_virtual_row_container(None));

        // 500-row virtualized table with 12 visible rows and 4 structural columns.
        assert_eq!(compute_offscreen_omitted(Some(500), None, 12, 4), 488);
        // When all rows are visible, zero rows are omitted.
        assert_eq!(compute_offscreen_omitted(Some(12), None, 12, 4), 0);
        // Fallback to AXChildren count when AXRows is absent.
        assert_eq!(compute_offscreen_omitted(None, Some(504), 12, 4), 488);
        assert_eq!(compute_offscreen_omitted(None, Some(16), 12, 4), 0);
        assert_eq!(compute_offscreen_omitted(None, None, 12, 4), 0);
    }

    #[test]
    fn cf_array_len_reads_500_element_array_without_hitting_256_item_budget() {
        let items: Vec<CFString> = (0..500)
            .map(|i| CFString::new(&format!("row-{i}")))
            .collect();
        let array = core_foundation::array::CFArray::from_CFTypes(&items);
        let cf = unsafe {
            ffi::Cf::owned(ffi::CFRetain(array.as_concrete_TypeRef().cast()))
                .expect("valid CFArray")
        };
        assert_eq!(cf.array_len().expect("500-item length"), 500);
        let Err(err) = (unsafe { ffi::array(cf.0, 256) }) else {
            panic!("expected native_array_budget for 500-item CFArray");
        };
        assert_eq!(err.code, "native_array_budget");
    }
}
