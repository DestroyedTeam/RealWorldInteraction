//! Shared native node metadata/revision reader; no UIA mutation or cached authority.
use super::*;
use crate::{
    uia_semantics::{
        HitMatch, UIA_ACTION_EXPAND_COLLAPSE, UIA_ACTION_INVOKE, UIA_ACTION_SCROLL,
        UIA_ACTION_SCROLL_INTO_VIEW, UIA_ACTION_SELECT, UIA_ACTION_TOGGLE,
        UIA_DESCRIPTION_TRANSPORT_CHARS, UIA_VALUE_TRANSPORT_CHARS, bounded_transport_text,
        control_type_role, expand_collapse_state, resolve_same_window_occlusion,
        runtime_id_host_hwnd, sparse_focused_flag, toggle_state_label,
    },
    uia_walk::{passive_text_occluded, skip_hit_test_for_passive_text},
};

fn cached_bool(e: &IUIAutomationElement, prop: UIA_PROPERTY_ID) -> Option<bool> {
    let variant = unsafe { e.GetCachedPropertyValueEx(prop, true) }.ok()?;
    if unsafe { variant.Anonymous.Anonymous.vt } == VT_BOOL {
        Some(unsafe { variant.Anonymous.Anonymous.Anonymous.boolVal }.as_bool())
    } else {
        None
    }
}

/// Read a cached `UIA_Is*PatternAvailablePropertyId` with `ignoreDefaultValue = false`.
/// In UIA, unsupported patterns have default `VARIANT_FALSE`; passing `true` converts them to
/// `UiaGetReservedNotSupportedValue` (`VT_UNKNOWN`), which would falsely hide known-absent patterns.
fn cached_pattern_available(e: &IUIAutomationElement, prop: UIA_PROPERTY_ID) -> Option<bool> {
    let variant = unsafe { e.GetCachedPropertyValueEx(prop, false) }.ok()?;
    if unsafe { variant.Anonymous.Anonymous.vt } == VT_BOOL {
        Some(unsafe { variant.Anonymous.Anonymous.Anonymous.boolVal }.as_bool())
    } else {
        None
    }
}

fn cached_i32(e: &IUIAutomationElement, prop: UIA_PROPERTY_ID) -> Option<i32> {
    let variant = unsafe { e.GetCachedPropertyValueEx(prop, true) }.ok()?;
    if unsafe { variant.Anonymous.Anonymous.vt } == VT_I4 {
        Some(unsafe { variant.Anonymous.Anonymous.Anonymous.lVal })
    } else {
        None
    }
}

fn cached_actions_checked(e: &IUIAutomationElement) -> (Vec<String>, bool) {
    let mut actions = Vec::new();
    let mut non_scroll_known = true;
    for (prop, name) in [
        (UIA_IsInvokePatternAvailablePropertyId, UIA_ACTION_INVOKE),
        (UIA_IsTogglePatternAvailablePropertyId, UIA_ACTION_TOGGLE),
        (
            UIA_IsExpandCollapsePatternAvailablePropertyId,
            UIA_ACTION_EXPAND_COLLAPSE,
        ),
        (
            UIA_IsSelectionItemPatternAvailablePropertyId,
            UIA_ACTION_SELECT,
        ),
    ] {
        match cached_pattern_available(e, prop) {
            Some(true) => actions.push(name.into()),
            Some(false) => {}
            None => non_scroll_known = false,
        }
    }
    if cached_pattern_available(e, UIA_IsScrollItemPatternAvailablePropertyId) == Some(true) {
        actions.push(UIA_ACTION_SCROLL_INTO_VIEW.into());
    }
    if cached_pattern_available(e, UIA_IsScrollPatternAvailablePropertyId) == Some(true) {
        actions.push(UIA_ACTION_SCROLL.into());
    }
    (actions, non_scroll_known)
}

pub(super) struct Reader<'a> {
    client: &'a Client,
    window_root: &'a IUIAutomationElement,
    w: HWND,
    pid: u32,
    epoch: &'a str,
    start: Instant,
    window_bounds: Option<rwi_imaging::Rect>,
    window_blocked: bool,
    projection: crate::uia_focus::Projection,
    pub(super) documents: crate::document_context::Documents,
    pub(super) elements: Vec<Element>,
    pub(super) details: Vec<serde_json::Value>,
}
impl<'a> Reader<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        client: &'a Client,
        window_root: &'a IUIAutomationElement,
        w: HWND,
        pid: u32,
        epoch: &'a str,
        start: Instant,
        focus: Option<Vec<i32>>,
        window_bounds: Option<rwi_imaging::Rect>,
        window_blocked: bool,
    ) -> Self {
        Self {
            client,
            window_root,
            w,
            pid,
            epoch,
            start,
            window_bounds,
            window_blocked,
            projection: crate::uia_focus::Projection::new(focus),
            documents: crate::document_context::Documents::default(),
            elements: vec![],
            details: vec![],
        }
    }
    pub(super) fn set_focus(&mut self, runtime: Vec<i32>) {
        self.projection.set_focus(runtime);
    }
    pub(super) fn is_focused_element(&self, e: &IUIAutomationElement) -> bool {
        unsafe { e.CachedHasKeyboardFocus() }
            .ok()
            .map(|b| b.as_bool())
            == Some(true)
            || self.projection.focused(runtime_id(e).ok().as_ref()) == Some(true)
    }
    pub(super) fn append(
        &mut self,
        e: &IUIAutomationElement,
        depth: Option<usize>,
    ) -> Result<Option<usize>> {
        let (client, w, pid, epoch, start) =
            (self.client, self.w, self.pid, self.epoch, self.start);
        let call = native_call("uia_node_metadata")?;
        let ep = unsafe { e.CachedProcessId() }.ok();
        let pass = unsafe { e.CachedIsPassword() }.ok().map(|b| b.as_bool());
        let enabled = unsafe { e.CachedIsEnabled() }.ok().map(|b| b.as_bool());
        let offscreen = unsafe { e.CachedIsOffscreen() }.ok().map(|b| b.as_bool());
        let cached_focus = unsafe { e.CachedHasKeyboardFocus() }
            .ok()
            .map(|b| b.as_bool());
        let bounds = unsafe { e.CachedBoundingRectangle() }.ok().and_then(rect);
        let rid = runtime_id(e).ok();
        let name = if pass == Some(false) {
            unsafe { e.CachedName() }
                .ok()
                .map(|s| s.to_string().chars().take(256).collect::<String>())
        } else {
            None
        };
        let automation_id = if pass == Some(false) {
            unsafe { e.CachedAutomationId() }
                .ok()
                .map(|s| s.to_string().chars().take(128).collect::<String>())
        } else {
            None
        };
        let help_text =
            if pass == Some(false) && name.as_deref().is_none_or(|n| n.trim().is_empty()) {
                unsafe { e.CachedHelpText() }.ok().and_then(|s| {
                    bounded_transport_text(&s.to_string(), UIA_DESCRIPTION_TRANSPORT_CHARS).0
                })
            } else {
                None
            };
        let control = unsafe { e.CachedControlType() }.ok().map(|x| x.0);
        let (actions, actions_known) = if pass == Some(false) {
            cached_actions_checked(e)
        } else {
            (vec![], false)
        };
        let selection_selected = cached_bool(e, UIA_SelectionItemIsSelectedPropertyId);
        let toggle_state =
            cached_i32(e, UIA_ToggleToggleStatePropertyId).and_then(toggle_state_label);
        let expand_state = cached_i32(e, UIA_ExpandCollapseExpandCollapseStatePropertyId)
            .and_then(expand_collapse_state);
        let selected = selection_selected.or_else(|| toggle_state.and_then(|(s, _)| s));
        let expanded = if pass == Some(false) {
            expand_state.and_then(|(b, _)| b)
        } else {
            None
        };
        drop(call);
        let id = rid
            .as_ref()
            .map(|r| digest(format!("{}:{pid}:{epoch}:{r:?}", window_id(w)).as_bytes()));
        let focus = self.projection.focused(rid.as_ref());
        if self.projection.publish(id.as_deref()) {
            let mut value_revision = None;
            let mut classification_error = None;
            let mut transport_value: Option<String> = None;
            let mut value_truncated = false;
            if matches!(control, Some(50004 | 50030)) {
                // Read only visible Edit/Document controls; no password or unknown
                // classification is silently converted to an empty document proof.
                if offscreen != Some(true) {
                    if pass != Some(false) || offscreen.is_none() || id.is_none() {
                        self.documents
                            .reject("document visibility/password/runtime identity unknown");
                    } else {
                        match bounded_document_value(client, e, pid) {
                            Ok(value) => {
                                value_revision = Some(digest(value.as_bytes()));
                                if let Some(elem_id) = id.as_deref() {
                                    self.documents.push(elem_id, &value);
                                }
                                // Keep Document raw bodies out of transport; surface bounded scalar Edit values.
                                if control == Some(50004) {
                                    let (bounded, trunc) =
                                        bounded_transport_text(&value, UIA_VALUE_TRANSPORT_CHARS);
                                    transport_value = bounded;
                                    value_truncated = trunc;
                                }
                            }
                            Err(error) if crate::uia_walk::is_abort_fault(&error) => {
                                return Err(error);
                            }
                            Err(error) => {
                                if crate::value_guard::blocks_input(&error.code) {
                                    classification_error = Some(error.code.clone());
                                }
                                self.documents.reject(&error.code);
                            }
                        }
                    }
                }
            } else if control.is_none() && offscreen != Some(true) {
                self.documents.reject("visible control type unknown");
            }
            if transport_value.is_none() && pass == Some(false) {
                if let Some((_, label)) = toggle_state {
                    transport_value = Some(label.into());
                } else if let Some((_, label)) = expand_state {
                    transport_value = Some(label.into());
                }
            }
            let role = control.map(control_type_role);
            let skipped_passive_text_hit_test = skip_hit_test_for_passive_text(
                depth,
                role.as_deref(),
                focus == Some(true),
                cached_focus,
                pass,
                actions_known,
                &actions,
            );
            if let (Some(id), Some(bounds)) = (&id, bounds) {
                let point = [
                    f64::from(bounds.x) + f64::from(bounds.width) / 2.,
                    f64::from(bounds.y) + f64::from(bounds.height) / 2.,
                ];
                let inside_window = self.window_bounds.map(|wb| {
                    point[0] >= f64::from(wb.x)
                        && point[0] < f64::from(wb.x) + f64::from(wb.width)
                        && point[1] >= f64::from(wb.y)
                        && point[1] < f64::from(wb.y) + f64::from(wb.height)
                });
                let occluded = if skipped_passive_text_hit_test {
                    passive_text_occluded(self.window_blocked, offscreen, inside_window)
                } else {
                    match hit_window(point) {
                        Some(h) if h != window_id(w) => {
                            if self.window_blocked
                                || offscreen == Some(true)
                                || inside_window != Some(true)
                            {
                                Some(true)
                            } else if offscreen == Some(false) {
                                Some(false)
                            } else {
                                None
                            }
                        }
                        Some(_) => {
                            let hit_match = client.hit_matches(
                                self.window_root,
                                e,
                                self.pid,
                                point,
                                start,
                                control == Some(50004),
                            )?;
                            let xaml_island_fallthrough = if matches!(
                                hit_match,
                                HitMatch::OtherElement | HitMatch::Unknown
                            ) {
                                let elem_hwnd = unsafe { e.CachedNativeWindowHandle() }
                                    .ok()
                                    .filter(|h| !h.0.is_null())
                                    .map(|h| HWND(h.0))
                                    .or_else(|| {
                                        rid.as_deref()
                                            .and_then(runtime_id_host_hwnd)
                                            .map(|raw| HWND(raw as *mut std::ffi::c_void))
                                    });
                                crate::desktop::activity::same_window_xaml_island_fallthrough(
                                    w, point, elem_hwnd,
                                )
                            } else {
                                false
                            };
                            resolve_same_window_occlusion(
                                hit_match,
                                xaml_island_fallthrough,
                                self.window_blocked,
                                offscreen,
                                inside_window == Some(true),
                            )
                        }
                        None => None,
                    }
                };
                let visible = if classification_error.is_some() {
                    None
                } else {
                    match (offscreen, enabled, pass, ep) {
                        // Control-view descendants can legitimately be hosted by another
                        // process (ApplicationFrameHost/UWP). Keep provider PID distinct
                        // from window PID; input/value use re-proves native root ancestry.
                        (Some(false), Some(true), Some(false), Some(p)) if p > 0 => Some(true),
                        (Some(true), _, _, _) | (_, Some(false), _, _) => Some(false),
                        _ => None,
                    }
                };
                let focused = sparse_focused_flag(focus);
                // Omit transient `focus` from `state_revision` so background focus shifts never
                // invalidate `act_checked` single-element revalidation (matches `Element::action_revision`).
                let revision = digest(
                    serde_json::to_string(&(
                        ep,
                        rid.as_ref(),
                        &name,
                        &automation_id,
                        &help_text,
                        &actions,
                        selected,
                        expanded,
                        expand_state.map(|(_, label)| label),
                        &transport_value,
                        bounds,
                        enabled,
                        offscreen,
                        pass,
                        control,
                        &value_revision,
                    ))
                    .unwrap_or_default()
                    .as_bytes(),
                );
                self.elements.push(Element {
                    id: id.clone(),
                    name: name.clone().unwrap_or_default(),
                    role,
                    enabled,
                    actions: actions.clone(),
                    point,
                    visible,
                    occluded,
                    state_revision: Some(revision),
                    selected,
                    expanded,
                    focused,
                    value: transport_value,
                    value_truncated,
                    children_truncated: false,
                    description: help_text.clone(),
                });
            }
            self.details.push(serde_json::json!({"element_id":id,"value_revision":value_revision,"classification_error":classification_error,"runtime_id":rid,"provider_pid":ep,"scope_source":"bounded control-view tree plus prioritized exact focus proven under HWND root; provider PID need not equal HWND owner PID; re-prove ancestry on input/value use","control_type":control,"actions":actions,"selected":selected,"expanded":expanded,"expand_collapse_state":expand_state.map(|(_, label)| label),"automation_id":automation_id,"rect_physical":bounds,"enabled":enabled,"offscreen":offscreen,"password":pass,"keyboard_focus":focus,"cached_keyboard_focus":cached_focus,"focus_source":"GetFocusedElementBuildCache + runtime ID + native root ancestry; cached flags are diagnostic only","depth":depth,"occlusion_scope": if skipped_passive_text_hit_test { "skipped for passive UIAText leaf during tree walk; occluded is true only when window_blocked/offscreen/outside-window, otherwise null; targeted revalidation still hit-tests" } else { "center WindowFromPoint plus UIA ElementFromPoint and bounded native descendant/ancestor comparisons; no whole-surface claim" }}));
        }
        Ok(self
            .elements
            .iter()
            .position(|element| Some(element.id.as_str()) == id.as_deref()))
    }
    pub(super) fn mark_children_truncated(&mut self, idx: usize) {
        let Some(element) = self.elements.get_mut(idx) else {
            return;
        };
        element.children_truncated = true;
        let id = element.id.clone();
        if let Some(detail) = self
            .details
            .iter_mut()
            .find(|detail| detail["element_id"].as_str() == Some(id.as_str()))
        {
            detail["children_truncated"] = serde_json::Value::Bool(true);
        }
    }
}
