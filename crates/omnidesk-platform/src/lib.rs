pub mod fallback;
pub mod window_manager;

pub use window_manager::{
    activate_desktop_window, close_desktop_window, list_desktop_windows, move_window_to_monitor,
    DesktopWindowInfo,
};

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "windows")]
pub mod windows;

use fallback::SyntheticDisplayHub;
use omnidesk_core::{CaptureBackend, InputInjectorBackend, VirtualDisplayBackend};
use std::sync::Arc;
use tracing::{info, warn};

pub struct PlatformBundle {
    pub os_name: &'static str,
    pub capture: Arc<dyn CaptureBackend>,
    pub virtual_display: Arc<dyn VirtualDisplayBackend>,
    pub input: Arc<dyn InputInjectorBackend>,
    pub is_synthetic_fallback: bool,
}

/// Auto-detects the native OS display & input subsystem across Linux, macOS, and Windows,
/// gracefully degrading to a dual-screen virtual canvas in headless CI / SSH environments.
pub fn init_platform(force_synthetic: bool) -> PlatformBundle {
    if !force_synthetic {
        #[cfg(target_os = "linux")]
        {
            match linux::LinuxPlatform::try_new() {
                Ok(p) => {
                    info!("Initialized Linux X11 MIT-SHM + RandR + XTest zero-copy platform backend");
                    return PlatformBundle {
                        os_name: "linux",
                        capture: p.clone(),
                        virtual_display: p.clone(),
                        input: p,
                        is_synthetic_fallback: false,
                    };
                }
                Err(e) => {
                    warn!("Linux X11 display unavailable ({e}); falling back to synthetic multi-monitor hub");
                }
            }
        }

        #[cfg(target_os = "macos")]
        {
            match macos::MacOsPlatform::try_new() {
                Ok(p) => {
                    info!("Initialized macOS CoreGraphics + CGEvent + CGVirtualDisplay platform backend");
                    return PlatformBundle {
                        os_name: "macos",
                        capture: p.clone(),
                        virtual_display: p.clone(),
                        input: p,
                        is_synthetic_fallback: false,
                    };
                }
                Err(e) => {
                    warn!("macOS CoreGraphics display unavailable ({e}); falling back to synthetic multi-monitor hub");
                }
            }
        }

        #[cfg(target_os = "windows")]
        {
            match windows::WindowsPlatform::try_new() {
                Ok(p) => {
                    info!("Initialized Windows VirtualDesktop + SendInput + IddCx platform backend");
                    return PlatformBundle {
                        os_name: "windows",
                        capture: p.clone(),
                        virtual_display: p.clone(),
                        input: p,
                        is_synthetic_fallback: false,
                    };
                }
                Err(e) => {
                    warn!("Windows display unavailable ({e}); falling back to synthetic multi-monitor hub");
                }
            }
        }
    }

    let hub = SyntheticDisplayHub::new_with_defaults(true);
    PlatformBundle {
        os_name: std::env::consts::OS,
        capture: hub.clone(),
        virtual_display: hub.clone(),
        input: hub,
        is_synthetic_fallback: true,
    }
}
