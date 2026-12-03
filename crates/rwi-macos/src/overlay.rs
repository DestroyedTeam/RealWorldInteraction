//! AI pointer overlay: the shared A1 lens rendered by the native presenter.
//! Purely visual: it never dispatches input, never moves the real cursor and
//! never takes focus.
//!
//! AppKit work is confined to the process main thread, which pumps commands and
//! animation frames; every other thread only sends bounded commands.
use core_foundation::runloop::{CFRunLoop, kCFRunLoopDefaultMode};
use objc2::{
    msg_send,
    rc::autoreleasepool,
    runtime::{AnyClass, AnyObject, Bool},
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use serde_json::json;
use std::{
    sync::{
        Mutex, OnceLock,
        mpsc::{Receiver, Sender, SyncSender, TryRecvError, channel, sync_channel},
    },
    time::{Duration, Instant},
};

mod render;
#[cfg(test)]
use render::{HOTSPOT_PT, cocoa_origin_with_height};
use render::{SIZE_PT, cocoa_origin, create_window, present, window_dpi};

const TICK: Duration = Duration::from_millis(16);

enum Action {
    Show { point: [f64; 2], persistent: bool },
    Hide,
}

/// Commands carry a one-shot acknowledgement so receipts describe the state
/// after the overlay actually applied them.
struct Command {
    action: Action,
    ack: SyncSender<()>,
}

#[derive(Default)]
struct Status {
    created: bool,
    visible: bool,
    point: Option<[f64; 2]>,
    applied_point: Option<[f64; 2]>,
    window_id: Option<u32>,
    display_id: Option<u32>,
    dpi: Option<u32>,
    last_error: Option<String>,
}

static SENDER: OnceLock<Sender<Command>> = OnceLock::new();
static RECEIVER: OnceLock<Mutex<Option<Receiver<Command>>>> = OnceLock::new();
static STATUS: OnceLock<Mutex<Status>> = OnceLock::new();

fn status() -> &'static Mutex<Status> {
    STATUS.get_or_init(|| Mutex::new(Status::default()))
}

fn set_status(update: impl FnOnce(&mut Status)) {
    if let Ok(mut guard) = status().lock() {
        update(&mut guard);
    }
}

/// Main-thread installation: initialize AppKit once and prepare the command
/// channel. Returns false when a channel is already installed.
pub fn install() -> bool {
    let (sender, receiver) = channel();
    if SENDER.set(sender).is_err() {
        return false;
    }
    let _ = RECEIVER.set(Mutex::new(Some(receiver)));
    unsafe {
        let Some(class) = AnyClass::get(c"NSApplication") else {
            set_status(|s| s.last_error = Some("NSApplication unavailable".into()));
            return false;
        };
        let app: *mut AnyObject = msg_send![class, sharedApplication];
        if app.is_null() {
            set_status(|s| s.last_error = Some("sharedApplication returned null".into()));
            return false;
        }
        // We use a custom event pump rather than NSApplication.run, so complete
        // AppKit launch explicitly. Prohibit activation until initialization
        // finishes; no windows exist yet. Then allow nonactivating panels.
        let prohibited: Bool = msg_send![app, setActivationPolicy: 2isize];
        if !prohibited.as_bool() {
            set_status(|s| s.last_error = Some("cannot prohibit startup activation".into()));
            return false;
        }
        let _: () = msg_send![app, finishLaunching];
        let accessory: Bool = msg_send![app, setActivationPolicy: 1isize];
        if !accessory.as_bool() {
            set_status(|s| s.last_error = Some("accessory presentation unavailable".into()));
            return false;
        }
    }
    crate::live::install();
    true
}

fn dispatch(action: Action) -> bool {
    let Some(sender) = SENDER.get() else {
        return false;
    };
    let (ack, wait) = sync_channel(1);
    if sender.send(Command { action, ack }).is_err() {
        return false;
    }
    // Bounded wait: the overlay pump runs on the main thread and always acks,
    // even when window creation failed.
    wait.recv_timeout(Duration::from_secs(2)).is_ok()
}

/// Any thread: show the marker at a desktop point (global, top-left origin)
/// with natural inter-action dwell and smooth fade-out.
pub fn show_at(point: [f64; 2]) -> bool {
    dispatch(Action::Show {
        point,
        persistent: false,
    })
}

/// Any thread: show the marker persistently until hidden or replaced.
pub fn show_persistent(point: [f64; 2]) -> bool {
    dispatch(Action::Show {
        point,
        persistent: true,
    })
}

/// Any thread: hide the marker. Blocks until the overlay applied the command.
pub fn hide() -> bool {
    dispatch(Action::Hide)
}

/// The most recent shown point, if any.
pub fn last_point() -> Option<[f64; 2]> {
    status().lock().ok().and_then(|s| s.point)
}

pub fn status_json() -> serde_json::Value {
    let snapshot = status().lock().ok();
    let (created, visible, point, applied_point, window_id, display_id, dpi, last_error) = snapshot
        .as_ref()
        .map(|s| {
            (
                s.created,
                s.visible,
                s.point,
                s.applied_point,
                s.window_id,
                s.display_id,
                s.dpi,
                s.last_error.clone(),
            )
        })
        .unwrap_or((false, false, None, None, None, None, None, None));
    let last_coordinates = point.map(|p| [p[0].round() as i32, p[1].round() as i32]);
    json!({
        "implemented": true,
        "installed": SENDER.get().is_some(),
        "created": created,
        "visible": visible,
        "point": point,
        "applied_point": applied_point,
        "last_coordinates": last_coordinates,
        "coordinates_badge": true,
        "dwell_ms": rwi_pointer::DWELL_MS,
        "fade_ms": rwi_pointer::FADE_MS,
        "window_id": window_id,
        "display_id": display_id,
        "dpi": dpi,
        "material": "a1_diamond_rcu",
        "last_error": last_error,
    })
}

/// Main thread: create/show/hide the marker and animate its highlight until the
/// process ends. Never returns; call this after `install()`.
pub fn pump_forever() -> ! {
    let receiver = RECEIVER
        .get()
        .and_then(|slot| slot.lock().ok().and_then(|mut guard| guard.take()));
    let Some(receiver) = receiver else {
        loop {
            std::thread::sleep(Duration::from_secs(3600));
        }
    };
    let start = Instant::now();
    let mut window: Option<*mut AnyObject> = None;
    let mut layer: Option<*mut AnyObject> = None;
    let mut material_cache: Option<(u32, rwi_pointer::material::Material)> = None;
    let mut dpi = 192u32;
    let mut visible = false;
    let mut persistent = false;
    let mut current_point: Option<[f64; 2]> = None;
    let mut last_opacity = 1.0_f64;
    let mut last_show = Instant::now();
    let mut motion = rwi_pointer::motion::Motion::default();
    let mut animating_until: Option<Instant> = None;
    let mut live = crate::live::Presenter::default();
    loop {
        loop {
            match receiver.try_recv() {
                Ok(Command {
                    action:
                        Action::Show {
                            point,
                            persistent: is_persistent,
                        },
                    ack,
                }) => {
                    autoreleasepool(|_| {
                        if window.is_none() {
                            match unsafe { create_window(dpi, &mut material_cache) } {
                                Ok((created, view_layer)) => {
                                    window = Some(created);
                                    layer = Some(view_layer);
                                    set_status(|s| s.created = true);
                                }
                                Err(error) => {
                                    set_status(|s| s.last_error = Some(error));
                                    return;
                                }
                            }
                        }
                        let (Some(created), Some(view_layer)) = (window, layer) else {
                            return;
                        };
                        let Some(origin) = cocoa_origin(point) else {
                            set_status(|s| s.last_error = Some("primary display unknown".into()));
                            return;
                        };
                        // Order onto the target display first, then read its real
                        // backing scale so the Retina raster stays 1:1.
                        unsafe {
                            let frame = NSRect::new(
                                NSPoint::new(origin[0], origin[1]),
                                NSSize::new(SIZE_PT, SIZE_PT),
                            );
                            let _: () =
                                msg_send![created, setFrame: frame, display: true, animate: false];
                            let _: () = msg_send![created, orderFrontRegardless];
                            // This presenter pumps CFRunLoop, not NSApplication.run.
                            // Commit pending layer/window transactions explicitly.
                            if let Some(transaction) = AnyClass::get(c"CATransaction") {
                                let _: () = msg_send![transaction, flush];
                            }
                        }
                        let wanted = unsafe { window_dpi(created) };
                        if wanted != dpi {
                            dpi = wanted;
                        }
                        let now_ms = start.elapsed().as_secs_f64() * 1000.0;
                        motion.sample(point, dpi, false, now_ms);
                        motion.click(now_ms);
                        current_point = Some(point);
                        persistent = is_persistent;
                        last_opacity = 1.0;
                        match unsafe {
                            present(
                                view_layer,
                                &mut material_cache,
                                dpi,
                                motion.frame(now_ms, true),
                                current_point,
                                1.0,
                            )
                        } {
                            Ok(()) => {
                                set_status(|s| s.last_error = None);
                            }
                            Err(error) => set_status(|s| s.last_error = Some(error)),
                        }
                        visible = true;
                        last_show = Instant::now();
                        animating_until = Some(
                            Instant::now() + Duration::from_millis(rwi_pointer::HIGHLIGHT_MS + 300),
                        );
                        set_status(|s| {
                            s.visible = true;
                            s.point = Some(point);
                            s.dpi = Some(dpi);
                        });
                        // Requested coordinates are not evidence of placement.
                        // Read the window server's actual window and display back.
                        let window_number: isize = unsafe { msg_send![created, windowNumber] };
                        let mut actual = u32::try_from(window_number).ok().and_then(|id| {
                            crate::native::windows()
                                .ok()?
                                .into_iter()
                                .find(|w| w.id == id)
                        });
                        // The window server can commit a move just after the
                        // AppKit call returns. Settle reads only; never repeat
                        // the placement command or manufacture an applied point.
                        let settle = Instant::now();
                        while actual
                            .as_ref()
                            .is_none_or(|w| !hotspot_matches(w.rect, point))
                            && settle.elapsed() < Duration::from_millis(50)
                        {
                            std::thread::sleep(Duration::from_millis(5));
                            actual = u32::try_from(window_number).ok().and_then(|id| {
                                crate::native::windows()
                                    .ok()?
                                    .into_iter()
                                    .find(|w| w.id == id)
                            });
                        }
                        set_status(|s| {
                            s.window_id = u32::try_from(window_number).ok();
                            s.applied_point = actual
                                .as_ref()
                                .map(|w| [w.rect.x + w.rect.w / 2.0, w.rect.y + w.rect.h / 2.0]);
                            s.display_id = actual.as_ref().and_then(|w| {
                                crate::native::displays().ok().and_then(|ds| {
                                    crate::native::containing_display(&ds, w.rect).map(|d| d.id)
                                })
                            });
                            if s.applied_point.is_none_or(|p| {
                                (p[0] - point[0]).abs() > 1.0 || (p[1] - point[1]).abs() > 1.0
                            }) {
                                s.last_error =
                                    Some("overlay placement not confirmed by window server".into());
                            }
                        });
                    });
                    let _ = ack.send(());
                }
                Ok(Command {
                    action: Action::Hide,
                    ack,
                }) => {
                    autoreleasepool(|_| {
                        if let Some(created) = window {
                            unsafe {
                                let _: () =
                                    msg_send![created, orderOut: std::ptr::null_mut::<AnyObject>()];
                            }
                        }
                    });
                    visible = false;
                    persistent = false;
                    animating_until = None;
                    set_status(|s| s.visible = false);
                    let _ = ack.send(());
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break,
            }
        }
        // Animate the highlight while it is active, then settle smoothly into dwell.
        if animating_until.is_some() || (visible && !persistent) {
            autoreleasepool(|_| {
                if let Some(until) = animating_until {
                    if let Some(view_layer) = layer {
                        let now_ms = start.elapsed().as_secs_f64() * 1000.0;
                        let frame = motion.frame(now_ms, true);
                        if Instant::now() >= until && !frame.animating {
                            animating_until = None;
                        }
                        let _ = unsafe {
                            present(
                                view_layer,
                                &mut material_cache,
                                dpi,
                                frame,
                                current_point,
                                last_opacity,
                            )
                        };
                    } else {
                        animating_until = None;
                    }
                }
                if visible && !persistent {
                    let elapsed_ms = last_show.elapsed().as_secs_f64() * 1000.0;
                    let op = rwi_pointer::dwell_opacity(elapsed_ms, false);
                    if op <= 0.001 {
                        if let Some(created) = window {
                            unsafe {
                                let _: () =
                                    msg_send![created, orderOut: std::ptr::null_mut::<AnyObject>()];
                            }
                        }
                        visible = false;
                        last_opacity = 0.0;
                        set_status(|s| s.visible = false);
                    } else if (op - last_opacity).abs() > 0.01 {
                        last_opacity = op;
                        if let Some(view_layer) = layer {
                            unsafe {
                                let _: () = msg_send![view_layer, setOpacity: op as f32];
                                if let Some(transaction) = AnyClass::get(c"CATransaction") {
                                    let _: () = msg_send![transaction, flush];
                                }
                            }
                        }
                    }
                }
            });
        }
        // Pump the main run loop so AppKit can service its own sources: a
        // borderless window is only ordered on screen while the loop runs.
        live.tick();
        unsafe {
            let _ = CFRunLoop::run_in_mode(kCFRunLoopDefaultMode, TICK, true);
        }
    }
}

fn hotspot_matches(frame: crate::geometry::Rect, point: [f64; 2]) -> bool {
    (frame.x + frame.w / 2.0 - point[0]).abs() <= 1.0
        && (frame.y + frame.h / 2.0 - point[1]).abs() <= 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_hotspot_conversion_preserves_non_primary_display_coordinates() {
        for point in [
            [3751.0, 372.0],
            [-800.0, 300.0],
            [300.0, -500.0],
            [100.0, 1300.0],
        ] {
            let origin = cocoa_origin_with_height(point, 982.0).unwrap();
            assert_eq!(
                [origin[0] + HOTSPOT_PT, 982.0 - origin[1] - HOTSPOT_PT],
                point
            );
        }
        assert!(cocoa_origin_with_height([f64::NAN, 0.0], 982.0).is_none());
        assert!(cocoa_origin_with_height([0.0, 0.0], 0.0).is_none());
    }
}
