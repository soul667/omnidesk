use anyhow::{anyhow, Result};
use base64::Engine;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{ColorType, ImageEncoder};
use omnidesk_core::{
    FrameEnvelope, FrameFilterPlugin, GuardedFrame, MonitorId, MonitorInfo, OmniKernel, PixelFormat,
    PluginKind, Rect,
};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiMonitorDigest {
    pub monitor_id: MonitorId,
    pub mean_luma: u8,
    pub contrast_index: u8,
    pub cursor_present: bool,
    pub cursor_local: Option<(i32, i32)>,
    pub updated_ts_us: u64,
}

/// Ultra-fast (<80 us) sparse-grid visual digest plugin so AI agents can query which monitor
/// currently holds cursor focus, dark/light IDE theme, or visual contrast without spending VLM tokens.
pub struct AiActivityDigestPlugin {
    digests: RwLock<HashMap<MonitorId, AiMonitorDigest>>,
}

impl AiActivityDigestPlugin {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            digests: RwLock::new(HashMap::new()),
        })
    }

    pub fn snapshot(&self) -> HashMap<MonitorId, AiMonitorDigest> {
        self.digests.read().clone()
    }
}

impl FrameFilterPlugin for AiActivityDigestPlugin {
    fn id(&self) -> &str {
        "ai.visual_activity_digest"
    }

    fn name(&self) -> &str {
        "AI Zero-Token Screen Telemetry & Focus Sensor"
    }

    fn description(&self) -> &str {
        "Samples sparse 64px grid luma/contrast & cursor focus across all monitors in <80us for instant AI context"
    }

    fn kind(&self) -> PluginKind {
        PluginKind::AiAgent
    }

    fn process_frame(&self, frame: &mut FrameEnvelope, _config: &serde_json::Value) -> Result<()> {
        let w = frame.monitor.width as usize;
        let h = frame.monitor.height as usize;
        let stride = frame.stride;
        let data = &frame.data[..];

        let mut sum_luma = 0u64;
        let mut sum_diff = 0u64;
        let mut count = 0u64;
        let mut prev_l = 0i32;

        let mut y = 16usize;
        while y < h {
            let row = &data[y * stride..];
            let mut x = 16usize;
            while x < w {
                let off = x * 4;
                let g = row[off + 1] as i32;
                let r = row[off + 2] as i32;
                let l = (r + g * 2) >> 2;
                if count > 0 {
                    sum_diff += (l - prev_l).unsigned_abs() as u64;
                }
                prev_l = l;
                sum_luma += l as u64;
                count += 1;
                x += 64;
            }
            y += 64;
        }

        let (cursor_present, cursor_local) = match frame.cursor {
            Some((cx, cy)) => {
                let lx = cx - frame.monitor.x;
                let ly = cy - frame.monitor.y;
                if lx >= 0
                    && lx < frame.monitor.width as i32
                    && ly >= 0
                    && ly < frame.monitor.height as i32
                {
                    (true, Some((lx, ly)))
                } else {
                    (false, None)
                }
            }
            None => (false, None),
        };

        let digest = AiMonitorDigest {
            monitor_id: frame.monitor.id,
            mean_luma: if count > 0 {
                (sum_luma / count).min(255) as u8
            } else {
                0
            },
            contrast_index: if count > 1 {
                ((sum_diff * 2) / (count - 1)).min(255) as u8
            } else {
                0
            },
            cursor_present,
            cursor_local,
            updated_ts_us: frame.capture_ts_us,
        };

        self.digests.write().insert(frame.monitor.id, digest);
        Ok(())
    }
}

/// Downscales & encodes a `FrameEnvelope` (or sub-region) to raw JPEG bytes in ~1..3 ms.
pub fn encode_frame_jpeg_bytes(
    frame: &FrameEnvelope,
    crop: Option<Rect>,
    max_width: u32,
    quality: u8,
) -> Result<(Vec<u8>, u32, u32)> {
    let region = crop
        .and_then(|r| r.clamp_to(frame.monitor.width, frame.monitor.height))
        .unwrap_or(Rect {
            x: 0,
            y: 0,
            w: frame.monitor.width,
            h: frame.monitor.height,
        });

    let target_w = region.w.min(max_width.max(96));
    let target_h = ((region.h as u64 * target_w as u64) / (region.w.max(1) as u64)).max(1) as u32;

    let mut rgb = vec![0u8; (target_w as usize) * (target_h as usize) * 3];
    let is_bgra = frame.format == PixelFormat::Bgra8;
    let src = &frame.data[..];
    let stride = frame.stride;
    // Fixed-point 16.16 step eliminates 72,000+ 64-bit integer divisions per 360p thumbnail!
    let step_x_fp = ((region.w as usize) << 16) / (target_w.max(1) as usize);
    let step_y_fp = ((region.h as usize) << 16) / (target_h.max(1) as usize);
    let base_x = region.x as usize;
    let base_y = region.y as usize;

    for ty in 0..target_h as usize {
        let sy = base_y + ((ty * step_y_fp) >> 16);
        let s_row = &src[sy * stride..];
        let d_row = &mut rgb[ty * (target_w as usize) * 3..];
        let mut x_fp = 0usize;
        for tx in 0..target_w as usize {
            let sx = base_x + (x_fp >> 16);
            x_fp += step_x_fp;
            let s_off = sx * 4;
            let d_off = tx * 3;
            if is_bgra {
                d_row[d_off] = s_row[s_off + 2];
                d_row[d_off + 1] = s_row[s_off + 1];
                d_row[d_off + 2] = s_row[s_off];
            } else {
                d_row[d_off] = s_row[s_off];
                d_row[d_off + 1] = s_row[s_off + 1];
                d_row[d_off + 2] = s_row[s_off + 2];
            }
        }
    }

    let mut jpeg_buf = Vec::with_capacity((target_w as usize) * (target_h as usize) / 4);
    let encoder = JpegEncoder::new_with_quality(&mut jpeg_buf, quality.clamp(30, 98));
    encoder.write_image(&rgb, target_w, target_h, ColorType::Rgb8.into())?;

    Ok((jpeg_buf, target_w, target_h))
}

/// Encodes a full-resolution `FrameEnvelope` directly into 100% lossless bit-exact 4:4:4 PNG bytes.
pub fn encode_frame_png_bytes(frame: &FrameEnvelope) -> Result<Vec<u8>> {
    let w = frame.monitor.width;
    let h = frame.monitor.height;
    let mut rgb = vec![0u8; (w as usize) * (h as usize) * 3];
    let is_bgra = frame.format == PixelFormat::Bgra8;
    let src = &frame.data[..];
    let stride = frame.stride;

    for y in 0..h as usize {
        let s_row = &src[y * stride..];
        let d_row = &mut rgb[y * (w as usize) * 3..];
        for x in 0..w as usize {
            let so = x * 4;
            let doff = x * 3;
            if is_bgra {
                d_row[doff] = s_row[so + 2];
                d_row[doff + 1] = s_row[so + 1];
                d_row[doff + 2] = s_row[so];
            } else {
                d_row[doff] = s_row[so];
                d_row[doff + 1] = s_row[so + 1];
                d_row[doff + 2] = s_row[so + 2];
            }
        }
    }

    let mut png_buf = Vec::with_capacity((w as usize) * (h as usize));
    let encoder = PngEncoder::new(&mut png_buf);
    encoder.write_image(&rgb, w, h, ColorType::Rgb8.into())?;
    Ok(png_buf)
}

/// Downscales & encodes a `FrameEnvelope` (or sub-region) to JPEG + base64 in ~2..4 ms
/// for MCP `omnidesk_capture_monitor` and VLM vision requests.
pub fn encode_frame_jpeg_base64(
    frame: &FrameEnvelope,
    crop: Option<Rect>,
    max_width: u32,
    quality: u8,
) -> Result<(String, u32, u32)> {
    let (jpeg_buf, target_w, target_h) =
        encode_frame_jpeg_bytes(frame, crop, max_width, quality)?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&jpeg_buf);
    Ok((b64, target_w, target_h))
}

/// Bridge to resident `dx-mouse` (Dexter-1-0.8B 28Hz W8A8 CUDA-Graph Visual Mouse Daemon)
/// AND OpenAI-compatible Vision-Language Models (e.g. local `gemini2api` 127.0.0.1:5918).
#[derive(Clone)]
pub struct AiBridgeClient {
    http: reqwest::Client,
    pub dx_mouse_url: String,
    pub vlm_api_url: String,
    pub vlm_model: String,
    pub vlm_api_key: String,
}

impl Default for AiBridgeClient {
    fn default() -> Self {
        Self::new()
    }
}

impl AiBridgeClient {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        Self {
            http,
            dx_mouse_url: std::env::var("OMNIDESK_DX_MOUSE_URL")
                .unwrap_or_else(|_| "http://127.0.0.1:18765".into()),
            vlm_api_url: std::env::var("OMNIDESK_VLM_URL")
                .unwrap_or_else(|_| "http://127.0.0.1:5918/v1/chat/completions".into()),
            vlm_model: std::env::var("OMNIDESK_VLM_MODEL")
                .unwrap_or_else(|_| "gemini-flash".into()),
            vlm_api_key: std::env::var("OMNIDESK_VLM_KEY")
                .unwrap_or_else(|_| "sk-local".into()),
        }
    }

    pub async fn dx_mouse_status(&self) -> Result<serde_json::Value> {
        let url = format!("{}/status", self.dx_mouse_url.trim_end_matches('/'));
        let resp = self
            .http
            .get(&url)
            .timeout(Duration::from_millis(1200))
            .send()
            .await?;
        Ok(resp.json::<serde_json::Value>().await?)
    }

    pub async fn dx_mouse_act(
        &self,
        instruction: &str,
        mon: &MonitorInfo,
        max_fires: u32,
        dry_run: bool,
    ) -> Result<serde_json::Value> {
        let url = format!("{}/act", self.dx_mouse_url.trim_end_matches('/'));
        let payload = serde_json::json!({
            "instruction": instruction,
            "region": [mon.x, mon.y, mon.width, mon.height],
            "max_fires": max_fires.clamp(1, 120),
            "timeout_s": 15.0,
            "dry_run": dry_run,
        });
        let resp = self.http.post(&url).json(&payload).send().await?;
        Ok(resp.json::<serde_json::Value>().await?)
    }

    pub async fn dx_mouse_stop(&self) -> Result<serde_json::Value> {
        let url = format!("{}/stop", self.dx_mouse_url.trim_end_matches('/'));
        let resp = self.http.post(&url).json(&serde_json::json!({})).send().await?;
        Ok(resp.json::<serde_json::Value>().await?)
    }

    pub async fn vlm_inspect_frame(
        &self,
        kernel: &OmniKernel,
        guarded: &GuardedFrame,
        prompt: &str,
        model_override: Option<&str>,
    ) -> Result<String> {
        let frame = guarded.pixels(kernel)?;
        let (b64, w, h) = encode_frame_jpeg_base64(frame, None, 1366, 82)?;
        let model = model_override.unwrap_or(&self.vlm_model);
        let body = serde_json::json!({
            "model": model,
            "messages": [
                {
                    "role": "user",
                    "content": [
                        {
                            "type": "text",
                            "text": format!(
                                "[Monitor {} '{}' ({}x{}, scaled {}x{})] {}",
                                frame.monitor.id,
                                frame.monitor.name,
                                frame.monitor.width,
                                frame.monitor.height,
                                w,
                                h,
                                prompt
                            )
                        },
                        {
                            "type": "image_url",
                            "image_url": {
                                "url": format!("data:image/jpeg;base64,{}", b64)
                            }
                        }
                    ]
                }
            ],
            "temperature": 0.2
        });

        let request = self
            .http
            .post(&self.vlm_api_url)
            .bearer_auth(&self.vlm_api_key)
            .json(&body);
        guarded.pixels(kernel)?;
        let resp = request.send().await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(anyhow!("VLM endpoint HTTP {}: {}", status, text));
        }

        let val: serde_json::Value = resp.json().await?;
        guarded.pixels(kernel)?;
        let answer = val
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .unwrap_or_else(|| "VLM returned non-string response")
            .to_string();
        Ok(answer)
    }
}
