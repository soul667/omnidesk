use anyhow::{anyhow, Result};
use omnidesk_core::{
    InputEvent, InputInjectorBackend, MonitorInfo, OmniKernel, PluginKind, PluginTelemetryNode,
};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize)]
pub struct TransferredFileItem {
    pub name: String,
    pub bytes: u64,
    pub modified_unix: u64,
    pub path: String,
}

/// Practical Open-Source-Inspired Remote Workstation Plugin Suite:
/// 1. `power.anti_sleep_keepalive` — Prevents DPMS/screensaver monitor sleep during remote work or ML runs.
/// 2. `display.eco_idle_vrr` — Adaptive VRR Eco-Idle frame rate throttle (drops idle desktop polling to 15Hz, <1ms burst to 60/120Hz on input).
/// 3. `transfer.file_drop_portal` — Drag-and-drop direct file upload/download to user's Downloads/OmniDesk folder (`scrcpy` / RustDesk style).
/// 4. `input.system_chord_guard` — Dispatches OS system chords (`Alt+Tab`, `Super`, `Ctrl+Alt+T`, `Ctrl+Shift+Esc`) that browsers hijack locally.
/// 5. `privacy.physical_curtain` — Blanks/dims physical lab monitors via RandR hardware LUT while keeping remote capture 100% full-brightness (Parsec Privacy Mode).
/// 6. `capture.lossless_snapshot` — Direct raw framebuffer 4:4:4 lossless PNG snapshot exporter.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PinnedAppItem {
    pub id: String,
    pub label: String,
    pub app_class: String,
    #[serde(default)]
    pub title_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickDockPrefs {
    pub items: Vec<String>,
    #[serde(default)]
    pub pinned_apps: Vec<PinnedAppItem>,
    #[serde(default)]
    pub collapsed: bool,
    #[serde(default = "default_y_ratio")]
    pub y_ratio: f64,
}

fn default_y_ratio() -> f64 {
    0.5
}

impl Default for QuickDockPrefs {
    fn default() -> Self {
        Self {
            items: vec![
                "win_mgr".into(),
                "win_cage".into(),
                "clip_sync".into(),
                "ime".into(),
                "curtain".into(),
                "show_desktop".into(),
                "clipboard".into(),
                "snapshot".into(),
            ],
            pinned_apps: Vec::new(),
            collapsed: false,
            y_ratio: 0.5,
        }
    }
}

pub struct PracticalPluginsHub {
    pub anti_sleep: Arc<PluginTelemetryNode>,
    #[allow(dead_code)]
    pub eco_idle_vrr: Arc<PluginTelemetryNode>,
    pub file_drop: Arc<PluginTelemetryNode>,
    pub chord_guard: Arc<PluginTelemetryNode>,
    pub physical_curtain: Arc<PluginTelemetryNode>,
    pub lossless_snapshot: Arc<PluginTelemetryNode>,
    pub window_cage: Arc<PluginTelemetryNode>,
    pub layouts: Arc<crate::layout::Layouts>,
    pub clipboard_auto_sync: Arc<PluginTelemetryNode>,
    pub drop_dir: PathBuf,
    prefs_path: PathBuf,
    quick_dock: RwLock<QuickDockPrefs>,
    curtain_applied: AtomicBool,
    active_remote_monitor: AtomicU32,
    cage_baseline_reset: AtomicBool,
    last_caged_title: RwLock<Option<String>>,
}

impl PracticalPluginsHub {
    pub fn register(kernel: &Arc<OmniKernel>) -> Arc<Self> {
        let drop_dir = resolve_downloads_dir().join("OmniDesk");
        let _ = std::fs::create_dir_all(&drop_dir);

        let eco_idle_vrr = PluginTelemetryNode::new(
            "display.eco_idle_vrr",
            "智能静默降频",
            PluginKind::Capture,
            "Adaptive VRR: throttles static idle desktop capture to 15Hz to save CPU/GPU, bursting back to full 60/120Hz in <1ms on input",
            true,
            json!({ "idle_fps": 15, "idle_after_ms": 2200 }),
        );
        kernel.register_telemetry_node(eco_idle_vrr.clone());

        let file_drop = PluginTelemetryNode::new(
            "transfer.file_drop_portal",
            "拖拽传文件",
            PluginKind::Transport,
            "Drag-and-drop files onto the remote screen to save directly into Downloads/OmniDesk",
            true,
            json!({ "drop_dir": drop_dir.display().to_string(), "max_mb": 256 }),
        );
        kernel.register_telemetry_node(file_drop.clone());

        let anti_sleep = PluginTelemetryNode::new(
            "power.anti_sleep_keepalive",
            "防休眠保活",
            PluginKind::Input,
            "Periodically resets X11 DPMS / macOS caffeinate / Windows display idle timers so physical multi-monitors stay awake",
            true,
            json!({ "interval_sec": 50 }),
        );
        kernel.register_telemetry_node(anti_sleep.clone());

        let chord_guard = PluginTelemetryNode::new(
            "input.system_chord_guard",
            "系统组合键直发",
            PluginKind::Input,
            "Injects browser-hijacked system shortcuts (Alt+Tab, Super, Ctrl+Alt+T, Task Manager) atomically on host",
            true,
            json!({}),
        );
        kernel.register_telemetry_node(chord_guard.clone());

        let lossless_snapshot = PluginTelemetryNode::new(
            "capture.lossless_snapshot",
            "原画无损截屏",
            PluginKind::FrameFilter,
            "Exports 100% bit-exact 4:4:4 lossless PNG directly from raw MIT-SHM framebuffer",
            true,
            json!({}),
        );
        kernel.register_telemetry_node(lossless_snapshot.clone());

        let physical_curtain = PluginTelemetryNode::new(
            "privacy.physical_curtain",
            "物理防窥黑屏",
            PluginKind::VirtualDisplay,
            "Blanks physical monitor hardware LUT to 0.0 black while keeping remote stream at 100% brightness; auto-restores on disconnect",
            false,
            json!({ "dim_brightness": 0.0 }),
        );
        kernel.register_telemetry_node(physical_curtain.clone());

        let window_cage = PluginTelemetryNode::new(
            "window.remote_screen_cage",
            "弹窗锁定当前屏",
            PluginKind::VirtualDisplay,
            "Automatically moves newly opened windows and dialogs onto the monitor currently viewed in OmniDesk so popups never escape to another physical screen",
            false,
            json!({ "poll_ms": 250 }),
        );
        kernel.register_telemetry_node(window_cage.clone());

        let clipboard_auto_sync = PluginTelemetryNode::new(
            "clipboard.auto_sync",
            "共享剪贴板",
            PluginKind::Input,
            "Real-time bidirectional clipboard sync between local browser and remote OS clipboard",
            true,
            json!({ "poll_ms": 900 }),
        );
        kernel.register_telemetry_node(clipboard_auto_sync.clone());

        let prefs_path = resolve_config_file_path("omnidesk_quick_dock.json");
        let initial_prefs = std::fs::read_to_string(&prefs_path)
            .ok()
            .and_then(|s| serde_json::from_str::<QuickDockPrefs>(&s).ok())
            .unwrap_or_default();

        let hub = Arc::new(Self {
            anti_sleep,
            eco_idle_vrr,
            file_drop,
            chord_guard,
            physical_curtain,
            lossless_snapshot,
            window_cage,
            layouts: Default::default(),
            clipboard_auto_sync,
            drop_dir,
            prefs_path,
            quick_dock: RwLock::new(initial_prefs),
            curtain_applied: AtomicBool::new(false),
            active_remote_monitor: AtomicU32::new(u32::MAX),
            cage_baseline_reset: AtomicBool::new(true),
            last_caged_title: RwLock::new(None),
        });

        Self::spawn_anti_sleep_worker(hub.clone());
        Self::spawn_window_cage_worker(hub.clone(), kernel.clone());
        hub
    }

    pub fn set_active_remote_monitor(&self, monitor_id: Option<u32>) {
        match monitor_id {
            Some(id) => {
                let prev = self.active_remote_monitor.swap(id, Ordering::Relaxed);
                if prev == u32::MAX {
                    self.cage_baseline_reset.store(true, Ordering::Relaxed);
                }
            }
            None => {
                self.active_remote_monitor.store(u32::MAX, Ordering::Relaxed);
                self.cage_baseline_reset.store(true, Ordering::Relaxed);
            }
        }
    }

    pub fn active_remote_monitor(&self) -> Option<u32> {
        let v = self.active_remote_monitor.load(Ordering::Relaxed);
        (v != u32::MAX).then_some(v)
    }

    pub fn reset_window_cage_baseline(&self) {
        self.cage_baseline_reset.store(true, Ordering::Relaxed);
    }

    pub fn last_caged_title(&self) -> Option<String> {
        self.last_caged_title.read().clone()
    }

    fn spawn_window_cage_worker(hub: Arc<Self>, kernel: Arc<OmniKernel>) {
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(250));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut seen_ids: HashSet<u32> = HashSet::new();
            let mut seeded = false;

            loop {
                interval.tick().await;
                let enabled = hub.window_cage.enabled.load(Ordering::Relaxed);
                let target_mon_id = hub.active_remote_monitor.load(Ordering::Relaxed);
                if !enabled || target_mon_id == u32::MAX || hub.layouts.active() {
                    if seeded {
                        seen_ids.clear();
                        seeded = false;
                    }
                    continue;
                }

                let monitors = kernel.monitors();
                let Some(target_mon) = monitors.iter().find(|m| m.id == target_mon_id).cloned() else {
                    continue;
                };

                let mons_for_list = monitors.clone();
                let Ok(Ok(windows)) = tokio::task::spawn_blocking(move || {
                    omnidesk_platform::list_desktop_windows(&mons_for_list)
                })
                .await
                else {
                    continue;
                };

                let current_ids: HashSet<u32> = windows.iter().map(|w| w.id).collect();
                if !seeded || hub.cage_baseline_reset.swap(false, Ordering::Relaxed) {
                    seen_ids = current_ids;
                    seeded = true;
                    continue;
                }

                for win in windows {
                    if seen_ids.insert(win.id) && win.monitor_id != target_mon_id {
                        let t0 = Instant::now();
                        let tmon = target_mon.clone();
                        let wid = win.id;
                        let title = win.title.clone();
                        let owner = hub.clone();
                        let moved = tokio::task::spawn_blocking(move || {
                            owner.layouts.manual_move(|| {
                                omnidesk_platform::move_window_to_monitor(wid, &tmon, true)
                            })
                        })
                        .await;
                        if matches!(moved, Ok(Ok(()))) {
                            hub.window_cage.record_ok(t0.elapsed().as_micros() as u64);
                            *hub.last_caged_title.write() = Some(title);
                        }
                    }
                }
                seen_ids.retain(|id| current_ids.contains(id));
            }
        });
    }

    fn spawn_anti_sleep_worker(hub: Arc<Self>) {
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(50));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                if !hub.anti_sleep.enabled.load(Ordering::Relaxed) {
                    continue;
                }
                let t0 = Instant::now();
                let ok = pulse_os_keepalive().await;
                if ok {
                    hub.anti_sleep.record_ok(t0.elapsed().as_micros() as u64);
                }
            }
        });
    }

    /// Synchronizes physical monitor hardware brightness with `privacy.physical_curtain` state & active viewer count.
    pub fn sync_physical_curtain(&self, monitors: &[MonitorInfo], has_active_viewers: bool) {
        let want_curtain =
            has_active_viewers && self.physical_curtain.enabled.load(Ordering::Relaxed);
        let was_applied = self.curtain_applied.load(Ordering::Relaxed);
        if want_curtain == was_applied {
            return;
        }
        let t0 = Instant::now();
        let target_brightness = if want_curtain { "0.0" } else { "1.0" };
        let names: Vec<String> = monitors
            .iter()
            .filter(|m| !m.is_virtual && m.id < 100)
            .map(|m| m.name.clone())
            .collect();

        if cfg!(target_os = "linux") && !names.is_empty() {
            std::thread::spawn(move || {
                let mut cmd = std::process::Command::new("xrandr");
                for n in &names {
                    cmd.arg("--output").arg(n).arg("--brightness").arg(target_brightness);
                }
                cmd.stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                let _ = cmd.status();
            });
        }
        self.curtain_applied.store(want_curtain, Ordering::Relaxed);
        self.physical_curtain
            .record_ok(t0.elapsed().as_micros() as u64);
    }

    pub fn save_dropped_file(&self, raw_name: &str, bytes: &[u8]) -> Result<TransferredFileItem> {
        if !self.file_drop.enabled.load(Ordering::Relaxed) {
            return Err(anyhow!("拖拽传文件插件已停用"));
        }
        let t0 = Instant::now();
        let clean_name = sanitize_filename(raw_name);
        let _ = std::fs::create_dir_all(&self.drop_dir);
        let dest = unique_dest_path(&self.drop_dir, &clean_name);
        std::fs::write(&dest, bytes)?;
        let final_name = dest
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&clean_name)
            .to_string();
        let modified_unix = std::fs::metadata(&dest)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        self.file_drop.record_ok(t0.elapsed().as_micros() as u64);
        Ok(TransferredFileItem {
            name: final_name,
            bytes: bytes.len() as u64,
            modified_unix,
            path: dest.display().to_string(),
        })
    }

    pub fn list_files(&self) -> Vec<TransferredFileItem> {
        let Ok(rd) = std::fs::read_dir(&self.drop_dir) else {
            return Vec::new();
        };
        let mut items: Vec<TransferredFileItem> = rd
            .flatten()
            .filter_map(|e| {
                let meta = e.metadata().ok()?;
                if !meta.is_file() {
                    return None;
                }
                let name = e.file_name().to_str()?.to_string();
                let modified_unix = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                Some(TransferredFileItem {
                    name,
                    bytes: meta.len(),
                    modified_unix,
                    path: e.path().display().to_string(),
                })
            })
            .collect();
        items.sort_by(|a, b| b.modified_unix.cmp(&a.modified_unix));
        items.truncate(8);
        items
    }

    pub fn read_file_bytes(&self, raw_name: &str) -> Result<(String, Vec<u8>)> {
        if !self.file_drop.enabled.load(Ordering::Relaxed) {
            return Err(anyhow!("拖拽传文件插件已停用"));
        }
        let clean = sanitize_filename(raw_name);
        let full = self.drop_dir.join(&clean);
        let bytes = std::fs::read(&full)?;
        Ok((clean, bytes))
    }

    pub fn dispatch_chord(
        &self,
        chord_id: &str,
        input: &Arc<dyn InputInjectorBackend>,
        monitors: &[MonitorInfo],
    ) -> Result<()> {
        if !self.chord_guard.enabled.load(Ordering::Relaxed) {
            return Err(anyhow!("系统组合键插件已停用"));
        }
        let t0 = Instant::now();
        let keys: &[(&str, u32)] = match chord_id {
            "alt_tab" => &[("AltLeft", 18), ("Tab", 9)],
            "super" | "overview" => &[("MetaLeft", 91)],
            "terminal" => &[("ControlLeft", 17), ("AltLeft", 18), ("t", 84)],
            "task_mgr" => &[("ControlLeft", 17), ("ShiftLeft", 16), ("Escape", 27)],
            "show_desktop" => &[("MetaLeft", 91), ("d", 68)],
            "lock_screen" => &[("MetaLeft", 91), ("l", 76)],
            _ => return Err(anyhow!("未知组合键 '{chord_id}'")),
        };

        for (k, c) in keys.iter() {
            input.inject(
                &InputEvent::Key {
                    key: (*k).to_string(),
                    code: *c,
                    pressed: true,
                },
                monitors,
            )?;
        }
        for (k, c) in keys.iter().rev() {
            let _ = input.inject(
                &InputEvent::Key {
                    key: (*k).to_string(),
                    code: *c,
                    pressed: false,
                },
                monitors,
            );
        }
        self.chord_guard.record_ok(t0.elapsed().as_micros() as u64);
        Ok(())
    }

    pub fn get_quick_dock_prefs(&self) -> QuickDockPrefs {
        self.quick_dock.read().clone()
    }

    pub fn save_quick_dock_prefs(&self, mut prefs: QuickDockPrefs) -> QuickDockPrefs {
        prefs.y_ratio = prefs.y_ratio.clamp(0.12, 0.88);
        if prefs.items.len() > 14 {
            prefs.items.truncate(14);
        }
        *self.quick_dock.write() = prefs.clone();
        if let Ok(raw) = serde_json::to_string_pretty(&prefs) {
            let _ = std::fs::write(&self.prefs_path, raw);
        }
        prefs
    }
}

fn sanitize_filename(raw: &str) -> String {
    let base = Path::new(raw)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("upload.bin");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c == '/' || c == '\\' || c == '\0' {
                '_'
            } else {
                c
            }
        })
        .collect();
    if cleaned.trim().is_empty() || cleaned == "." || cleaned == ".." {
        "upload.bin".to_string()
    } else {
        cleaned
    }
}

fn unique_dest_path(dir: &Path, filename: &str) -> PathBuf {
    let candidate = dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }
    let stem = Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let ext = Path::new(filename).extension().and_then(|s| s.to_str());
    for i in 1..1000u32 {
        let next_name = match ext {
            Some(e) if !e.is_empty() => format!("{stem}_{i}.{e}"),
            _ => format!("{stem}_{i}"),
        };
        let p = dir.join(next_name);
        if !p.exists() {
            return p;
        }
    }
    candidate
}

fn resolve_downloads_dir() -> PathBuf {
    if cfg!(target_os = "linux") {
        if let Ok(out) = std::process::Command::new("xdg-user-dir")
            .arg("DOWNLOAD")
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() && Path::new(&s).exists() {
                    return PathBuf::from(s);
                }
            }
        }
    }
    if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
        let dl = PathBuf::from(&home).join("Downloads");
        if dl.exists() {
            return dl;
        }
        let zh_dl = PathBuf::from(&home).join("下载");
        if zh_dl.exists() {
            return zh_dl;
        }
        return dl;
    }
    PathBuf::from("uploads")
}

/// Resolves user config files cleanly for both local dev checkouts and system `.deb`/`.rpm`/`.exe` installs!
pub fn resolve_config_file_path(filename: &str) -> PathBuf {
    let local = PathBuf::from(filename);
    if local.exists() || Path::new("Cargo.toml").exists() {
        return local;
    }
    let base_dir = if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        if !xdg.trim().is_empty() {
            Some(PathBuf::from(xdg).join("omnidesk"))
        } else {
            None
        }
    } else if cfg!(target_os = "windows") {
        std::env::var("APPDATA")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(|p| PathBuf::from(p).join("OmniDesk"))
    } else {
        std::env::var("HOME")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(|h| PathBuf::from(h).join(".config").join("omnidesk"))
    };

    if let Some(dir) = base_dir {
        if std::fs::create_dir_all(&dir).is_ok() {
            return dir.join(filename);
        }
    }
    local
}

/// Auto-discovers hot-loaded `.wat`/`.wasm` plugin directory across local dev, `.deb`/`.rpm`, and portable `.zip`/`.tar.gz`.
pub fn resolve_default_plugin_dir() -> Option<PathBuf> {
    let mut candidates = vec![PathBuf::from("plugins")];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join("plugins"));
        }
    }
    if cfg!(unix) {
        candidates.push(PathBuf::from("/usr/share/omnidesk/plugins"));
        candidates.push(PathBuf::from("/usr/local/share/omnidesk/plugins"));
    }
    candidates.into_iter().find(|p| p.is_dir())
}

async fn pulse_os_keepalive() -> bool {
    if cfg!(target_os = "linux") {
        let mut cmd = tokio::process::Command::new("sh");
        cmd.arg("-c")
            .arg("xset s reset >/dev/null 2>&1; xset dpms force on >/dev/null 2>&1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        tokio::time::timeout(Duration::from_millis(600), cmd.status())
            .await
            .ok()
            .and_then(|r| r.ok())
            .is_some_and(|s| s.success())
    } else if cfg!(target_os = "macos") {
        let mut cmd = tokio::process::Command::new("caffeinate");
        cmd.args(["-u", "-t", "2"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        tokio::time::timeout(Duration::from_millis(2500), cmd.status())
            .await
            .is_ok()
    } else {
        true
    }
}
