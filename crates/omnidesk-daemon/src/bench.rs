use anyhow::Result;
use omnidesk_ai::{
    shm_path_for_monitor, AiActivityDigestPlugin, AiBridgeClient, ShmFrameTapPlugin, SHM_MAGIC,
};
use omnidesk_codecs::{decode_packet_into_bgra, probe_hardware_encoders, SimdAdaptiveTileCodec};
use omnidesk_core::{scan_dirty_tiles, CodecPlugin, NetQualityProfile, OmniKernel};
use omnidesk_platform::init_platform;
use omnidesk_wasm::register_wasm_plugins;
use rayon::prelude::*;
use serde::Serialize;
use std::time::Instant;

#[derive(Debug, Serialize)]
pub struct BenchmarkReport {
    pub os: String,
    pub arch: String,
    pub simd_backend: &'static str,
    pub capture_backend: String,
    pub monitors_detected: usize,
    pub total_desktop_megapixels: f64,
    pub single_monitor_resolution: String,
    pub single_capture_median_ms: f64,
    pub parallel_all_monitors_capture_ms: f64,
    pub frame_pool_reused: u64,
    pub frame_pool_allocated: u64,
    pub idle_trimmed_pool_mib: f64,
    pub simd_scan_idle_ms: f64,
    pub simd_scan_idle_gbps: f64,
    pub simd_scan_delta_2pct_ms: f64,
    pub lossless_keyframe_kb: f64,
    pub balanced_whole_lz4_keyframe_kb: f64,
    pub low_bandwidth_keyframe_kb: f64,
    pub balanced_encode_ms: f64,
    pub delta_2pct_lossless_kb: f64,
    pub delta_2pct_balanced_kb: f64,
    pub delta_2pct_encode_ms: f64,
    pub delta_decode_ms: f64,
    pub lossless_roundtrip_bit_exact: bool,
    pub wasm_filter_chain_us: f64,
    pub shm_header_verified: bool,
    pub hw_encoders: Vec<String>,
    pub dx_mouse_ready: bool,
}

pub async fn run_live_benchmark(force_synthetic: bool, iterations: usize) -> Result<BenchmarkReport> {
    let iters = iterations.clamp(5, 200);
    let platform = init_platform(force_synthetic);
    let kernel = OmniKernel::new(12);

    register_wasm_plugins(&kernel, None)?;
    let shm_tap = ShmFrameTapPlugin::new();
    let digest = AiActivityDigestPlugin::new();
    kernel.register_frame_filter(digest, true);
    kernel.register_frame_filter(shm_tap, true);

    let monitors = platform.capture.list_monitors()?;
    let primary = monitors
        .iter()
        .find(|m| m.is_primary)
        .or_else(|| monitors.first())
        .cloned()
        .expect("at least one monitor");

    let total_mp: f64 = monitors
        .iter()
        .map(|m| (m.width as f64 * m.height as f64) / 1_000_000.0)
        .sum();

    let base_frame = platform
        .capture
        .capture_monitor(primary.id, &kernel.frame_pool)?;

    let mut cap_samples_us = Vec::with_capacity(iters);
    let mut latest = platform
        .capture
        .capture_monitor(primary.id, &kernel.frame_pool)?;
    for _ in 0..iters {
        let t0 = Instant::now();
        let f = platform
            .capture
            .capture_monitor(primary.id, &kernel.frame_pool)?;
        cap_samples_us.push(t0.elapsed().as_micros() as u64);
        latest = f;
    }
    cap_samples_us.sort_unstable();
    let single_capture_median_ms = (cap_samples_us[cap_samples_us.len() / 2] as f64) / 1000.0;

    let mon_ids: Vec<u32> = monitors.iter().map(|m| m.id).collect();
    let t_par = Instant::now();
    let _all_frames: Vec<_> = mon_ids
        .par_iter()
        .filter_map(|&id| platform.capture.capture_monitor(id, &kernel.frame_pool).ok())
        .collect();
    let parallel_all_monitors_capture_ms = t_par.elapsed().as_secs_f64() * 1000.0;

    let mut clone_same = platform
        .capture
        .capture_monitor(primary.id, &kernel.frame_pool)?;
    clone_same.data.copy_from_slice(&base_frame.data);

    let mut idle_scan_us = Vec::with_capacity(iters);
    for _ in 0..iters {
        let res = scan_dirty_tiles(Some(&base_frame), &clone_same, false);
        idle_scan_us.push(res.scan_duration_us);
    }
    idle_scan_us.sort_unstable();
    let simd_scan_idle_ms = (idle_scan_us[idle_scan_us.len() / 2] as f64) / 1000.0;
    let bytes_compared = (base_frame.data.len() * 2) as f64;
    let simd_scan_idle_gbps = (bytes_compared / 1e9) / ((simd_scan_idle_ms / 1000.0).max(1e-9));

    let mut delta_frame = clone_same;
    let total_rows = delta_frame.monitor.height as usize;
    let stride = delta_frame.stride;
    for idx in 0..18usize {
        let tx = ((idx * 192) % (delta_frame.monitor.width as usize).saturating_sub(64)) * 4;
        let ty = (idx * 64) % total_rows.saturating_sub(32);
        for dy in 0..16 {
            let off = (ty + dy) * stride + tx;
            if off + 64 <= delta_frame.data.len() {
                for b in &mut delta_frame.data[off..off + 64] {
                    *b = b.wrapping_add(73);
                }
            }
        }
    }

    let delta_dirty = scan_dirty_tiles(Some(&base_frame), &delta_frame, false);
    let simd_scan_delta_2pct_ms = (delta_dirty.scan_duration_us as f64) / 1000.0;

    // Compare all 3 network compression tiers on the real live monitor!
    let kf_dirty = scan_dirty_tiles(None, &base_frame, true);
    let mut codec_lossless = SimdAdaptiveTileCodec::with_profile(NetQualityProfile::Lossless);
    let mut codec_balanced = SimdAdaptiveTileCodec::with_profile(NetQualityProfile::Balanced);
    let mut codec_lowbw = SimdAdaptiveTileCodec::with_profile(NetQualityProfile::LowBandwidth);

    let kf_lossless = codec_lossless
        .encode(None, &base_frame, &kf_dirty, true)?
        .expect("lossless kf");
    let kf_balanced = codec_balanced
        .encode(None, &base_frame, &kf_dirty, true)?
        .expect("balanced kf");
    let kf_lowbw = codec_lowbw
        .encode(None, &base_frame, &kf_dirty, true)?
        .expect("lowbw kf");

    let delta_lossless = codec_lossless
        .encode(Some(&base_frame), &delta_frame, &delta_dirty, false)?
        .expect("lossless delta");
    let delta_balanced = codec_balanced
        .encode(Some(&base_frame), &delta_frame, &delta_dirty, false)?
        .expect("balanced delta");

    let mut recon = vec![0u8; base_frame.data.len()];
    decode_packet_into_bgra(&kf_lossless.payload, &mut recon, stride)?;
    let t_dec = Instant::now();
    decode_packet_into_bgra(&delta_lossless.payload, &mut recon, stride)?;
    let delta_decode_ms = t_dec.elapsed().as_secs_f64() * 1000.0;

    let lossless_roundtrip_bit_exact = recon
        .chunks_exact(4)
        .zip(delta_frame.data.chunks_exact(4))
        .all(|(a, b)| a[0] == b[0] && a[1] == b[1] && a[2] == b[2]);

    latest.cursor = Some((primary.x + 400, primary.y + 300));
    kernel.run_frame_filters(&mut latest);
    let wasm_us = kernel
        .get_node("wasm.cursor_foveated_roi")
        .map(|n| n.snapshot().last_us as f64)
        .unwrap_or(0.0);

    let shm_path = shm_path_for_monitor(primary.id);
    let shm_header_verified = std::fs::read(&shm_path)
        .map(|bytes| bytes.len() >= 64 && &bytes[0..8] == SHM_MAGIC)
        .unwrap_or(false);

    drop(_all_frames);
    kernel.frame_pool.trim_to(2);
    let idle_trimmed_pool_mib = (kernel.frame_pool.cached_bytes() as f64) / (1024.0 * 1024.0);

    let hw = probe_hardware_encoders();
    let ai_bridge = AiBridgeClient::new();
    let dx_mouse_ready = ai_bridge
        .dx_mouse_status()
        .await
        .map(|v| v.get("status").and_then(|s| s.as_str()) == Some("ready"))
        .unwrap_or(false);

    let (reused, allocated, _) = kernel.frame_pool.stats();
    let simd_backend = {
        #[cfg(target_arch = "x86_64")]
        {
            if std::arch::is_x86_feature_detected!("avx2") {
                "x86_64 AVX2 (256-bit)"
            } else {
                "x86_64 u64-wide"
            }
        }
        #[cfg(target_arch = "aarch64")]
        {
            "aarch64 NEON (128-bit)"
        }
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        {
            "portable u64-wide"
        }
    };

    Ok(BenchmarkReport {
        os: platform.os_name.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        simd_backend,
        capture_backend: platform.capture.id().to_string(),
        monitors_detected: monitors.len(),
        total_desktop_megapixels: (total_mp * 100.0).round() / 100.0,
        single_monitor_resolution: format!(
            "{}x{} ({})",
            primary.width, primary.height, primary.name
        ),
        single_capture_median_ms: (single_capture_median_ms * 1000.0).round() / 1000.0,
        parallel_all_monitors_capture_ms: (parallel_all_monitors_capture_ms * 1000.0).round()
            / 1000.0,
        frame_pool_reused: reused,
        frame_pool_allocated: allocated,
        idle_trimmed_pool_mib: (idle_trimmed_pool_mib * 100.0).round() / 100.0,
        simd_scan_idle_ms: (simd_scan_idle_ms * 1000.0).round() / 1000.0,
        simd_scan_idle_gbps: (simd_scan_idle_gbps * 100.0).round() / 100.0,
        simd_scan_delta_2pct_ms: (simd_scan_delta_2pct_ms * 1000.0).round() / 1000.0,
        lossless_keyframe_kb: ((kf_lossless.payload.len() as f64) / 1024.0 * 10.0).round() / 10.0,
        balanced_whole_lz4_keyframe_kb: ((kf_balanced.payload.len() as f64) / 1024.0 * 10.0)
            .round()
            / 10.0,
        low_bandwidth_keyframe_kb: ((kf_lowbw.payload.len() as f64) / 1024.0 * 10.0).round()
            / 10.0,
        balanced_encode_ms: (kf_balanced.encode_us as f64) / 1000.0,
        delta_2pct_lossless_kb: ((delta_lossless.payload.len() as f64) / 1024.0 * 100.0).round()
            / 100.0,
        delta_2pct_balanced_kb: ((delta_balanced.payload.len() as f64) / 1024.0 * 100.0).round()
            / 100.0,
        delta_2pct_encode_ms: (delta_balanced.encode_us as f64) / 1000.0,
        delta_decode_ms: (delta_decode_ms * 1000.0).round() / 1000.0,
        lossless_roundtrip_bit_exact,
        wasm_filter_chain_us: wasm_us,
        shm_header_verified,
        hw_encoders: hw.encoders,
        dx_mouse_ready,
    })
}
