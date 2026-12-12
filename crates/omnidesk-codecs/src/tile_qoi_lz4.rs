use anyhow::{anyhow, Result};
use omnidesk_core::{
    CodecPlugin, CodecTag, DirtyScanResult, DirtyTile, EncodedPacket, FrameEnvelope,
    NetQualityProfile, PixelFormat,
};
use rayon::prelude::*;
use std::time::Instant;

pub const WIRE_MAGIC: u16 = 0x4D4F; // "OM" little-endian
pub const PACKET_HEADER_LEN: usize = 24;
pub const TILE_HEADER_LEN: usize = 12;

pub const PACKET_FLAG_KEYFRAME: u8 = 0x01;
pub const PACKET_FLAG_WHOLE_LZ4: u8 = 0x02;

pub const TILE_MODE_QOI_444: u8 = 1;
pub const TILE_MODE_QOI_SUB2X2: u8 = 2;
pub const TILE_MODE_QOI_LZ4: u8 = 3;
pub const TILE_MODE_SOLID_RGB: u8 = 4;

struct EncodedTileChunk {
    x: u16,
    y: u16,
    w: u16,
    h: u16,
    mode: u8,
    text_score: u8,
    data: Vec<u8>,
}

/// Content- & Network-Aware Parallel SIMD Dirty-Tile Codec v2.
/// Combines:
/// 1. Sub-LSB compositor dithering noise gate (drops invisible ±1..3 temporal noise to 0 KB/s!)
/// 2. Content-adaptive bit-masking (`0xFF` lossless on code/text & AI-ROI, `0xFC`/`0xF8` on smooth gradients)
/// 3. Whole-packet cross-tile LZ4 super-compression (`PACKET_FLAG_WHOLE_LZ4`) exploiting inter-tile dictionary repetition!
pub struct SimdAdaptiveTileCodec {
    pub profile: NetQualityProfile,
    pub enable_whole_packet_lz4: bool,
}

impl Default for SimdAdaptiveTileCodec {
    fn default() -> Self {
        Self {
            profile: NetQualityProfile::Balanced,
            enable_whole_packet_lz4: true,
        }
    }
}

impl SimdAdaptiveTileCodec {
    pub fn new(allow_motion_subsampling: bool) -> Self {
        Self {
            profile: if allow_motion_subsampling {
                NetQualityProfile::Balanced
            } else {
                NetQualityProfile::Lossless
            },
            enable_whole_packet_lz4: true,
        }
    }

    pub fn with_profile(profile: NetQualityProfile) -> Self {
        Self {
            profile,
            enable_whole_packet_lz4: true,
        }
    }
}

impl CodecPlugin for SimdAdaptiveTileCodec {
    fn id(&self) -> &str {
        "codec.simd_adaptive_qoi_lz4"
    }

    fn name(&self) -> &str {
        "SIMD Dirty-Tile 4:4:4 QOI + Whole-Packet LZ4 (Network Adaptive)"
    }

    fn codec_tag(&self) -> CodecTag {
        CodecTag::DirtyTileQoiLz4
    }

    fn encode(
        &mut self,
        prev: Option<&FrameEnvelope>,
        curr: &FrameEnvelope,
        dirty: &DirtyScanResult,
        force_keyframe: bool,
    ) -> Result<Option<EncodedPacket>> {
        if dirty.tiles.is_empty() && !force_keyframe {
            return Ok(None);
        }
        let t0 = Instant::now();
        let is_bgra = curr.format == PixelFormat::Bgra8;
        let stride = curr.stride;
        let pixels = &curr.data[..];
        let profile = self.profile;

        let (text_mask, smooth_mask, noise_gate, sub2x2_ratio_thresh): (u8, u8, u8, f32) =
            match profile {
                NetQualityProfile::Lossless => (0xFF, 0xFF, 0, 2.0),
                NetQualityProfile::Balanced => (0xFF, 0xFC, 2, 0.32),
                NetQualityProfile::LowBandwidth => (0xFE, 0xF8, 4, 0.06),
            };

        let prev_pixels: Option<&[u8]> = if !force_keyframe && noise_gate > 0 {
            prev.filter(|p| {
                p.monitor.width == curr.monitor.width
                    && p.monitor.height == curr.monitor.height
                    && p.stride == stride
            })
            .map(|p| &p.data[..])
        } else {
            None
        };

        let high_motion = !force_keyframe && dirty.dirty_ratio >= sub2x2_ratio_thresh;
        let low_bw_non_text_sub = profile == NetQualityProfile::LowBandwidth;

        let encode_one = |tile: &DirtyTile| -> Option<EncodedTileChunk> {
            let tx = tile.x as usize;
            let ty = tile.y as usize;
            let tw = tile.w as usize;
            let th = tile.h as usize;

            // Dithering noise gate: skip tiles whose max pixel change is invisible GPU/video temporal dithering
            if let Some(p_buf) = prev_pixels {
                if !tile.is_ai_roi
                    && tile.text_score < 64
                    && tile_within_noise_gate(p_buf, pixels, stride, tx, ty, tw, th, noise_gate)
                {
                    return None;
                }
            }

            let is_sharp_or_roi = tile.is_ai_roi || tile.text_score >= 56;
            let mask = if is_sharp_or_roi {
                text_mask
            } else {
                smooth_mask
            };

            // Fast-path RSI: 3-byte Solid RGB tile encoding for uniform IDE/terminal/window tiles (35..65% of desktop)
            if let Some(rgb) = detect_solid_tile_rgb(pixels, stride, tx, ty, tw, th, is_bgra, mask) {
                return Some(EncodedTileChunk {
                    x: tile.x,
                    y: tile.y,
                    w: tile.w,
                    h: tile.h,
                    mode: TILE_MODE_SOLID_RGB,
                    text_score: tile.text_score,
                    data: vec![rgb[0], rgb[1], rgb[2]],
                });
            }

            let use_sub2x2 = (high_motion || low_bw_non_text_sub)
                && !is_sharp_or_roi
                && tw >= 8
                && th >= 8
                && (tw % 2 == 0)
                && (th % 2 == 0);

            let (mode, qoi_bytes) = if use_sub2x2 {
                (
                    TILE_MODE_QOI_SUB2X2,
                    encode_tile_qoi_sub2x2_masked(pixels, stride, tx, ty, tw, th, is_bgra, mask),
                )
            } else {
                (
                    TILE_MODE_QOI_444,
                    encode_tile_qoi_444_masked(pixels, stride, tx, ty, tw, th, is_bgra, mask),
                )
            };

            Some(EncodedTileChunk {
                x: tile.x,
                y: tile.y,
                w: tile.w,
                h: tile.h,
                mode,
                text_score: tile.text_score,
                data: qoi_bytes,
            })
        };

        let chunks: Vec<EncodedTileChunk> = if dirty.tiles.len() >= 16 {
            dirty.tiles.par_iter().filter_map(encode_one).collect()
        } else {
            dirty.tiles.iter().filter_map(encode_one).collect()
        };

        if chunks.is_empty() && !force_keyframe {
            return Ok(None);
        }

        let raw_tiles_len: usize = chunks
            .iter()
            .map(|c| TILE_HEADER_LEN + c.data.len())
            .sum();
        let mut tiles_stream = Vec::with_capacity(raw_tiles_len);
        for c in &chunks {
            tiles_stream.extend_from_slice(&c.x.to_le_bytes());
            tiles_stream.extend_from_slice(&c.y.to_le_bytes());
            tiles_stream.extend_from_slice(&c.w.to_le_bytes());
            tiles_stream.extend_from_slice(&c.h.to_le_bytes());
            tiles_stream.push(c.mode);
            tiles_stream.push(c.text_score);
            tiles_stream.extend_from_slice(&(c.data.len() as u16).to_le_bytes());
            tiles_stream.extend_from_slice(&c.data);
        }

        let mut flags: u8 = if force_keyframe || dirty.tiles.len() == dirty.total_tiles {
            PACKET_FLAG_KEYFRAME
        } else {
            0
        };

        // Whole-Packet Cross-Tile LZ4 Super-Compression
        let body_bytes = if self.enable_whole_packet_lz4 && tiles_stream.len() >= 192 {
            let compressed = lz4_flex::block::compress(&tiles_stream);
            if compressed.len() + 24 < (tiles_stream.len() * 93) / 100 {
                flags |= PACKET_FLAG_WHOLE_LZ4;
                let mut wrapped = Vec::with_capacity(4 + compressed.len());
                wrapped.extend_from_slice(&(tiles_stream.len() as u32).to_le_bytes());
                wrapped.extend_from_slice(&compressed);
                wrapped
            } else {
                tiles_stream
            }
        } else {
            tiles_stream
        };

        let mut out = Vec::with_capacity(PACKET_HEADER_LEN + body_bytes.len());
        out.extend_from_slice(&WIRE_MAGIC.to_le_bytes());
        out.push(CodecTag::DirtyTileQoiLz4 as u8);
        out.push(flags);
        out.extend_from_slice(&(curr.monitor.id as u16).to_le_bytes());
        out.extend_from_slice(&(chunks.len() as u16).to_le_bytes());
        out.extend_from_slice(&(curr.monitor.width as u16).to_le_bytes());
        out.extend_from_slice(&(curr.monitor.height as u16).to_le_bytes());
        out.extend_from_slice(&(curr.seq as u32).to_le_bytes());
        out.extend_from_slice(&curr.capture_ts_us.to_le_bytes());
        out.extend_from_slice(&body_bytes);

        let encode_us = t0.elapsed().as_micros() as u64;
        Ok(Some(EncodedPacket {
            monitor_id: curr.monitor.id,
            seq: curr.seq,
            capture_ts_us: curr.capture_ts_us,
            codec_tag: CodecTag::DirtyTileQoiLz4,
            is_keyframe: (flags & PACKET_FLAG_KEYFRAME) != 0,
            width: curr.monitor.width as u16,
            height: curr.monitor.height as u16,
            tile_count: chunks.len() as u16,
            encode_us,
            scan_us: dirty.scan_duration_us,
            payload: out,
        }))
    }
}

#[inline]
fn tile_within_noise_gate(
    prev: &[u8],
    curr: &[u8],
    stride: usize,
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    gate: u8,
) -> bool {
    let row_bytes = w * 4;
    let base_x = x0 * 4;
    for dy in 0..h {
        let off = (y0 + dy) * stride + base_x;
        let pr = &prev[off..off + row_bytes];
        let cr = &curr[off..off + row_bytes];
        let mut px = 0usize;
        while px < row_bytes {
            if pr[px].abs_diff(cr[px]) > gate
                || pr[px + 1].abs_diff(cr[px + 1]) > gate
                || pr[px + 2].abs_diff(cr[px + 2]) > gate
            {
                return false;
            }
            px += 4;
        }
    }
    true
}

#[inline]
fn detect_solid_tile_rgb(
    src: &[u8],
    stride: usize,
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    is_bgra: bool,
    mask: u8,
) -> Option<[u8; 3]> {
    if w == 0 || h == 0 {
        return None;
    }
    let mask32 = u32::from_le_bytes([mask, mask, mask, 0]);
    let base_x = x0 * 4;
    let first_row = &src[y0 * stride + base_x..];
    let ref_u32 =
        u32::from_le_bytes([first_row[0], first_row[1], first_row[2], first_row[3]]) & mask32;

    let row_bytes = w * 4;
    for dy in 0..h {
        let row = &src[(y0 + dy) * stride + base_x..y0 * stride + dy * stride + base_x + row_bytes];
        let mut off = 0usize;
        while off + 16 <= row_bytes {
            let p0 = u32::from_le_bytes([row[off], row[off + 1], row[off + 2], row[off + 3]]) & mask32;
            let p1 = u32::from_le_bytes([row[off + 4], row[off + 5], row[off + 6], row[off + 7]]) & mask32;
            let p2 = u32::from_le_bytes([row[off + 8], row[off + 9], row[off + 10], row[off + 11]]) & mask32;
            let p3 = u32::from_le_bytes([row[off + 12], row[off + 13], row[off + 14], row[off + 15]]) & mask32;
            if ((p0 ^ ref_u32) | (p1 ^ ref_u32) | (p2 ^ ref_u32) | (p3 ^ ref_u32)) != 0 {
                return None;
            }
            off += 16;
        }
        while off < row_bytes {
            let p = u32::from_le_bytes([row[off], row[off + 1], row[off + 2], row[off + 3]]) & mask32;
            if p != ref_u32 {
                return None;
            }
            off += 4;
        }
    }

    let b0 = first_row[0] & mask;
    let b1 = first_row[1] & mask;
    let b2 = first_row[2] & mask;
    if is_bgra {
        Some([b2, b1, b0])
    } else {
        Some([b0, b1, b2])
    }
}

#[inline]
fn qoi_hash(r: u8, g: u8, b: u8) -> usize {
    ((r as usize) * 3 + (g as usize) * 5 + (b as usize) * 7 + 255 * 11) & 63
}

pub fn encode_tile_qoi_444(
    src: &[u8],
    stride: usize,
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    is_bgra: bool,
) -> Vec<u8> {
    encode_tile_qoi_444_masked(src, stride, x0, y0, w, h, is_bgra, 0xFF)
}

pub fn encode_tile_qoi_444_masked(
    src: &[u8],
    stride: usize,
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    is_bgra: bool,
    mask: u8,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(((w * h) / 2).max(64));
    let mut index = [[0u8; 3]; 64];
    let mut prev = [0u8, 0u8, 0u8];
    let mask32 = u32::from_le_bytes([mask, mask, mask, 0]);
    let mut prev_masked_u32: u32 = 0; // Matches initial prev = [0, 0, 0]
    let mut run = 0u8;

    for dy in 0..h {
        let row = &src[(y0 + dy) * stride + x0 * 4..];
        for dx in 0..w {
            let off = dx * 4;
            let raw_u32 =
                u32::from_le_bytes([row[off], row[off + 1], row[off + 2], row[off + 3]]) & mask32;

            if raw_u32 == prev_masked_u32 {
                run += 1;
                if run == 62 {
                    out.push(0xC0 | (run - 1));
                    run = 0;
                }
                continue;
            }
            prev_masked_u32 = raw_u32;

            let (r, g, b) = if is_bgra {
                (row[off + 2] & mask, row[off + 1] & mask, row[off] & mask)
            } else {
                (row[off] & mask, row[off + 1] & mask, row[off + 2] & mask)
            };
            let curr = [r, g, b];

            if run > 0 {
                out.push(0xC0 | (run - 1));
                run = 0;
            }

            let h_idx = qoi_hash(r, g, b);
            if index[h_idx] == curr {
                out.push(h_idx as u8);
            } else {
                index[h_idx] = curr;
                let dr = r.wrapping_sub(prev[0]) as i8;
                let dg = g.wrapping_sub(prev[1]) as i8;
                let db = b.wrapping_sub(prev[2]) as i8;

                if (-2..=1).contains(&dr) && (-2..=1).contains(&dg) && (-2..=1).contains(&db) {
                    out.push(
                        0x40 | (((dr + 2) as u8) << 4)
                            | (((dg + 2) as u8) << 2)
                            | ((db + 2) as u8),
                    );
                } else {
                    let dgr = dr.wrapping_sub(dg);
                    let dgb = db.wrapping_sub(dg);
                    if (-32..=31).contains(&dg) && (-8..=7).contains(&dgr) && (-8..=7).contains(&dgb)
                    {
                        out.push(0x80 | ((dg + 32) as u8));
                        out.push((((dgr + 8) as u8) << 4) | ((dgb + 8) as u8));
                    } else {
                        out.extend_from_slice(&[0xFE, r, g, b]);
                    }
                }
            }
            prev = curr;
        }
    }

    if run > 0 {
        out.push(0xC0 | (run - 1));
    }
    out
}

pub fn encode_tile_qoi_sub2x2(
    src: &[u8],
    stride: usize,
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    is_bgra: bool,
) -> Vec<u8> {
    encode_tile_qoi_sub2x2_masked(src, stride, x0, y0, w, h, is_bgra, 0xFF)
}

pub fn encode_tile_qoi_sub2x2_masked(
    src: &[u8],
    stride: usize,
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    is_bgra: bool,
    mask: u8,
) -> Vec<u8> {
    let hw = w / 2;
    let hh = h / 2;
    let mut sub = vec![0u8; hw * hh * 4];
    for sy in 0..hh {
        let r0 = &src[(y0 + sy * 2) * stride + x0 * 4..];
        let r1 = &src[(y0 + sy * 2 + 1) * stride + x0 * 4..];
        for sx in 0..hw {
            let o0 = sx * 8;
            let o1 = o0 + 4;
            let c0 = ((r0[o0] as u32 + r0[o1] as u32 + r1[o0] as u32 + r1[o1] as u32) >> 2) as u8;
            let c1 = ((r0[o0 + 1] as u32
                + r0[o1 + 1] as u32
                + r1[o0 + 1] as u32
                + r1[o1 + 1] as u32)
                >> 2) as u8;
            let c2 = ((r0[o0 + 2] as u32
                + r0[o1 + 2] as u32
                + r1[o0 + 2] as u32
                + r1[o1 + 2] as u32)
                >> 2) as u8;
            let dst = (sy * hw + sx) * 4;
            sub[dst..dst + 4].copy_from_slice(&[c0, c1, c2, 255]);
        }
    }
    encode_tile_qoi_444_masked(&sub, hw * 4, 0, 0, hw, hh, is_bgra, mask)
}

/// Native Rust decoder supporting both raw tile streams and `PACKET_FLAG_WHOLE_LZ4` super-compressed packets.
pub fn decode_packet_into_bgra(
    packet: &[u8],
    dst_bgra: &mut [u8],
    dst_stride: usize,
) -> Result<u16> {
    if packet.len() < PACKET_HEADER_LEN {
        return Err(anyhow!("packet too short"));
    }
    let magic = u16::from_le_bytes([packet[0], packet[1]]);
    if magic != WIRE_MAGIC {
        return Err(anyhow!("bad wire magic: {:#x}", magic));
    }
    let flags = packet[3];
    let tile_count = u16::from_le_bytes([packet[6], packet[7]]);

    let decompressed_holder: Vec<u8>;
    let body: &[u8] = if (flags & PACKET_FLAG_WHOLE_LZ4) != 0 {
        if packet.len() < PACKET_HEADER_LEN + 4 {
            return Err(anyhow!("truncated whole-packet LZ4 size"));
        }
        let raw_len = u32::from_le_bytes([
            packet[PACKET_HEADER_LEN],
            packet[PACKET_HEADER_LEN + 1],
            packet[PACKET_HEADER_LEN + 2],
            packet[PACKET_HEADER_LEN + 3],
        ]) as usize;
        if raw_len > 64 * 1024 * 1024 {
            return Err(anyhow!("unreasonable whole-packet LZ4 length {}", raw_len));
        }
        decompressed_holder =
            lz4_flex::block::decompress(&packet[PACKET_HEADER_LEN + 4..], raw_len)
                .map_err(|e| anyhow!("whole-packet LZ4 decompress failed: {e}"))?;
        &decompressed_holder
    } else {
        &packet[PACKET_HEADER_LEN..]
    };

    let mut cursor = 0usize;
    let mut qoi_scratch = Vec::with_capacity(64 * 64 * 4);

    for _ in 0..tile_count {
        if cursor + TILE_HEADER_LEN > body.len() {
            return Err(anyhow!("truncated tile header"));
        }
        let tx = u16::from_le_bytes([body[cursor], body[cursor + 1]]) as usize;
        let ty = u16::from_le_bytes([body[cursor + 2], body[cursor + 3]]) as usize;
        let tw = u16::from_le_bytes([body[cursor + 4], body[cursor + 5]]) as usize;
        let th = u16::from_le_bytes([body[cursor + 6], body[cursor + 7]]) as usize;
        let mode = body[cursor + 8];
        let comp_len = u16::from_le_bytes([body[cursor + 10], body[cursor + 11]]) as usize;
        cursor += TILE_HEADER_LEN;

        if cursor + comp_len > body.len() {
            return Err(anyhow!("truncated tile payload"));
        }
        let tile_data = &body[cursor..cursor + comp_len];
        cursor += comp_len;

        match mode {
            TILE_MODE_QOI_444 => {
                decode_qoi_into_bgra_rect(tile_data, dst_bgra, dst_stride, tx, ty, tw, th)?;
            }
            TILE_MODE_QOI_LZ4 => {
                qoi_scratch.resize(tw * th * 4 + 64, 0);
                let n = lz4_flex::block::decompress_into(tile_data, &mut qoi_scratch)
                    .map_err(|e| anyhow!("lz4 tile decompress failed: {e}"))?;
                decode_qoi_into_bgra_rect(
                    &qoi_scratch[..n],
                    dst_bgra,
                    dst_stride,
                    tx,
                    ty,
                    tw,
                    th,
                )?;
            }
            TILE_MODE_QOI_SUB2X2 => {
                let hw = tw / 2;
                let hh = th / 2;
                let mut sub = vec![0u8; hw * hh * 4];
                decode_qoi_into_bgra_rect(tile_data, &mut sub, hw * 4, 0, 0, hw, hh)?;
                for sy in 0..hh {
                    for sx in 0..hw {
                        let px = &sub[(sy * hw + sx) * 4..(sy * hw + sx) * 4 + 4];
                        for dy in 0..2 {
                            let row_off = (ty + sy * 2 + dy) * dst_stride + (tx + sx * 2) * 4;
                            dst_bgra[row_off..row_off + 4].copy_from_slice(px);
                            dst_bgra[row_off + 4..row_off + 8].copy_from_slice(px);
                        }
                    }
                }
            }
            TILE_MODE_SOLID_RGB => {
                if tile_data.len() < 3 {
                    return Err(anyhow!("truncated solid RGB tile"));
                }
                let px = [tile_data[2], tile_data[1], tile_data[0], 255u8];
                for dy in 0..th {
                    let row = &mut dst_bgra[(ty + dy) * dst_stride + tx * 4..];
                    for dx in 0..tw {
                        let off = dx * 4;
                        row[off..off + 4].copy_from_slice(&px);
                    }
                }
            }
            other => return Err(anyhow!("unknown tile mode {}", other)),
        }
    }

    Ok(tile_count)
}

fn decode_qoi_into_bgra_rect(
    qoi: &[u8],
    dst_bgra: &mut [u8],
    dst_stride: usize,
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
) -> Result<()> {
    let mut index = [[0u8; 3]; 64];
    let mut prev = [0u8, 0u8, 0u8];
    let mut run = 0u8;
    let mut p = 0usize;

    for dy in 0..h {
        let row = &mut dst_bgra[(y0 + dy) * dst_stride + x0 * 4..];
        for dx in 0..w {
            if run > 0 {
                run -= 1;
            } else if p < qoi.len() {
                let b1 = qoi[p];
                p += 1;
                if b1 == 0xFE {
                    if p + 3 > qoi.len() {
                        return Err(anyhow!("truncated QOI_OP_RGB"));
                    }
                    prev = [qoi[p], qoi[p + 1], qoi[p + 2]];
                    p += 3;
                    index[qoi_hash(prev[0], prev[1], prev[2])] = prev;
                } else {
                    match b1 & 0xC0 {
                        0x00 => {
                            prev = index[(b1 & 0x3F) as usize];
                        }
                        0x40 => {
                            prev[0] = prev[0].wrapping_add(((b1 >> 4) & 0x03).wrapping_sub(2));
                            prev[1] = prev[1].wrapping_add(((b1 >> 2) & 0x03).wrapping_sub(2));
                            prev[2] = prev[2].wrapping_add((b1 & 0x03).wrapping_sub(2));
                            index[qoi_hash(prev[0], prev[1], prev[2])] = prev;
                        }
                        0x80 => {
                            if p >= qoi.len() {
                                return Err(anyhow!("truncated QOI_OP_LUMA"));
                            }
                            let b2 = qoi[p];
                            p += 1;
                            let vg = (b1 & 0x3F).wrapping_sub(32);
                            prev[0] = prev[0]
                                .wrapping_add(vg.wrapping_sub(8).wrapping_add((b2 >> 4) & 0x0F));
                            prev[1] = prev[1].wrapping_add(vg);
                            prev[2] = prev[2]
                                .wrapping_add(vg.wrapping_sub(8).wrapping_add(b2 & 0x0F));
                            index[qoi_hash(prev[0], prev[1], prev[2])] = prev;
                        }
                        0xC0 => {
                            run = b1 & 0x3F;
                        }
                        _ => unreachable!(),
                    }
                }
            }
            let off = dx * 4;
            row[off] = prev[2];
            row[off + 1] = prev[1];
            row[off + 2] = prev[0];
            row[off + 3] = 255;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use omnidesk_core::{scan_dirty_tiles, FramePool, MonitorInfo};

    #[test]
    fn test_whole_packet_lz4_lossless_roundtrip_and_balanced_compression() {
        let pool = FramePool::new(4);
        let w = 256u32;
        let h = 192u32;
        let stride = (w as usize) * 4;
        let mut data = pool.checkout(stride * (h as usize));
        for y in 0..(h as usize) {
            for x in 0..(w as usize) {
                let off = y * stride + x * 4;
                data[off] = ((x * 7 + y * 3) & 0xFF) as u8;
                data[off + 1] = ((x ^ y) & 0xFF) as u8;
                data[off + 2] = ((x * 13) & 0xFF) as u8;
                data[off + 3] = 255;
            }
        }
        let frame = FrameEnvelope {
            monitor: MonitorInfo {
                id: 1,
                name: "DP-4".into(),
                x: 0,
                y: 0,
                width: w,
                height: h,
                refresh_hz: 60,
                scale_milli: 1000,
                is_primary: true,
                is_virtual: false,
            },
            format: PixelFormat::Bgra8,
            stride,
            seq: 42,
            capture_ts_us: 123456,
            capture_duration_us: 500,
            cursor: None,
            ai_roi_hints: vec![],
            data,
        };

        let dirty = scan_dirty_tiles(None, &frame, true);
        let mut lossless = SimdAdaptiveTileCodec::with_profile(NetQualityProfile::Lossless);
        let pkt = lossless
            .encode(None, &frame, &dirty, true)
            .unwrap()
            .expect("packet");

        let mut decoded = vec![0u8; stride * (h as usize)];
        let count = decode_packet_into_bgra(&pkt.payload, &mut decoded, stride).unwrap();
        assert_eq!(count, 12);
        assert_eq!(&decoded[..], &frame.data[..]);

        let mut low_bw = SimdAdaptiveTileCodec::with_profile(NetQualityProfile::LowBandwidth);
        let pkt_low = low_bw
            .encode(None, &frame, &dirty, true)
            .unwrap()
            .expect("low_bw packet");
        assert!(pkt_low.payload.len() < pkt.payload.len());
    }

    #[test]
    fn test_solid_tile_mode_4_lossless_roundtrip() {
        let pool = FramePool::new(2);
        let w = 128u32;
        let h = 128u32;
        let stride = (w as usize) * 4;
        let mut data = pool.checkout(stride * (h as usize));
        for px in data.chunks_exact_mut(4) {
            px.copy_from_slice(&[34, 22, 18, 255]);
        }
        let frame = FrameEnvelope {
            monitor: MonitorInfo {
                id: 0,
                name: "HDMI-0".into(),
                x: 0,
                y: 0,
                width: w,
                height: h,
                refresh_hz: 144,
                scale_milli: 1000,
                is_primary: true,
                is_virtual: false,
            },
            format: PixelFormat::Bgra8,
            stride,
            seq: 1,
            capture_ts_us: 100,
            capture_duration_us: 50,
            cursor: None,
            ai_roi_hints: vec![],
            data,
        };
        let dirty = scan_dirty_tiles(None, &frame, true);
        let mut codec = SimdAdaptiveTileCodec::with_profile(NetQualityProfile::Lossless);
        let pkt = codec.encode(None, &frame, &dirty, true).unwrap().unwrap();
        // 4 solid tiles * (12B header + 3B RGB) + 24B packet header = <= 90 bytes!
        assert!(pkt.payload.len() <= 96, "solid packet len={}", pkt.payload.len());

        let mut decoded = vec![0u8; stride * (h as usize)];
        let count = decode_packet_into_bgra(&pkt.payload, &mut decoded, stride).unwrap();
        assert_eq!(count, 4);
        assert_eq!(&decoded[..], &frame.data[..]);
    }
}
