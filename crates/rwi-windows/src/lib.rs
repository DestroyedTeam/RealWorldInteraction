//! Windows-native observation and opt-in grounded input. No implicit target/focus.
#[cfg(windows)]
pub mod agent_binding;
pub mod agent_contract;
pub mod app_icon;
mod contract;
#[cfg(any(windows, test))]
mod document_context;
#[cfg(any(windows, test))]
mod foreground;
#[cfg(windows)]
pub mod recovery;
#[cfg(any(windows, test))]
mod recovery_policy;
#[cfg(any(windows, test))]
mod uia_focus;
#[cfg(any(windows, test))]
mod value_guard;
pub use contract::*;
#[cfg(any(windows, test))]
mod application;
#[cfg(windows)]
pub use application::WindowsLifecycleDriver;
#[cfg(windows)]
mod capture;
#[cfg(any(windows, test))]
mod capture_policy;
#[cfg(windows)]
mod capture_wgc;
#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod input;
#[cfg(any(windows, test))]
mod input_plan;
#[cfg(any(windows, test))]
mod integrity_policy;
#[cfg(any(windows, test))]
mod live;
#[cfg(windows)]
mod native;
#[cfg(windows)]
pub mod pipe;
#[cfg(any(windows, test))]
mod pointer_feedback;
#[cfg(any(windows, test))]
mod popup_policy;
#[cfg(any(windows, test))]
mod revalidation;
#[cfg(any(windows, test))]
mod set_text_settlement;
#[cfg(any(windows, test))]
mod system_modal_policy;
#[cfg(any(windows, test))]
mod text_effect_policy;
#[cfg(windows)]
mod uia;
#[cfg(any(windows, test))]
mod uia_ancestry;
#[cfg(any(windows, test))]
mod uia_layered_text;
#[cfg(any(windows, test))]
mod uia_scroll_policy;
#[cfg(any(windows, test))]
mod uia_semantics;
#[cfg(any(windows, test))]
mod uia_walk;
#[cfg(any(windows, test))]
mod visual_policy;
#[cfg(any(windows, test))]
mod window_geometry_policy;
#[cfg(any(windows, test))]
mod window_ready_policy;
#[cfg(windows)]
pub use native::*;

/// Explicit service lifecycle, not a side effect of discovery/observation.
#[cfg(windows)]
pub fn start_pointer_feedback() -> rwi_core::Result<()> {
    pointer_feedback::start()
}
#[cfg(windows)]
pub fn stop_pointer_feedback() {
    pointer_feedback::stop();
}
