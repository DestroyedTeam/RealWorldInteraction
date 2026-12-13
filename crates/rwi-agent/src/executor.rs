//! Device-side domain dispatch. MCP and business workflows are not dependencies.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use rwi_core::{
    Engine, Result, Verification,
    device::{DeviceImage, DeviceResult, api::*},
};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

pub struct Executor {
    pub engine: Engine,
    /// Metadata-only catalog for authenticated target ownership checks. Never
    /// acquire the native executor lock on the async acceptance/query path.
    pub target_catalog: Arc<Mutex<Value>>,
    pub live_controls: Arc<Mutex<rwi_core::LiveControllers>>,
    views: VecDeque<(String, String, String, String, rwi_imaging::ViewMapping)>,
}
fn value(v: impl serde::Serialize) -> Result<DeviceResult> {
    Ok(DeviceResult::value(v))
}
impl Executor {
    #[cfg(test)]
    pub fn new(engine: Engine) -> Self {
        let targets = engine.targets();
        Self::with_targets(engine, targets)
    }
    pub fn with_targets(engine: Engine, targets: Value) -> Self {
        let target_catalog = Arc::new(Mutex::new(targets));
        let live_controls = Arc::new(Mutex::new(engine.live_controllers()));
        Self {
            target_catalog,
            live_controls,
            engine,
            views: VecDeque::new(),
        }
    }
    fn publish_targets(&self) {
        let catalog = self.engine.targets();
        *self
            .target_catalog
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = catalog;
        self.publish_live_controls();
    }
    fn publish_live_controls(&self) {
        *self.live_controls.lock().unwrap_or_else(|e| e.into_inner()) =
            self.engine.live_controllers();
    }
    pub fn companion_live_sync(
        &mut self,
        owner_target: &str,
        source_target: &str,
        options: rwi_core::LiveOptions,
    ) -> Result<DeviceResult> {
        let result = self
            .engine
            .companion_live_sync(owner_target, source_target, options);
        self.publish_live_controls();
        value(result?)
    }
    pub fn companion_live_present_remote(
        &mut self,
        owner_target: &str,
        frame: rwi_core::RemoteCompanionFrame,
    ) -> Result<DeviceResult> {
        let result = self
            .engine
            .companion_live_present_remote(owner_target, frame);
        self.publish_live_controls();
        value(result?)
    }
    pub fn invoke(&mut self, tool: &str, args: Value) -> Result<DeviceResult> {
        macro_rules! args {
            ($t:ty) => {
                serde_json::from_value::<$t>(args).map_err(|_| {
                    rwi_core::fault("invalid_arguments", "Use the advertised capability schema.")
                })?
            };
        }
        match tool {
            "computer.targets" => value(json!({
                "targets": self.engine.targets(),
                "recent_operations": self.engine.recent_operations(5),
            })),
            "computer.observe" => {
                let a = args!(ObserveArgs);
                let observation = self.engine.observe_with_options(
                    &a.target,
                    a.region,
                    a.root_element.as_deref(),
                )?;
                let mut result = DeviceResult::value(&observation);
                if a.inline_image
                    && let Some(artifact) = &observation.artifact_id
                {
                    let (bytes, _, total) =
                        self.engine.artifact(artifact, 0, rwi_core::INLINE_BYTES)?;
                    if bytes.len() == total {
                        result.images.push(DeviceImage {
                            mime: "image/png".into(),
                            base64: STANDARD.encode(bytes),
                        });
                    }
                }
                Ok(result)
            }
            "computer.capture_visual" => {
                let a = args!(CaptureVisualArgs);
                let encoding = a.encoding()?;
                let visual = self.engine.capture_visual(
                    &a.target,
                    rwi_core::VisualOptions {
                        max_edge: a.max_edge,
                        feedback: a.feedback,
                    },
                )?;
                // Capture stays lossless PNG (validated, hashed as png_*);
                // only the delivered bytes follow the requested encoding.
                let delivered = rwi_imaging::transcode_png(
                    &visual.capture.png,
                    encoding,
                    rwi_core::MAX_VISUAL_IMAGE_BYTES,
                )?;
                rwi_core::operation::checkpoint("capture_visual_encoded")?;
                let encoded = STANDARD.encode(&delivered);
                if encoded.len() != delivered.len().div_ceil(3) * 4
                    || encoded.len() > rwi_core::MAX_VISUAL_BASE64_BYTES
                {
                    return Err(rwi_core::fault(
                        "visual_transport_budget",
                        "Visual base64 exceeded its independent transport budget.",
                    ));
                }
                rwi_core::operation::checkpoint("capture_visual_base64_encoded")?;
                let mut result = DeviceResult::value(&visual);
                result.data["base64_bytes"] = json!(encoded.len());
                result.data["image_encoding"] = json!({
                    "mime": encoding.mime(),
                    "format": encoding.format.name(),
                    "quality": encoding.quality,
                    "bytes": delivered.len(),
                    "sha256": rwi_core::digest(&delivered),
                    "lossless": encoding.quality.is_none(),
                    "source": "png_sha256/png_bytes describe the validated lossless capture",
                });
                result.images.push(DeviceImage {
                    mime: encoding.mime().into(),
                    base64: encoded,
                });
                Ok(result)
            }
            "computer.discover" => {
                let a = args!(TargetArgs);
                value(self.engine.discover_with(
                    &a.target,
                    rwi_core::DiscoveryQuery {
                        cursor: a.cursor,
                        pid: a.pid,
                        title_contains: a.title_contains,
                        owner_contains: a.owner_contains,
                    },
                )?)
            }
            "computer.live" => {
                let a = args!(LiveArgs);
                if let Some(update) = a.view {
                    if a.action != rwi_core::LiveAction::Status || a.options.is_some() {
                        return Err(rwi_core::fault(
                            "invalid_live_view",
                            "Visibility updates cannot also control a session.",
                        ));
                    }
                    return value(self.engine.live_view(&a.target, update)?);
                }
                let result = self.engine.live(&a.target, a.action, a.options);
                self.publish_live_controls();
                value(result?)
            }
            "computer.bind_window" => {
                let a = args!(BindArgs);
                let result = self.engine.bind_window(&a.target, &a.selection)?;
                self.publish_targets();
                value(result)
            }
            "computer.attach_window" => {
                let a = args!(BindArgs);
                let result = self.engine.attach_window(&a.target, &a.selection)?;
                self.publish_targets();
                value(result)
            }
            "computer.detach_window" => {
                let a = args!(DetachWindowArgs);
                let result = self.engine.detach_window(&a.target)?;
                self.views.retain(|(_, t, _, _, _)| t != &a.target);
                self.publish_targets();
                value(result)
            }
            "computer.resolve" => {
                let a = args!(ResolveArgs);
                value(self.engine.resolve(&a.target, &a.frame, a.locator)?)
            }
            "computer.claim" => {
                let a = args!(ClaimArgs);
                let grant = self.engine.claim_cooperative(
                    &a.target,
                    a.ttl_ms,
                    a.wait_ms.unwrap_or(0),
                    a.holder.as_deref(),
                )?;
                value(json!({
                    "lease": grant.token,
                    "ttl_ms": a.ttl_ms,
                    "waited_ms": grant.waited_ms,
                    "contended": grant.contended,
                    "previous_holder": grant.previous_holder,
                }))
            }
            "computer.release" => {
                let a = args!(ReleaseArgs);
                self.engine.release(&a.lease)?;
                value(json!({"released":true}))
            }
            "computer.act" => {
                let a = args!(ActArgs);
                value(self.engine.act(
                    &a.target,
                    &a.reference,
                    &a.lease,
                    &a.request_id,
                    a.intent,
                    a.value,
                )?)
            }
            "computer.pointer_feedback" => {
                let a = args!(PointerFeedbackArgs);
                value(self.engine.feedback(&a.target, a.visible, a.point)?)
            }
            "computer.set_text" => {
                let a = args!(SetTextArgs);
                let request = rwi_core::set_text::SetTextRequest {
                    target: a.target,
                    frame: a.frame,
                    element: a.element,
                    request_id: a.request_id,
                    text: a.text,
                };
                value(self.engine.set_text(&request, &a.lease)?)
            }
            "computer.focus_element" => {
                let a = args!(FocusElementArgs);
                let request = rwi_core::semantic_focus::FocusElementRequest {
                    target: a.target,
                    frame: a.frame,
                    element: a.element,
                    request_id: a.request_id,
                };
                value(self.engine.focus_element(&request, &a.lease)?)
            }
            "computer.select_window_local" => {
                let a = args!(WindowLocalArgs);
                let request = rwi_core::window_local::WindowLocalRequest {
                    target: a.target,
                    frame: a.frame,
                    kind: a.kind,
                    request_id: a.request_id,
                };
                value(self.engine.select_window_local(&request, &a.lease)?)
            }
            "computer.focus_window" => {
                let a = args!(FocusWindowArgs);
                value(self.engine.focus_window(
                    &a.target,
                    &a.lease,
                    &a.reference,
                    &a.request_id,
                    &a.expected_foreground,
                )?)
            }
            "computer.hotkey" => {
                let a = args!(HotkeyArgs);
                value(self.engine.hotkey(
                    &a.target,
                    &a.lease,
                    &a.request_id,
                    &a.key,
                    &a.expected_foreground,
                )?)
            }
            "computer.move_window" => {
                let a = args!(MoveWindowArgs);
                value(self.engine.move_window(
                    &a.target,
                    &a.lease,
                    &a.reference,
                    &a.request_id,
                    &a.display,
                )?)
            }
            "computer.resize_window" => {
                let a = args!(ResizeWindowArgs);
                value(self.engine.resize_window(
                    &a.target,
                    &a.lease,
                    &a.request_id,
                    rwi_core::WindowSize {
                        width: a.width,
                        height: a.height,
                    },
                )?)
            }
            "computer.window_state" => {
                let a = args!(WindowStateArgs);
                value(
                    self.engine
                        .window_state(&a.target, &a.lease, &a.request_id, a.state)?,
                )
            }
            "computer.act_checked" => {
                let a = args!(CheckedActArgs);
                value(self.engine.act_checked(rwi_core::CheckedAction {
                    target: &a.target,
                    frame: &a.frame,
                    element: &a.element,
                    lease: &a.lease,
                    request: &a.request_id,
                    intent: a.intent,
                    value: a.value,
                })?)
            }
            "computer.verify" => {
                let a = args!(VerifyArgs);
                value(self.engine.verify(Verification {
                    target: &a.target,
                    frame: &a.frame,
                    element: a.element,
                    request: a.request_id,
                    predicate: a.predicate,
                    expected: &a.expected,
                    timeout_ms: a.timeout_ms,
                    stable_samples: a.stable_samples,
                })?)
            }
            "computer.lifecycle_preflight" => {
                let a = args!(LifecyclePreflightArgs);
                value(
                    self.engine
                        .lifecycle_preflight(&a.target, &a.authorization_id)?,
                )
            }
            "computer.launch_application" => {
                let a = args!(LaunchArgs);
                value(self.engine.launch_application(
                    &a.target,
                    &a.lease,
                    rwi_core::lifecycle::LaunchRequest {
                        authorization_id: &a.authorization_id,
                        request_id: &a.request_id,
                        timeout_ms: a.timeout_ms,
                    },
                )?)
            }
            "computer.activate_window" => {
                let a = args!(ActivateArgs);
                value(self.engine.activate_window(
                    &a.target,
                    &a.lease,
                    rwi_core::lifecycle::ActivateRequest {
                        authorization_id: &a.authorization_id,
                        request_id: &a.request_id,
                        expected_foreground: &a.expected_foreground,
                    },
                )?)
            }
            "computer.lifecycle_receipt" => {
                let a = args!(LifecycleReceiptArgs);
                value(self.engine.lifecycle_receipt(
                    &a.target,
                    &a.kind,
                    &a.authorization_id,
                    &a.request_id,
                )?)
            }
            "computer.artifact" => {
                let a = args!(ArtifactArgs);
                let (bytes, hash, total) =
                    self.engine.artifact(&a.artifact_id, a.offset, a.length)?;
                if a.as_image && (a.offset != 0 || bytes.len() != total) {
                    return Err(rwi_core::fault(
                        "incomplete_image",
                        "Image requires complete original bytes.",
                    ));
                }
                let mut r = DeviceResult::value(
                    json!({"artifact_id":a.artifact_id,"offset":a.offset,"total_bytes":total,"sha256":hash,"base64":if a.as_image {Value::Null} else {json!(STANDARD.encode(&bytes))}}),
                );
                if a.as_image {
                    r.images.push(DeviceImage {
                        mime: "image/png".into(),
                        base64: STANDARD.encode(bytes),
                    });
                }
                Ok(r)
            }
            "computer.image" => self.image(args!(ImageArgs)),
            "computer.resolve_view" => {
                let a = args!(ResolveViewArgs);
                let (_, _, frame, artifact, map) = self
                    .views
                    .iter()
                    .find(|(id, target, ..)| id == &a.view_id && target == &a.target)
                    .ok_or_else(|| {
                        rwi_core::fault("unknown_view", "Request a view in this context.")
                    })?;
                self.engine.original(&a.target, frame, artifact)?;
                let [x, y] = map.original_point([a.x, a.y])?;
                // Keep an explicit opt-in intact through the device executor.
                // Core/native unsupported-marker checks must reject it, never
                // silently substitute the ordinary strict pixel locator.
                let locator = if a.red_marker_cluster {
                    rwi_core::Locator::RedMarkerCluster { x, y }
                } else {
                    rwi_core::Locator::Pixel { x, y }
                };
                value(self.engine.resolve(&a.target, frame, locator)?)
            }
            _ => Err(rwi_core::fault(
                "unsupported_capability",
                "Capability is not dispatched by this native executor.",
            )),
        }
    }
    fn image(&mut self, a: ImageArgs) -> Result<DeviceResult> {
        let (original, scene) = self.engine.original(&a.target, &a.frame, &a.artifact_id)?;
        let crop = a
            .crop
            .map(|[x, y, width, height]| -> Result<_> {
                Ok(rwi_imaging::Rect {
                    x: i32::try_from(x).map_err(|_| {
                        rwi_core::fault("crop_overflow", "Use original image coordinates.")
                    })?,
                    y: i32::try_from(y).map_err(|_| {
                        rwi_core::fault("crop_overflow", "Use original image coordinates.")
                    })?,
                    width,
                    height,
                })
            })
            .transpose()?;
        let encoding = a.encoding()?;
        let (png, mapping) =
            rwi_imaging::view_as(original, crop, a.max_edge, scene.pixel_to_desktop, encoding)?;
        // Image delivery is not input authority. An AX-less macOS scene keeps
        // its original pixels and native tiles, but cannot register a view
        // whose coordinates the Host could later ask to resolve for input.
        let view_id = (scene.binding.is_some() && scene.pixel_to_desktop.is_some())
            .then(|| uuid::Uuid::new_v4().to_string());
        let input_reference_available = view_id.is_some();
        let mut result = DeviceResult::value(
            json!({"view_id":view_id,"frame":a.frame,"target":a.target,"original_artifact_id":a.artifact_id,"original_sha256":rwi_core::digest(original),"view_sha256":rwi_core::digest(&png),"view_bytes":png.len(),"view_mime":encoding.mime(),"view_quality":encoding.quality,"mapping":mapping,"resolve_tool":input_reference_available.then_some("computer.resolve_view"),"input_reference_available":input_reference_available}),
        );
        if let Some(id) = view_id {
            self.views
                .push_back((id, a.target, a.frame, a.artifact_id, mapping));
            while self.views.len() > 64 {
                self.views.pop_front();
            }
        }
        result.images.push(DeviceImage {
            mime: encoding.mime().into(),
            base64: STANDARD.encode(png),
        });
        Ok(result)
    }
}

#[cfg(test)]
mod tests;
