use crate::frame::{
    FrameEnvelope, FramePool, MonitorId, MonitorInfo, VirtualMonitorSpec,
};
use crate::simd_dirty::DirtyScanResult;
use anyhow::{ensure, Result};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::watch;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginKind {
    Capture,
    VirtualDisplay,
    FrameFilter,
    Codec,
    Input,
    WasmSandbox,
    AiAgent,
    Transport,
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodecTag {
    DirtyTileQoiLz4 = 1,
    DirtyTileFastSubsampleLz4 = 2,
    H264AnnexB = 3,
    HevcAnnexB = 4,
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetQualityProfile {
    Balanced = 0,
    Lossless = 1,
    LowBandwidth = 2,
}

impl NetQualityProfile {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Lossless,
            2 => Self::LowBandwidth,
            _ => Self::Balanced,
        }
    }
}

#[derive(Debug, Clone)]
pub struct EncodedPacket {
    pub monitor_id: MonitorId,
    pub seq: u64,
    pub capture_ts_us: u64,
    pub codec_tag: CodecTag,
    pub is_keyframe: bool,
    pub width: u16,
    pub height: u16,
    pub tile_count: u16,
    pub encode_us: u64,
    pub scan_us: u64,
    pub payload: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InputEvent {
    MouseMove {
        monitor_id: Option<MonitorId>,
        x: f64,
        y: f64,
        #[serde(default)]
        normalized: bool,
    },
    MouseButton {
        button: u8,
        pressed: bool,
    },
    MouseScroll {
        dx: i32,
        dy: i32,
    },
    Key {
        #[serde(default)]
        key: String,
        #[serde(default)]
        code: u32,
        pressed: bool,
    },
    Text {
        text: String,
    },
}

pub trait CaptureBackend: Send + Sync {
    fn id(&self) -> &str;
    fn list_monitors(&self) -> Result<Vec<MonitorInfo>>;
    fn capture_monitor(
        &self,
        monitor_id: MonitorId,
        pool: &Arc<FramePool>,
    ) -> Result<FrameEnvelope>;
}

pub trait VirtualDisplayBackend: Send + Sync {
    fn id(&self) -> &str;
    fn create_virtual_monitor(&self, spec: VirtualMonitorSpec) -> Result<MonitorInfo>;
    fn remove_virtual_monitor(&self, name: &str) -> Result<()>;
    fn list_virtual_monitors(&self) -> Vec<MonitorInfo>;
}

pub trait FrameFilterPlugin: Send + Sync {
    fn id(&self) -> &str;
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn kind(&self) -> PluginKind {
        PluginKind::FrameFilter
    }
    fn process_frame(&self, frame: &mut FrameEnvelope, config: &serde_json::Value) -> Result<()>;
    /// Mask filters run separately from cursor/ROI transforms and frame observers.
    fn is_mask(&self) -> bool {
        false
    }
    fn apply_mask(&self, _: &mut FrameEnvelope, _: &serde_json::Value) -> Result<()> {
        anyhow::bail!("unsupported mask: {}", self.id())
    }
    fn default_config(&self) -> serde_json::Value {
        serde_json::json!({})
    }
}

pub trait InputFilterPlugin: Send + Sync {
    fn id(&self) -> &str;
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn filter_input(
        &self,
        event: &mut InputEvent,
        config: &serde_json::Value,
    ) -> Result<bool>;
    fn default_config(&self) -> serde_json::Value {
        serde_json::json!({})
    }
}

pub trait CodecPlugin: Send + Sync {
    fn id(&self) -> &str;
    fn name(&self) -> &str;
    fn codec_tag(&self) -> CodecTag;
    fn encode(
        &mut self,
        prev: Option<&FrameEnvelope>,
        curr: &FrameEnvelope,
        dirty: &DirtyScanResult,
        force_keyframe: bool,
    ) -> Result<Option<EncodedPacket>>;
}

pub trait InputInjectorBackend: Send + Sync {
    fn id(&self) -> &str;
    fn inject(&self, event: &InputEvent, monitors: &[MonitorInfo]) -> Result<()>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginStatusSnapshot {
    pub id: String,
    pub name: String,
    pub kind: PluginKind,
    pub description: String,
    pub enabled: bool,
    pub calls: u64,
    pub avg_us: f64,
    pub last_us: u64,
    pub errors: u64,
    pub config: serde_json::Value,
}

pub struct PluginTelemetryNode {
    pub id: String,
    pub name: String,
    pub kind: PluginKind,
    pub description: String,
    pub enabled: AtomicBool,
    pub calls: AtomicU64,
    pub total_us: AtomicU64,
    pub last_us: AtomicU64,
    pub errors: AtomicU64,
    pub config: RwLock<serde_json::Value>,
}

impl PluginTelemetryNode {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        kind: PluginKind,
        description: impl Into<String>,
        enabled: bool,
        config: serde_json::Value,
    ) -> Arc<Self> {
        Arc::new(Self {
            id: id.into(),
            name: name.into(),
            kind,
            description: description.into(),
            enabled: AtomicBool::new(enabled),
            calls: AtomicU64::new(0),
            total_us: AtomicU64::new(0),
            last_us: AtomicU64::new(0),
            errors: AtomicU64::new(0),
            config: RwLock::new(config),
        })
    }

    #[inline]
    pub fn record_ok(&self, elapsed_us: u64) {
        self.calls.fetch_add(1, Ordering::Relaxed);
        self.total_us.fetch_add(elapsed_us, Ordering::Relaxed);
        self.last_us.store(elapsed_us, Ordering::Relaxed);
    }

    #[inline]
    pub fn record_err(&self) {
        self.errors.fetch_add(1, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> PluginStatusSnapshot {
        let calls = self.calls.load(Ordering::Relaxed);
        let total = self.total_us.load(Ordering::Relaxed);
        PluginStatusSnapshot {
            id: self.id.clone(),
            name: self.name.clone(),
            kind: self.kind,
            description: self.description.clone(),
            enabled: self.enabled.load(Ordering::Relaxed),
            calls,
            avg_us: if calls > 0 {
                (total as f64) / (calls as f64)
            } else {
                0.0
            },
            last_us: self.last_us.load(Ordering::Relaxed),
            errors: self.errors.load(Ordering::Relaxed),
            config: self.config.read().clone(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FrameStage {
    Transform,
    Mask,
    Observe,
}

/// Only the checked capture path can mint a cacheable frame. A new identity on
/// every policy write also rejects off/on/off changes during capture or encode.
#[derive(Clone, Debug)]
pub struct GuardedFrame {
    frame: Arc<FrameEnvelope>,
    policy: Arc<()>,
    started: Instant,
}

impl GuardedFrame {
    pub fn pixels(&self, kernel: &OmniKernel) -> Result<&Arc<FrameEnvelope>> {
        ensure!(
            Arc::ptr_eq(&self.policy, &kernel.policy.read()),
            "frame policy changed"
        );
        Ok(&self.frame)
    }

    fn recent(&self, kernel: &OmniKernel, limit: Duration) -> bool {
        self.started.elapsed() <= limit && self.pixels(kernel).is_ok()
    }
}

/// Central Microkernel Plugin Bus & Zero-Queue-Bloat Per-Monitor Frame Broadcast Hub.
pub struct OmniKernel {
    pub frame_pool: Arc<FramePool>,
    nodes: RwLock<HashMap<String, Arc<PluginTelemetryNode>>>,
    order: RwLock<Vec<String>>,
    frame_filters: RwLock<Vec<(Arc<PluginTelemetryNode>, Arc<dyn FrameFilterPlugin>)>>,
    input_filters: RwLock<Vec<(Arc<PluginTelemetryNode>, Arc<dyn InputFilterPlugin>)>>,
    monitors: RwLock<Option<Vec<MonitorInfo>>>,
    policy: RwLock<Arc<()>>,
    frame_channels: RwLock<HashMap<MonitorId, watch::Sender<Option<GuardedFrame>>>>,
}

impl OmniKernel {
    pub fn new(pool_size: usize) -> Arc<Self> {
        Arc::new(Self {
            frame_pool: FramePool::new(pool_size),
            nodes: RwLock::new(HashMap::new()),
            order: RwLock::new(Vec::new()),
            frame_filters: RwLock::new(Vec::new()),
            input_filters: RwLock::new(Vec::new()),
            monitors: RwLock::new(None),
            policy: RwLock::new(Arc::new(())),
            frame_channels: RwLock::new(HashMap::new()),
        })
    }

    pub fn register_telemetry_node(&self, node: Arc<PluginTelemetryNode>) {
        let id = node.id.clone();
        let mut nodes = self.nodes.write();
        if !nodes.contains_key(&id) {
            self.order.write().push(id.clone());
        }
        nodes.insert(id, node);
    }

    pub fn register_frame_filter(&self, plugin: Arc<dyn FrameFilterPlugin>, enabled: bool) {
        let mut policy = self.policy.write();
        *policy = Arc::new(());
        let node = PluginTelemetryNode::new(
            plugin.id(),
            plugin.name(),
            plugin.kind(),
            plugin.description(),
            enabled,
            plugin.default_config(),
        );
        self.register_telemetry_node(node.clone());
        self.frame_filters.write().push((node, plugin));
    }

    pub fn register_input_filter(&self, plugin: Arc<dyn InputFilterPlugin>, enabled: bool) {
        let node = PluginTelemetryNode::new(
            plugin.id(),
            plugin.name(),
            PluginKind::Input,
            plugin.description(),
            enabled,
            plugin.default_config(),
        );
        self.register_telemetry_node(node.clone());
        self.input_filters.write().push((node, plugin));
    }

    /// Legacy best-effort path for the benchmark. Cannot populate the checked cache.
    pub fn run_frame_filters(&self, frame: &mut FrameEnvelope) {
        let filters = self.frame_filters.read().clone();
        for (node, plugin) in filters {
            if !node.enabled.load(Ordering::Relaxed) {
                continue;
            }
            let cfg = node.config.read().clone();
            let t0 = Instant::now();
            match plugin.process_frame(frame, &cfg) {
                Ok(()) => node.record_ok(t0.elapsed().as_micros() as u64),
                Err(_) => node.record_err(),
            }
        }
    }

    /// Fresh exports intentionally skip cursor, ROI, digest, SHM and publication.
    /// Stream observers run only after *all* masks have succeeded.
    fn capture_checked(
        &self,
        backend: &dyn CaptureBackend,
        id: MonitorId,
        stream: bool,
    ) -> Result<GuardedFrame> {
        let policy = self.policy.read().clone();
        let started = Instant::now();
        let mut frame = backend.capture_monitor(id, &self.frame_pool)?;
        let m = &frame.monitor;
        ensure!(m.id == id && m.width > 0 && m.height > 0, "invalid monitor");
        if let Some(known) = self.monitors.read().as_ref() {
            ensure!(
                known.iter().find(|mon| mon.id == id) == Some(m),
                "monitor topology mismatch"
            );
        }
        ensure!(
            m.width <= u16::MAX.into() && m.height <= u16::MAX.into(),
            "invalid size"
        );
        ensure!(
            frame.stride >= m.width as usize * 4
                && frame.stride.checked_mul(m.height as usize) == Some(frame.data.len()),
            "invalid frame layout"
        );
        // The tap copies full strides. Never expose pooled alignment padding.
        if frame.stride > m.width as usize * 4 {
            for row in frame.data.chunks_exact_mut(frame.stride) {
                row[m.width as usize * 4..].fill(0);
            }
        }

        let filters = self.frame_filters.read().clone();
        use FrameStage::{Mask, Observe, Transform};
        for stage in [Transform, Mask, Observe] {
            if !stream && stage != Mask {
                continue;
            }
            // Don't hold the policy lock over capture, WASM, encoding or I/O to clients.
            let current = self.policy.read();
            ensure!(Arc::ptr_eq(&current, &policy), "frame policy changed");
            let _observer_guard = (stage == Observe).then_some(current);
            for (node, plugin) in &filters {
                let phase = if plugin.is_mask() {
                    Mask
                } else if node.kind == PluginKind::AiAgent {
                    Observe
                } else {
                    Transform
                };
                if phase != stage || !node.enabled.load(Ordering::Relaxed) {
                    continue;
                }
                let config = node.config.read().clone();
                let t0 = Instant::now();
                let result = if stage == Mask {
                    plugin.apply_mask(&mut frame, &config)
                } else {
                    plugin.process_frame(&mut frame, &config)
                };
                match result {
                    Ok(()) => node.record_ok(t0.elapsed().as_micros() as u64),
                    Err(e) => {
                        node.record_err();
                        if stage == Mask {
                            return Err(e.context(format!("mask {} failed", node.id)));
                        }
                    }
                }
            }
        }
        let result = GuardedFrame {
            frame: Arc::new(frame),
            policy,
            started,
        };
        result.pixels(self)?;
        Ok(result)
    }

    pub fn capture_stream(
        &self,
        backend: &dyn CaptureBackend,
        id: MonitorId,
    ) -> Result<GuardedFrame> {
        self.capture_checked(backend, id, true)
    }

    pub async fn export_frame(
        self: &Arc<Self>,
        backend: Arc<dyn CaptureBackend>,
        id: MonitorId,
        fresh: bool,
    ) -> Result<GuardedFrame> {
        if !fresh {
            if let Some(hit) = self.latest_frame(id) {
                return Ok(hit);
            }
        }
        let kernel = self.clone();
        tokio::task::spawn_blocking(move || kernel.capture_checked(backend.as_ref(), id, false))
            .await?
    }

    pub fn run_input_filters(&self, event: &mut InputEvent) -> bool {
        let filters = self.input_filters.read().clone();
        for (node, plugin) in filters {
            if !node.enabled.load(Ordering::Relaxed) {
                continue;
            }
            let cfg = node.config.read().clone();
            let t0 = Instant::now();
            match plugin.filter_input(event, &cfg) {
                Ok(keep) => {
                    node.record_ok(t0.elapsed().as_micros() as u64);
                    if !keep {
                        return false;
                    }
                }
                Err(_) => node.record_err(),
            }
        }
        true
    }

    pub fn set_monitors(&self, list: Vec<MonitorInfo>) {
        let mut policy = self.policy.write();
        if self.monitors.read().as_ref() != Some(&list) {
            *policy = Arc::new(());
        }
        let mut ch = self.frame_channels.write();
        for m in &list {
            ch.entry(m.id).or_insert_with(|| watch::channel(None).0);
        }
        *self.monitors.write() = Some(list);
    }

    pub fn monitors(&self) -> Vec<MonitorInfo> {
        self.monitors.read().clone().unwrap_or_default()
    }

    /// Publishes latest frame for `monitor_id` with O(1) zero-queue-bloat semantics.
    pub fn publish_frame(&self, frame: GuardedFrame) {
        if frame.pixels(self).is_err() {
            return;
        }
        let mon_id = frame.frame.monitor.id;
        {
            let ch = self.frame_channels.read();
            if let Some(tx) = ch.get(&mon_id) {
                let _ = tx.send(Some(frame));
                return;
            }
        }
        let mut ch = self.frame_channels.write();
        let tx = ch.entry(mon_id).or_insert_with(|| watch::channel(None).0);
        let _ = tx.send(Some(frame));
    }

    pub fn subscribe_monitor(
        &self,
        monitor_id: MonitorId,
    ) -> watch::Receiver<Option<GuardedFrame>> {
        let mut rx = {
            let ch = self.frame_channels.read();
            if let Some(tx) = ch.get(&monitor_id) {
                Some(tx.subscribe())
            } else {
                None
            }
        }
        .unwrap_or_else(|| {
            let mut ch = self.frame_channels.write();
            let tx = ch
                .entry(monitor_id)
                .or_insert_with(|| watch::channel(None).0);
            tx.subscribe()
        });

        // If a fresh frame (<= 400ms old) is already available, mark unseen so new viewers render in <1ms!
        let cached = rx.borrow().clone();
        let has_fresh = cached.is_some_and(|f| f.recent(self, Duration::from_millis(400)));
        if has_fresh {
            rx.mark_changed();
        }
        rx
    }

    pub fn latest_frame(&self, monitor_id: MonitorId) -> Option<GuardedFrame> {
        let hit = self
            .frame_channels
            .read()
            .get(&monitor_id)
            .and_then(|tx| tx.borrow().clone());
        hit.filter(|f| f.recent(self, Duration::from_millis(1500)))
    }

    /// Releases pinned multi-megabyte `Arc<FrameEnvelope>` slots back to `FramePool` when 0 viewers remain.
    pub fn clear_cached_frames(&self) {
        let ch = self.frame_channels.read();
        for tx in ch.values() {
            let _ = tx.send_replace(None);
        }
    }

    pub fn list_plugins(&self) -> Vec<PluginStatusSnapshot> {
        let order = self.order.read();
        let nodes = self.nodes.read();
        order
            .iter()
            .filter_map(|id| nodes.get(id).map(|n| n.snapshot()))
            .collect()
    }

    pub fn set_plugin_enabled(&self, id: &str, enabled: bool) -> bool {
        let mut policy = self.policy.write();
        if let Some(node) = self.nodes.read().get(id) {
            *policy = Arc::new(());
            node.enabled.store(enabled, Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    pub fn update_plugin_config(&self, id: &str, config: serde_json::Value) -> bool {
        let mut policy = self.policy.write();
        if let Some(node) = self.nodes.read().get(id) {
            *policy = Arc::new(());
            *node.config.write() = config;
            true
        } else {
            false
        }
    }

    pub fn get_node(&self, id: &str) -> Option<Arc<PluginTelemetryNode>> {
        self.nodes.read().get(id).cloned()
    }
}
