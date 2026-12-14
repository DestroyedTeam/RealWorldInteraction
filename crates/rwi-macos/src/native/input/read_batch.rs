//! Shared pre-dispatch input batch revalidation (grounding + continuation facts).
use super::*;

impl NativeMac {
    pub(super) fn read_input_batch(
        &mut self,
        continuing_hit: Option<&AxObject>,
        expected: &Binding,
        target: &Resolved,
        intent: &Intent,
    ) -> Result<Facts<AxObject>> {
        self.read_input_batch_for_kind(
            continuing_hit,
            expected,
            target,
            intent,
            Kind::of(intent),
            anchor_native::CanvasProofMode::Background,
        )
    }
    pub(super) fn read_input_batch_for_kind(
        &mut self,
        continuing_hit: Option<&AxObject>,
        expected: &Binding,
        target: &Resolved,
        intent: &Intent,
        kind: Kind,
        canvas_mode: anchor_native::CanvasProofMode,
    ) -> Result<Facts<AxObject>> {
        operation::checkpoint("macos_before_input_batch")?;
        let mut scoped = target.clone();
        if continuing_hit.is_none() {
            let now = self.revalidate(target)?;
            validate_batch_scene(&self.identity, expected, target, &now)?;
            scoped.pixel_anchor_used |= (scoped.pixel_anchor.is_some()
                || scoped.red_marker_anchor.is_some())
                && now.binding.as_ref().map(|binding| &binding.content) != Some(&expected.content);
        }
        self.input_anchor_facts_in_sequence(
            &scoped,
            kind,
            continuing_hit.filter(|_| matches!(intent, Intent::Text)),
            canvas_mode,
        )
    }
}
