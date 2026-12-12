use anyhow::{Context, Result};
use omnidesk_core::{
    redact_rect_in_place, FrameEnvelope, FrameFilterPlugin, InputEvent, InputFilterPlugin,
    OmniKernel, PluginKind, Rect,
};
use parking_lot::Mutex;
use std::path::Path;
use std::sync::Arc;
use tracing::{info, warn};
use wasmi::{Caller, Engine, Instance, Linker, Module, Store, TypedFunc};

#[derive(Default)]
struct WasmHostActions {
    redactions: Vec<(Rect, u32)>,
    ai_rois: Vec<Rect>,
}

/// Built-in WebAssembly source #1: Cursor-Centered Foveated 4:4:4 AI-ROI Booster.
/// Computes a clamped foveated rectangle around the active mouse pointer inside the WASM sandbox
/// and instructs the host codec to lock 100% lossless 4:4:4 sharpness around the user's focus.
pub const WAT_CURSOR_FOVEATED_ROI: &str = r#"
(module
  (import "omnidesk" "add_ai_roi" (func $add_ai_roi (param i32 i32 i32 i32)))
  (func (export "on_frame")
    (param $mon_x i32) (param $mon_y i32) (param $w i32) (param $h i32)
    (param $cur_x i32) (param $cur_y i32) (param $box_w i32) (param $box_h i32)
    (local $lx i32) (local $ly i32) (local $rx i32) (local $ry i32)
    ;; Convert global cursor to monitor-local coordinates
    (local.set $lx (i32.sub (local.get $cur_x) (local.get $mon_x)))
    (local.set $ly (i32.sub (local.get $cur_y) (local.get $mon_y)))
    ;; Ignore if cursor is outside this monitor
    (if (i32.or
          (i32.or (i32.lt_s (local.get $lx) (i32.const 0)) (i32.ge_s (local.get $lx) (local.get $w)))
          (i32.or (i32.lt_s (local.get $ly) (i32.const 0)) (i32.ge_s (local.get $ly) (local.get $h))))
      (then (return))
    )
    ;; Center ROI box around cursor, clamped >= 0
    (local.set $rx (i32.sub (local.get $lx) (i32.shr_s (local.get $box_w) (i32.const 1))))
    (local.set $ry (i32.sub (local.get $ly) (i32.shr_s (local.get $box_h) (i32.const 1))))
    (if (i32.lt_s (local.get $rx) (i32.const 0)) (then (local.set $rx (i32.const 0))))
    (if (i32.lt_s (local.get $ry) (i32.const 0)) (then (local.set $ry (i32.const 0))))
    (call $add_ai_roi (local.get $rx) (local.get $ry) (local.get $box_w) (local.get $box_h))
  )
)
"#;

/// Built-in WebAssembly source #2: Sandboxed Privacy Zone Redactor.
/// Redacts/pixelates a configurable sensitive region (e.g. notification corner / password box) before encoding.
pub const WAT_PRIVACY_SHIELD: &str = r#"
(module
  (import "omnidesk" "redact_rect" (func $redact_rect (param i32 i32 i32 i32 i32)))
  (func (export "on_frame")
    (param $mon_x i32) (param $mon_y i32) (param $w i32) (param $h i32)
    (param $rx i32) (param $ry i32) (param $rw i32) (param $rh i32)
    (if (i32.and (i32.gt_s (local.get $rw) (i32.const 0)) (i32.gt_s (local.get $rh) (i32.const 0)))
      (then
        (call $redact_rect (local.get $rx) (local.get $ry) (local.get $rw) (local.get $rh) (i32.const 16))
      )
    )
  )
)
"#;

/// Built-in WebAssembly source #3: Cross-OS macOS Command <-> Linux/Windows Ctrl Key Remapper.
pub const WAT_KEY_REMAPPER: &str = r#"
(module
  (func (export "remap_key") (param $code i32) (result i32)
    ;; Map Left/Right Meta/Command (91, 93, 224) -> Control (17)
    (if (i32.or
          (i32.or (i32.eq (local.get $code) (i32.const 91)) (i32.eq (local.get $code) (i32.const 93)))
          (i32.eq (local.get $code) (i32.const 224)))
      (then (return (i32.const 17)))
    )
    (local.get $code)
  )
)
"#;

struct WasmFrameRuntime {
    store: Store<WasmHostActions>,
    #[allow(dead_code)]
    instance: Instance,
    func: TypedFunc<(i32, i32, i32, i32, i32, i32, i32, i32), ()>,
}

pub struct WasmFrameFilterPlugin {
    id: String,
    name: String,
    description: String,
    mode_is_privacy: bool,
    runtime: Mutex<WasmFrameRuntime>,
}

impl WasmFrameFilterPlugin {
    pub fn from_wat_or_wasm(
        id: impl Into<String>,
        name: impl Into<String>,
        description: impl Into<String>,
        bytes_or_wat: &[u8],
        mode_is_privacy: bool,
    ) -> Result<Arc<Self>> {
        let wasm_bytes = wat::parse_bytes(bytes_or_wat)
            .context("parse WAT/WASM bytes")?
            .into_owned();
        let engine = Engine::default();
        let module = Module::new(&engine, &wasm_bytes).context("compile WASM module")?;
        let mut store = Store::new(&engine, WasmHostActions::default());
        let mut linker = <Linker<WasmHostActions>>::new(&engine);

        linker.func_wrap(
            "omnidesk",
            "redact_rect",
            |mut caller: Caller<'_, WasmHostActions>,
             x: i32,
             y: i32,
             w: i32,
             h: i32,
             blk: i32| {
                if w > 0 && h > 0 {
                    caller.data_mut().redactions.push((
                        Rect {
                            x: x.max(0) as u32,
                            y: y.max(0) as u32,
                            w: w as u32,
                            h: h as u32,
                        },
                        blk.clamp(4, 64) as u32,
                    ));
                }
            },
        )?;

        linker.func_wrap(
            "omnidesk",
            "add_ai_roi",
            |mut caller: Caller<'_, WasmHostActions>, x: i32, y: i32, w: i32, h: i32| {
                if w > 0 && h > 0 {
                    caller.data_mut().ai_rois.push(Rect {
                        x: x.max(0) as u32,
                        y: y.max(0) as u32,
                        w: w as u32,
                        h: h as u32,
                    });
                }
            },
        )?;

        let instance = linker
            .instantiate(&mut store, &module)?
            .start(&mut store)
            .context("start WASM plugin instance")?;
        let func = instance
            .get_typed_func::<(i32, i32, i32, i32, i32, i32, i32, i32), ()>(&store, "on_frame")
            .context("resolve WASM export 'on_frame'")?;

        Ok(Arc::new(Self {
            id: id.into(),
            name: name.into(),
            description: description.into(),
            mode_is_privacy,
            runtime: Mutex::new(WasmFrameRuntime {
                store,
                instance,
                func,
            }),
        }))
    }
}

impl FrameFilterPlugin for WasmFrameFilterPlugin {
    fn id(&self) -> &str {
        &self.id
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn description(&self) -> &str {
        &self.description
    }

    fn kind(&self) -> PluginKind {
        PluginKind::WasmSandbox
    }

    fn default_config(&self) -> serde_json::Value {
        if self.mode_is_privacy {
            serde_json::json!({
                "x": 2080,
                "y": 24,
                "w": 440,
                "h": 160
            })
        } else {
            serde_json::json!({
                "fovea_w": 512,
                "fovea_h": 384
            })
        }
    }

    fn process_frame(&self, frame: &mut FrameEnvelope, config: &serde_json::Value) -> Result<()> {
        let (p4, p5, p6, p7) = if self.mode_is_privacy {
            (
                config.get("x").and_then(|v| v.as_i64()).unwrap_or(2080) as i32,
                config.get("y").and_then(|v| v.as_i64()).unwrap_or(24) as i32,
                config.get("w").and_then(|v| v.as_i64()).unwrap_or(440) as i32,
                config.get("h").and_then(|v| v.as_i64()).unwrap_or(160) as i32,
            )
        } else {
            let (cx, cy) = frame.cursor.unwrap_or((-10000, -10000));
            let fw = config.get("fovea_w").and_then(|v| v.as_i64()).unwrap_or(512) as i32;
            let fh = config.get("fovea_h").and_then(|v| v.as_i64()).unwrap_or(384) as i32;
            (cx, cy, fw, fh)
        };

        let (redactions, rois) = {
            let mut rt = self.runtime.lock();
            rt.store.data_mut().redactions.clear();
            rt.store.data_mut().ai_rois.clear();
            let func = rt.func;
            func.call(
                &mut rt.store,
                (
                    frame.monitor.x,
                    frame.monitor.y,
                    frame.monitor.width as i32,
                    frame.monitor.height as i32,
                    p4,
                    p5,
                    p6,
                    p7,
                ),
            )?;
            let actions = rt.store.data_mut();
            (
                std::mem::take(&mut actions.redactions),
                std::mem::take(&mut actions.ai_rois),
            )
        };

        for r in rois {
            if let Some(clamped) = r.clamp_to(frame.monitor.width, frame.monitor.height) {
                frame.ai_roi_hints.push(clamped);
            }
        }
        for (rect, blk) in redactions {
            redact_rect_in_place(
                &mut frame.data,
                frame.monitor.width,
                frame.monitor.height,
                frame.stride,
                rect,
                blk,
            );
        }
        Ok(())
    }
}

pub struct WasmKeyRemapPlugin {
    id: String,
    runtime: Mutex<(Store<()>, TypedFunc<i32, i32>)>,
}

impl WasmKeyRemapPlugin {
    pub fn new() -> Result<Arc<Self>> {
        let wasm_bytes = wat::parse_str(WAT_KEY_REMAPPER)?;
        let engine = Engine::default();
        let module = Module::new(&engine, &wasm_bytes)?;
        let mut store = Store::new(&engine, ());
        let linker = <Linker<()>>::new(&engine);
        let instance = linker.instantiate(&mut store, &module)?.start(&mut store)?;
        let func = instance.get_typed_func::<i32, i32>(&store, "remap_key")?;
        Ok(Arc::new(Self {
            id: "wasm.cross_os_keymapper".into(),
            runtime: Mutex::new((store, func)),
        }))
    }
}

impl InputFilterPlugin for WasmKeyRemapPlugin {
    fn id(&self) -> &str {
        &self.id
    }

    fn name(&self) -> &str {
        "WASM Cross-OS Cmd/Ctrl Keymapper"
    }

    fn description(&self) -> &str {
        "Sandboxed WebAssembly input filter mapping macOS Command keys to Linux/Windows Control"
    }

    fn filter_input(&self, event: &mut InputEvent, _config: &serde_json::Value) -> Result<bool> {
        if let InputEvent::Key { key, code, .. } = event {
            let mut rt = self.runtime.lock();
            let func = rt.1;
            let mapped = func.call(&mut rt.0, *code as i32)? as u32;
            if mapped != *code {
                *code = mapped;
                if key == "Meta" || key == "MetaLeft" || key == "MetaRight" {
                    *key = "Control".into();
                }
            }
        }
        Ok(true)
    }
}

/// Registers built-in WASM plugins and auto-loads any user `.wasm` / `.wat` modules from `plugin_dir`.
pub fn register_wasm_plugins(kernel: &Arc<OmniKernel>, plugin_dir: Option<&Path>) -> Result<()> {
    let fovea = WasmFrameFilterPlugin::from_wat_or_wasm(
        "wasm.cursor_foveated_roi",
        "WASM Cursor Foveated 4:4:4 Booster",
        "WebAssembly plugin locking 100% lossless 4:4:4 encoding inside a 512x384 fovea around the live cursor",
        WAT_CURSOR_FOVEATED_ROI.as_bytes(),
        false,
    )?;
    kernel.register_frame_filter(fovea, true);

    let privacy = WasmFrameFilterPlugin::from_wat_or_wasm(
        "wasm.privacy_shield",
        "WASM Privacy Zone Redactor",
        "WebAssembly sandbox filter pixelating sensitive screen coordinates (notifications / secrets) pre-encode",
        WAT_PRIVACY_SHIELD.as_bytes(),
        true,
    )?;
    // Disabled by default so normal monitors stream unredacted until toggled on via UI or MCP
    kernel.register_frame_filter(privacy, false);

    let keymap = WasmKeyRemapPlugin::new()?;
    kernel.register_input_filter(keymap, false);

    if let Some(dir) = plugin_dir {
        if dir.is_dir() {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
                    if ext == "wasm" || ext == "wat" {
                        let stem = path
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("custom");
                        let is_redactor = stem.contains("redact") || stem.contains("privacy");
                        let default_enabled = !stem.starts_with("opt_");
                        match std::fs::read(&path).and_then(|bytes| {
                            WasmFrameFilterPlugin::from_wat_or_wasm(
                                format!("wasm.user.{stem}"),
                                format!("WASM User Plugin ({stem})"),
                                format!("Loaded dynamically from {}", path.display()),
                                &bytes,
                                is_redactor,
                            )
                            .map_err(std::io::Error::other)
                        }) {
                            Ok(p) => {
                                info!("Loaded external WASM plugin: {}", path.display());
                                kernel.register_frame_filter(p, default_enabled);
                            }
                            Err(e) => warn!("Skipping external WASM {}: {}", path.display(), e),
                        }
                    }
                }
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use omnidesk_core::{FramePool, MonitorInfo, PixelFormat};

    #[test]
    fn test_wasm_fovea_and_privacy_plugins_execute() {
        let kernel = OmniKernel::new(2);
        register_wasm_plugins(&kernel, None).unwrap();
        kernel.set_plugin_enabled("wasm.privacy_shield", true);

        let pool = FramePool::new(2);
        let mut frame = FrameEnvelope {
            monitor: MonitorInfo {
                id: 0,
                name: "DP-0".into(),
                x: 0,
                y: 0,
                width: 2560,
                height: 1440,
                refresh_hz: 60,
                scale_milli: 1000,
                is_primary: true,
                is_virtual: false,
            },
            format: PixelFormat::Bgra8,
            stride: 2560 * 4,
            seq: 1,
            capture_ts_us: 100,
            capture_duration_us: 100,
            cursor: Some((600, 500)),
            ai_roi_hints: vec![],
            data: {
                let mut d = pool.checkout(2560 * 1440 * 4);
                d.fill(200);
                d
            },
        };

        kernel.run_frame_filters(&mut frame);
        assert_eq!(frame.ai_roi_hints.len(), 1);
        // Privacy shield darkens the redacted region (200 / 2 = 100)
        let redacted_px = frame.data[40 * frame.stride + 2100 * 4];
        assert_eq!(redacted_px, 100);
    }
}
