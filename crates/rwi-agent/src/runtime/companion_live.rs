//! Internal adapter-only session-companion Live RPC (`computer.companion_live`).
//! Not advertised in the model tool catalog and never creates durable executions.
mod remote;
use super::{dispatch::fault_result, *};
use remote::{RemoteFrameArgs, decode_remote_frame};
use rwi_core::{LiveAction, LiveOptions, LiveViewUpdate};

pub(super) const METHOD: &str = "computer.companion_live";

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CompanionArgs {
    action: String,
    owner_target: String,
    #[serde(default)]
    source_target: Option<String>,
    #[serde(default)]
    options: Option<LiveOptions>,
    #[serde(default)]
    view: Option<LiveViewUpdate>,
    #[serde(default)]
    remote: Option<RemoteFrameArgs>,
}

fn parse_control_action(action: &str) -> Option<LiveAction> {
    match action {
        "complete" => Some(LiveAction::Complete),
        "stop" => Some(LiveAction::Stop),
        "hide" => Some(LiveAction::Hide),
        "pause" => Some(LiveAction::Pause),
        "resume" => Some(LiveAction::Resume),
        "status" => Some(LiveAction::Status),
        _ => None,
    }
}

impl Runtime {
    pub(super) async fn companion_live_call(
        &self,
        peer: &PeerPin,
        policy: &Principal,
        token: Option<&str>,
        arguments: serde_json::Value,
    ) -> DeviceResult {
        if !policy.observe {
            return DeviceResult::error("permission_denied", "No observation authorization.");
        }
        let args: CompanionArgs = match serde_json::from_value(arguments) {
            Ok(v) => v,
            Err(_) => {
                return DeviceResult::error(
                    "invalid_arguments",
                    "Use companion_live action, owner_target, and optional source_target/options.",
                );
            }
        };
        let Some(context) = self.context(peer, token) else {
            return DeviceResult::error("context_unknown", "Use the authenticated owning context.");
        };
        if !context.owns_target(&json!(args.owner_target)) {
            return DeviceResult::error(
                "foreign_target",
                "Companion Live owner target must belong to this context.",
            );
        }
        if context.closed.load(Ordering::Acquire) {
            return DeviceResult::error(
                "context_closed",
                "No companion Live after context closure.",
            );
        }

        if args.action == "sync" {
            let Some(source_target) = args.source_target else {
                return DeviceResult::error(
                    "invalid_arguments",
                    "companion_live sync requires source_target.",
                );
            };
            if !context.owns_target(&json!(source_target)) {
                return DeviceResult::error(
                    "foreign_target",
                    "Companion Live source target must belong to this context.",
                );
            }
            let mut options = match args.options {
                Some(opts) => opts,
                None => match serde_json::from_value::<LiveOptions>(json!({"companion": true})) {
                    Ok(opts) => opts,
                    Err(_) => {
                        return DeviceResult::error(
                            "invalid_live_options",
                            "Companion Live defaults unavailable.",
                        );
                    }
                },
            };
            if !options.host_image_only && options.host_view_id.is_some() {
                return DeviceResult::error(
                    "invalid_live_presentation",
                    "Companion Live native mode cannot carry a Host view binding.",
                );
            }
            options.companion = true;
            if let Err(e) = options.validate() {
                return fault_result(e);
            }
            let Ok(permit) = context.gate.clone().try_acquire_owned() else {
                return DeviceResult::error(
                    "context_busy",
                    "Context is busy; companion Live sync skipped without blocking.",
                );
            };
            if context.closed.load(Ordering::Acquire) {
                return DeviceResult::error(
                    "context_closed",
                    "No companion Live after context closure.",
                );
            }
            let owner_target = args.owner_target;
            return match tokio::task::spawn_blocking(move || {
                let _permit = permit;
                let Ok(mut executor) = context.executor.lock() else {
                    return DeviceResult::error(
                        "executor_unavailable",
                        "Native context executor unavailable.",
                    );
                };
                match executor.companion_live_sync(&owner_target, &source_target, options) {
                    Ok(mut result) => {
                        result.data["result_kind"] = json!("companion_live");
                        result.data["native_dispatch_entered"] = json!(false);
                        result
                    }
                    Err(e) => fault_result(e),
                }
            })
            .await
            {
                Ok(result) => result,
                Err(_) => DeviceResult::error(
                    "companion_live_worker_failed",
                    "Companion Live sync worker failed.",
                ),
            };
        }

        if args.action == "present_remote" {
            let Some(remote_args) = args.remote else {
                return DeviceResult::error(
                    "invalid_arguments",
                    "companion_live present_remote requires remote frame payload.",
                );
            };
            let frame = match decode_remote_frame(remote_args, args.options) {
                Ok(f) => f,
                Err(e) => return fault_result(e),
            };
            let Ok(permit) = context.gate.clone().try_acquire_owned() else {
                return DeviceResult::error(
                    "context_busy",
                    "Context is busy; remote companion frame skipped without blocking.",
                );
            };
            if context.closed.load(Ordering::Acquire) {
                return DeviceResult::error(
                    "context_closed",
                    "No companion Live after context closure.",
                );
            }
            let owner_target = args.owner_target;
            return match tokio::task::spawn_blocking(move || {
                let _permit = permit;
                let Ok(mut executor) = context.executor.lock() else {
                    return DeviceResult::error(
                        "executor_unavailable",
                        "Native context executor unavailable.",
                    );
                };
                match executor.companion_live_present_remote(&owner_target, frame) {
                    Ok(mut result) => {
                        result.data["result_kind"] = json!("companion_live");
                        result.data["native_dispatch_entered"] = json!(false);
                        result
                    }
                    Err(e) => fault_result(e),
                }
            })
            .await
            {
                Ok(result) => result,
                Err(_) => DeviceResult::error(
                    "companion_live_worker_failed",
                    "Companion Live remote presenter worker failed.",
                ),
            };
        }

        if args.action == "view_update" {
            let Some(update) = args.view else {
                return DeviceResult::error(
                    "invalid_arguments",
                    "companion_live view_update requires view payload.",
                );
            };
            if let Err(e) = update.validate() {
                return fault_result(e);
            }
            let Ok(permit) = context.live_gate.clone().try_acquire_owned() else {
                return DeviceResult::error(
                    "live_control_busy",
                    "Live control lane is busy; no input was dispatched.",
                );
            };
            let controller = match context.live_controls.lock() {
                Ok(controls) => controls.get(&args.owner_target).cloned(),
                Err(_) => {
                    return DeviceResult::error(
                        "live_state_unavailable",
                        "Owned preview registry is unavailable.",
                    );
                }
            };
            let controller = match controller {
                Some(Ok(c)) => c,
                Some(Err(e)) => return fault_result(e),
                None => {
                    return DeviceResult::error(
                        "unknown_target",
                        "Companion Live owner target was retired.",
                    );
                }
            };
            return match tokio::task::spawn_blocking(move || {
                let _permit = permit;
                if context.closed.load(Ordering::Acquire) {
                    return DeviceResult::error(
                        "context_closed",
                        "No companion Live after context closure.",
                    );
                }
                let mut result = match controller.view_update(update) {
                    Ok(v) => DeviceResult::value(v),
                    Err(e) => fault_result(e),
                };
                result.data["result_kind"] = json!("companion_live");
                result.data["native_dispatch_entered"] = json!(false);
                result
            })
            .await
            {
                Ok(result) => result,
                Err(_) => DeviceResult::error(
                    "companion_live_worker_failed",
                    "Companion Live view_update worker failed.",
                ),
            };
        }

        let Some(live_action) = parse_control_action(&args.action) else {
            return DeviceResult::error(
                "invalid_arguments",
                "Unknown companion_live action; use sync/present_remote/view_update/complete/stop/hide/pause/resume/status.",
            );
        };
        if args.source_target.is_some()
            || args.options.is_some()
            || args.view.is_some()
            || args.remote.is_some()
        {
            return DeviceResult::error(
                "invalid_arguments",
                "Companion Live control actions take only action and owner_target.",
            );
        }
        let Ok(permit) = context.live_gate.clone().try_acquire_owned() else {
            return DeviceResult::error(
                "live_control_busy",
                "Live control lane is busy; no input was dispatched.",
            );
        };
        if context.closed.load(Ordering::Acquire) {
            return DeviceResult::error(
                "context_closed",
                "No companion Live after context closure.",
            );
        }
        let controller = match context.live_controls.lock() {
            Ok(controls) => controls.get(&args.owner_target).cloned(),
            Err(_) => {
                return DeviceResult::error(
                    "live_state_unavailable",
                    "Owned preview registry is unavailable.",
                );
            }
        };
        let controller = match controller {
            Some(Ok(c)) => c,
            Some(Err(e)) => return fault_result(e),
            None => {
                return DeviceResult::error(
                    "unknown_target",
                    "Companion Live owner target was retired.",
                );
            }
        };
        match tokio::task::spawn_blocking(move || {
            let _permit = permit;
            if context.closed.load(Ordering::Acquire) {
                return DeviceResult::error(
                    "context_closed",
                    "No companion Live after context closure.",
                );
            }
            let mut result = match controller.control_companion(live_action) {
                Ok(v) => DeviceResult::value(v),
                Err(e) => fault_result(e),
            };
            result.data["result_kind"] = json!("companion_live");
            result.data["native_dispatch_entered"] = json!(false);
            result
        })
        .await
        {
            Ok(result) => result,
            Err(_) => DeviceResult::error(
                "companion_live_worker_failed",
                "Companion Live control worker failed.",
            ),
        }
    }
}

#[cfg(all(test, feature = "fixture"))]
mod tests {
    use super::*;
    use crate::runtime::dispatch_tests::{tracked_backend_context, wire};
    use rwi_core::{
        Backend, Binding, Identity, Intent, LiveSourceHandle, Oracle, Predicate, Resolved, Scene,
        Scope,
    };
    use std::sync::atomic::AtomicUsize;

    #[derive(Default)]
    struct MockCompanion {
        syncs: AtomicUsize,
        controls: AtomicUsize,
        last_action: Mutex<Option<LiveAction>>,
    }
    impl rwi_core::LiveController for MockCompanion {
        fn control(&self, _: LiveAction) -> rwi_core::Result<serde_json::Value> {
            Ok(json!({"status":"running"}))
        }
        fn view_update(&self, _: rwi_core::LiveViewUpdate) -> rwi_core::Result<serde_json::Value> {
            Ok(json!({"accepted":false}))
        }
        fn control_companion(&self, action: LiveAction) -> rwi_core::Result<serde_json::Value> {
            self.controls.fetch_add(1, Ordering::SeqCst);
            *self.last_action.lock().unwrap() = Some(action);
            Ok(json!({"status":"stopped","action":action,"companion":true}))
        }
    }
    struct MockBackend {
        fixture: rwi_core::fixture::Fixture,
        mock: Arc<MockCompanion>,
    }
    impl Backend for MockBackend {
        fn identity(&self) -> Identity {
            self.fixture.identity()
        }
        fn capabilities(&self) -> serde_json::Value {
            self.fixture.capabilities()
        }
        fn observe(&mut self) -> rwi_core::Result<Scene> {
            self.fixture.observe()
        }
        fn act(
            &mut self,
            b: &Binding,
            r: &Resolved,
            i: &Intent,
            v: Option<&str>,
        ) -> rwi_core::Result<Option<bool>> {
            self.fixture.act(b, r, i, v)
        }
        fn inspect(&mut self, s: &Scope, p: &Predicate, e: &str) -> rwi_core::Result<Oracle> {
            self.fixture.inspect(s, p, e)
        }
        fn live_controller(&self) -> rwi_core::Result<Arc<dyn rwi_core::LiveController>> {
            Ok(self.mock.clone())
        }
        fn export_live_source(&mut self) -> rwi_core::Result<LiveSourceHandle> {
            Ok(LiveSourceHandle(Box::new(42u32)))
        }
        fn companion_live_sync(
            &mut self,
            source: LiveSourceHandle,
            options: LiveOptions,
        ) -> rwi_core::Result<serde_json::Value> {
            assert!(options.companion);
            assert_eq!(*source.0.downcast::<u32>().unwrap(), 42);
            self.mock.syncs.fetch_add(1, Ordering::SeqCst);
            Ok(json!({"session_id":"live:1","status":"running","companion":true}))
        }
    }

    #[tokio::test]
    async fn companion_live_is_internal_authenticated_and_enforces_target_ownership() {
        assert!(
            !rwi_core::device::catalog::definitions()
                .iter()
                .any(|d| d.name == METHOD)
        );
        let temp = tempfile::tempdir().unwrap();
        let principal = Principal {
            journal_identity: None,
            certificate: PeerPin::parse(&"a".repeat(64)).unwrap(),
            observe: true,
            input: true,
        };
        let runtime = Runtime::new(Config {
            version: 1,
            device_id: "device".into(),
            bind: "127.0.0.1:0".parse().unwrap(),
            identity: rwi_link_trust::IdentityPaths::in_profile(temp.path()),
            principals: vec![principal.clone()],
            state_root: temp.path().join("state"),
            platform: crate::config::PlatformPolicy::Fixture,
        })
        .unwrap();
        let mock = Arc::new(MockCompanion::default());
        let (token, target) = tracked_backend_context(
            &runtime,
            &principal,
            Box::new(MockBackend {
                fixture: rwi_core::fixture::Fixture::default(),
                mock: mock.clone(),
            }),
        )
        .await;

        // Prepare must reject internal companion_live method.
        let prep = wire(
            &runtime,
            &principal,
            Some(&token),
            Call::Prepare {
                tool: METHOD.into(),
                arguments: json!({"action":"sync","owner_target":target,"source_target":target}),
            },
        )
        .await;
        assert!(prep.is_error);

        // Cached sync succeeds and creates zero durable executions.
        let synced = wire(
            &runtime,
            &principal,
            Some(&token),
            Call::Cached {
                tool: METHOD.into(),
                arguments: json!({"action":"sync","owner_target":target,"source_target":target}),
            },
        )
        .await;
        assert!(!synced.is_error, "{}", synced.data);
        assert_eq!(synced.data["session_id"], "live:1");
        assert_eq!(mock.syncs.load(Ordering::SeqCst), 1);

        // Foreign target rejected.
        let foreign = wire(
            &runtime,
            &principal,
            Some(&token),
            Call::Cached {
                tool: METHOD.into(),
                arguments: json!({"action":"sync","owner_target":target,"source_target":"foreign"}),
            },
        )
        .await;
        assert_eq!(foreign.data["code"], "foreign_target");

        // Complete uses lock-free live_controls lane.
        let completed = wire(
            &runtime,
            &principal,
            Some(&token),
            Call::Cached {
                tool: METHOD.into(),
                arguments: json!({"action":"complete","owner_target":target}),
            },
        )
        .await;
        assert!(!completed.is_error, "{}", completed.data);
        assert_eq!(mock.controls.load(Ordering::SeqCst), 1);
        assert_eq!(
            *mock.last_action.lock().unwrap(),
            Some(LiveAction::Complete)
        );
    }
}
