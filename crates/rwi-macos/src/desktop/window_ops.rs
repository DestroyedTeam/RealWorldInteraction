//! Desktop-level window placement, resize, and state management helpers.
use super::*;

impl NativeMacDesktop {
    pub(super) fn move_window_op(
        &mut self,
        reference: &Resolved,
        display: &rwi_core::DisplayTarget,
    ) -> Result<Value> {
        self.check_identity()?;
        let target = {
            let native = self.selected()?;
            if reference.scope.pid != native.pid || reference.scope.window != native.window_name() {
                return Err(fault(
                    "target_mismatch",
                    "Reference belongs to another native window; observe this exact one.",
                ));
            }
            crate::native::displays()?
                .into_iter()
                .find(|candidate| {
                    display.matches(candidate.built_in, candidate.id, candidate.uuid.as_deref())
                })
                .ok_or_else(|| {
                    fault(
                        "display_not_found",
                        "No active display matches the requested target; nothing was moved.",
                    )
                })?
        };
        let requested_origin = {
            let native = self.selected()?;
            native.place_window_on(&target)?
        };
        let mut readback = self.settle_window_placement(
            reference.scope.pid,
            &reference.scope.window,
            &target,
            requested_origin,
        )?;
        if let Some(confirmed_id) = confirmed_moved_display_id(&readback, target.id)
            && let Ok(native) = self.selected()
        {
            native.set_bound_display_id(Some(confirmed_id));
        }
        readback["requested"] = json!(display);
        Ok(readback)
    }

    pub(super) fn resize_window_op(&mut self, size: rwi_core::WindowSize) -> Result<Value> {
        self.check_identity()?;
        let native = self.selected()?;
        native.resize_window_to(size)
    }

    pub(super) fn set_window_state_op(
        &mut self,
        state: rwi_core::WindowStateAction,
    ) -> Result<Value> {
        self.check_identity()?;
        let native = self.selected()?;
        native.apply_window_state(state)
    }
}

/// Update `bound_display_id` ONLY when `settle_window_placement` explicitly
/// confirmed placement on `target_id` (`AUDIT-20261213-020` P1-4).
fn confirmed_moved_display_id(readback: &Value, target_id: u32) -> Option<u32> {
    (readback["placement_confirmed"] == true).then_some(target_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bound_display_id_updates_only_when_placement_confirmed_is_true() {
        assert_eq!(
            confirmed_moved_display_id(&json!({"placement_confirmed": true}), 2),
            Some(2)
        );
        assert_eq!(
            confirmed_moved_display_id(&json!({"placement_confirmed": false}), 2),
            None
        );
        assert_eq!(confirmed_moved_display_id(&json!({}), 2), None);
    }
}
