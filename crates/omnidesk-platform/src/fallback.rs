use anyhow::{anyhow, Result};
use omnidesk_core::{
    CaptureBackend, FrameEnvelope, FramePool, InputEvent, InputInjectorBackend, MonitorId,
    MonitorInfo, PixelFormat, VirtualDisplayBackend, VirtualMonitorSpec,
};
use parking_lot::RwLock;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

/// High-speed synthetic multi-monitor backend used both for headless CI/servers and for
/// software virtual AI workspace monitors when all physical GPU CRTC heads are occupied.
pub struct SyntheticDisplayHub {
    monitors: RwLock<Vec<MonitorInfo>>,
    next_id: AtomicU32,
    seq: AtomicU64,
    cursor: RwLock<(i32, i32)>,
}

impl SyntheticDisplayHub {
    pub fn new_with_defaults(create_default_pair: bool) -> Arc<Self> {
        let mut initial = Vec::new();
        if create_default_pair {
            initial.push(MonitorInfo {
                id: 0,
                name: "VIRT-MAIN-0".into(),
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
                refresh_hz: 60,
                scale_milli: 1000,
                is_primary: true,
                is_virtual: true,
            });
            initial.push(MonitorInfo {
                id: 1,
                name: "VIRT-EXT-1".into(),
                x: 1920,
                y: 0,
                width: 1920,
                height: 1080,
                refresh_hz: 60,
                scale_milli: 1000,
                is_primary: false,
                is_virtual: true,
            });
        }
        Arc::new(Self {
            monitors: RwLock::new(initial),
            next_id: AtomicU32::new(100),
            seq: AtomicU64::new(1),
            cursor: RwLock::new((400, 300)),
        })
    }

    pub fn add_virtual(&self, spec: VirtualMonitorSpec, base_x: i32) -> MonitorInfo {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let info = MonitorInfo {
            id,
            name: spec.name,
            x: spec.x.unwrap_or(base_x),
            y: spec.y.unwrap_or(0),
            width: spec.width.clamp(320, 7680),
            height: spec.height.clamp(240, 4320),
            refresh_hz: spec.refresh_hz.clamp(15, 240),
            scale_milli: 1000,
            is_primary: false,
            is_virtual: true,
        };
        self.monitors.write().push(info.clone());
        info
    }

    pub fn remove_virtual(&self, name: &str) -> Result<()> {
        let mut guard = self.monitors.write();
        let before = guard.len();
        guard.retain(|m| m.name != name && m.id.to_string() != name);
        if guard.len() == before {
            return Err(anyhow!("virtual monitor '{}' not found", name));
        }
        Ok(())
    }

    pub fn list(&self) -> Vec<MonitorInfo> {
        self.monitors.read().clone()
    }

    pub fn render_synthetic_frame(
        &self,
        mon: &MonitorInfo,
        pool: &Arc<FramePool>,
    ) -> Result<FrameEnvelope> {
        let t0 = Instant::now();
        let seq = self.seq.fetch_add(1, Ordering::Relaxed);
        let stride = (mon.width as usize) * 4;
        let total = stride * (mon.height as usize);
        let mut buf = pool.checkout(total);

        // Render clean dark-slate grid + animated AI telemetry bar & live virtual cursor crosshair
        let (cx, cy) = *self.cursor.read();
        let local_cx = cx - mon.x;
        let local_cy = cy - mon.y;
        let bar_x = ((seq as u32 * 12) % mon.width) as usize;

        for y in 0..(mon.height as usize) {
            let row = &mut buf[y * stride..(y + 1) * stride];
            let is_grid_y = (y % 64) == 0;
            let base_bg: [u8; 4] = if is_grid_y {
                [46, 36, 28, 255]
            } else {
                [26, 20, 16, 255]
            };
            for chunk in row.chunks_exact_mut(4) {
                chunk.copy_from_slice(&base_bg);
            }
            // Vertical 64px grid ticks
            let mut gx = 0usize;
            while gx < mon.width as usize {
                let off = gx * 4;
                row[off..off + 4].copy_from_slice(&[52, 42, 32, 255]);
                gx += 64;
            }
            // Moving low-latency pulse indicator inside top header strip (y < 48)
            if y >= 12 && y < 36 {
                let end_x = (bar_x + 96).min(mon.width as usize);
                for x in bar_x..end_x {
                    let off = x * 4;
                    row[off..off + 4].copy_from_slice(&[235, 175, 56, 255]);
                }
            }
        }

        // Draw cursor indicator if on this virtual display
        if local_cx >= 0
            && local_cx < mon.width as i32
            && local_cy >= 0
            && local_cy < mon.height as i32
        {
            let ux = local_cx as usize;
            let uy = local_cy as usize;
            for dy in uy.saturating_sub(8)..=(uy + 8).min(mon.height as usize - 1) {
                for dx in ux.saturating_sub(8)..=(ux + 8).min(mon.width as usize - 1) {
                    if dx == ux || dy == uy {
                        let off = dy * stride + dx * 4;
                        buf[off..off + 4].copy_from_slice(&[80, 240, 120, 255]);
                    }
                }
            }
        }

        Ok(FrameEnvelope {
            monitor: mon.clone(),
            format: PixelFormat::Bgra8,
            stride,
            seq,
            capture_ts_us: FrameEnvelope::now_us(),
            capture_duration_us: t0.elapsed().as_micros() as u64,
            cursor: Some((cx, cy)),
            ai_roi_hints: Vec::new(),
            data: buf,
        })
    }

    pub fn update_cursor(&self, event: &InputEvent, monitors: &[MonitorInfo]) {
        if let InputEvent::MouseMove {
            monitor_id,
            x,
            y,
            normalized,
        } = event
        {
            let target = monitor_id
                .and_then(|id| monitors.iter().find(|m| m.id == id))
                .or_else(|| monitors.first());
            if let Some(m) = target {
                let (gx, gy) = if *normalized {
                    (
                        m.x + (x.clamp(0.0, 1.0) * (m.width as f64)) as i32,
                        m.y + (y.clamp(0.0, 1.0) * (m.height as f64)) as i32,
                    )
                } else {
                    (m.x + (*x as i32), m.y + (*y as i32))
                };
                *self.cursor.write() = (gx, gy);
            }
        }
    }
}

impl CaptureBackend for SyntheticDisplayHub {
    fn id(&self) -> &str {
        "capture.synthetic.virtual"
    }

    fn list_monitors(&self) -> Result<Vec<MonitorInfo>> {
        Ok(self.list())
    }

    fn capture_monitor(
        &self,
        monitor_id: MonitorId,
        pool: &Arc<FramePool>,
    ) -> Result<FrameEnvelope> {
        let mon = self
            .monitors
            .read()
            .iter()
            .find(|m| m.id == monitor_id)
            .cloned()
            .ok_or_else(|| anyhow!("synthetic monitor {} not found", monitor_id))?;
        self.render_synthetic_frame(&mon, pool)
    }
}

impl VirtualDisplayBackend for SyntheticDisplayHub {
    fn id(&self) -> &str {
        "vdisplay.synthetic"
    }

    fn create_virtual_monitor(&self, spec: VirtualMonitorSpec) -> Result<MonitorInfo> {
        let max_x = self
            .monitors
            .read()
            .iter()
            .map(|m| m.x + m.width as i32)
            .max()
            .unwrap_or(0);
        Ok(self.add_virtual(spec, max_x))
    }

    fn remove_virtual_monitor(&self, name: &str) -> Result<()> {
        self.remove_virtual(name)
    }

    fn list_virtual_monitors(&self) -> Vec<MonitorInfo> {
        self.list()
    }
}

impl InputInjectorBackend for SyntheticDisplayHub {
    fn id(&self) -> &str {
        "input.synthetic"
    }

    fn inject(&self, event: &InputEvent, monitors: &[MonitorInfo]) -> Result<()> {
        self.update_cursor(event, monitors);
        Ok(())
    }
}
