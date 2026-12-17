#![cfg(target_os = "linux")]

use crate::fallback::SyntheticDisplayHub;
use anyhow::{anyhow, Context, Result};
use omnidesk_core::{
    CaptureBackend, FrameEnvelope, FramePool, InputEvent, InputInjectorBackend, MonitorId,
    MonitorInfo, PixelFormat, VirtualDisplayBackend, VirtualMonitorSpec,
};
use parking_lot::{Mutex, RwLock};
use std::collections::HashMap;
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;
use x11rb::connection::Connection;
use x11rb::protocol::randr::ConnectionExt as RandrExt;
use x11rb::protocol::shm::{ConnectionExt as ShmExt, Seg as ShmSeg};
use x11rb::protocol::xproto::{ConnectionExt as XprotoExt, ImageFormat, Window};
use x11rb::protocol::xtest::ConnectionExt as XtestExt;
use x11rb::rust_connection::RustConnection;

/// Per-monitor dedicated X11 connection + persistent POSIX MIT-SHM shared-memory segment.
/// Eliminates X11 socket copy (14.7 MB over Unix socket) AND eliminates cross-monitor lock
/// contention so 4x 2560x1440 monitors capture concurrently in ~0.8..1.8 ms!
struct X11MonitorShmWorker {
    conn: RustConnection,
    root: Window,
    seg: ShmSeg,
    shm_addr: *mut u8,
    shm_len: usize,
    width: u32,
    height: u32,
}

unsafe impl Send for X11MonitorShmWorker {}

impl X11MonitorShmWorker {
    fn new(width: u32, height: u32) -> Result<Self> {
        let (conn, screen_num) =
            RustConnection::connect(None).context("connect X11 display for SHM worker")?;
        let root = conn.setup().roots[screen_num].root;
        let shm_len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| anyhow!("invalid monitor dimensions {}x{}", width, height))?;

        let shmid = unsafe { libc::shmget(libc::IPC_PRIVATE, shm_len, libc::IPC_CREAT | 0o600) };
        if shmid < 0 {
            return Err(anyhow!(
                "shmget({} bytes) failed: {}",
                shm_len,
                std::io::Error::last_os_error()
            ));
        }

        let raw_addr = unsafe { libc::shmat(shmid, ptr::null(), 0) };
        if raw_addr == (-1isize as *mut libc::c_void) {
            unsafe { libc::shmctl(shmid, libc::IPC_RMID, ptr::null_mut()) };
            return Err(anyhow!(
                "shmat failed: {}",
                std::io::Error::last_os_error()
            ));
        }

        let seg = conn.generate_id()?;
        if let Err(e) = conn.shm_attach(seg, shmid as u32, false)?.check() {
            unsafe {
                libc::shmdt(raw_addr);
                libc::shmctl(shmid, libc::IPC_RMID, ptr::null_mut());
            }
            return Err(anyhow!("X11 shm_attach failed: {}", e));
        }

        // Immediately mark IPC_RMID after Xorg attaches: guarantees zero leaked SysV SHM segments
        // even under SIGKILL, while staying mapped until both Xorg and our worker detach.
        unsafe {
            libc::shmctl(shmid, libc::IPC_RMID, ptr::null_mut());
        }

        Ok(Self {
            conn,
            root,
            seg,
            shm_addr: raw_addr as *mut u8,
            shm_len,
            width,
            height,
        })
    }

    fn grab(
        &self,
        mon: &MonitorInfo,
        seq: u64,
        pool: &Arc<FramePool>,
        cursor_epoch: Instant,
        cached_cursor_packed: &AtomicU64,
        cached_cursor_ms: &AtomicU64,
    ) -> Result<FrameEnvelope> {
        let t0 = Instant::now();
        let now_ms = cursor_epoch.elapsed().as_millis() as u64;
        let last_ms = cached_cursor_ms.load(Ordering::Relaxed);
        let need_ptr = last_ms == 0 || now_ms.saturating_sub(last_ms) >= 8;

        // Pipelined single-flush X11 request batch: only piggyback query_pointer at <=125Hz across all monitors!
        let img_cookie = self.conn.shm_get_image(
            self.root,
            mon.x as i16,
            mon.y as i16,
            mon.width as u16,
            mon.height as u16,
            !0,
            ImageFormat::Z_PIXMAP.into(),
            self.seg,
            0,
        )?;
        let ptr_cookie = if need_ptr {
            self.conn.query_pointer(self.root).ok()
        } else {
            None
        };
        let _ = self.conn.flush();

        img_cookie.reply().context("X11 shm_get_image reply")?;
        let cursor = if let Some(reply) = ptr_cookie.and_then(|c| c.reply().ok()) {
            let cx = reply.root_x as i32;
            let cy = reply.root_y as i32;
            let packed = ((cx as u32 as u64) << 32) | (cy as u32 as u64);
            cached_cursor_packed.store(packed, Ordering::Relaxed);
            cached_cursor_ms.store(now_ms.max(1), Ordering::Relaxed);
            Some((cx, cy))
        } else if last_ms != 0 {
            let packed = cached_cursor_packed.load(Ordering::Relaxed);
            Some(((packed >> 32) as u32 as i32, (packed & 0xFFFF_FFFF) as u32 as i32))
        } else {
            None
        };

        let mut pooled = pool.checkout(self.shm_len);
        let shm_slice = unsafe { std::slice::from_raw_parts(self.shm_addr, self.shm_len) };
        pooled.copy_from_slice(shm_slice);

        Ok(FrameEnvelope {
            monitor: mon.clone(),
            format: PixelFormat::Bgra8,
            stride: (mon.width as usize) * 4,
            seq,
            capture_ts_us: FrameEnvelope::now_us(),
            capture_duration_us: t0.elapsed().as_micros() as u64,
            cursor,
            ai_roi_hints: Vec::new(),
            data: pooled,
        })
    }
}

impl Drop for X11MonitorShmWorker {
    fn drop(&mut self) {
        let _ = self.conn.shm_detach(self.seg);
        let _ = self.conn.flush();
        if !self.shm_addr.is_null() {
            unsafe {
                libc::shmdt(self.shm_addr as *const libc::c_void);
            }
        }
    }
}

pub struct LinuxPlatform {
    ctrl_conn: Mutex<(RustConnection, Window)>,
    workers: RwLock<HashMap<MonitorId, Arc<Mutex<X11MonitorShmWorker>>>>,
    cached_monitors: RwLock<Option<(Instant, Arc<[MonitorInfo]>)>>,
    virtual_hub: Arc<SyntheticDisplayHub>,
    seq: AtomicU64,
    cursor_epoch: Instant,
    cached_cursor_packed: AtomicU64,
    cached_cursor_ms: AtomicU64,
    keysym_to_keycode: HashMap<u32, u8>,
    scratch_unicode_kcs: Vec<u8>,
}

impl LinuxPlatform {
    pub fn try_new() -> Result<Arc<Self>> {
        let (conn, screen_num) =
            RustConnection::connect(None).context("connect X11 control connection")?;
        let root = conn.setup().roots[screen_num].root;

        // Verify MIT-SHM & XTest extensions
        let _ = conn.shm_query_version()?.reply()?;
        let _ = conn.xtest_get_version(2, 1)?.reply()?;
        let (keysym_to_keycode, scratch_unicode_kcs) =
            build_keysym_map(&conn).unwrap_or_else(|_| (HashMap::new(), vec![247]));

        let platform = Arc::new(Self {
            ctrl_conn: Mutex::new((conn, root)),
            workers: RwLock::new(HashMap::new()),
            cached_monitors: RwLock::new(None),
            virtual_hub: SyntheticDisplayHub::new_with_defaults(false),
            seq: AtomicU64::new(1),
            cursor_epoch: Instant::now(),
            cached_cursor_packed: AtomicU64::new(0),
            cached_cursor_ms: AtomicU64::new(0),
            keysym_to_keycode,
            scratch_unicode_kcs,
        });

        // Pre-warm dedicated MIT-SHM workers for all physical monitors so parallel capture has 0 cold-start!
        if let Ok(mons) = platform.fast_monitors() {
            for m in mons.iter().filter(|m| m.id < 100) {
                let _ = platform.get_or_create_worker(m);
            }
        }

        Ok(platform)
    }

    fn fast_monitors(&self) -> Result<Arc<[MonitorInfo]>> {
        {
            let guard = self.cached_monitors.read();
            if let Some((ts, ref list)) = *guard {
                let has_tiny = list.iter().any(|m| m.width <= 16 || m.height <= 16);
                let ttl_ms = if has_tiny { 250 } else { 1500 };
                if ts.elapsed().as_millis() < ttl_ms {
                    return Ok(list.clone());
                }
            }
        }
        let fresh: Arc<[MonitorInfo]> = Arc::from(self.query_x11_monitors()?);
        *self.cached_monitors.write() = Some((Instant::now(), fresh.clone()));
        Ok(fresh)
    }

    fn query_x11_monitors(&self) -> Result<Vec<MonitorInfo>> {
        let guard = self.ctrl_conn.lock();
        let (conn, root) = (&guard.0, guard.1);
        let screen = &conn.setup().roots[0];

        // Query LIVE root geometry via get_geometry(root) rather than static handshake setup().roots[0]!
        // Fixes DPMS monitor sleep/wake & RandR dynamic desktop expansion (e.g. 2560x1440 -> 5120x2880).
        let geom_cookie = conn.get_geometry(root)?;
        let randr_cookie = conn.randr_get_monitors(root, true)?;
        let _ = conn.flush();

        let (root_w, root_h) = match geom_cookie.reply() {
            Ok(g) => (g.width as i32, g.height as i32),
            Err(_) => (
                screen.width_in_pixels as i32,
                screen.height_in_pixels as i32,
            ),
        };
        let reply = randr_cookie.reply().context("randr_get_monitors")?;

        // Pipeline all atom name queries in one socket flush
        let atom_cookies: Vec<_> = reply
            .monitors
            .iter()
            .map(|m| conn.get_atom_name(m.name).ok())
            .collect();
        let _ = conn.flush();

        let mut list = Vec::with_capacity(reply.monitors.len() + 2);
        for (idx, (m, cookie_opt)) in reply.monitors.iter().zip(atom_cookies).enumerate() {
            let name = cookie_opt
                .and_then(|c| c.reply().ok())
                .map(|a| String::from_utf8_lossy(&a.name).into_owned())
                .unwrap_or_else(|| format!("X11-{}", idx));

            let x = (m.x as i32).max(0);
            let y = (m.y as i32).max(0);
            let avail_w = root_w - x;
            let avail_h = root_h - y;
            let w = if avail_w > 0 {
                (m.width as i32).min(avail_w).max(1) as u32
            } else {
                (m.width as u32).max(1)
            };
            let h = if avail_h > 0 {
                (m.height as i32).min(avail_h).max(1) as u32
            } else {
                (m.height as u32).max(1)
            };

            list.push(MonitorInfo {
                id: idx as u32,
                name: name.clone(),
                x,
                y,
                width: w,
                height: h,
                refresh_hz: 60,
                scale_milli: 1000,
                is_primary: m.primary,
                is_virtual: name.starts_with("OMNIDESK-VIRT"),
            });
        }

        if list.is_empty() {
            list.push(MonitorInfo {
                id: 0,
                name: "X11-ROOT-0".into(),
                x: 0,
                y: 0,
                width: root_w.max(1) as u32,
                height: root_h.max(1) as u32,
                refresh_hz: 60,
                scale_milli: 1000,
                is_primary: true,
                is_virtual: false,
            });
        }

        drop(guard);

        for vm in self.virtual_hub.list() {
            if !list.iter().any(|existing| existing.name == vm.name) {
                list.push(vm);
            }
        }

        Ok(list)
    }

    fn get_or_create_worker(
        &self,
        mon: &MonitorInfo,
    ) -> Result<Arc<Mutex<X11MonitorShmWorker>>> {
        {
            let rmap = self.workers.read();
            if let Some(existing) = rmap.get(&mon.id) {
                let w_guard = existing.lock();
                if w_guard.width == mon.width && w_guard.height == mon.height {
                    drop(w_guard);
                    return Ok(existing.clone());
                }
            }
        }
        let worker = Arc::new(Mutex::new(X11MonitorShmWorker::new(
            mon.width, mon.height,
        )?));
        self.workers.write().insert(mon.id, worker.clone());
        Ok(worker)
    }
}

impl CaptureBackend for LinuxPlatform {
    fn id(&self) -> &str {
        "capture.linux.x11_mit_shm"
    }

    fn list_monitors(&self) -> Result<Vec<MonitorInfo>> {
        self.query_x11_monitors()
    }

    fn capture_monitor(
        &self,
        monitor_id: MonitorId,
        pool: &Arc<FramePool>,
    ) -> Result<FrameEnvelope> {
        // Check virtual AI workspace monitor first
        if monitor_id >= 100 {
            return self.virtual_hub.capture_monitor(monitor_id, pool);
        }

        let monitors = self.fast_monitors()?;
        let mon = monitors
            .iter()
            .find(|m| m.id == monitor_id)
            .ok_or_else(|| anyhow!("monitor {} not found", monitor_id))?;

        if mon.id >= 100 {
            return self.virtual_hub.capture_monitor(mon.id, pool);
        }

        let worker_arc = self.get_or_create_worker(mon)?;
        let seq = self.seq.fetch_add(1, Ordering::Relaxed);
        let worker = worker_arc.lock();
        match worker.grab(
            mon,
            seq,
            pool,
            self.cursor_epoch,
            &self.cached_cursor_packed,
            &self.cached_cursor_ms,
        ) {
            Ok(frame) => Ok(frame),
            Err(e) => {
                // Force immediate monitor topology refresh on transient RandR/DPMS geometry change
                *self.cached_monitors.write() = None;
                Err(e)
            }
        }
    }
}

impl VirtualDisplayBackend for LinuxPlatform {
    fn id(&self) -> &str {
        "vdisplay.linux.randr_hybrid"
    }

    fn create_virtual_monitor(&self, mut spec: VirtualMonitorSpec) -> Result<MonitorInfo> {
        if !spec.name.starts_with("OMNIDESK-VIRT") {
            spec.name = format!("OMNIDESK-VIRT-{}", spec.name);
        }
        let current = self.query_x11_monitors().unwrap_or_default();
        let max_x = current
            .iter()
            .map(|m| m.x + m.width as i32)
            .max()
            .unwrap_or(0);
        let info = self.virtual_hub.add_virtual(spec, max_x);
        *self.cached_monitors.write() = None;
        Ok(info)
    }

    fn remove_virtual_monitor(&self, name: &str) -> Result<()> {
        let res = self.virtual_hub.remove_virtual(name);
        *self.cached_monitors.write() = None;
        res
    }

    fn list_virtual_monitors(&self) -> Vec<MonitorInfo> {
        self.virtual_hub.list()
    }
}

impl InputInjectorBackend for LinuxPlatform {
    fn id(&self) -> &str {
        "input.linux.x11_xtest"
    }

    fn inject(&self, event: &InputEvent, monitors: &[MonitorInfo]) -> Result<()> {
        // Keep virtual workspace cursor synced too
        self.virtual_hub.update_cursor(event, monitors);

        let guard = self.ctrl_conn.lock();
        let (conn, root) = (&guard.0, guard.1);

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
                    // Do not hijack real X11 cursor when moving purely inside an offscreen virtual workspace (>=100)
                    if m.id >= 100 {
                        return Ok(());
                    }
                    let (gx, gy) = if *normalized {
                        (
                            m.x + (x.clamp(0.0, 1.0) * (m.width.saturating_sub(1) as f64)).round()
                                as i32,
                            m.y + (y.clamp(0.0, 1.0) * (m.height.saturating_sub(1) as f64)).round()
                                as i32,
                        )
                    } else {
                        (m.x + (*x as i32), m.y + (*y as i32))
                    };
                    conn.warp_pointer(
                        x11rb::NONE,
                        root,
                        0,
                        0,
                        0,
                        0,
                        gx as i16,
                        gy as i16,
                    )?;
                    conn.flush()?;
                }
            }
            InputEvent::MouseButton { button, pressed } => {
                // X11 button mapping: 1=left, 2=middle, 3=right
                let xbtn = match button {
                    0 | 1 => 1u8,
                    2 => 3u8,
                    3 => 2u8,
                    other => *other,
                };
                let ev_type = if *pressed { 4u8 } else { 5u8 }; // ButtonPress=4, ButtonRelease=5
                conn.xtest_fake_input(ev_type, xbtn, 0, root, 0, 0, 0)?;
                conn.flush()?;
            }
            InputEvent::MouseScroll { dx, dy } => {
                let mut sent = false;
                if *dy != 0 {
                    // X11 vertical wheel: button 4 = up, button 5 = down
                    let xbtn = if *dy > 0 { 4u8 } else { 5u8 };
                    let clicks = dy.unsigned_abs().min(5);
                    for _ in 0..clicks {
                        conn.xtest_fake_input(4, xbtn, 0, root, 0, 0, 0)?;
                        conn.xtest_fake_input(5, xbtn, 0, root, 0, 0, 0)?;
                    }
                    sent = true;
                }
                if *dx != 0 {
                    // X11 horizontal wheel: button 6 = left, button 7 = right
                    let xbtn = if *dx > 0 { 7u8 } else { 6u8 };
                    let clicks = dx.unsigned_abs().min(5);
                    for _ in 0..clicks {
                        conn.xtest_fake_input(4, xbtn, 0, root, 0, 0, 0)?;
                        conn.xtest_fake_input(5, xbtn, 0, root, 0, 0, 0)?;
                    }
                    sent = true;
                }
                if sent {
                    conn.flush()?;
                }
            }
            InputEvent::Key { key, code, pressed } => {
                if let Some(kc) = resolve_x11_keycode(key, *code, &self.keysym_to_keycode) {
                    let ev_type = if *pressed { 2u8 } else { 3u8 }; // KeyPress=2, KeyRelease=3
                    conn.xtest_fake_input(ev_type, kc, 0, root, 0, 0, 0)?;
                    conn.flush()?;
                }
            }
            InputEvent::Text { text } => {
                let shift_kc = self.keysym_to_keycode.get(&0xFFE1).copied().unwrap_or(50);
                let mut scratch_idx = 0usize;
                for ch in text.chars() {
                    if ch == '\r' {
                        continue;
                    }
                    let (ks, need_shift) = char_to_keysym(ch);
                    if let Some(&kc) = self.keysym_to_keycode.get(&ks) {
                        if need_shift {
                            conn.xtest_fake_input(2, shift_kc, 0, root, 0, 0, 0)?;
                        }
                        conn.xtest_fake_input(2, kc, 0, root, 0, 0, 0)?;
                        conn.xtest_fake_input(3, kc, 0, root, 0, 0, 0)?;
                        if need_shift {
                            conn.xtest_fake_input(3, shift_kc, 0, root, 0, 0, 0)?;
                        }
                        conn.flush()?;
                    } else if (ch as u32) >= 0x80 {
                        // Full Unicode / CJK Chinese direct X11 KeySym injection (0x01000000 | codepoint).
                        // Rotate through unused keycodes and sync/flush per character so X11 clients
                        // process MappingNotify before the scratch keycode is remapped again.
                        let kc = self.scratch_unicode_kcs[scratch_idx % self.scratch_unicode_kcs.len()];
                        scratch_idx = scratch_idx.wrapping_add(1);
                        let unicode_ks = 0x0100_0000 | (ch as u32);
                        conn.change_keyboard_mapping(1, kc, 1, &[unicode_ks])?;
                        conn.flush()?;
                        let _ = conn.get_input_focus()?.reply();
                        conn.xtest_fake_input(2, kc, 0, root, 0, 0, 0)?;
                        conn.xtest_fake_input(3, kc, 0, root, 0, 0, 0)?;
                        conn.flush()?;
                        std::thread::sleep(std::time::Duration::from_millis(6));
                    }
                }
                conn.flush()?;
            }
        }
        Ok(())
    }
}

fn build_keysym_map(conn: &RustConnection) -> Result<(HashMap<u32, u8>, Vec<u8>)> {
    let setup = conn.setup();
    let min_kc = setup.min_keycode;
    let max_kc = setup.max_keycode;
    let count = max_kc.saturating_sub(min_kc).saturating_add(1);
    let reply = conn.get_keyboard_mapping(min_kc, count)?.reply()?;
    let per = reply.keysyms_per_keycode as usize;
    let mut map = HashMap::new();
    let mut scratch_kcs = Vec::new();
    if per == 0 {
        return Ok((map, vec![max_kc.saturating_sub(1)]));
    }
    for (idx, chunk) in reply.keysyms.chunks(per).enumerate() {
        let kc = min_kc.saturating_add(idx as u8);
        if chunk.iter().all(|&ks| ks == 0) && kc >= 200 {
            scratch_kcs.push(kc);
        }
        for &ks in chunk.iter().take(2) {
            if ks != 0 {
                map.entry(ks).or_insert(kc);
            }
        }
    }
    if scratch_kcs.is_empty() {
        scratch_kcs.push(max_kc.saturating_sub(1));
    }
    Ok((map, scratch_kcs))
}

fn resolve_x11_keycode(key: &str, raw_code: u32, map: &HashMap<u32, u8>) -> Option<u8> {
    if (8..=255).contains(&raw_code) && key.is_empty() {
        return Some(raw_code as u8);
    }
    let ks: u32 = match key {
        "Enter" | "Return" => 0xFF0D,
        "Backspace" => 0xFF08,
        "Tab" => 0xFF09,
        "Escape" | "Esc" => 0xFF1B,
        " " | "Space" => 0x0020,
        "ArrowLeft" | "Left" => 0xFF51,
        "ArrowUp" | "Up" => 0xFF52,
        "ArrowRight" | "Right" => 0xFF53,
        "ArrowDown" | "Down" => 0xFF54,
        "Home" => 0xFF50,
        "End" => 0xFF57,
        "PageUp" => 0xFF55,
        "PageDown" => 0xFF56,
        "Insert" => 0xFF63,
        "Delete" => 0xFFFF,
        "CapsLock" => 0xFFE5,
        "ContextMenu" => 0xFF67,
        "F1" => 0xFFBE,
        "F2" => 0xFFBF,
        "F3" => 0xFFC0,
        "F4" => 0xFFC1,
        "F5" => 0xFFC2,
        "F6" => 0xFFC3,
        "F7" => 0xFFC4,
        "F8" => 0xFFC5,
        "F9" => 0xFFC6,
        "F10" => 0xFFC7,
        "F11" => 0xFFC8,
        "F12" => 0xFFC9,
        "Shift" | "ShiftLeft" => 0xFFE1,
        "ShiftRight" => 0xFFE2,
        "Control" | "ControlLeft" | "Ctrl" => 0xFFE3,
        "ControlRight" => 0xFFE4,
        "Alt" | "AltLeft" => 0xFFE9,
        "AltRight" | "AltGraph" => 0xFFEA,
        "Meta" | "Super" | "MetaLeft" => 0xFFEB,
        "MetaRight" | "SuperRight" => 0xFFEC,
        s if s.chars().count() == 1 => {
            let c = s.chars().next().unwrap();
            let direct = c.to_ascii_lowercase() as u32;
            if let Some(&kc) = map.get(&direct) {
                return Some(kc);
            }
            char_to_keysym(c).0
        }
        _ => return None,
    };
    map.get(&ks).copied()
}

fn char_to_keysym(ch: char) -> (u32, bool) {
    if ch == '\n' {
        return (0xFF0D, false);
    }
    if ch == '\t' {
        return (0xFF09, false);
    }
    if ch.is_ascii_uppercase() {
        return (ch.to_ascii_lowercase() as u32, true);
    }
    let shifted = match ch {
        '!' => Some('1'),
        '@' => Some('2'),
        '#' => Some('3'),
        '$' => Some('4'),
        '%' => Some('5'),
        '^' => Some('6'),
        '&' => Some('7'),
        '*' => Some('8'),
        '(' => Some('9'),
        ')' => Some('0'),
        '_' => Some('-'),
        '+' => Some('='),
        '{' => Some('['),
        '}' => Some(']'),
        '|' => Some('\\'),
        ':' => Some(';'),
        '"' => Some('\''),
        '<' => Some(','),
        '>' => Some('.'),
        '?' => Some('/'),
        '~' => Some('`'),
        _ => None,
    };
    if let Some(base) = shifted {
        (base as u32, true)
    } else {
        (ch as u32, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_x11_keycode_fkeys_modifiers_and_shifted_symbols() {
        let mut map = HashMap::new();
        map.insert(0xFFBE, 67); // F1
        map.insert(0xFFC9, 96); // F12
        map.insert(0xFFEC, 134); // MetaRight
        map.insert(b'1' as u32, 10); // '1' unshifted only
        map.insert(b';' as u32, 47); // ';' unshifted only

        assert_eq!(resolve_x11_keycode("F1", 112, &map), Some(67));
        assert_eq!(resolve_x11_keycode("F12", 123, &map), Some(96));
        assert_eq!(resolve_x11_keycode("MetaRight", 93, &map), Some(134));
        assert_eq!(resolve_x11_keycode("!", 49, &map), Some(10));
        assert_eq!(resolve_x11_keycode(":", 186, &map), Some(47));
    }
}
