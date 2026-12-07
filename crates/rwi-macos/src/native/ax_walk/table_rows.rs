//! Visible-row pruning for macOS `AXTable` / `AXOutline` containers (PROP-006).
//!
//! Large tables/lists (Finder, Notes, Mail, Xcode) can expose hundreds or
//! thousands of offscreen `AXRow` children via `AXChildren`, exhausting the
//! 256-child array budget and 512-node walk budget before visible rows or
//! sibling toolbars are seen. Reading `AXVisibleRows` + structural columns/
//! header while querying `AXRows` length via `CFArrayGetCount` keeps visible
//! rows grounded and honestly records `offscreen_rows_omitted` and any
//! `dropped_children` past the 256-item cap (`complete: false`).
use super::*;

pub(super) const TABLE_CHILDREN_CAP: usize = 256;

pub(super) struct TableChildren {
    pub children: Vec<Cf>,
    pub offscreen_rows_omitted: usize,
    pub dropped_children: usize,
    pub read_errors: usize,
}

/// Distinguish normal AX attribute absence (`-25205`/`-25212`) from genuine AX
/// read failures (e.g. `-25204` timeout) so partial reads fail closed honestly.
pub(super) fn classify_attr_result<T>(
    res: Result<T>,
    attr: &str,
    read_errors: &mut usize,
) -> Option<T> {
    match res {
        Ok(v) => Some(v),
        Err(ref err) if ffi::attribute_is_absent(err, attr) => None,
        Err(_) => {
            *read_errors += 1;
            None
        }
    }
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

/// Merge visible rows with structural children (`AXHeader`, `AXColumns`) up to `cap`,
/// deduplicating by `same` and honestly counting every unique child dropped by `cap`.
pub(super) fn merge_table_children<T, F>(
    visible_rows: Vec<T>,
    structural: Vec<T>,
    cap: usize,
    mut same: F,
) -> (Vec<T>, usize, usize)
where
    F: FnMut(&T, &T) -> bool,
{
    let mut children = visible_rows;
    let mut structural_added = 0usize;
    let mut dropped_children = 0usize;
    if children.len() > cap {
        dropped_children += children.len() - cap;
        children.truncate(cap);
    }
    let mut dropped_unique: Vec<T> = Vec::new();
    for item in structural {
        let dup = children.iter().any(|existing| same(existing, &item))
            || dropped_unique.iter().any(|existing| same(existing, &item));
        if dup {
            continue;
        }
        if children.len() < cap {
            children.push(item);
            structural_added += 1;
        } else {
            dropped_unique.push(item);
            dropped_children += 1;
        }
    }
    (children, structural_added, dropped_children)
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
    let visible_rows = unsafe { ffi::array(visible_val.0, TABLE_CHILDREN_CAP) }.ok()?;
    if visible_rows.is_empty() {
        return None;
    }
    let visible_count = visible_rows.len();
    let mut read_errors = 0usize;
    let total_rows = classify_attr_result(node.attr("AXRows"), "AXRows", &mut read_errors)
        .and_then(|v| match v.array_len() {
            Ok(n) => Some(n),
            Err(_) => {
                read_errors += 1;
                None
            }
        });
    let total_children = if total_rows.is_none() {
        classify_attr_result(node.attr("AXChildren"), "AXChildren", &mut read_errors).and_then(
            |v| match v.array_len() {
                Ok(n) => Some(n),
                Err(_) => {
                    read_errors += 1;
                    None
                }
            },
        )
    } else {
        None
    };

    // Preserve non-row structural children (header + columns) without forcing
    // materialization of a >256-entry `AXChildren` array.
    let mut structural: Vec<Cf> = Vec::new();
    let mut dropped_children = 0usize;
    if let Some(header) = classify_attr_result(node.attr("AXHeader"), "AXHeader", &mut read_errors)
    {
        structural.push(header);
    }
    if let Some(cols_val) =
        classify_attr_result(node.attr("AXColumns"), "AXColumns", &mut read_errors)
    {
        match unsafe { ffi::array(cols_val.0, TABLE_CHILDREN_CAP) } {
            Ok(cols) => structural.extend(cols),
            Err(_) => {
                // `AXColumns` exceeded 256 items or failed to materialize: account
                // honestly so the walk never falsely reports `complete: true`.
                dropped_children += cols_val.array_len().unwrap_or(1).max(1);
            }
        }
    }

    let (children, structural_added, merge_dropped) = merge_table_children(
        visible_rows,
        structural,
        TABLE_CHILDREN_CAP,
        |existing, item| unsafe { ffi::CFEqual(existing.0, item.0) != 0 },
    );
    dropped_children += merge_dropped;

    let offscreen_rows_omitted =
        compute_offscreen_omitted(total_rows, total_children, visible_count, structural_added);
    Some(TableChildren {
        children,
        offscreen_rows_omitted,
        dropped_children,
        read_errors,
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
    fn merge_table_children_counts_structural_items_dropped_past_cap_without_double_counting_dups()
    {
        let visible: Vec<usize> = (0..255).collect();
        // 1 duplicate of visible row 0, 1 fits at slot 255 (1000), 4 unique overflow (1001..=1004),
        // plus 1 duplicate of an already-dropped structural item (1002).
        let structural = vec![0, 1000, 1001, 1002, 1002, 1003, 1004];
        let (merged, added, dropped) =
            merge_table_children(visible, structural, TABLE_CHILDREN_CAP, |a, b| a == b);
        assert_eq!(merged.len(), TABLE_CHILDREN_CAP);
        assert_eq!(added, 1);
        assert_eq!(dropped, 4);
        assert_eq!(merged[255], 1000);

        // Even with zero offscreen rows, dropped structural children must force `complete: false`.
        let mut cov = coverage::Coverage::default();
        cov.dropped_queue_nodes += dropped;
        let evidence = cov.evidence(0);
        assert_eq!(evidence["complete"], false);
        assert_eq!(evidence["dropped_queue_nodes"], 4);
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
        let Err(err) = (unsafe { ffi::array(cf.0, TABLE_CHILDREN_CAP) }) else {
            panic!("expected native_array_budget for 500-item CFArray");
        };
        assert_eq!(err.code, "native_array_budget");
    }

    #[test]
    fn classify_attr_result_counts_real_ax_errors_but_not_normal_absence() {
        let mut errors = 0usize;
        let mut absent = rwi_core::fault("ax_attribute_unavailable", "unsupported");
        absent.diagnostic = Some(Box::new(serde_json::json!({
            "api": "AXUIElementCopyAttributeValue",
            "attribute": "AXHeader",
            "ax_error": -25205
        })));
        assert!(classify_attr_result::<()>(Err(absent), "AXHeader", &mut errors).is_none());
        assert_eq!(errors, 0);

        let mut timeout = rwi_core::fault("ax_attribute_unavailable", "cannot complete");
        timeout.diagnostic = Some(Box::new(serde_json::json!({
            "api": "AXUIElementCopyAttributeValue",
            "attribute": "AXRows",
            "ax_error": -25204
        })));
        assert!(classify_attr_result::<()>(Err(timeout), "AXRows", &mut errors).is_none());
        assert_eq!(errors, 1);
    }
}
