//! Fresh exact UIA input scope; COM proxies never cross threads.
use super::*;

/// Kept on the native worker/MTA only. Focus is checked; never SetFocus/Invoke/SetValue.
pub(crate) struct InputScope {
    root: IUIAutomationElement,
    window: HWND,
    pid: u32,
    epoch: String,
    wanted: Option<String>,
    point: [f64; 2],
    keyboard: bool,
    text: bool,
    provider_pid: Option<i32>,
    // Drop the root and all other proxies before Client uninitializes COM.
    client: Client,
}
impl InputScope {
    pub(crate) fn set_point(&mut self, point: [f64; 2]) {
        self.point = point;
    }
    const POINTER_ANCESTRY_BUDGET: Duration = Duration::from_millis(1500);

    fn try_layered_text_fallback(
        &self,
        leaf: &IUIAutomationElement,
        start: Instant,
    ) -> Result<Option<IUIAutomationElement>> {
        let Some(wanted) = self.wanted.as_deref() else {
            return Ok(None);
        };
        if start.elapsed() >= Self::POINTER_ANCESTRY_BUDGET {
            return Ok(None);
        }
        if !layered_text_native::is_layered_text_overlay_candidate(leaf)? {
            return Ok(None);
        }
        let lookup_client = self.client.with_full_cache()?;
        let lookup_root = api("uia_window_unavailable", unsafe {
            self.root.BuildUpdatedCache(&lookup_client.cache)
        })?;
        match actions::locate_exact_element_within(
            &lookup_client,
            &lookup_root,
            self.window,
            self.pid,
            &self.epoch,
            wanted,
            self.point,
            start,
            Self::POINTER_ANCESTRY_BUDGET,
        ) {
            Ok((target, _, _)) => {
                if layered_text_native::equivalent_layered_text_overlay(
                    &lookup_client,
                    &self.root,
                    &target,
                    leaf,
                    self.pid,
                    self.point,
                    start + Self::POINTER_ANCESTRY_BUDGET,
                )? {
                    return Ok(Some(target));
                }
                checkpoint("uia_pointer_layered_settled")?;
                Ok(None)
            }
            Err(loc_err) if crate::uia_walk::is_abort_fault(&loc_err) => Err(loc_err),
            Err(_) => {
                checkpoint("uia_pointer_layered_settled")?;
                Ok(None)
            }
        }
    }
    pub fn new(
        w: HWND,
        pid: u32,
        epoch: &str,
        wanted: Option<&str>,
        point: [f64; 2],
        keyboard: bool,
        text: bool,
    ) -> Result<Self> {
        if keyboard && wanted.is_none() {
            return Err(fault(
                "focused_element_required",
                "Keyboard input requires the exact observed focused UIA element, not a pixel reference.",
            ));
        }
        let client = if keyboard {
            Client::new()?
        } else {
            Client::input()?
        };
        let root = client.root(w)?;
        let mut scope = Self {
            client,
            root,
            window: w,
            pid,
            epoch: epoch.into(),
            wanted: wanted.map(str::to_owned),
            point,
            keyboard,
            text,
            provider_pid: None,
        };
        scope.check()?;
        Ok(scope)
    }
    pub fn check(&mut self) -> Result<()> {
        checkpoint("uia_input_scope")?;
        if self.keyboard {
            let e = {
                let _call = native_call("uia_focused_element")?;
                api("uia_focus_unavailable", unsafe {
                    self.client.automation.GetFocusedElement()
                })?
            };
            self.client.under_root(&self.root, &e)?;
            let _call = native_call("uia_focused_properties")?;
            let provider = api("uia_provider_unknown", unsafe { e.CurrentProcessId() })?;
            let rid = runtime_id(&e)?;
            let id = digest(
                format!(
                    "{}:{}:{}:{rid:?}",
                    window_id(self.window),
                    self.pid,
                    self.epoch
                )
                .as_bytes(),
            );
            if provider <= 0
                || self.provider_pid.is_some_and(|p| p != provider)
                || self.wanted.as_deref() != Some(&id)
                || !api("uia_focus_unknown", unsafe { e.CurrentHasKeyboardFocus() })?.as_bool()
                || !api("uia_enabled_unknown", unsafe { e.CurrentIsEnabled() })?.as_bool()
                || api("uia_password_unknown", unsafe { e.CurrentIsPassword() })?.as_bool()
                || actions::is_win32_password_edit_hwnd(&self.client, &e, self.pid)
            {
                return Err(fault(
                    "keyboard_focus_changed",
                    "Exact focused runtime ID/provider/enabled/password classification did not match; no further input.",
                ));
            }
            if self.text {
                require_writable(&e)?;
            }
            self.provider_pid = Some(provider);
        } else {
            let leaf = {
                let _call = native_call("uia_pointer_element")?;
                api("uia_pointer_unavailable", unsafe {
                    self.client.automation.ElementFromPoint(POINT {
                        x: self.point[0].round() as i32,
                        y: self.point[1].round() as i32,
                    })
                })?
            };
            let mut e = leaf.clone();
            let start = Instant::now();
            let mut proof = crate::uia_ancestry::PointerAncestry::new(self.wanted.is_some());
            let mut root_proven = false;
            let mut layered_target: Option<IUIAutomationElement> = None;
            for _ in 0..32 {
                checkpoint("uia_pointer_ancestry")?;
                if start.elapsed() > Duration::from_millis(1500) {
                    break;
                }
                let _call = native_call("uia_pointer_ancestry_native")?;
                let root = api("uia_ancestry_compare", unsafe {
                    self.client.automation.CompareElements(&self.root, &e)
                })?
                .as_bool();
                let matches = if proof.needs_target() {
                    let rid = runtime_id(&e)?;
                    let id = digest(
                        format!(
                            "{}:{}:{}:{rid:?}",
                            window_id(self.window),
                            self.pid,
                            self.epoch
                        )
                        .as_bytes(),
                    );
                    self.wanted.as_deref() == Some(&id)
                } else {
                    false
                };
                match proof.visit(root, matches) {
                    Ok(true) => {
                        root_proven = true;
                        break;
                    }
                    Ok(false) => {}
                    Err(err)
                        if err.code == "pointer_target_changed"
                            && root
                            && self.wanted.is_some() =>
                    {
                        if let Some(target) = self.try_layered_text_fallback(&leaf, start)? {
                            layered_target = Some(target);
                            root_proven = true;
                            break;
                        }
                        return Err(err);
                    }
                    Err(err) => return Err(err),
                }
                match self.client.related(&e, 2)? {
                    Some(parent) => e = parent,
                    None => {
                        return Err(fault(
                            "uia_wrong_root",
                            "Pointer element is not under the allocated root; no input.",
                        ));
                    }
                }
            }
            if !root_proven
                && proof.should_try_layered_text_on_incomplete()
                && start.elapsed() < Self::POINTER_ANCESTRY_BUDGET
                && let Some(target) = self.try_layered_text_fallback(&leaf, start)?
            {
                layered_target = Some(target);
                root_proven = true;
            }
            if !root_proven {
                return Err(fault(
                    "uia_ancestry_incomplete",
                    "Could not attest pointer root within 32 levels / 1500 ms; no input.",
                ));
            }
            // These remain current reads AFTER potentially blocking ancestry,
            // not stale classifications cached before walking the tree.
            let check_target = |node: &IUIAutomationElement| -> Result<()> {
                let extra_pid = unsafe { node.CurrentProcessId() }
                    .ok()
                    .filter(|&p| p > 0 && p as u32 != self.pid)
                    .map(|p| p as u32);
                if api("uia_password_unknown", unsafe { node.CurrentIsPassword() })?.as_bool()
                    || actions::is_win32_password_edit_hwnd(&self.client, node, self.pid)
                    || extra_pid.is_some_and(|p| {
                        actions::is_win32_password_edit_hwnd(&self.client, node, p)
                    })
                    || !api("uia_enabled_unknown", unsafe { node.CurrentIsEnabled() })?.as_bool()
                {
                    return Err(fault(
                        "pointer_sensitive_or_disabled",
                        "Pointer input cannot bypass password/enabled classification through a pixel locator.",
                    ));
                }
                Ok(())
            };
            check_target(&leaf)?;
            if let Some(target) = &layered_target {
                check_target(target)?;
            }
        }
        Ok(())
    }
}
