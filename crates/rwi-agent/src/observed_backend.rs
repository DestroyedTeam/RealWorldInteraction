//! Distinguish rejection before native dispatch from uncertain native effects.
use rwi_core::*;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
pub struct Observed {
    pub inner: Box<dyn Backend>,
    pub entered: Arc<AtomicBool>,
}
impl Backend for Observed {
    fn take_keyboard_dispatch(&mut self) -> Option<rwi_core::post_evidence::KeyboardDispatch> {
        self.inner.take_keyboard_dispatch()
    }
    fn take_pointer_dispatch(&mut self) -> Option<rwi_core::pointer_dispatch::PointerDispatch> {
        // Drain the selected backend's retained evidence only. This is not input.
        self.inner.take_pointer_dispatch()
    }
    fn take_text_effect(&mut self) -> Option<rwi_core::text_effect::TextEffect> {
        self.inner.take_text_effect()
    }
    fn drag_surface(
        &mut self,
        endpoint: &drag_between::Endpoint,
        initial: bool,
    ) -> Result<drag_between::Surface> {
        self.inner.drag_surface(endpoint, initial)
    }
    fn drag_between(
        &mut self,
        pair: &drag_between::Pair,
        destination: &mut dyn Backend,
    ) -> Result<Option<bool>> {
        let before = self.inner.input_dispatch_count();
        let previous = self.entered.swap(true, Ordering::AcqRel);
        let result = self.inner.drag_between(pair, destination);
        if !previous
            && before.is_some_and(|n| n < u64::MAX)
            && before == self.inner.input_dispatch_count()
        {
            self.entered.store(false, Ordering::Release);
        }
        result
    }
    fn local_pixel_anchor(&self) -> bool {
        self.inner.local_pixel_anchor()
    }
    fn input_dispatch_count(&self) -> Option<u64> {
        self.inner.input_dispatch_count()
    }
    fn identity(&self) -> Identity {
        self.inner.identity()
    }
    fn capabilities(&self) -> serde_json::Value {
        self.inner.capabilities()
    }
    fn runtime_status(&self) -> serde_json::Value {
        self.inner.runtime_status()
    }
    fn observe(&mut self) -> Result<Scene> {
        self.inner.observe()
    }
    fn capture_visual(&mut self, options: VisualOptions) -> Result<VisualCapture> {
        self.inner.capture_visual(options)
    }
    fn live(
        &mut self,
        action: LiveAction,
        options: Option<LiveOptions>,
    ) -> Result<serde_json::Value> {
        self.inner.live(action, options)
    }
    fn live_view(&mut self, update: LiveViewUpdate) -> Result<serde_json::Value> {
        self.inner.live_view(update)
    }
    fn live_controller(&self) -> Result<Arc<dyn LiveController>> {
        self.inner.live_controller()
    }
    fn export_live_source(&mut self) -> Result<LiveSourceHandle> {
        self.inner.export_live_source()
    }
    fn companion_live_sync(
        &mut self,
        source: LiveSourceHandle,
        options: LiveOptions,
    ) -> Result<serde_json::Value> {
        self.inner.companion_live_sync(source, options)
    }
    fn companion_live_present_remote(
        &mut self,
        frame: rwi_core::RemoteCompanionFrame,
    ) -> Result<serde_json::Value> {
        self.inner.companion_live_present_remote(frame)
    }
    fn observe_region(&mut self, r: [u32; 4]) -> Result<Scene> {
        self.inner.observe_region(r)
    }
    fn observe_root_element(&mut self, root_element: &str) -> Result<Scene> {
        self.inner.observe_root_element(root_element)
    }
    fn revalidate(&mut self, r: &Resolved) -> Result<Scene> {
        self.inner.revalidate(r)
    }
    fn discover(&mut self) -> Result<serde_json::Value> {
        self.inner.discover()
    }
    fn discover_with(&mut self, q: &DiscoveryQuery) -> Result<serde_json::Value> {
        self.inner.discover_with(q)
    }
    fn bind_window(&mut self, s: &WindowSelection) -> Result<serde_json::Value> {
        self.inner.bind_window(s)
    }
    fn attach_window(&mut self, s: &WindowSelection) -> Result<rwi_core::WindowAttachment> {
        let attachment = self.inner.attach_window(s)?;
        Ok(rwi_core::WindowAttachment {
            backend: Box::new(Observed {
                inner: attachment.backend,
                entered: self.entered.clone(),
            }),
            details: attachment.details,
        })
    }
    fn inspect(&mut self, s: &Scope, p: &Predicate, e: &str) -> Result<Oracle> {
        self.inner.inspect(s, p, e)
    }
    fn feedback(&mut self, visible: bool, point: Option<[f64; 2]>) -> Result<serde_json::Value> {
        self.inner.feedback(visible, point)
    }
    fn popups(&mut self, scope: &Scope) -> Result<Vec<Popup>> {
        self.inner.popups(scope)
    }
    fn set_text_preflight(
        &mut self,
        r: &Resolved,
    ) -> Result<rwi_core::set_text::SetTextNativeFacts> {
        self.inner.set_text_preflight(r)
    }
    fn set_text(
        &mut self,
        binding: &Binding,
        r: &Resolved,
        text: &str,
    ) -> Result<rwi_core::set_text::SetTextReadback> {
        let before = self.inner.input_dispatch_count();
        let previous = self.entered.swap(true, Ordering::AcqRel);
        let result = self.inner.set_text(binding, r, text);
        let after = self.inner.input_dispatch_count();
        if !previous && before.is_some_and(|n| n < u64::MAX) && before == after {
            self.entered.store(false, Ordering::Release);
        }
        result
    }
    fn focus_element_preflight(
        &mut self,
        r: &Resolved,
    ) -> Result<rwi_core::semantic_focus::FocusNativeFacts> {
        self.inner.focus_element_preflight(r)
    }
    fn focus_element(
        &mut self,
        binding: &Binding,
        r: &Resolved,
        plan: rwi_core::semantic_focus::FocusWritePlan,
    ) -> Result<rwi_core::semantic_focus::FocusReadback> {
        let before = self.inner.input_dispatch_count();
        let previous = self.entered.swap(true, Ordering::AcqRel);
        let result = self.inner.focus_element(binding, r, plan);
        let after = self.inner.input_dispatch_count();
        if !previous && before.is_some_and(|n| n < u64::MAX) && before == after {
            self.entered.store(false, Ordering::Release);
        }
        result
    }
    fn window_local_revalidate(&mut self, r: &Resolved) -> Result<Scene> {
        self.inner.window_local_revalidate(r)
    }
    fn select_window_local_preflight(
        &mut self,
        r: &Resolved,
        kind: rwi_core::window_local::WindowLocalKind,
    ) -> Result<rwi_core::window_local::WindowLocalNativeFacts> {
        self.inner.select_window_local_preflight(r, kind)
    }
    fn select_window_local(
        &mut self,
        binding: &Binding,
        r: &Resolved,
        kind: rwi_core::window_local::WindowLocalKind,
        plan: rwi_core::window_local::WindowLocalWritePlan,
    ) -> Result<rwi_core::window_local::WindowLocalReadback> {
        let before = self.inner.input_dispatch_count();
        let previous = self.entered.swap(true, Ordering::AcqRel);
        let result = self.inner.select_window_local(binding, r, kind, plan);
        let after = self.inner.input_dispatch_count();
        if !previous && before.is_some_and(|n| n < u64::MAX) && before == after {
            self.entered.store(false, Ordering::Release);
        }
        result
    }
    fn focus_window(&mut self, r: &Resolved, f: &ForegroundState) -> Result<serde_json::Value> {
        let before = self.inner.input_dispatch_count();
        let previous = self.entered.swap(true, Ordering::AcqRel);
        let result = self.inner.focus_window(r, f);
        let after = self.inner.input_dispatch_count();
        if !previous && before.is_some_and(|n| n < u64::MAX) && before == after {
            self.entered.store(false, Ordering::Release);
        }
        result
    }
    fn hotkey(&mut self, key: &str, f: &ForegroundState) -> Result<serde_json::Value> {
        let before = self.inner.input_dispatch_count();
        let previous = self.entered.swap(true, Ordering::AcqRel);
        let result = self.inner.hotkey(key, f);
        let after = self.inner.input_dispatch_count();
        if !previous && before.is_some_and(|n| n < u64::MAX) && before == after {
            self.entered.store(false, Ordering::Release);
        }
        result
    }
    fn move_window(&mut self, r: &Resolved, d: &DisplayTarget) -> Result<serde_json::Value> {
        let before = self.inner.input_dispatch_count();
        let previous = self.entered.swap(true, Ordering::AcqRel);
        let result = self.inner.move_window(r, d);
        let after = self.inner.input_dispatch_count();
        if !previous && before.is_some_and(|n| n < u64::MAX) && before == after {
            // No native dispatch happened; keep the explicit pre-dispatch proof.
            self.entered.store(false, Ordering::Release);
        }
        result
    }
    fn resize_window(&mut self, size: rwi_core::WindowSize) -> Result<serde_json::Value> {
        let before = self.inner.input_dispatch_count();
        let previous = self.entered.swap(true, Ordering::AcqRel);
        let result = self.inner.resize_window(size);
        let after = self.inner.input_dispatch_count();
        if !previous && before.is_some_and(|n| n < u64::MAX) && before == after {
            self.entered.store(false, Ordering::Release);
        }
        result
    }
    fn set_window_state(
        &mut self,
        state: rwi_core::WindowStateAction,
    ) -> Result<serde_json::Value> {
        let before = self.inner.input_dispatch_count();
        let previous = self.entered.swap(true, Ordering::AcqRel);
        let result = self.inner.set_window_state(state);
        let after = self.inner.input_dispatch_count();
        if !previous && before.is_some_and(|n| n < u64::MAX) && before == after {
            self.entered.store(false, Ordering::Release);
        }
        result
    }
    fn lifecycle_grant(&self) -> Result<lifecycle::LifecycleGrant> {
        self.inner.lifecycle_grant()
    }
    fn lifecycle_deadline(&self) -> Result<Instant> {
        self.inner.lifecycle_deadline()
    }
    fn validate_activation(&self, w: &lifecycle::WindowIdentity) -> Result<()> {
        self.inner.validate_activation(w)
    }
    fn lifecycle_driver(&mut self) -> Result<Box<dyn lifecycle::LifecycleDriver>> {
        Ok(Box::new(ObservedLifecycle {
            inner: self.inner.lifecycle_driver()?,
            entered: self.entered.clone(),
        }))
    }
    fn act(
        &mut self,
        b: &Binding,
        r: &Resolved,
        i: &Intent,
        v: Option<&str>,
    ) -> Result<Option<bool>> {
        let before = self.inner.input_dispatch_count();
        self.entered.store(true, Ordering::Release);
        let result = self.inner.act(b, r, i, v);
        let after = self.inner.input_dispatch_count();
        if before.is_some_and(|n| n < u64::MAX) && before == after {
            // Native Windows counters prove a pre-dispatch rejection. Preserve
            // its receipt without unnecessarily fencing the entire input domain.
            self.entered.store(false, Ordering::Release);
        }
        result
    }
}

struct ObservedLifecycle {
    inner: Box<dyn lifecycle::LifecycleDriver>,
    entered: Arc<AtomicBool>,
}
impl ObservedLifecycle {
    fn effect<T>(
        &mut self,
        f: impl FnOnce(&mut dyn lifecycle::LifecycleDriver) -> Result<T>,
    ) -> Result<T> {
        let before = self.inner.native_effect_count();
        let already_entered = self.entered.swap(true, Ordering::AcqRel);
        let result = f(self.inner.as_mut());
        // Unknown drivers and panics retain the conservative effect signal.
        if !already_entered && before.is_some() && before == self.inner.native_effect_count() {
            self.entered.store(false, Ordering::Release);
        }
        result
    }
}
impl lifecycle::LifecycleDriver for ObservedLifecycle {
    fn identity(&mut self) -> Result<Identity> {
        self.inner.identity()
    }
    fn verify_application(&mut self, a: &lifecycle::ApplicationIdentity) -> Result<()> {
        self.inner.verify_application(a)
    }
    fn verify_file(&mut self, f: &lifecycle::AllowedFile) -> Result<()> {
        self.inner.verify_file(f)
    }
    fn verify_observed_package(
        &mut self,
        p: &lifecycle::ObservedPackage,
        w: &[lifecycle::WindowIdentity],
    ) -> Result<()> {
        self.inner.verify_observed_package(p, w)
    }
    fn inventory(&mut self, a: &[lifecycle::ApplicationIdentity]) -> Result<lifecycle::Inventory> {
        self.inner.inventory(a)
    }
    fn begin_events(&mut self) -> Result<()> {
        self.inner.begin_events()
    }
    fn begin_activation_events(&mut self, w: &lifecycle::WindowIdentity) -> Result<()> {
        self.inner.begin_activation_events(w)
    }
    fn events(&mut self) -> Result<lifecycle::EventBatch> {
        self.inner.events()
    }
    fn end_events(&mut self) -> Result<lifecycle::EventBatch> {
        self.inner.end_events()
    }
    fn launch(&mut self, p: &lifecycle::LaunchPermission) -> Result<lifecycle::NativeLaunch> {
        self.effect(|d| d.launch(p))
    }
    fn foreground(&mut self) -> Result<Option<lifecycle::WindowIdentity>> {
        self.inner.foreground()
    }
    fn user_input_tick(&mut self) -> Result<u64> {
        self.inner.user_input_tick()
    }
    fn check_window(&mut self, w: &lifecycle::WindowIdentity) -> Result<()> {
        self.inner.check_window(w)
    }
    fn window_presentation(
        &mut self,
        w: &lifecycle::WindowIdentity,
    ) -> Result<lifecycle::WindowPresentation> {
        self.inner.window_presentation(w)
    }
    fn restore(&mut self, w: &lifecycle::WindowIdentity) -> Result<bool> {
        self.effect(|d| d.restore(w))
    }
    fn activate(&mut self, w: &lifecycle::WindowIdentity) -> Result<bool> {
        self.effect(|d| d.activate(w))
    }
    fn native_effect_count(&self) -> Option<u64> {
        self.inner.native_effect_count()
    }
    fn pause(&mut self, ms: u64) {
        self.inner.pause(ms)
    }
}

#[cfg(test)]
mod pointer_dispatch_tests;
#[cfg(test)]
#[path = "observed_backend_tests.rs"]
mod tests;
