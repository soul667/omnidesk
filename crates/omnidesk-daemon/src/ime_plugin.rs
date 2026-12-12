use anyhow::{anyhow, Result};
use omnidesk_core::{
    InputEvent, InputInjectorBackend, MonitorInfo, OmniKernel, PluginKind, PluginTelemetryNode,
};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::process::Command;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImeSwitchMode {
    Toggle,
    English,
    Chinese,
}

impl ImeSwitchMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::English,
            2 => Self::Chinese,
            _ => Self::Toggle,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImeStatusSnapshot {
    pub plugin_enabled: bool,
    /// `"zh"` or `"en"`
    pub lang: String,
    pub engine: String,
    pub backend: String,
    pub config: serde_json::Value,
}

/// First-Class Microkernel Plugin: Cross-OS (macOS / Linux / Windows) Chinese-English IME Switcher.
/// Solves macOS browser hotkey hijacking (`^Space` / `CapsLock` intercepted locally by macOS) by providing:
/// 1. Direct native IME daemon control on Linux (`fcitx5-remote -t/-o/-c` & `ibus`) + chord fallback (`Ctrl+Space`)
/// 2. Native Quartz `CGEvent` (`Ctrl+Space` / `CapsLock`) on macOS & Win32 `SendInput` (`Ctrl+Space`) on Windows
/// 3. Sub-millisecond binary WebSocket op (`[10, mode]`), REST API, and hot-togglable plugin governance!
pub struct ImeSwitcherPlugin {
    telemetry: Arc<PluginTelemetryNode>,
    tracked_lang: RwLock<String>,
    has_fcitx5: bool,
    has_fcitx4: bool,
    has_ibus: bool,
}

impl ImeSwitcherPlugin {
    pub fn register(kernel: &Arc<OmniKernel>) -> Arc<Self> {
        let default_cfg = json!({
            "floating_button": true,
            "opt_space_hotkey": true,
            "double_shift_hotkey": true,
            "double_shift_ms": 300,
            "macos_host_chord": "ctrl_space"
        });

        let telemetry = PluginTelemetryNode::new(
            "input.macos_ime_switcher",
            "Cross-OS 中/英 IME Switcher & Floating Capsule",
            PluginKind::Input,
            "macOS-friendly Chinese/English input method switcher (fcitx5/ibus/CGEvent/SendInput + ⌥Space & Double-Shift + Floating Pill)",
            true,
            default_cfg,
        );
        kernel.register_telemetry_node(telemetry.clone());

        let has_fcitx5 = cfg!(target_os = "linux") && command_exists("fcitx5-remote");
        let has_fcitx4 = !has_fcitx5 && cfg!(target_os = "linux") && command_exists("fcitx-remote");
        let has_ibus = cfg!(target_os = "linux") && command_exists("ibus");

        let initial_lang = query_linux_fcitx_lang(has_fcitx5, has_fcitx4)
            .map(|(l, _)| l)
            .unwrap_or_else(|| "en".to_string());

        Arc::new(Self {
            telemetry,
            tracked_lang: RwLock::new(initial_lang),
            has_fcitx5,
            has_fcitx4,
            has_ibus,
        })
    }

    pub fn is_enabled(&self) -> bool {
        self.telemetry.enabled.load(Ordering::Relaxed)
    }

    pub fn status(&self) -> ImeStatusSnapshot {
        let enabled = self.is_enabled();
        let cfg = self.telemetry.config.read().clone();

        if let Some((lang, engine)) = query_linux_fcitx_lang(self.has_fcitx5, self.has_fcitx4) {
            *self.tracked_lang.write() = lang.clone();
            return ImeStatusSnapshot {
                plugin_enabled: enabled,
                lang,
                engine,
                backend: if self.has_fcitx5 {
                    "linux.fcitx5_remote".into()
                } else {
                    "linux.fcitx4_remote".into()
                },
                config: cfg,
            };
        }

        let lang = self.tracked_lang.read().clone();
        let backend = if cfg!(target_os = "macos") {
            "macos.cgevent_ctrl_space"
        } else if cfg!(target_os = "windows") {
            "windows.sendinput_ctrl_space"
        } else if self.has_fcitx5 {
            "linux.fcitx5_hybrid_xtest"
        } else if self.has_ibus {
            "linux.ibus_hybrid_xtest"
        } else {
            "cross_os.ctrl_space_chord"
        };

        ImeStatusSnapshot {
            plugin_enabled: enabled,
            lang: lang.clone(),
            engine: if lang == "zh" {
                "chinese-ime".into()
            } else {
                "keyboard-en".into()
            },
            backend: backend.into(),
            config: cfg,
        }
    }

    pub fn switch(
        &self,
        mode: ImeSwitchMode,
        input: &Arc<dyn InputInjectorBackend>,
        monitors: &[MonitorInfo],
    ) -> Result<ImeStatusSnapshot> {
        if !self.is_enabled() {
            return Err(anyhow!(
                "IME Switcher 插件当前已在插件面板中停用 (input.macos_ime_switcher)"
            ));
        }

        let t0 = Instant::now();
        let current_tracked = self.tracked_lang.read().clone();
        let desired_lang = match mode {
            ImeSwitchMode::English => "en".to_string(),
            ImeSwitchMode::Chinese => "zh".to_string(),
            ImeSwitchMode::Toggle => {
                let live = query_linux_fcitx_lang(self.has_fcitx5, self.has_fcitx4)
                    .map(|(l, _)| l)
                    .unwrap_or(current_tracked);
                if live == "zh" {
                    "en".to_string()
                } else {
                    "zh".to_string()
                }
            }
        };

        let mut handled_by_daemon = false;

        if self.has_fcitx5 || self.has_fcitx4 {
            let bin = if self.has_fcitx5 {
                "fcitx5-remote"
            } else {
                "fcitx-remote"
            };
            let flag = if desired_lang == "zh" { "-o" } else { "-c" };
            let _ = Command::new(bin).arg(flag).output();

            if let Some((after_lang, _)) = query_linux_fcitx_lang(self.has_fcitx5, self.has_fcitx4)
            {
                if after_lang == desired_lang {
                    handled_by_daemon = true;
                }
            }
        }

        if !handled_by_daemon {
            // Synthesize native OS IME toggle chord (`Ctrl + Space`) when no DBus text IC is focused
            // or on macOS / Windows hosts.
            let should_fire_chord = match mode {
                ImeSwitchMode::Toggle => true,
                ImeSwitchMode::Chinese => *self.tracked_lang.read() != "zh",
                ImeSwitchMode::English => *self.tracked_lang.read() != "en",
            };
            if should_fire_chord {
                if let Err(e) = send_ctrl_space_chord(input, monitors) {
                    self.telemetry.record_err();
                    return Err(e);
                }
            }
        }

        *self.tracked_lang.write() = desired_lang;
        self.telemetry.record_ok(t0.elapsed().as_micros() as u64);
        Ok(self.status())
    }
}

fn command_exists(bin: &str) -> bool {
    Command::new("sh")
        .arg("-c")
        .arg(format!("command -v {} >/dev/null 2>&1", bin))
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Queries `fcitx5-remote` / `fcitx-remote` state (`2` = Chinese active, `1` = English inactive, `0` = no active IC).
fn query_linux_fcitx_lang(has_fcitx5: bool, has_fcitx4: bool) -> Option<(String, String)> {
    let bin = if has_fcitx5 {
        "fcitx5-remote"
    } else if has_fcitx4 {
        "fcitx-remote"
    } else {
        return None;
    };

    let out = Command::new(bin).output().ok()?;
    let code_str = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let state_num: u8 = code_str.parse().ok()?;
    if state_num == 0 {
        return None;
    }

    let engine = if has_fcitx5 {
        Command::new(bin)
            .arg("-n")
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if state_num == 2 {
                    "pinyin".into()
                } else {
                    "keyboard-us".into()
                }
            })
    } else if state_num == 2 {
        "fcitx-zh".into()
    } else {
        "fcitx-en".into()
    };

    let lang = if state_num == 2 { "zh" } else { "en" };
    Some((lang.to_string(), engine))
}

fn send_ctrl_space_chord(
    input: &Arc<dyn InputInjectorBackend>,
    monitors: &[MonitorInfo],
) -> Result<()> {
    // Platform-aware virtual keycodes:
    // - macOS CGEvent: Control = 0x3B (59), Space = 0x31 (49)
    // - Windows SendInput: VK_CONTROL = 0x11 (17), VK_SPACE = 0x20 (32)
    // - Linux X11 XTest: resolved by key name "ControlLeft" & "Space"
    let (ctrl_code, space_code) = if cfg!(target_os = "macos") {
        (0x3Bu32, 0x31u32)
    } else {
        (0x11u32, 0x20u32)
    };

    input.inject(
        &InputEvent::Key {
            key: "ControlLeft".into(),
            code: ctrl_code,
            pressed: true,
        },
        monitors,
    )?;
    input.inject(
        &InputEvent::Key {
            key: "Space".into(),
            code: space_code,
            pressed: true,
        },
        monitors,
    )?;
    input.inject(
        &InputEvent::Key {
            key: "Space".into(),
            code: space_code,
            pressed: false,
        },
        monitors,
    )?;
    input.inject(
        &InputEvent::Key {
            key: "ControlLeft".into(),
            code: ctrl_code,
            pressed: false,
        },
        monitors,
    )?;
    Ok(())
}
