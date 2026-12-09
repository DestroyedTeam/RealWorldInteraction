//! Fixed background window attachments (`attach_window` / `detach_window`) and
//! context-owned Live preview control (`computer.live` / `live_view`).
use super::*;
use crate::live::{
    self, Session as LiveSession,
    native::{WindowsLiveSource, start_session},
};
use rwi_core::{
    LiveAction, LiveController, LiveOptions, LiveViewUpdate, WindowAttachment, WindowRelation,
};

impl NativeWindows {
    pub(super) fn resolve_discovered_window(&self, s: &WindowSelection) -> Result<WindowRecord> {
        if self
            .catalog_at
            .is_none_or(|t| t.elapsed() > Duration::from_secs(30))
        {
            return Err(fault(
                "catalog_expired",
                "Discover again before binding or attaching.",
            ));
        }
        let discovered = self
            .catalog
            .iter()
            .find(|w| {
                w.window == s.window
                    && w.pid == s.pid
                    && w.native_epoch.as_deref() == Some(&s.native_epoch)
            })
            .ok_or_else(|| {
                fault(
                    "window_not_discovered",
                    "Use an exact native catalog entry; unknown process epochs cannot bind or attach.",
                )
            })?;
        let current = desktop::record(hwnd(&s.window)?, discovered.z_index)?;
        if current.native_epoch != discovered.native_epoch
            || current.owner_chain != discovered.owner_chain
        {
            return Err(fault(
                "window_epoch_changed",
                "Window or owner relation changed since discovery.",
            ));
        }
        Ok(current)
    }

    pub(super) fn attach_window_impl(&mut self, s: &WindowSelection) -> Result<WindowAttachment> {
        if self.fixed_attachment {
            return Err(fault(
                "attachment_source_required",
                "Attach new windows through the root desktop target, not an existing fixed attachment.",
            ));
        }
        if !matches!(s.relation, WindowRelation::Initial) {
            return Err(fault(
                "window_relation_unproven",
                "attach_window attaches an initial discovered window; owned popups bind within a target.",
            ));
        }
        self.check_discovery_identity()?;
        let _dpi = DpiScope::enter()?;
        let current = self.resolve_discovered_window(s)?;
        if self.desktop_policy.is_none()
            && self
                .input_grant
                .as_ref()
                .is_some_and(|g| !g.allows(&current))
        {
            return Err(fault(
                "input_window_not_allocated",
                "Input-enabled connection may attach only its allocated root or native-owned dialogs.",
            ));
        }
        let mut attached = NativeWindows {
            desktop_policy: self.desktop_policy.clone(),
            fixed_attachment: true,
            identity: self.identity.clone(),
            selected: Some(current.clone()),
            catalog: self.catalog.clone(),
            catalog_at: self.catalog_at,
            catalog_id: self.catalog_id.clone(),
            catalog_header: self.catalog_header.clone(),
            catalog_complete: self.catalog_complete,
            root_runtime: None,
            foreground_anchor: None,
            diagnostics: Value::Null,
            input_grant: self.input_grant.clone(),
            grant_deadline: self.grant_deadline,
            input_counters: input::Counters::default(),
            lifecycle_grant: None,
            lifecycle_deadline: None,
            allocated_root: self.allocated_root.clone(),
            agent_input: None,
            selected_catalog_id: self.catalog_id.clone(),
            revalidation_timings: crate::revalidation::Timings::default(),
            live: None,
            text_effect: None,
        };
        attached.narrow_service_selection(&current, &WindowRelation::Initial)?;
        let target_security = desktop::integrity::inspect_target_process(current.pid);
        Ok(WindowAttachment {
            backend: Box::new(attached),
            details: json!({
                "bound": current,
                "relation": s.relation,
                "fixed_binding": true,
                "placed": null,
                "source_live_changed": false,
                "input_sent": false,
                "activated": false,
                "target_security": target_security,
            }),
        })
    }

    pub(super) fn sync_live_source(&self) {
        let Some(session) = &self.live else {
            return;
        };
        if !session.active() {
            return;
        }
        match self.selected() {
            Ok(primary) => {
                session.set_source(Arc::new(WindowsLiveSource {
                    identity: self.identity.clone(),
                    primary: primary.clone(),
                    additional: Vec::new(),
                }));
            }
            Err(err) => session.source_failed(err.code),
        }
    }

    pub(super) fn live_impl(
        &mut self,
        action: LiveAction,
        options: Option<LiveOptions>,
    ) -> Result<Value> {
        self.check_discovery_identity()?;
        if action == LiveAction::Start {
            if let Some(existing) = &self.live
                && existing.active()
            {
                let mut status = existing.status();
                status["start"] = json!("already_running; stop before reconfiguring");
                return Ok(status);
            }
            let opts = options.ok_or_else(|| {
                fault(
                    "live_options_missing",
                    "LiveAction::Start requires LiveOptions.",
                )
            })?;
            opts.validate()?;
            let primary = self.selected()?.clone();
            let _dpi = DpiScope::enter()?;
            let mut additional = Vec::new();
            for sel in &opts.additional_windows {
                if !matches!(sel.relation, WindowRelation::Initial) {
                    return Err(fault(
                        "invalid_additional_window",
                        "Additional Live windows must use Initial discovered selections.",
                    ));
                }
                let rec = self.resolve_discovered_window(sel)?;
                if rec.pid == std::process::id() {
                    return Err(fault(
                        "live_self_capture_excluded",
                        "Additional Live windows cannot reference RWI Agent windows.",
                    ));
                }
                if rec.window == primary.window {
                    return Err(fault(
                        "duplicate_additional_window",
                        "Additional Live windows must be distinct from the primary bound window.",
                    ));
                }
                additional.push(rec);
            }
            let session: LiveSession = start_session(
                WindowsLiveSource {
                    identity: self.identity.clone(),
                    primary,
                    additional,
                },
                opts,
            )?;
            let reply = session.control_value(LiveAction::Start);
            self.live = Some(session);
            return Ok(reply);
        }
        let session = self.live.as_ref().ok_or_else(|| {
            fault(
                "live_not_started",
                "Start a Live preview session on this target first.",
            )
        })?;
        Ok(session.control_value(action))
    }

    pub(super) fn live_view_impl(&mut self, update: LiveViewUpdate) -> Result<Value> {
        let session = self.live.as_ref().ok_or_else(|| {
            fault(
                "live_not_started",
                "Start a Live preview session on this target first.",
            )
        })?;
        session.view_update(update)
    }

    pub(super) fn live_controller_impl(&self) -> Result<Arc<dyn LiveController>> {
        let session = self.live.as_ref().ok_or_else(|| {
            fault(
                "live_not_started",
                "Start a Live preview session on this target first.",
            )
        })?;
        Ok(session.controller())
    }

    pub(super) fn export_live_source_impl(&mut self) -> Result<rwi_core::LiveSourceHandle> {
        self.check_discovery_identity()?;
        let primary = self.selected()?.clone();
        Ok(rwi_core::LiveSourceHandle(Box::new(WindowsLiveSource {
            identity: self.identity.clone(),
            primary,
            additional: Vec::new(),
        })))
    }

    pub(super) fn companion_live_sync_impl(
        &mut self,
        source: rwi_core::LiveSourceHandle,
        mut options: LiveOptions,
    ) -> Result<Value> {
        self.check_discovery_identity()?;
        options.companion = true;
        options.validate()?;
        let source = *source.0.downcast::<WindowsLiveSource>().map_err(|_| {
            fault(
                "live_source_mismatch",
                "Companion Live source belongs to a different platform backend.",
            )
        })?;
        if let Some(existing) = &self.live
            && let Ok(status) = existing.follow_companion(Arc::new(source.clone()), &options)?
        {
            return Ok(status);
        }
        let _dpi = DpiScope::enter()?;
        let session: LiveSession = start_session(source, options)?;
        let status = session.status();
        self.live = Some(session);
        Ok(status)
    }
}

#[allow(dead_code)]
pub(super) fn live_capability() -> Value {
    live::capability()
}
