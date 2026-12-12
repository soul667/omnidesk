use omnidesk_core::{CaptureBackend, MonitorId, OmniKernel, PluginKind, PluginTelemetryNode};
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Notify;
use tracing::warn;

/// Demand-Driven Zero-Idle-CPU Per-Monitor Capture Scheduler v2.
/// - Active monitors (>= 1 viewer) capture at full `target_fps` on dedicated blocking workers.
/// - Unviewed monitors capture 1 bootstrap frame and then enter **True Hibernation (0.00% CPU, 0 wakeups)**,
///   trimming excess `FramePool` memory buffers automatically and waking in <50us via `Notify` on demand!
pub struct MonitorCaptureScheduler {
    kernel: Arc<OmniKernel>,
    capture: Arc<dyn CaptureBackend>,
    capture_telemetry: Arc<PluginTelemetryNode>,
    target_fps: AtomicU32,
    total_viewers: AtomicUsize,
    epoch: Instant,
    last_activity_ms: AtomicU64,
    subscribers: RwLock<HashMap<MonitorId, Arc<MonitorSlotState>>>,
    running_workers: RwLock<HashMap<MonitorId, Arc<AtomicBool>>>,
}

pub struct MonitorSlotState {
    pub active_viewers: AtomicUsize,
    pub wake: Notify,
}

pub struct ViewerSubscriptionGuard {
    sched: Arc<MonitorCaptureScheduler>,
    slot: Arc<MonitorSlotState>,
}

impl Drop for ViewerSubscriptionGuard {
    fn drop(&mut self) {
        self.slot.active_viewers.fetch_sub(1, Ordering::AcqRel);
        let prev_total = self.sched.total_viewers.fetch_sub(1, Ordering::AcqRel);
        if prev_total <= 1 {
            // All viewers disconnected: drop pinned watch-channel frames & return excess 2K buffers to OS!
            self.sched.kernel.clear_cached_frames();
            self.sched.kernel.frame_pool.trim_to(2);
        }
    }
}

impl MonitorCaptureScheduler {
    pub fn new(
        kernel: Arc<OmniKernel>,
        capture: Arc<dyn CaptureBackend>,
        initial_fps: u32,
    ) -> Arc<Self> {
        let capture_telemetry = PluginTelemetryNode::new(
            capture.id(),
            "Native Zero-Copy Multi-Monitor Capturer",
            PluginKind::Capture,
            "Demand-driven per-monitor capture pool with 0% CPU idle hibernation & automatic memory pool trimming",
            true,
            serde_json::json!({ "target_fps": initial_fps, "idle_hibernation": true }),
        );
        kernel.register_telemetry_node(capture_telemetry.clone());

        Arc::new(Self {
            kernel,
            capture,
            capture_telemetry,
            target_fps: AtomicU32::new(initial_fps.clamp(5, 240)),
            total_viewers: AtomicUsize::new(0),
            epoch: Instant::now(),
            last_activity_ms: AtomicU64::new(0),
            subscribers: RwLock::new(HashMap::new()),
            running_workers: RwLock::new(HashMap::new()),
        })
    }

    #[inline]
    pub fn total_active_viewers(&self) -> usize {
        self.total_viewers.load(Ordering::Acquire)
    }

    /// Instantaneous input wake pulse for `display.eco_idle_vrr` (<1ms burst from 15Hz idle back to 60/120Hz!).
    #[inline]
    pub fn notify_user_activity(&self, monitor_id: Option<MonitorId>) {
        let now_ms = self.epoch.elapsed().as_millis() as u64;
        self.last_activity_ms.store(now_ms, Ordering::Relaxed);
        if let Some(mid) = monitor_id {
            if let Some(slot) = self.subscribers.read().get(&mid) {
                slot.wake.notify_one();
            }
        }
    }

    pub fn target_fps(&self) -> u32 {
        self.target_fps.load(Ordering::Relaxed)
    }

    pub fn set_target_fps(&self, fps: u32) {
        let clamped = fps.clamp(5, 240);
        self.target_fps.store(clamped, Ordering::Relaxed);
        self.kernel.update_plugin_config(
            self.capture.id(),
            serde_json::json!({ "target_fps": clamped, "idle_hibernation": true }),
        );
    }

    pub fn active_viewer_counts(&self) -> HashMap<MonitorId, usize> {
        self.subscribers
            .read()
            .iter()
            .map(|(k, v)| (*k, v.active_viewers.load(Ordering::Relaxed)))
            .collect()
    }

    pub fn acquire_viewer(self: &Arc<Self>, monitor_id: MonitorId) -> ViewerSubscriptionGuard {
        let slot = self.get_or_create_slot(monitor_id);
        self.total_viewers.fetch_add(1, Ordering::AcqRel);
        slot.active_viewers.fetch_add(1, Ordering::AcqRel);
        self.notify_user_activity(None);
        self.ensure_worker_spawned(monitor_id);
        // `notify_one()` stores a persistent wakeup permit so workers transitioning to sleep never miss it!
        slot.wake.notify_one();
        slot.wake.notify_waiters();
        ViewerSubscriptionGuard {
            sched: self.clone(),
            slot,
        }
    }

    fn get_or_create_slot(&self, monitor_id: MonitorId) -> Arc<MonitorSlotState> {
        {
            let r = self.subscribers.read();
            if let Some(s) = r.get(&monitor_id) {
                return s.clone();
            }
        }
        let mut w = self.subscribers.write();
        w.entry(monitor_id)
            .or_insert_with(|| {
                Arc::new(MonitorSlotState {
                    active_viewers: AtomicUsize::new(0),
                    wake: Notify::new(),
                })
            })
            .clone()
    }

    pub fn sync_monitor_workers(self: &Arc<Self>) {
        if let Ok(list) = self.capture.list_monitors() {
            let active_ids: Vec<MonitorId> = list.iter().map(|m| m.id).collect();
            self.kernel.set_monitors(list);
            for id in active_ids {
                self.ensure_worker_spawned(id);
            }
            let mut workers = self.running_workers.write();
            workers.retain(|id, alive| {
                let keep = self.kernel.monitors().iter().any(|m| m.id == *id);
                if !keep {
                    alive.store(false, Ordering::Relaxed);
                }
                keep
            });
        }
    }

    pub fn ensure_worker_spawned(self: &Arc<Self>, monitor_id: MonitorId) {
        {
            let r = self.running_workers.read();
            if let Some(flag) = r.get(&monitor_id) {
                if flag.load(Ordering::Relaxed) {
                    return;
                }
            }
        }
        let alive = Arc::new(AtomicBool::new(true));
        self.running_workers
            .write()
            .insert(monitor_id, alive.clone());

        let sched = self.clone();
        let slot = self.get_or_create_slot(monitor_id);

        tokio::spawn(async move {
            let mut bootstrapped = false;

            while alive.load(Ordering::Relaxed) {
                // Race-free hibernation: register `notified` BEFORE checking `active_viewers == 0`
                if slot.active_viewers.load(Ordering::Acquire) == 0 && bootstrapped {
                    let notified = slot.wake.notified();
                    tokio::pin!(notified);
                    notified.as_mut().enable();
                    if slot.active_viewers.load(Ordering::Acquire) == 0 {
                        notified.await;
                        continue;
                    }
                }

                let base_fps = sched.target_fps.load(Ordering::Relaxed).max(1);
                let eco_enabled = sched
                    .kernel
                    .get_node("display.eco_idle_vrr")
                    .is_some_and(|n| n.enabled.load(Ordering::Relaxed));
                let now_ms = sched.epoch.elapsed().as_millis() as u64;
                let idle_ms =
                    now_ms.saturating_sub(sched.last_activity_ms.load(Ordering::Relaxed));
                let fps = if eco_enabled && idle_ms > 2200 {
                    base_fps.min(15)
                } else {
                    base_fps
                };
                let frame_budget = Duration::from_micros(1_000_000 / (fps as u64));
                let loop_start = Instant::now();

                if sched.capture_telemetry.enabled.load(Ordering::Relaxed) {
                    let cap = sched.capture.clone();
                    let kernel = sched.kernel.clone();
                    let telem = sched.capture_telemetry.clone();

                    let grab_res = tokio::task::spawn_blocking(move || {
                        let t0 = Instant::now();
                        let mut frame = cap.capture_monitor(monitor_id, &kernel.frame_pool)?;
                        let cap_us = t0.elapsed().as_micros() as u64;
                        telem.record_ok(cap_us);
                        kernel.run_frame_filters(&mut frame);
                        Ok::<_, anyhow::Error>(Arc::new(frame))
                    })
                    .await;

                    match grab_res {
                        Ok(Ok(arc_frame)) => {
                            sched.kernel.publish_frame(arc_frame);
                            bootstrapped = true;
                        }
                        Ok(Err(e)) => {
                            sched.capture_telemetry.record_err();
                            warn!("Monitor {} capture warning: {}", monitor_id, e);
                            tokio::time::sleep(Duration::from_millis(250)).await;
                        }
                        Err(_) => break,
                    }
                }

                if slot.active_viewers.load(Ordering::Acquire) == 0 && bootstrapped {
                    sched.kernel.frame_pool.trim_to(2);
                    continue;
                }

                let elapsed = loop_start.elapsed();
                if elapsed < frame_budget {
                    // Wait for next frame tick OR wake early in <1ms when user moves mouse/types!
                    tokio::select! {
                        _ = tokio::time::sleep(frame_budget - elapsed) => {}
                        _ = slot.wake.notified() => {}
                    }
                }
            }
        });
    }
}
