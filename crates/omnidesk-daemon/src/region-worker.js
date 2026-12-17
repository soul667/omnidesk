// Bundled into STUDIO_HTML. Each recording owns a fresh, self-contained worker.
function regionWorker() {
  'use strict';
  let width, height, gif;
  let first, previous, before;
  const highlights = [];
  const parts = [];
  let encodedBytes = 0, lastTick = 0, pending;
  const le = n => [n & 255, n >> 8];

  // Exact palette for menus, glyphs and other low-colour deltas. For richer
  // patches, reserve 40 grey levels for antialiased text alongside a 6³ cube.
  function indexPatch(frame, { x, y, w, h }) {
    const pixels = new Uint8Array(w * h);
    const palette = new Uint8Array(768);
    const colors = new Map();
    const src = new Uint8Array(frame.buffer);
    let p = 0;
    exact: for (let row = y; row < y + h; row++) {
      for (let i = row * width + x; i < row * width + x + w; i++) {
        const color = frame[i];
        if (!colors.has(color)) {
          if (colors.size === 256) break exact;
          const slot = colors.size;
          colors.set(color, slot);
          palette[3 * slot] = src[4 * i];
          palette[3 * slot + 1] = src[4 * i + 1];
          palette[3 * slot + 2] = src[4 * i + 2];
        }
        pixels[p++] = colors.get(color);
      }
    }
    if (p === pixels.length) {
      const bits = Math.max(2, Math.ceil(Math.log2(colors.size)));
      return { pixels, palette: palette.subarray(0, 3 << bits), bits };
    }
    for (let i = 0; i < 216; i++) {
      palette[3 * i] = Math.floor(i / 36) * 51;
      palette[3 * i + 1] = Math.floor(i / 6) % 6 * 51;
      palette[3 * i + 2] = i % 6 * 51;
    }
    for (let i = 0; i < 40; i++) palette.fill(Math.round(i * 255 / 39), 648 + i * 3, 651 + i * 3);
    p = 0;
    for (let row = y; row < y + h; row++) {
      for (let i = 4 * (row * width + x), end = i + 4 * w; i < end; i += 4) {
        const r = src[i], g = src[i + 1], b = src[i + 2];
        pixels[p++] = Math.max(r, g, b) - Math.min(r, g, b) < 12
          ? 216 + Math.round((r + g + b) * 13 / 255)
          : Math.round(r / 51) * 36 + Math.round(g / 51) * 6 + Math.round(b / 51);
      }
    }
    return { pixels, palette, bits: 8 };
  }

  // GIF89a image data: little-endian variable-width LZW codes in sub-blocks.
  function lzw(pixels, bits) {
    const clear = 1 << bits, dict = new Map();
    let next = clear + 2, size = bits + 1, value = 0, used = 0;
    const out = new Uint8Array(2 * pixels.length + 16);
    let at = 2, block = 1;
    out[0] = bits;
    function write(code) {
      value |= code << used;
      used += size;
      while (used >= 8) {
        out[at++] = value & 255;
        value >>>= 8;
        used -= 8;
        if (++out[block] === 255) block = at++;
      }
      // The decoder adds each dictionary entry one code later than the encoder.
      if (next === 1 << size && size < 12) size++;
    }
    write(clear);
    let prefix = pixels[0];
    for (let i = 1; i < pixels.length; i++) {
      const key = prefix * 256 + pixels[i];
      const match = dict.get(key);
      if (match !== undefined) { prefix = match; continue; }
      write(prefix);
      if (next < 4096) dict.set(key, next++);
      else {
        write(clear);
        dict.clear();
        next = clear + 2;
        size = bits + 1;
      }
      prefix = pixels[i];
    }
    write(prefix);
    write(clear + 1);
    if (used) { out[at++] = value; out[block]++; }
    if (out[block]) out[at++] = 0;
    return out.slice(0, at);
  }

  function finishImage(ms) {
    if (!pending) return;
    // Round the timeline, not each duration. Static spans extend the previous
    // image. Shorter delays than 2cs are commonly stretched to 100ms by viewers.
    const tick = Math.max(lastTick + 2, Math.round(ms / 10));
    const control = new Uint8Array([0x21, 0xf9, 4, 4, ...le(tick - lastTick), 0, 0]);
    parts.push(control, pending);
    lastTick = tick;
  }

  function encode(frame, bounds, ms) {
    finishImage(ms);
    const { x, y, w, h } = bounds;
    const { pixels, palette, bits } = indexPatch(frame, bounds);
    const descriptor = new Uint8Array([0x2c, ...le(x), ...le(y), ...le(w), ...le(h), 0x80 | (bits - 1)]);
    pending = new Blob([descriptor, palette, lzw(pixels, bits)]);
    encodedBytes += 8 + pending.size;
  }

  function regionDelta(frame) {
    let left = width, top = height, right = -1, bottom = -1;
    let changed = 0, restored = 0, peak = 0;
    for (let i = 0; i < frame.length; i++) {
      const a = previous.frame[i], b = frame[i];
      if (a === b) continue;
      changed++;
      if (before && b === before.frame[i]) restored++;
      const x = i % width, y = Math.floor(i / width);
      left = Math.min(left, x); right = Math.max(right, x);
      top = Math.min(top, y); bottom = y;
      // A one-pixel high-contrast edit can matter more than a large fade.
      peak = Math.max(peak, Math.abs((a & 255) - (b & 255)),
        Math.abs((a >> 8 & 255) - (b >> 8 & 255)), Math.abs((a >> 16 & 255) - (b >> 16 & 255)));
    }
    if (!changed) return null;
    return {
      bounds: { x: left, y: top, w: right - left + 1, h: bottom - top + 1 },
      score: peak + 8 * Math.log2(changed + 1),
      reverted: restored / changed > 0.75
    };
  }

  // Coalesce rapid motion toward 25 fps, but spend the extra GIF timing
  // resolution on short reversals and high-contrast transitions. Union dirty
  // areas so a skipped update never leaves stale pixels in the next image.
  function advanceGif(next, flash) {
    const ticks = Math.round(previous.ms / 10) - lastTick;
    if (ticks >= 4 || (ticks >= 2 && previous.score >= 280) ||
        (flash && ticks >= 0) || next.ms - previous.ms >= 40) {
      encode(previous.frame, previous.bounds, previous.ms);
      return;
    }
    const a = previous.bounds, b = next.bounds;
    const x = Math.min(a.x, b.x), y = Math.min(a.y, b.y);
    next.bounds = { x, y, w: Math.max(a.x + a.w, b.x + b.w) - x,
      h: Math.max(a.y + a.h, b.y + b.h) - y };
  }

  function accept(frame, ms) {
    if (!first) {
      first = previous = { frame, ms: 0 };
      if (gif) encode(frame, { x: 0, y: 0, w: width, h: height }, 0);
      return;
    }
    const delta = regionDelta(frame);
    if (!delta) return;
    const next = { frame, ms, score: delta.score, bounds: delta.bounds };
    if (previous !== first) {
      // One-frame lookahead: prioritise a brief A→B→A flash. Avoid filling
      // the entire shortlist with adjacent frames of the same scroll.
      const flash = delta.reverted && ms - previous.ms <= 300;
      if (flash) previous.score += 512;
      if (gif) advanceGif(next, flash);
      const near = highlights.findIndex(f => previous.ms - f.ms < 200);
      if (near < 0) highlights.push(previous);
      else if (highlights[near].score < previous.score) highlights[near] = previous;
      highlights.sort((a, b) => b.score - a.score);
      if (highlights.length > 6) highlights.pop();
    }
    before = previous;
    previous = next;
  }

  self.onmessage = ({ data }) => {
    if (data.type === 'init') {
      ({ width, height, gif } = data);
      if (gif) parts.push('GIF89a', new Uint8Array([...le(width), ...le(height), 0x70, 0, 0, 0x21, 0xff, 11]),
        'NETSCAPE2.0', new Uint8Array([3, 1, 0, 0, 0]));
    } else if (data.type === 'frame') {
      accept(new Uint32Array(data.buffer), data.ms);
      self.postMessage({ type: 'ack', encodedBytes });
    } else if (data.type === 'finish') {
      const keys = [first, ...highlights.sort((a, b) => a.ms - b.ms)];
      if (previous !== first) {
        keys.push(previous);
        if (gif) encode(previous.frame, previous.bounds, previous.ms);
      }
      if (gif) finishImage(data.ms);
      const blob = gif ? new Blob([...parts, ';'], { type: 'image/gif' }) : null;
      self.postMessage({ type: 'done', blob, keys }, keys.map(k => k.frame.buffer));
    }
  };
}
