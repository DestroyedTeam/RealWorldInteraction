use super::*;
use lifecycle::*;
#[derive(Default)]
struct Driver {
    count: u64,
    known_counter: bool,
    reject_before: bool,
    fail_after: bool,
    panic_after: bool,
}
fn identity() -> Identity {
    Identity {
        host: "offline".into(),
        guest: None,
        session: "s".into(),
        seat: "seat".into(),
        desktop: "d".into(),
    }
}
fn window() -> WindowIdentity {
    WindowIdentity {
        window: "hwnd:1".into(),
        pid: 1,
        process_created: 1,
        native_epoch: "epoch".into(),
    }
}
impl Driver {
    fn mutate(&mut self) -> Result<bool> {
        if self.reject_before {
            return Err(fault("fixture_predispatch", "No native effect."));
        }
        self.count += 1;
        assert!(!self.panic_after, "fixture panic after native effect");
        if self.fail_after {
            return Err(fault("fixture_after_dispatch", "Effect is uncertain."));
        }
        Ok(true)
    }
}
impl LifecycleDriver for Driver {
    fn identity(&mut self) -> Result<Identity> {
        Ok(identity())
    }
    fn verify_application(&mut self, _: &ApplicationIdentity) -> Result<()> {
        Ok(())
    }
    fn verify_file(&mut self, _: &AllowedFile) -> Result<()> {
        Ok(())
    }
    fn inventory(&mut self, _: &[ApplicationIdentity]) -> Result<Inventory> {
        unreachable!()
    }
    fn begin_events(&mut self) -> Result<()> {
        Ok(())
    }
    fn events(&mut self) -> Result<EventBatch> {
        Ok(EventBatch {
            complete: true,
            ..Default::default()
        })
    }
    fn end_events(&mut self) -> Result<EventBatch> {
        Ok(EventBatch {
            complete: true,
            hooks_released: true,
            ..Default::default()
        })
    }
    fn launch(&mut self, _: &LaunchPermission) -> Result<NativeLaunch> {
        self.mutate()?;
        Ok(NativeLaunch {
            api: "fixture".into(),
            accepted: true,
            process_id: None,
            process_created: None,
            process_handles_released: true,
            error: None,
        })
    }
    fn foreground(&mut self) -> Result<Option<WindowIdentity>> {
        Ok(None)
    }
    fn user_input_tick(&mut self) -> Result<u64> {
        Ok(1)
    }
    fn check_window(&mut self, _: &WindowIdentity) -> Result<()> {
        Ok(())
    }
    fn window_presentation(&mut self, _: &WindowIdentity) -> Result<WindowPresentation> {
        Ok(WindowPresentation {
            visible: true,
            minimized: false,
            cloaked: Some(false),
            usable_geometry: true,
        })
    }
    fn restore(&mut self, _: &WindowIdentity) -> Result<bool> {
        self.mutate()
    }
    fn activate(&mut self, _: &WindowIdentity) -> Result<bool> {
        self.mutate()
    }
    fn native_effect_count(&self) -> Option<u64> {
        self.known_counter.then_some(self.count)
    }
    fn pause(&mut self, _: u64) {}
}
struct DriverBackend;
impl Backend for DriverBackend {
    fn identity(&self) -> Identity {
        identity()
    }
    fn capabilities(&self) -> serde_json::Value {
        serde_json::Value::Null
    }
    fn observe(&mut self) -> Result<Scene> {
        unreachable!()
    }
    fn act(
        &mut self,
        _: &Binding,
        _: &Resolved,
        _: &Intent,
        _: Option<&str>,
    ) -> Result<Option<bool>> {
        unreachable!()
    }
    fn inspect(&mut self, _: &Scope, _: &Predicate, _: &str) -> Result<Oracle> {
        unreachable!()
    }
    fn lifecycle_driver(&mut self) -> Result<Box<dyn LifecycleDriver>> {
        Ok(Box::new(Driver {
            known_counter: true,
            ..Default::default()
        }))
    }
}
fn wrapper(inner: Driver) -> ObservedLifecycle {
    ObservedLifecycle {
        inner: Box::new(inner),
        entered: Arc::new(AtomicBool::new(false)),
    }
}
#[test]
fn lifecycle_driver_creation_and_readonly_preflight_do_not_mark_native_dispatch() {
    let entered = Arc::new(AtomicBool::new(false));
    let mut backend = Observed {
        inner: Box::new(DriverBackend),
        entered: entered.clone(),
    };
    let mut driver = backend.lifecycle_driver().unwrap();
    driver.identity().unwrap();
    driver.begin_activation_events(&window()).unwrap();
    driver.check_window(&window()).unwrap();
    assert!(driver.window_presentation(&window()).unwrap().presented());
    driver.foreground().unwrap();
    driver.user_input_tick().unwrap();
    driver.events().unwrap();
    driver.end_events().unwrap();
    assert!(!entered.load(Ordering::Acquire));
    assert_eq!(driver.native_effect_count(), Some(0));
    driver.activate(&window()).unwrap();
    assert!(entered.load(Ordering::Acquire));
    assert_eq!(driver.native_effect_count(), Some(1));
}
#[test]
fn known_predispatch_rejection_is_precise_and_unknown_driver_remains_conservative() {
    for known_counter in [false, true] {
        let mut driver = wrapper(Driver {
            known_counter,
            reject_before: true,
            ..Default::default()
        });
        assert!(driver.activate(&window()).is_err());
        assert_eq!(driver.entered.load(Ordering::Acquire), !known_counter);
    }
}
#[test]
fn native_errors_panics_and_prior_effects_cannot_clear_dispatch_evidence() {
    let mut driver = wrapper(Driver {
        known_counter: true,
        fail_after: true,
        ..Default::default()
    });
    assert!(driver.activate(&window()).is_err());
    assert!(driver.entered.load(Ordering::Acquire));
    let mut driver = wrapper(Driver {
        known_counter: true,
        panic_after: true,
        ..Default::default()
    });
    let panic =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| driver.activate(&window())));
    assert!(panic.is_err() && driver.entered.load(Ordering::Acquire));
    let mut driver = wrapper(Driver {
        known_counter: true,
        reject_before: true,
        ..Default::default()
    });
    driver.entered.store(true, Ordering::Release);
    assert!(driver.activate(&window()).is_err());
    assert!(driver.entered.load(Ordering::Acquire));
}
#[test]
fn launch_and_activation_share_only_real_effect_accounting() {
    let permission = LaunchPermission {
        authorization_id: "launch".into(),
        application: ApplicationIdentity {
            executable: "fixture".into(),
            sha256: "a".repeat(64),
        },
        arguments: vec![],
        allowed_files: vec![],
        observed_applications: vec![],
        observed_packages: vec![],
        allowed_existing_windows: vec![],
        application_startup_effects_authorized: true,
    };
    for reject_before in [false, true] {
        let mut driver = wrapper(Driver {
            known_counter: true,
            reject_before,
            ..Default::default()
        });
        assert_eq!(driver.launch(&permission).is_err(), reject_before);
        assert_eq!(driver.entered.load(Ordering::Acquire), !reject_before);
    }
}
#[test]
fn restore_is_an_observed_effect_including_rejection_failure_and_panic() {
    for known_counter in [false, true] {
        let mut driver = wrapper(Driver {
            known_counter,
            reject_before: true,
            ..Default::default()
        });
        assert!(driver.restore(&window()).is_err());
        assert_eq!(driver.entered.load(Ordering::Acquire), !known_counter);
    }
    for panic_after in [false, true] {
        let mut driver = wrapper(Driver {
            known_counter: true,
            fail_after: !panic_after,
            panic_after,
            ..Default::default()
        });
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| driver.restore(&window())));
        assert!(result.is_err() || result.unwrap().is_err());
        assert!(driver.entered.load(Ordering::Acquire));
        assert_eq!(driver.native_effect_count(), Some(1));
    }
    let mut driver = wrapper(Driver {
        known_counter: true,
        ..Default::default()
    });
    assert!(driver.restore(&window()).unwrap());
    assert!(driver.activate(&window()).unwrap());
    assert!(driver.entered.load(Ordering::Acquire));
    assert_eq!(driver.native_effect_count(), Some(2));
}
