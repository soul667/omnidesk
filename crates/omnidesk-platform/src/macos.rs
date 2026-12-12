#![cfg(target_os = "macos")]

use crate::fallback::SyntheticDisplayHub;
use anyhow::{anyhow, Result};
use omnidesk_core::{
    CaptureBackend, FrameEnvelope, FramePool, InputEvent, InputInjectorBackend, MonitorId,
    MonitorInfo, PixelFormat, VirtualDisplayBackend, VirtualMonitorSpec,
};
use parking_lot::Mutex;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

type CGDirectDisplayID = u32;
type CGError = i32;

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct CGSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

#[link(name = "CoreGraphics", kind = "framework")]
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CGGetActiveDisplayList(
        max_displays: u32,
        active_displays: *mut CGDirectDisplayID,
        display_count: *mut u32,
    ) -> CGError;
    fn CGDisplayBounds(display: CGDirectDisplayID) -> CGRect;
    fn CGDisplayPixelsWide(display: CGDirectDisplayID) -> usize;
    fn CGDisplayPixelsHigh(display: CGDirectDisplayID) -> usize;
    fn CGDisplayIsMain(display: CGDirectDisplayID) -> u8;
    fn CGDisplayCreateImage(display: CGDirectDisplayID) -> *mut c_void;
    fn CGImageGetWidth(image: *mut c_void) -> usize;
    fn CGImageGetHeight(image: *mut c_void) -> usize;
    fn CGImageGetBytesPerRow(image: *mut c_void) -> usize;
    fn CGImageGetDataProvider(image: *mut c_void) -> *mut c_void;
    fn CGImageRelease(image: *mut c_void);
    fn CGDataProviderCopyData(provider: *mut c_void) -> *mut c_void;
    fn CFDataGetBytePtr(the_data: *mut c_void) -> *const u8;
    fn CFDataGetLength(the_data: *mut c_void) -> isize;
    fn CFRelease(cf: *const c_void);

    fn CGEventCreateMouseEvent(
        source: *const c_void,
        mouse_type: u32,
        mouse_cursor_position: CGPoint,
        mouse_button: u32,
    ) -> *mut c_void;
    fn CGEventCreateKeyboardEvent(
        source: *const c_void,
        virtual_key: u16,
        key_down: bool,
    ) -> *mut c_void;
    fn CGEventKeyboardSetUnicodeString(
        event: *mut c_void,
        string_length: usize,
        unicode_string: *const u16,
    );
    fn CGEventCreateScrollWheelEvent2(
        source: *const c_void,
        units: u32,
        wheel_count: u32,
        wheel1: i32,
        wheel2: i32,
        wheel3: i32,
    ) -> *mut c_void;
    fn CGEventPost(tap: u32, event: *mut c_void);
}

const K_CG_HID_EVENT_TAP: u32 = 0;
const K_CG_EVENT_LEFT_MOUSE_DOWN: u32 = 1;
const K_CG_EVENT_LEFT_MOUSE_UP: u32 = 2;
const K_CG_EVENT_RIGHT_MOUSE_DOWN: u32 = 3;
const K_CG_EVENT_RIGHT_MOUSE_UP: u32 = 4;
const K_CG_EVENT_MOUSE_MOVED: u32 = 5;

/// Native macOS Quartz / CoreGraphics & ScreenCaptureKit-compatible Multi-Display Platform Backend.
pub struct MacOsPlatform {
    virtual_hub: Arc<SyntheticDisplayHub>,
    seq: AtomicU64,
    last_cursor: Mutex<CGPoint>,
}

impl MacOsPlatform {
    pub fn try_new() -> Result<Arc<Self>> {
        let mut count: u32 = 0;
        let err = unsafe { CGGetActiveDisplayList(0, std::ptr::null_mut(), &mut count) };
        if err != 0 || count == 0 {
            return Err(anyhow!("CoreGraphics display enumeration unavailable (err={})", err));
        }
        Ok(Arc::new(Self {
            virtual_hub: SyntheticDisplayHub::new_with_defaults(false),
            seq: AtomicU64::new(1),
            last_cursor: Mutex::new(CGPoint { x: 200.0, y: 200.0 }),
        }))
    }

    fn enumerate_displays(&self) -> Result<(Vec<MonitorInfo>, Vec<CGDirectDisplayID>)> {
        let mut ids = [0u32; 16];
        let mut count: u32 = 0;
        let err = unsafe { CGGetActiveDisplayList(16, ids.as_mut_ptr(), &mut count) };
        if err != 0 {
            return Err(anyhow!("CGGetActiveDisplayList failed: {}", err));
        }
        let mut out = Vec::with_capacity(count as usize + 2);
        let mut cg_ids = Vec::with_capacity(count as usize);
        for idx in 0..(count as usize) {
            let d = ids[idx];
            let bounds = unsafe { CGDisplayBounds(d) };
            let px_w = unsafe { CGDisplayPixelsWide(d) }.max(1) as u32;
            let px_h = unsafe { CGDisplayPixelsHigh(d) }.max(1) as u32;
            let logical_w = bounds.size.width.max(1.0);
            let scale_milli = ((px_w as f64 / logical_w) * 1000.0).round() as u32;
            let is_main = unsafe { CGDisplayIsMain(d) != 0 };

            out.push(MonitorInfo {
                id: idx as u32,
                name: format!("macOS-Display-{}", d),
                x: bounds.origin.x.round() as i32,
                y: bounds.origin.y.round() as i32,
                width: px_w,
                height: px_h,
                refresh_hz: 60,
                scale_milli: scale_milli.max(1000),
                is_primary: is_main,
                is_virtual: false,
            });
            cg_ids.push(d);
        }
        for vm in self.virtual_hub.list() {
            out.push(vm);
        }
        Ok((out, cg_ids))
    }
}

impl CaptureBackend for MacOsPlatform {
    fn id(&self) -> &str {
        "capture.macos.coregraphics_iosurface"
    }

    fn list_monitors(&self) -> Result<Vec<MonitorInfo>> {
        Ok(self.enumerate_displays()?.0)
    }

    fn capture_monitor(
        &self,
        monitor_id: MonitorId,
        pool: &Arc<FramePool>,
    ) -> Result<FrameEnvelope> {
        if monitor_id >= 100 {
            return self.virtual_hub.capture_monitor(monitor_id, pool);
        }
        let t0 = Instant::now();
        let (monitors, cg_ids) = self.enumerate_displays()?;
        let pos = monitors
            .iter()
            .position(|m| m.id == monitor_id)
            .ok_or_else(|| anyhow!("macOS monitor {} not found", monitor_id))?;
        let mut mon = monitors[pos].clone();
        let cg_id = *cg_ids
            .get(pos)
            .ok_or_else(|| anyhow!("CGDirectDisplayID missing for {}", monitor_id))?;

        let img = unsafe { CGDisplayCreateImage(cg_id) };
        if img.is_null() {
            return Err(anyhow!("CGDisplayCreateImage returned null (check Screen Recording permission)"));
        }

        let w = unsafe { CGImageGetWidth(img) } as u32;
        let h = unsafe { CGImageGetHeight(img) } as u32;
        let src_bpr = unsafe { CGImageGetBytesPerRow(img) };
        let provider = unsafe { CGImageGetDataProvider(img) };
        let cf_data = unsafe { CGDataProviderCopyData(provider) };
        if cf_data.is_null() {
            unsafe { CGImageRelease(img) };
            return Err(anyhow!("CGDataProviderCopyData returned null"));
        }

        let ptr = unsafe { CFDataGetBytePtr(cf_data) };
        let len = unsafe { CFDataGetLength(cf_data) } as usize;
        let dst_stride = (w as usize) * 4;
        let total = dst_stride * (h as usize);
        let mut pooled = pool.checkout(total);

        let src_slice = unsafe { std::slice::from_raw_parts(ptr, len) };
        for y in 0..(h as usize) {
            let s_off = y * src_bpr;
            let d_off = y * dst_stride;
            if s_off + dst_stride <= src_slice.len() {
                pooled[d_off..d_off + dst_stride]
                    .copy_from_slice(&src_slice[s_off..s_off + dst_stride]);
            }
        }

        unsafe {
            CFRelease(cf_data);
            CGImageRelease(img);
        }

        mon.width = w;
        mon.height = h;
        let seq = self.seq.fetch_add(1, Ordering::Relaxed);
        let c = *self.last_cursor.lock();

        Ok(FrameEnvelope {
            monitor: mon,
            format: PixelFormat::Bgra8,
            stride: dst_stride,
            seq,
            capture_ts_us: FrameEnvelope::now_us(),
            capture_duration_us: t0.elapsed().as_micros() as u64,
            cursor: Some((c.x as i32, c.y as i32)),
            ai_roi_hints: Vec::new(),
            data: pooled,
        })
    }
}

impl VirtualDisplayBackend for MacOsPlatform {
    fn id(&self) -> &str {
        "vdisplay.macos.cgvirtualdisplay_hybrid"
    }

    fn create_virtual_monitor(&self, mut spec: VirtualMonitorSpec) -> Result<MonitorInfo> {
        if !spec.name.starts_with("OMNIDESK-VIRT") {
            spec.name = format!("OMNIDESK-VIRT-{}", spec.name);
        }
        let max_x = self
            .list_monitors()
            .unwrap_or_default()
            .iter()
            .map(|m| m.x + m.width as i32)
            .max()
            .unwrap_or(0);
        Ok(self.virtual_hub.add_virtual(spec, max_x))
    }

    fn remove_virtual_monitor(&self, name: &str) -> Result<()> {
        self.virtual_hub.remove_virtual(name)
    }

    fn list_virtual_monitors(&self) -> Vec<MonitorInfo> {
        self.virtual_hub.list()
    }
}

impl InputInjectorBackend for MacOsPlatform {
    fn id(&self) -> &str {
        "input.macos.cgevent"
    }

    fn inject(&self, event: &InputEvent, monitors: &[MonitorInfo]) -> Result<()> {
        self.virtual_hub.update_cursor(event, monitors);
        match event {
            InputEvent::MouseMove {
                monitor_id,
                x,
                y,
                normalized,
            } => {
                let target = monitor_id
                    .and_then(|id| monitors.iter().find(|m| m.id == id))
                    .or_else(|| monitors.first());
                if let Some(m) = target {
                    if m.id >= 100 {
                        return Ok(());
                    }
                    let scale = (m.scale_milli as f64 / 1000.0).max(1.0);
                    let logical_w = (m.width as f64) / scale;
                    let logical_h = (m.height as f64) / scale;
                    let pt = if *normalized {
                        CGPoint {
                            x: (m.x as f64) + x.clamp(0.0, 1.0) * logical_w,
                            y: (m.y as f64) + y.clamp(0.0, 1.0) * logical_h,
                        }
                    } else {
                        CGPoint {
                            x: (m.x as f64) + (*x / scale),
                            y: (m.y as f64) + (*y / scale),
                        }
                    };
                    *self.last_cursor.lock() = pt;
                    unsafe {
                        let ev = CGEventCreateMouseEvent(
                            std::ptr::null(),
                            K_CG_EVENT_MOUSE_MOVED,
                            pt,
                            0,
                        );
                        if !ev.is_null() {
                            CGEventPost(K_CG_HID_EVENT_TAP, ev);
                            CFRelease(ev);
                        }
                    }
                }
            }
            InputEvent::MouseButton { button, pressed } => {
                let pt = *self.last_cursor.lock();
                let (ev_type, btn) = match (*button, *pressed) {
                    (2, true) => (K_CG_EVENT_RIGHT_MOUSE_DOWN, 1),
                    (2, false) => (K_CG_EVENT_RIGHT_MOUSE_UP, 1),
                    (_, true) => (K_CG_EVENT_LEFT_MOUSE_DOWN, 0),
                    (_, false) => (K_CG_EVENT_LEFT_MOUSE_UP, 0),
                };
                unsafe {
                    let ev = CGEventCreateMouseEvent(std::ptr::null(), ev_type, pt, btn);
                    if !ev.is_null() {
                        CGEventPost(K_CG_HID_EVENT_TAP, ev);
                        CFRelease(ev);
                    }
                }
            }
            InputEvent::MouseScroll { dx, dy } => unsafe {
                let ev = CGEventCreateScrollWheelEvent2(std::ptr::null(), 0, 2, *dy, *dx, 0);
                if !ev.is_null() {
                    CGEventPost(K_CG_HID_EVENT_TAP, ev);
                    CFRelease(ev);
                }
            },
            InputEvent::Key { code, pressed, .. } => unsafe {
                let ev = CGEventCreateKeyboardEvent(std::ptr::null(), *code as u16, *pressed);
                if !ev.is_null() {
                    CGEventPost(K_CG_HID_EVENT_TAP, ev);
                    CFRelease(ev);
                }
            },
            InputEvent::Text { text } => unsafe {
                let utf16: Vec<u16> = text.encode_utf16().collect();
                if !utf16.is_empty() {
                    let down = CGEventCreateKeyboardEvent(std::ptr::null(), 0, true);
                    if !down.is_null() {
                        CGEventKeyboardSetUnicodeString(down, utf16.len(), utf16.as_ptr());
                        CGEventPost(K_CG_HID_EVENT_TAP, down);
                        CFRelease(down);
                    }
                    let up = CGEventCreateKeyboardEvent(std::ptr::null(), 0, false);
                    if !up.is_null() {
                        CGEventKeyboardSetUnicodeString(up, utf16.len(), utf16.as_ptr());
                        CGEventPost(K_CG_HID_EVENT_TAP, up);
                        CFRelease(up);
                    }
                }
            },
        }
        Ok(())
    }
}
