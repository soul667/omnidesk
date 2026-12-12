use crate::tile_qoi_lz4::{PACKET_HEADER_LEN, WIRE_MAGIC};
use anyhow::{anyhow, Context, Result};
use omnidesk_core::{CodecPlugin, CodecTag, DirtyScanResult, EncodedPacket, FrameEnvelope};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Instant;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HwEncoderCapability {
    pub ffmpeg_available: bool,
    pub encoders: Vec<String>,
    pub preferred_h264: Option<String>,
    pub preferred_hevc: Option<String>,
}

/// Probes cross-platform GPU hardware video encoders across Linux, macOS, and Windows:
/// - NVIDIA: `h264_nvenc`, `hevc_nvenc`
/// - Apple Silicon / macOS: `h264_videotoolbox`, `hevc_videotoolbox`
/// - Linux / Intel / AMD: `h264_vaapi`, `h264_qsv`, `hevc_vaapi`
/// - Windows: `h264_amf`, `h264_mf`
pub fn probe_hardware_encoders() -> HwEncoderCapability {
    let output = match Command::new("ffmpeg")
        .args(["-hide_banner", "-encoders"])
        .output()
    {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).into_owned(),
        _ => {
            return HwEncoderCapability {
                ffmpeg_available: false,
                encoders: vec![],
                preferred_h264: None,
                preferred_hevc: None,
            }
        }
    };

    let candidates = [
        "h264_nvenc",
        "hevc_nvenc",
        "h264_videotoolbox",
        "hevc_videotoolbox",
        "h264_amf",
        "hevc_amf",
        "h264_qsv",
        "hevc_qsv",
        "h264_vaapi",
        "hevc_vaapi",
        "h264_mf",
    ];

    let mut found = Vec::new();
    for c in candidates {
        if output.contains(c) {
            found.push(c.to_string());
        }
    }

    let h264_priority = [
        "h264_nvenc",
        "h264_videotoolbox",
        "h264_amf",
        "h264_qsv",
        "h264_vaapi",
        "h264_mf",
    ];
    let hevc_priority = [
        "hevc_nvenc",
        "hevc_videotoolbox",
        "hevc_amf",
        "hevc_qsv",
        "hevc_vaapi",
    ];

    let preferred_h264 = h264_priority
        .iter()
        .find(|&&name| found.iter().any(|f| f == name))
        .map(|&s| s.to_string());
    let preferred_hevc = hevc_priority
        .iter()
        .find(|&&name| found.iter().any(|f| f == name))
        .map(|&s| s.to_string());

    HwEncoderCapability {
        ffmpeg_available: true,
        encoders: found,
        preferred_h264,
        preferred_hevc,
    }
}

/// Persistent Zero-Latency GPU Hardware Video Pipe Encoder (NVENC / VideoToolbox / MediaFoundation / VAAPI).
pub struct FfmpegHwVideoCodec {
    encoder_name: String,
    bitrate_kbps: u32,
    fps: u32,
    width: u32,
    height: u32,
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    nal_rx: Option<Mutex<Receiver<Vec<u8>>>>,
}

impl FfmpegHwVideoCodec {
    pub fn new(encoder_name: impl Into<String>, bitrate_kbps: u32, fps: u32) -> Self {
        Self {
            encoder_name: encoder_name.into(),
            bitrate_kbps,
            fps: fps.clamp(15, 240),
            width: 0,
            height: 0,
            child: None,
            stdin: None,
            nal_rx: None,
        }
    }

    fn ensure_spawned(&mut self, width: u32, height: u32) -> Result<()> {
        if self.child.is_some() && self.width == width && self.height == height {
            return Ok(());
        }
        self.shutdown();

        let size_arg = format!("{}x{}", width, height);
        let fps_arg = self.fps.to_string();
        let br_arg = format!("{}k", self.bitrate_kbps);
        let is_hevc = self.encoder_name.contains("hevc");
        let mux_fmt = if is_hevc { "hevc" } else { "h264" };

        let mut cmd = Command::new("ffmpeg");
        cmd.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-fflags",
            "nobuffer",
            "-flags",
            "low_delay",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "bgra",
            "-s",
            &size_arg,
            "-r",
            &fps_arg,
            "-i",
            "pipe:0",
            "-an",
            "-c:v",
            &self.encoder_name,
        ]);

        if self.encoder_name.contains("nvenc") {
            cmd.args([
                "-preset",
                "p1",
                "-tune",
                "ull",
                "-zerolatency",
                "1",
                "-bf",
                "0",
                "-g",
                "120",
                "-b:v",
                &br_arg,
            ]);
        } else if self.encoder_name.contains("videotoolbox") {
            cmd.args(["-realtime", "true", "-allow_sw", "1", "-b:v", &br_arg]);
        } else {
            cmd.args(["-bf", "0", "-g", "120", "-b:v", &br_arg]);
        }

        cmd.args(["-f", mux_fmt, "pipe:1"]);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        let mut child = cmd
            .spawn()
            .with_context(|| format!("spawn ffmpeg hardware encoder {}", self.encoder_name))?;
        let stdin = child.stdin.take().ok_or_else(|| anyhow!("no ffmpeg stdin"))?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("no ffmpeg stdout"))?;

        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        thread::spawn(move || {
            let mut buf = [0u8; 65536];
            while let Ok(n) = stdout.read(&mut buf) {
                if n == 0 {
                    break;
                }
                if tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });

        self.width = width;
        self.height = height;
        self.child = Some(child);
        self.stdin = Some(stdin);
        self.nal_rx = Some(Mutex::new(rx));
        Ok(())
    }

    fn shutdown(&mut self) {
        self.stdin.take();
        self.nal_rx.take();
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl Drop for FfmpegHwVideoCodec {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl CodecPlugin for FfmpegHwVideoCodec {
    fn id(&self) -> &str {
        "codec.gpu_hardware_video"
    }

    fn name(&self) -> &str {
        "GPU Hardware Low-Latency Encoder (NVENC / VideoToolbox / VAAPI / MF)"
    }

    fn codec_tag(&self) -> CodecTag {
        if self.encoder_name.contains("hevc") {
            CodecTag::HevcAnnexB
        } else {
            CodecTag::H264AnnexB
        }
    }

    fn encode(
        &mut self,
        _prev: Option<&FrameEnvelope>,
        curr: &FrameEnvelope,
        dirty: &DirtyScanResult,
        force_keyframe: bool,
    ) -> Result<Option<EncodedPacket>> {
        if dirty.tiles.is_empty() && !force_keyframe {
            return Ok(None);
        }
        let t0 = Instant::now();
        self.ensure_spawned(curr.monitor.width, curr.monitor.height)?;

        if let Some(stdin) = self.stdin.as_mut() {
            stdin.write_all(&curr.data)?;
            stdin.flush()?;
        }

        let mut annexb = Vec::new();
        if let Some(rx_lock) = self.nal_rx.as_ref() {
            let rx = rx_lock.lock();
            // Drain any immediately emitted low-latency NAL chunks
            if let Ok(first) = rx.recv_timeout(std::time::Duration::from_millis(25)) {
                annexb.extend_from_slice(&first);
                while let Ok(more) = rx.try_recv() {
                    annexb.extend_from_slice(&more);
                }
            }
        }

        if annexb.is_empty() {
            return Ok(None);
        }

        let tag = self.codec_tag();
        let mut out = Vec::with_capacity(PACKET_HEADER_LEN + annexb.len());
        out.extend_from_slice(&WIRE_MAGIC.to_le_bytes());
        out.push(tag as u8);
        out.push(if force_keyframe { 1 } else { 0 });
        out.extend_from_slice(&(curr.monitor.id as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(curr.monitor.width as u16).to_le_bytes());
        out.extend_from_slice(&(curr.monitor.height as u16).to_le_bytes());
        out.extend_from_slice(&(curr.seq as u32).to_le_bytes());
        out.extend_from_slice(&curr.capture_ts_us.to_le_bytes());
        out.extend_from_slice(&annexb);

        Ok(Some(EncodedPacket {
            monitor_id: curr.monitor.id,
            seq: curr.seq,
            capture_ts_us: curr.capture_ts_us,
            codec_tag: tag,
            is_keyframe: force_keyframe,
            width: curr.monitor.width as u16,
            height: curr.monitor.height as u16,
            tile_count: 0,
            encode_us: t0.elapsed().as_micros() as u64,
            scan_us: dirty.scan_duration_us,
            payload: out,
        }))
    }
}
