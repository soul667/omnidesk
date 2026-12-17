// Coordinates are always exclusive edges in decoded source pixels. The DOM
// rect includes the viewer's pan/zoom; contain may add bars inside that rect.
function regionGeometry(canvas) {
  const r = canvas.getBoundingClientRect();
  const scale = Math.min(r.width / canvas.width, r.height / canvas.height);
  const left = r.left + (r.width - canvas.width * scale) / 2;
  const top = r.top + (r.height - canvas.height * scale) / 2;
  const clip = canvas.parentElement;
  const c = clip.getBoundingClientRect();
  const x0 = Math.max(0, left, c.left + clip.clientLeft);
  const y0 = Math.max(0, top, c.top + clip.clientTop);
  const x1 = Math.min(innerWidth, left + canvas.width * scale, c.right - clip.clientLeft);
  const y1 = Math.min(innerHeight, top + canvas.height * scale, c.bottom - clip.clientTop);
  function point(x, y, clamp) {
    if (!(x0 < x1 && y0 < y1)) return null;
    if (!clamp && (x < x0 || x > x1 || y < y0 || y > y1)) return null;
    return {
      x: (Math.max(x0, Math.min(x1, x)) - left) / scale,
      y: (Math.max(y0, Math.min(y1, y)) - top) / scale
    };
  }
  return { left, top, scale, point };
}

function regionRect(a, b, width, height) {
  if (a.x === b.x || a.y === b.y) return null;
  // Tolerate floating point noise at exact integral edges.
  const x = Math.max(0, Math.floor(Math.min(a.x, b.x) + 1e-7));
  const y = Math.max(0, Math.floor(Math.min(a.y, b.y) + 1e-7));
  const w = Math.min(width, Math.ceil(Math.max(a.x, b.x) - 1e-7)) - x;
  const h = Math.min(height, Math.ceil(Math.max(a.y, b.y) - 1e-7)) - y;
  return w > 0 && h > 0 ? { x, y, w, h } : null;
}

function createRegionCapture({ canvas, allowed, releaseInput, closeTools, showToast, fullScreenPng }) {
  const el = name => document.getElementById('rc' + (name ? '-' + name : ''));
  const dialog = el(), area = el('area'), box = el('box'), bar = el('bar'), live = el('live');
  const format = el('format'), scale = el('scale'), download = el('download');
  const mime = regionMp4Type();
  if (mime) format.add(new Option('MP4', 'MP4'));
  const urls = new Set();
  let ready = false, rect = null, drag = null, recording = null, timer;
  let state = 'idle', generation = 0, canRepeat = false;
  const available = () => ready && allowed();
  const output = () => regionOutput(rect, Number(scale.value));
  const seconds = ms => (ms / 1000).toFixed(2) + ' s';
  const dimensions = (w, h) => `${w} × ${h}`;
  const encodedSize = (w, h) => format.value === 'MP4'
    ? dimensions(w + w % 2, h + h % 2) : dimensions(w, h);

  for (const edge of ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w']) {
    const handle = document.createElement('i');
    handle.dataset.edge = edge;
    handle.style.left = edge.includes('w') ? '0' : edge.includes('e') ? '100%' : '50%';
    handle.style.top = edge.includes('n') ? '0' : edge.includes('s') ? '100%' : '50%';
    handle.style.cursor = edge + '-resize';
    box.append(handle);
  }

  function draw() {
    if (state !== 'select') return;
    box.hidden = !rect;
    area.classList.toggle('empty', !rect);
    el('full').hidden = !!rect;
    for (const control of [el('reset'), el('shot'), format, scale, el('start')]) control.hidden = !rect;
    if (!rect) {
      el('size').textContent = '拖动框选 · Esc 取消';
      return;
    }
    const g = regionGeometry(canvas);
    Object.assign(box.style, {
      left: g.left + rect.x * g.scale + 'px', top: g.top + rect.y * g.scale + 'px',
      width: rect.w * g.scale + 'px', height: rect.h * g.scale + 'px'
    });
    const { width, height } = output();
    el('size').textContent = dimensions(rect.w, rect.h);
    el('start').textContent = `● 开始录制 ${encodedSize(width, height)}`;
    el('start').title = '无音频 · 最长 30 秒 · 仅在浏览器中处理';
  }

  function moved(r, dx, dy) {
    return { ...r, x: Math.max(0, Math.min(canvas.width - r.w, r.x + Math.round(dx))),
      y: Math.max(0, Math.min(canvas.height - r.h, r.y + Math.round(dy))) };
  }

  area.onpointerdown = e => {
    if (drag || e.button !== 0 || !e.isPrimary) return;
    const start = regionGeometry(canvas).point(e.clientX, e.clientY, !!e.target.dataset.edge);
    if (!start) return;
    e.preventDefault();
    area.setPointerCapture(e.pointerId);
    drag = { id: e.pointerId, start, old: rect, edge: e.target.dataset.edge, move: e.target === box };
  };
  area.onpointermove = e => {
    if (e.pointerId !== drag?.id) return;
    const end = regionGeometry(canvas).point(e.clientX, e.clientY, true);
    if (!end) return;
    const { start, old, edge, move } = drag;
    if (move) rect = moved(old, end.x - start.x, end.y - start.y);
    else if (edge) {
      const a = { x: old.x, y: old.y }, b = { x: old.x + old.w, y: old.y + old.h };
      if (edge.includes('w')) a.x = end.x;
      if (edge.includes('e')) b.x = end.x;
      if (edge.includes('n')) a.y = end.y;
      if (edge.includes('s')) b.y = end.y;
      rect = regionRect(a, b, canvas.width, canvas.height);
    } else rect = regionRect(start, end, canvas.width, canvas.height);
    draw();
  };
  area.onpointerup = e => {
    if (e.pointerId !== drag?.id) return;
    area.onpointermove(e);
    drag = null;
  };
  area.onpointercancel = area.onlostpointercapture = e => {
    if (e.pointerId !== drag?.id) return;
    rect = drag.old;
    drag = null;
    draw();
  };
  area.oncontextmenu = e => e.preventDefault();
  new ResizeObserver(draw).observe(canvas);
  window.addEventListener('resize', draw);
  canvas.closest('#stage').addEventListener('transitionend', draw);
  scale.onchange = format.onchange = draw;
  el('flip').onclick = () => bar.classList.toggle('top');
  el('move').onclick = () => live.classList.toggle('top');
  el('reset').onclick = () => { rect = null; draw(); };

  function clearResources() {
    generation++;
    clearInterval(timer);
    recording?.dispose();
    recording = null;
    drag = null;
    live.hidden = true;
    el('media').replaceChildren();
    el('keys').replaceChildren();
    el('strip').hidden = download.hidden = true;
    download.removeAttribute('href');
    for (const url of urls) URL.revokeObjectURL(url);
    urls.clear();
  }

  function close() {
    clearResources();
    rect = null;
    state = 'idle';
    dialog.close();
    canvas.focus({ preventScroll: true });
  }

  function select() {
    if (!available()) return showToast('请等待画面就绪并启用原画无损截屏');
    clearResources();
    releaseInput();
    closeTools();
    state = 'select';
    canRepeat = true;
    area.hidden = bar.hidden = false;
    el('review').hidden = true;
    draw();
    if (!dialog.open) dialog.showModal();
    el('cancel').focus();
  }
  el('again').onclick = select;
  el('cancel').onclick = el('close').onclick = close;
  el('full').onclick = () => { if (available()) { close(); fullScreenPng(); } };
  dialog.oncancel = e => { e.preventDefault(); close(); };

  // A modal dialog makes the viewer inert. Stop window-level IME shortcuts,
  // paste and file-drop handling too, including the keyup after Escape closes.
  const held = new Set();
  window.addEventListener('keydown', e => {
    if (!dialog.open) return;
    e.stopImmediatePropagation();
    held.add(e.code);
    if (e.key === 'Escape') { e.preventDefault(); close(); return; }
    if (state !== 'select' || !rect || e.target.tagName === 'SELECT') return;
    const offset = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (offset) { e.preventDefault(); rect = moved(rect, ...offset); draw(); }
  }, true);
  window.addEventListener('keyup', e => {
    if (held.delete(e.code) || dialog.open) e.stopImmediatePropagation();
  }, true);
  window.addEventListener('blur', () => held.clear());
  for (const event of ['paste', 'dragenter', 'dragover', 'drop']) {
    window.addEventListener(event, e => {
      if (dialog.open) { e.preventDefault(); e.stopImmediatePropagation(); }
    }, true);
  }

  function review(text) {
    state = 'review';
    live.hidden = area.hidden = bar.hidden = true;
    el('review').hidden = false;
    el('again').hidden = !canRepeat || !available();
    el('info').textContent = text;
    if (!dialog.open) { releaseInput(); dialog.showModal(); }
    el('close').focus();
  }
  function fail(message) {
    clearResources();
    review(message);
  }
  function localUrl(blob) {
    const url = URL.createObjectURL(blob);
    urls.add(url);
    return url;
  }
  function preview(blob, description) {
    const ext = blob.type.split('/')[1];
    const media = document.createElement(ext === 'mp4' ? 'video' : 'img');
    media.draggable = false;
    if (ext === 'mp4') { media.controls = true; media.playsInline = true; media.muted = true; }
    media.onerror = () => {
      if (media.isConnected) el('info').textContent += ' · 当前浏览器无法预览此文件';
    };
    download.href = media.src = localUrl(blob);
    download.download = `OmniDesk-${Date.now()}.${ext}`;
    download.textContent = '保存 ' + ext.toUpperCase();
    download.hidden = false;
    el('media').replaceChildren(media);
    el('info').textContent = `${description} · ${(blob.size / 1024).toFixed(1)} KiB · 仅本地`;
  }
  function png(source) {
    return new Promise((resolve, reject) => source.toBlob(blob => blob ? resolve(blob) : reject(), 'image/png'));
  }
  el('shot').onclick = async () => {
    if (!rect || drag || !available()) return;
    const id = generation;
    try {
      const { x, y, w, h } = rect;
      const crop = regionCanvas(w, h);
      crop.getContext('2d').drawImage(canvas, x, y, w, h, 0, 0, w, h);
      review('正在生成 PNG…');
      const blob = await png(crop);
      if (generation === id) preview(blob, `当前画面 · ${dimensions(w, h)}`);
    } catch (_) { if (generation === id) fail('无法生成 PNG，请尝试较小选区'); }
  };

  async function keyframes({ keys, width, height }, id) {
    const frame = regionCanvas(width, height);
    for (const key of keys) {
      const bytes = new Uint8ClampedArray(key.frame.buffer);
      frame.getContext('2d').putImageData(new ImageData(bytes, width, height), 0, 0);
      const blob = await png(frame);
      if (generation !== id) return;
      const link = document.createElement('a'), img = new Image();
      link.href = img.src = localUrl(blob);
      link.download = `OmniDesk-${key.ms}ms.png`;
      link.draggable = img.draggable = false;
      link.append(img, seconds(key.ms));
      el('keys').append(link);
      el('strip').hidden = false;
    }
  }

  async function stop(reason = '') {
    if (state !== 'record') return;
    const id = generation;
    clearInterval(timer);
    review('正在整理录制与关键帧…');
    try {
      const result = await recording.finish();
      if (id !== generation) return;
      recording.dispose();
      recording = null;
      const { blob, ms, skipped, width, height } = result;
      let summary = `${seconds(ms)} · ${encodedSize(width, height)} · 无音频`;
      if (reason) summary += ` · ${reason}`;
      if (skipped) summary += ` · 编码繁忙，${blob?.type === 'image/gif' ? '动图' : '关键帧分析'}跳过 ${skipped} 帧`;
      if (blob) preview(blob, summary);
      else el('info').textContent = '未生成有效 MP4，请保存关键帧或改用 GIF 重录';
      await keyframes(result, id);
    } catch (_) {
      if (id !== generation) return;
      if (!download.hidden) el('info').textContent += ' · 关键帧生成失败';
      else fail('录制处理失败，请尝试精简模式或 GIF');
    }
  }
  function tick() {
    if (!available()) return stop('画面不可用');
    const paused = recording.paused(), ms = recording.elapsed();
    live.classList.toggle('paused', paused);
    el('time').textContent = `${paused ? '已暂停' : format.value} · ${(ms / 1000).toFixed(1)} / 30 s · 无声`;
    el('pause').textContent = paused ? '继续' : '暂停';
    if (ms >= 30000) stop('已达 30 秒限制');
  }
  el('start').onclick = () => {
    if (!rect || drag || !available() || state !== 'select') return;
    const id = generation;
    try {
      recording = startRegionRecorder({ canvas, rect, ...output(), mime: format.value === 'MP4' ? mime : '',
        onLimit: stop, onError: message => { if (id === generation) fail(message); } });
      state = 'record';
      dialog.close();
      live.hidden = false;
      canvas.focus({ preventScroll: true });
      timer = setInterval(tick, 100);
      tick();
    } catch (_) { fail('无法启动录制。请尝试 GIF、缩小选区或更换浏览器。'); }
  };
  el('pause').onclick = () => {
    try { recording.pause(); tick(); } catch (_) { stop('暂停失败'); }
  };
  el('stop').onclick = () => stop();
  el('discard').onclick = () => { if (confirm('放弃此次录制？')) close(); };
  document.addEventListener('visibilitychange', () => { if (document.hidden) stop('页面已隐藏'); });
  window.addEventListener('pagehide', () => { if (state !== 'idle') close(); });

  return {
    open() {
      if (state !== 'idle') return;
      if (!dialog.showModal) return showToast('此浏览器不支持区域选择，请使用插件中的原画无损截屏');
      select();
    },
    blocked: () => dialog.open,
    invalidate(reason) {
      ready = canRepeat = false;
      el('again').hidden = true;
      if (state === 'select') { close(); showToast(reason + '，请重新框选'); }
      else stop(reason);
    },
    present(image, [x0, y0, x1, y1]) {
      ready = true;
      if (state !== 'record') return;
      if (!allowed()) return stop('录制已停用');
      if (x0 >= rect.x + rect.w || y0 >= rect.y + rect.h || x1 <= rect.x || y1 <= rect.y) return;
      try { recording.sample(image); } catch (_) { stop('读取画面失败'); }
    }
  };
}
