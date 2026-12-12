#![cfg(target_os = "windows")]

use crate::fallback::SyntheticDisplayHub;
use anyhow::{anyhow, Result};
use omnidesk_core::{
    CaptureBackend, FrameEnvelope, FramePool, InputEvent, InputInjectorBackend, MonitorId,
    MonitorInfo, PixelFormat, VirtualDisplayBackend, VirtualMonitorSpec,
};
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

type HMONITOR = *mut c_void;
type HDC = *mut c_void;
type HBITMAP = *mut c_void;
type HGDIOBJ = *mut c_void;
type HWND = *mut c_void;
type BOOL = i32;

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct WinPoint {
    x: i32,
    y: i32,
}

#[repr(C)]
struct MonitorInfoExW {
    cb_size: u32,
    rc_monitor: WinRect,
    rc_work: WinRect,
    dw_flags: u32,
    sz_device: [u16; 32],
}

#[repr(C)]
struct BitmapInfoHeader {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct MouseInput {
    dx: i32,
    dy: i32,
    mouse_data: u32,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct KeybdInput {
    w_vk: u16,
    w_scan: u16,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
union InputUnion {
    mi: MouseInput,
    ki: KeybdInput,
}

#[repr(C)]
struct WinInput {
    input_type: u32,
    u: InputUnion,
}

const INPUT_MOUSE: u32 = 0;
const INPUT_KEYBOARD: u32 = 1;
const MOUSEEVENTF_MOVE: u32 = 0x0001;
const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
const MOUSEEVENTF_WHEEL: u32 = 0x0800;
const MOUSEEVENTF_VIRTUALDESK: u32 = 0x4000;
const MOUSEEVENTF_ABSOLUTE: u32 = 0x8000;
const KEYEVENTF_KEYUP: u32 = 0x0002;
const KEYEVENTF_UNICODE: u32 = 0x0004;
const SRCCOPY: u32 = 0x00CC0020;

#[link(name = "user32")]
#[link(name = "gdi32")]
extern "system" {
    fn EnumDisplayMonitors(
        hdc: HDC,
        lprc_clip: *const WinRect,
        lpfn_enum: unsafe extern "system" fn(HMONITOR, HDC, *mut WinRect, isize) -> BOOL,
        dw_data: isize,
    ) -> BOOL;
    fn GetMonitorInfoW(hmonitor: HMONITOR, lpmi: *mut MonitorInfoExW) -> BOOL;
    fn GetDC(hwnd: HWND) -> HDC;
    fn ReleaseDC(hwnd: HWND, hdc: HDC) -> i32;
    fn CreateCompatibleDC(hdc: HDC) -> HDC;
    fn DeleteDC(hdc: HDC) -> BOOL;
    fn CreateCompatibleBitmap(hdc: HDC, cx: i32, cy: i32) -> HBITMAP;
    fn SelectObject(hdc: HDC, h: HGDIOBJ) -> HGDIOBJ;
    fn DeleteObject(ho: HGDIOBJ) -> BOOL;
    fn BitBlt(
        hdc: HDC,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        hdc_src: HDC,
        x1: i32,
        y1: i32,
        rop: u32,
    ) -> BOOL;
    fn GetDIBits(
        hdc: HDC,
        hbm: HBITMAP,
        start: u32,
        c_lines: u32,
        lpv_bits: *mut c_void,
        lpbmi: *mut BitmapInfoHeader,
        usage: u32,
    ) -> i32;
    fn GetCursorPos(lp_point: *mut WinPoint) -> BOOL;
    fn GetSystemMetrics(n_index: i32) -> i32;
    fn SendInput(c_inputs: u32, p_inputs: *const WinInput, cb_size: i32) -> u32;
}

unsafe extern "system" fn enum_mon_proc(
    hmon: HMONITOR,
    _hdc: HDC,
    _rc: *mut WinRect,
    data: isize,
) -> BOOL {
    let vec = &mut *(data as *mut Vec<MonitorInfo>);
    let mut mi = MonitorInfoExW {
        cb_size: std::mem::size_of::<MonitorInfoExW>() as u32,
        rc_monitor: WinRect::default(),
        rc_work: WinRect::default(),
        dw_flags: 0,
        sz_device: [0u16; 32],
    };
    if GetMonitorInfoW(hmon, &mut mi) != 0 {
        let nul = mi
            .sz_device
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(mi.sz_device.len());
        let name = String::from_utf16_lossy(&mi.sz_device[..nul]);
        let w = (mi.rc_monitor.right - mi.rc_monitor.left).max(1) as u32;
        let h = (mi.rc_monitor.bottom - mi.rc_monitor.top).max(1) as u32;
        let id = vec.len() as u32;
        vec.push(MonitorInfo {
            id,
            name,
            x: mi.rc_monitor.left,
            y: mi.rc_monitor.top,
            width: w,
            height: h,
            refresh_hz: 60,
            scale_milli: 1000,
            is_primary: (mi.dw_flags & 1) != 0,
            is_virtual: false,
        });
    }
    1
}

/// Native Windows Multi-Monitor VirtualDesktop & IddCx Hybrid Platform Backend.
pub struct WindowsPlatform {
    virtual_hub: Arc<SyntheticDisplayHub>,
    seq: AtomicU64,
}

impl WindowsPlatform {
    pub fn try_new() -> Result<Arc<Self>> {
        let p = Arc::new(Self {
            virtual_hub: SyntheticDisplayHub::new_with_defaults(false),
            seq: AtomicU64::new(1),
        });
        if p.list_monitors()?.is_empty() {
            return Err(anyhow!("no Windows display monitors detected"));
        }
        Ok(p)
    }
}

impl CaptureBackend for WindowsPlatform {
    fn id(&self) -> &str {
        "capture.windows.gdi_dxgi_hybrid"
    }

    fn list_monitors(&self) -> Result<Vec<MonitorInfo>> {
        let mut list: Vec<MonitorInfo> = Vec::new();
        unsafe {
            EnumDisplayMonitors(
                std::ptr::null_mut(),
                std::ptr::null(),
                enum_mon_proc,
                (&mut list as *mut Vec<MonitorInfo>) as isize,
            );
        }
        for vm in self.virtual_hub.list() {
            list.push(vm);
        }
        Ok(list)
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
        let mon = self
            .list_monitors()?
            .into_iter()
            .find(|m| m.id == monitor_id)
            .ok_or_else(|| anyhow!("Windows monitor {} not found", monitor_id))?;

        let stride = (mon.width as usize) * 4;
        let total = stride * (mon.height as usize);
        let mut pooled = pool.checkout(total);

        unsafe {
            let screen_dc = GetDC(std::ptr::null_mut());
            if screen_dc.is_null() {
                return Err(anyhow!("GetDC failed"));
            }
            let mem_dc = CreateCompatibleDC(screen_dc);
            let bmp = CreateCompatibleBitmap(screen_dc, mon.width as i32, mon.height as i32);
            let old = SelectObject(mem_dc, bmp);

            BitBlt(
                mem_dc,
                0,
                0,
                mon.width as i32,
                mon.height as i32,
                screen_dc,
                mon.x,
                mon.y,
                SRCCOPY,
            );

            let mut bmi = BitmapInfoHeader {
                bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                bi_width: mon.width as i32,
                bi_height: -(mon.height as i32), // Top-down BGRA!
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: 0,
                bi_size_image: total as u32,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            };

            GetDIBits(
                mem_dc,
                bmp,
                0,
                mon.height,
                pooled.as_mut_ptr() as *mut c_void,
                &mut bmi,
                0,
            );

            SelectObject(mem_dc, old);
            DeleteObject(bmp);
            DeleteDC(mem_dc);
            ReleaseDC(std::ptr::null_mut(), screen_dc);
        }

        let mut pt = WinPoint::default();
        let cursor = unsafe {
            if GetCursorPos(&mut pt) != 0 {
                Some((pt.x, pt.y))
            } else {
                None
            }
        };

        Ok(FrameEnvelope {
            monitor: mon,
            format: PixelFormat::Bgra8,
            stride,
            seq: self.seq.fetch_add(1, Ordering::Relaxed),
            capture_ts_us: FrameEnvelope::now_us(),
            capture_duration_us: t0.elapsed().as_micros() as u64,
            cursor,
            ai_roi_hints: Vec::new(),
            data: pooled,
        })
    }
}

impl VirtualDisplayBackend for WindowsPlatform {
    fn id(&self) -> &str {
        "vdisplay.windows.iddcx_hybrid"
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

impl InputInjectorBackend for WindowsPlatform {
    fn id(&self) -> &str {
        "input.windows.sendinput_virtualdesk"
    }

    fn inject(&self, event: &InputEvent, monitors: &[MonitorInfo]) -> Result<()> {
        self.virtual_hub.update_cursor(event, monitors);
        unsafe {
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
                        let (gx, gy) = if *normalized {
                            (
                                m.x as f64 + x.clamp(0.0, 1.0) * (m.width as f64),
                                m.y as f64 + y.clamp(0.0, 1.0) * (m.height as f64),
                            )
                        } else {
                            (m.x as f64 + *x, m.y as f64 + *y)
                        };
                        let vx = GetSystemMetrics(76) as f64; // SM_XVIRTUALSCREEN
                        let vy = GetSystemMetrics(77) as f64; // SM_YVIRTUALSCREEN
                        let vw = (GetSystemMetrics(78).max(1)) as f64; // SM_CXVIRTUALSCREEN
                        let vh = (GetSystemMetrics(79).max(1)) as f64; // SM_CYVIRTUALSCREEN

                        let norm_dx = (((gx - vx) / vw) * 65535.0).round() as i32;
                        let norm_dy = (((gy - vy) / vh) * 65535.0).round() as i32;
                        let inp = WinInput {
                            input_type: INPUT_MOUSE,
                            u: InputUnion {
                                mi: MouseInput {
                                    dx: norm_dx,
                                    dy: norm_dy,
                                    mouse_data: 0,
                                    dw_flags: MOUSEEVENTF_MOVE
                                        | MOUSEEVENTF_ABSOLUTE
                                        | MOUSEEVENTF_VIRTUALDESK,
                                    time: 0,
                                    dw_extra_info: 0,
                                },
                            },
                        };
                        SendInput(1, &inp, std::mem::size_of::<WinInput>() as i32);
                    }
                }
                InputEvent::MouseButton { button, pressed } => {
                    let flags = match (*button, *pressed) {
                        (2, true) => MOUSEEVENTF_RIGHTDOWN,
                        (2, false) => MOUSEEVENTF_RIGHTUP,
                        (_, true) => MOUSEEVENTF_LEFTDOWN,
                        (_, false) => MOUSEEVENTF_LEFTUP,
                    };
                    let inp = WinInput {
                        input_type: INPUT_MOUSE,
                        u: InputUnion {
                            mi: MouseInput {
                                dx: 0,
                                dy: 0,
                                mouse_data: 0,
                                dw_flags: flags,
                                time: 0,
                                dw_extra_info: 0,
                            },
                        },
                    };
                    SendInput(1, &inp, std::mem::size_of::<WinInput>() as i32);
                }
                InputEvent::MouseScroll { dy, .. } => {
                    let inp = WinInput {
                        input_type: INPUT_MOUSE,
                        u: InputUnion {
                            mi: MouseInput {
                                dx: 0,
                                dy: 0,
                                mouse_data: (*dy * 120) as u32,
                                dw_flags: MOUSEEVENTF_WHEEL,
                                time: 0,
                                dw_extra_info: 0,
                            },
                        },
                    };
                    SendInput(1, &inp, std::mem::size_of::<WinInput>() as i32);
                }
                InputEvent::Key { code, pressed, .. } => {
                    let inp = WinInput {
                        input_type: INPUT_KEYBOARD,
                        u: InputUnion {
                            ki: KeybdInput {
                                w_vk: *code as u16,
                                w_scan: 0,
                                dw_flags: if *pressed { 0 } else { KEYEVENTF_KEYUP },
                                time: 0,
                                dw_extra_info: 0,
                            },
                        },
                    };
                    SendInput(1, &inp, std::mem::size_of::<WinInput>() as i32);
                }
                InputEvent::Text { text } => {
                    for utf16 in text.encode_utf16() {
                        for flag in [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP] {
                            let inp = WinInput {
                                input_type: INPUT_KEYBOARD,
                                u: InputUnion {
                                    ki: KeybdInput {
                                        w_vk: 0,
                                        w_scan: utf16,
                                        dw_flags: flag,
                                        time: 0,
                                        dw_extra_info: 0,
                                    },
                                },
                            };
                            SendInput(1, &inp, std::mem::size_of::<WinInput>() as i32);
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
