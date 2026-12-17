use crate::ai_plugins::{encode_frame_jpeg_base64, AiActivityDigestPlugin, AiBridgeClient};
use crate::shm_ring::{shm_path_for_monitor, ShmFrameTapPlugin};
use anyhow::{anyhow, Result};
use omnidesk_core::{
    CaptureBackend, InputEvent, InputInjectorBackend, MonitorId, OmniKernel, Rect,
    VirtualDisplayBackend, VirtualMonitorSpec,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

#[derive(Clone)]
pub struct McpServiceContext {
    pub curtain_toggle: Arc<dyn Fn(bool) -> tokio::task::JoinHandle<Value> + Send + Sync>,
    pub kernel: Arc<OmniKernel>,
    pub capture: Arc<dyn CaptureBackend>,
    pub virtual_display: Arc<dyn VirtualDisplayBackend>,
    pub input: Arc<dyn InputInjectorBackend>,
    pub shm_tap: Arc<ShmFrameTapPlugin>,
    pub digest_plugin: Arc<AiActivityDigestPlugin>,
    pub ai_bridge: AiBridgeClient,
}

#[derive(Debug, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: Option<String>,
    pub id: Option<Value>,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Serialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<Value>,
}

impl McpServiceContext {
    pub async fn handle_rpc(&self, req: JsonRpcRequest) -> Option<JsonRpcResponse> {
        // Notifications (no `id`) do not expect a response
        if req.id.is_none() && req.method.starts_with("notifications/") {
            return None;
        }
        let id = req.id.clone();

        let outcome: Result<Value> = match req.method.as_str() {
            "initialize" => Ok(json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {
                    "tools": { "listChanged": false }
                },
                "serverInfo": {
                    "name": "omnidesk-mcp",
                    "version": "0.1.0"
                }
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({
                "tools": mcp_tool_schemas()
            })),
            "tools/call" => self.call_tool(&req.params).await,
            other => Err(anyhow!("Method '{}' not supported", other)),
        };

        Some(match outcome {
            Ok(result) => JsonRpcResponse {
                jsonrpc: "2.0",
                id,
                result: Some(result),
                error: None,
            },
            Err(e) => JsonRpcResponse {
                jsonrpc: "2.0",
                id,
                result: None,
                error: Some(json!({
                    "code": -32603,
                    "message": e.to_string()
                })),
            },
        })
    }

    async fn call_tool(&self, params: &Value) -> Result<Value> {
        let name = params
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow!("missing tool 'name'"))?;
        let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));

        match name {
            "omnidesk_list_monitors" => {
                let monitors = self.capture.list_monitors()?;
                self.kernel.set_monitors(monitors.clone());
                let digests = self.digest_plugin.snapshot();
                let shm_paths = self.shm_tap.active_paths();

                let enriched: Vec<Value> = monitors
                    .iter()
                    .map(|m| {
                        json!({
                            "monitor": m,
                            "shm_seqlock_path": shm_paths.get(&m.id).cloned().unwrap_or_else(|| shm_path_for_monitor(m.id).display().to_string()),
                            "ai_digest": digests.get(&m.id),
                        })
                    })
                    .collect();

                Ok(mcp_text(serde_json::to_string_pretty(&enriched)?))
            }

            "omnidesk_capture_monitor" => {
                let mon_id = args.get("monitor_id").and_then(|v| v.as_u64()).unwrap_or(0) as MonitorId;
                let max_width = args.get("max_width").and_then(|v| v.as_u64()).unwrap_or(1366) as u32;
                let quality = args.get("quality").and_then(|v| v.as_u64()).unwrap_or(82) as u8;
                let crop = args.get("crop").and_then(|c| serde_json::from_value::<Rect>(c.clone()).ok());

                let frame = match self.kernel.latest_frame(mon_id) {
                    Some(f) => f,
                    None => {
                        let mut raw = self.capture.capture_monitor(mon_id, &self.kernel.frame_pool)?;
                        self.kernel.run_frame_filters(&mut raw);
                        let arc = Arc::new(raw);
                        self.kernel.publish_frame(arc.clone());
                        arc
                    }
                };

                let (b64, w, h) = encode_frame_jpeg_base64(&frame, crop, max_width, quality)?;
                Ok(json!({
                    "content": [
                        {
                            "type": "text",
                            "text": format!(
                                "Captured monitor {} ('{}') native={}x{} scaled={}x{} seq={} shm={}",
                                frame.monitor.id,
                                frame.monitor.name,
                                frame.monitor.width,
                                frame.monitor.height,
                                w,
                                h,
                                frame.seq,
                                shm_path_for_monitor(mon_id).display()
                            )
                        },
                        {
                            "type": "image",
                            "data": b64,
                            "mimeType": "image/jpeg"
                        }
                    ]
                }))
            }

            "omnidesk_input_action" => {
                let monitors = self.capture.list_monitors()?;
                let action = args
                    .get("action")
                    .and_then(|v| v.as_str())
                    .unwrap_or("click");
                let mon_id = args.get("monitor_id").and_then(|v| v.as_u64()).map(|v| v as u32);
                let normalized = args
                    .get("normalized")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);

                if let (Some(x), Some(y)) = (
                    args.get("x").and_then(|v| v.as_f64()),
                    args.get("y").and_then(|v| v.as_f64()),
                ) {
                    let mut mv = InputEvent::MouseMove {
                        monitor_id: mon_id,
                        x,
                        y,
                        normalized,
                    };
                    if self.kernel.run_input_filters(&mut mv) {
                        self.input.inject(&mv, &monitors)?;
                    }
                }

                match action {
                    "move" => {}
                    "click" | "left_click" => {
                        self.input.inject(
                            &InputEvent::MouseButton {
                                button: 1,
                                pressed: true,
                            },
                            &monitors,
                        )?;
                        self.input.inject(
                            &InputEvent::MouseButton {
                                button: 1,
                                pressed: false,
                            },
                            &monitors,
                        )?;
                    }
                    "right_click" => {
                        self.input.inject(
                            &InputEvent::MouseButton {
                                button: 2,
                                pressed: true,
                            },
                            &monitors,
                        )?;
                        self.input.inject(
                            &InputEvent::MouseButton {
                                button: 2,
                                pressed: false,
                            },
                            &monitors,
                        )?;
                    }
                    "double_click" => {
                        for _ in 0..2 {
                            self.input.inject(
                                &InputEvent::MouseButton {
                                    button: 1,
                                    pressed: true,
                                },
                                &monitors,
                            )?;
                            self.input.inject(
                                &InputEvent::MouseButton {
                                    button: 1,
                                    pressed: false,
                                },
                                &monitors,
                            )?;
                        }
                    }
                    "scroll" => {
                        let dy = args.get("dy").and_then(|v| v.as_i64()).unwrap_or(-3) as i32;
                        self.input
                            .inject(&InputEvent::MouseScroll { dx: 0, dy }, &monitors)?;
                    }
                    "type" => {
                        let text = args
                            .get("text")
                            .and_then(|v| v.as_str())
                            .ok_or_else(|| anyhow!("missing 'text'"))?
                            .to_string();
                        self.input.inject(&InputEvent::Text { text }, &monitors)?;
                    }
                    "key" => {
                        let key = args
                            .get("key")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Enter")
                            .to_string();
                        let mut down = InputEvent::Key {
                            key: key.clone(),
                            code: 0,
                            pressed: true,
                        };
                        let mut up = InputEvent::Key {
                            key,
                            code: 0,
                            pressed: false,
                        };
                        if self.kernel.run_input_filters(&mut down) {
                            self.input.inject(&down, &monitors)?;
                        }
                        if self.kernel.run_input_filters(&mut up) {
                            self.input.inject(&up, &monitors)?;
                        }
                    }
                    other => return Err(anyhow!("unsupported action '{}'", other)),
                }

                Ok(mcp_text(format!("Executed '{}' successfully", action)))
            }

            "omnidesk_dx_mouse_act" => {
                let instruction = args
                    .get("instruction")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("missing 'instruction'"))?;
                let mon_id = args.get("monitor_id").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                let max_fires = args.get("max_fires").and_then(|v| v.as_u64()).unwrap_or(40) as u32;
                let dry_run = args.get("dry_run").and_then(|v| v.as_bool()).unwrap_or(false);

                let monitors = self.capture.list_monitors()?;
                let mon = monitors
                    .iter()
                    .find(|m| m.id == mon_id)
                    .ok_or_else(|| anyhow!("monitor {} not found", mon_id))?;

                let res = self
                    .ai_bridge
                    .dx_mouse_act(instruction, mon, max_fires, dry_run)
                    .await?;
                Ok(mcp_text(serde_json::to_string_pretty(&res)?))
            }

            "omnidesk_vlm_analyze" => {
                let mon_id = args.get("monitor_id").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                let prompt = args
                    .get("prompt")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Describe the active windows and key content on this screen concisely.");
                let model = args.get("model").and_then(|v| v.as_str());

                let frame = match self.kernel.latest_frame(mon_id) {
                    Some(f) => f,
                    None => Arc::new(
                        self.capture
                            .capture_monitor(mon_id, &self.kernel.frame_pool)?,
                    ),
                };

                let answer = self.ai_bridge.vlm_inspect_frame(&frame, prompt, model).await?;
                Ok(mcp_text(answer))
            }

            "omnidesk_manage_plugins" => {
                let op = args.get("op").and_then(|v| v.as_str()).unwrap_or("list");
                match op {
                    "list" => {
                        let list = self.kernel.list_plugins();
                        Ok(mcp_text(serde_json::to_string_pretty(&list)?))
                    }
                    "enable" | "disable" => {
                        let plugin_id = args
                            .get("plugin_id")
                            .and_then(|v| v.as_str())
                            .ok_or_else(|| anyhow!("missing 'plugin_id'"))?;
                        let enabled = op == "enable";
                        if plugin_id == "privacy.physical_curtain" {
                            let result = (self.curtain_toggle)(enabled).await?;
                            return Ok(mcp_text(result.to_string()));
                        }
                        let ok = self.kernel.set_plugin_enabled(plugin_id, enabled);
                        Ok(mcp_text(
                            json!({ "ok": ok, "plugin_id": plugin_id, "enabled": enabled })
                                .to_string(),
                        ))
                    }
                    "configure" => {
                        let plugin_id = args
                            .get("plugin_id")
                            .and_then(|v| v.as_str())
                            .ok_or_else(|| anyhow!("missing 'plugin_id'"))?;
                        let cfg = args.get("config").cloned().unwrap_or_else(|| json!({}));
                        let ok = self.kernel.update_plugin_config(plugin_id, cfg.clone());
                        Ok(mcp_text(
                            json!({ "ok": ok, "plugin_id": plugin_id, "config": cfg }).to_string(),
                        ))
                    }
                    other => Err(anyhow!("unknown plugin op '{}'", other)),
                }
            }

            "omnidesk_virtual_display" => {
                let op = args.get("op").and_then(|v| v.as_str()).unwrap_or("list");
                match op {
                    "list" => {
                        let list = self.virtual_display.list_virtual_monitors();
                        Ok(mcp_text(serde_json::to_string_pretty(&list)?))
                    }
                    "create" => {
                        let spec = VirtualMonitorSpec {
                            name: args
                                .get("name")
                                .and_then(|v| v.as_str())
                                .unwrap_or("AI-DESK")
                                .to_string(),
                            width: args.get("width").and_then(|v| v.as_u64()).unwrap_or(2560) as u32,
                            height: args.get("height").and_then(|v| v.as_u64()).unwrap_or(1440) as u32,
                            x: args.get("x").and_then(|v| v.as_i64()).map(|v| v as i32),
                            y: args.get("y").and_then(|v| v.as_i64()).map(|v| v as i32),
                            refresh_hz: args.get("refresh_hz").and_then(|v| v.as_u64()).unwrap_or(60)
                                as u32,
                        };
                        let created = self.virtual_display.create_virtual_monitor(spec)?;
                        if let Ok(all) = self.capture.list_monitors() {
                            self.kernel.set_monitors(all);
                        }
                        Ok(mcp_text(serde_json::to_string_pretty(&created)?))
                    }
                    "remove" => {
                        let name = args
                            .get("name")
                            .and_then(|v| v.as_str())
                            .ok_or_else(|| anyhow!("missing 'name'"))?;
                        self.virtual_display.remove_virtual_monitor(name)?;
                        if let Ok(all) = self.capture.list_monitors() {
                            self.kernel.set_monitors(all);
                        }
                        Ok(mcp_text(format!("Removed virtual monitor '{}'", name)))
                    }
                    other => Err(anyhow!("unknown virtual_display op '{}'", other)),
                }
            }

            other => Err(anyhow!("unknown tool '{}'", other)),
        }
    }
}

fn mcp_text(text: String) -> Value {
    json!({
        "content": [
            {
                "type": "text",
                "text": text
            }
        ]
    })
}

pub fn mcp_tool_schemas() -> Value {
    json!([
        {
            "name": "omnidesk_list_monitors",
            "description": "List all physical and virtual monitors across Linux/macOS/Windows with geometry, zero-copy /dev/shm mmap path, and AI visual activity digest.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "omnidesk_capture_monitor",
            "description": "Capture a live zero-copy frame (or sub-region) from a specific monitor as downscaled JPEG.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "monitor_id": { "type": "integer", "description": "Monitor ID from omnidesk_list_monitors (default 0)" },
                    "max_width": { "type": "integer", "description": "Max output JPEG width (default 1366)" },
                    "quality": { "type": "integer", "description": "JPEG quality 30..98 (default 82)" }
                }
            }
        },
        {
            "name": "omnidesk_input_action",
            "description": "Inject mouse or keyboard actions onto a specific monitor (supports pixel or normalized 0..1 coordinates).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["move", "click", "right_click", "double_click", "scroll", "type", "key"] },
                    "monitor_id": { "type": "integer" },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "normalized": { "type": "boolean" },
                    "dy": { "type": "integer" },
                    "text": { "type": "string" },
                    "key": { "type": "string" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "omnidesk_dx_mouse_act",
            "description": "Execute a natural-language GUI control instruction on a chosen monitor via resident 28Hz Dexter-1-0.8B (dx-mouse).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "instruction": { "type": "string" },
                    "monitor_id": { "type": "integer" },
                    "max_fires": { "type": "integer" },
                    "dry_run": { "type": "boolean" }
                },
                "required": ["instruction"]
            }
        },
        {
            "name": "omnidesk_vlm_analyze",
            "description": "Run VLM visual OCR / UI inspection on a live monitor frame via OpenAI-compatible Vision API.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "monitor_id": { "type": "integer" },
                    "prompt": { "type": "string" },
                    "model": { "type": "string" }
                }
            }
        },
        {
            "name": "omnidesk_manage_plugins",
            "description": "List, enable, disable, or hot-configure Native, WASM, Codec, and AI plugins with microsecond profiling telemetry.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "op": { "type": "string", "enum": ["list", "enable", "disable", "configure"] },
                    "plugin_id": { "type": "string" },
                    "config": { "type": "object" }
                }
            }
        },
        {
            "name": "omnidesk_virtual_display",
            "description": "Dynamically create, remove, or list virtual monitors for headless / multi-screen / isolated AI agent workspaces.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "op": { "type": "string", "enum": ["list", "create", "remove"] },
                    "name": { "type": "string" },
                    "width": { "type": "integer" },
                    "height": { "type": "integer" }
                }
            }
        }
    ])
}

/// Runs standard line-delimited JSON-RPC 2.0 MCP Server over `stdin`/`stdout`.
pub async fn run_mcp_stdio(ctx: McpServiceContext) -> Result<()> {
    let stdin = tokio::io::stdin();
    let mut stdout = tokio::io::stdout();
    let mut lines = BufReader::new(stdin).lines();

    while let Some(line) = lines.next_line().await? {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parsed: JsonRpcRequest = match serde_json::from_str(trimmed) {
            Ok(r) => r,
            Err(e) => {
                let err = JsonRpcResponse {
                    jsonrpc: "2.0",
                    id: None,
                    result: None,
                    error: Some(json!({ "code": -32700, "message": format!("Parse error: {e}") })),
                };
                let mut out = serde_json::to_string(&err)?;
                out.push('\n');
                stdout.write_all(out.as_bytes()).await?;
                stdout.flush().await?;
                continue;
            }
        };

        if let Some(resp) = ctx.handle_rpc(parsed).await {
            let mut out = serde_json::to_string(&resp)?;
            out.push('\n');
            stdout.write_all(out.as_bytes()).await?;
            stdout.flush().await?;
        }
    }
    Ok(())
}
