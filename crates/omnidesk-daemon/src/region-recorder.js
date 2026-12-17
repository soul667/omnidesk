function regionCanvas(width, height) {
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  return canvas;
}

function regionMp4Type() {
  if (!HTMLCanvasElement.prototype.captureStream || !window.MediaRecorder?.isTypeSupported) return '';
  const video = document.createElement('video');
  return ['video/mp4;codecs=avc1.42E02A', 'video/mp4'].find(type =>
    MediaRecorder.isTypeSupported(type) && video.canPlayType(type)) || '';
}

function regionOutput(rect, edge) {
  const scale = Math.min(1, edge / Math.max(rect.w, rect.h), Math.sqrt(2073600 / (rect.w * rect.h)));
  return { width: Math.max(1, Math.floor(rect.w * scale)), height: Math.max(1, Math.floor(rect.h * scale)) };
}

// Only the cropped canvas supplies video. The worker gets transferred RGBA
// buffers, never the desktop, the socket, DOM controls or any audio tracks.
function startRegionRecorder({ canvas, rect, width, height, mime, onLimit, onError }) {
  const limit = 32 * 1024 * 1024;
  const script = new Blob([`(${regionWorker.toString()})();`], { type: 'text/javascript' });
  const url = URL.createObjectURL(script);
  let worker;
  try { worker = new Worker(url); } finally { URL.revokeObjectURL(url); }
  const started = performance.now();
  let pausedAt = null, excluded = 0, stopped = false;
  let backlog = 0, skipped = 0, deferred = null;
  let stream, recorder, video, heartbeat, mp4Bytes = 0;
  const chunks = [];
  let resolveWorker, resolveVideo;
  const analysis = new Promise(resolve => { resolveWorker = resolve; });
  const movie = new Promise(resolve => { resolveVideo = resolve; });
  const elapsed = () => Math.round((pausedAt ?? performance.now()) - started - excluded);

  function dispose() {
    stopped = true;
    clearInterval(heartbeat);
    worker.terminate();
    resolveWorker(null);
    if (recorder) {
      recorder.ondataavailable = recorder.onstop = recorder.onerror = null;
      if (recorder.state !== 'inactive') recorder.stop();
    }
    stream?.getTracks().forEach(t => t.stop());
    resolveVideo(null);
    deferred = null;
    chunks.length = 0;
  }

  function post(sample) {
    backlog++;
    worker.postMessage(sample, [sample.buffer]);
  }

  worker.onmessage = ({ data }) => {
    if (data.type === 'done') return resolveWorker(data);
    backlog--;
    if (deferred) { post(deferred); deferred = null; }
    if (!stopped && data.encodedBytes >= limit) onLimit('已达 32 MiB 限制');
  };
  worker.onerror = () => onError('编码线程异常，请缩小区域后重试');

  // Preserve a 1:1 crop before scaling: the resampler must not borrow pixels
  // from just outside the selection. Canvas dimensions, not CSS/DPR, apply.
  let crop, scaled;
  function sample(source) {
    if (stopped || pausedAt !== null) return;
    const ms = elapsed();
    if (source) crop.putImageData(source, -rect.x, -rect.y, rect.x, rect.y, rect.w, rect.h);
    else crop.drawImage(canvas, rect.x, rect.y, rect.w, rect.h, 0, 0, rect.w, rect.h);
    if (scaled) scaled.drawImage(crop.canvas, 0, 0, width, height);
    const output = scaled || crop;
    if (video) video.drawImage(output.canvas, 0, 0);
    const { buffer } = output.getImageData(0, 0, width, height).data;
    const item = { type: 'frame', ms, buffer };
    // A slow encoder must not stall remote control or grow an unbounded queue.
    if (backlog < 3) post(item);
    else {
      if (deferred) skipped++;
      deferred = item;
    }
  }

  function pause() {
    if (pausedAt === null) {
      recorder?.pause();
      pausedAt = performance.now();
    } else {
      recorder?.resume();
      excluded += performance.now() - pausedAt;
      pausedAt = null;
      sample();
    }
  }

  async function finish() {
    const ms = elapsed();
    stopped = true;
    clearInterval(heartbeat);
    if (deferred) { post(deferred); deferred = null; }
    worker.postMessage({ type: 'finish', ms });
    if (recorder?.state === 'recording' || recorder?.state === 'paused') recorder.stop();
    const result = await analysis;
    if (!result) return null;
    const blob = mime ? await movie : result.blob;
    return { blob, keys: result.keys, ms, skipped, width, height };
  }

  try {
    worker.postMessage({ type: 'init', width, height, gif: !mime });
    crop = regionCanvas(rect.w, rect.h).getContext('2d', { willReadFrequently: true });
    if (width !== rect.w || height !== rect.h) {
      scaled = regionCanvas(width, height).getContext('2d', { willReadFrequently: true });
      scaled.imageSmoothingQuality = 'high';
    }
    if (mime) {
      // Pad odd dimensions with black instead of rounding the crop outwards.
      const padded = regionCanvas(width + width % 2, height + height % 2);
      video = padded.getContext('2d', { alpha: false });
      stream = padded.captureStream(30);
      recorder = new MediaRecorder(stream, {
        mimeType: mime, videoBitsPerSecond: Math.max(1500000, width * height * 5)
      });
      recorder.ondataavailable = ({ data }) => {
        if (!data.size) return;
        chunks.push(data);
        mp4Bytes += data.size;
        if (!stopped && mp4Bytes >= limit) onLimit('已达 32 MiB 限制');
      };
      recorder.onerror = () => {
        resolveVideo(null);
        if (!stopped) onLimit('MP4 编码失败，请改用 GIF');
      };
      recorder.onstop = async () => {
        const blob = new Blob(chunks, { type: 'video/mp4' });
        try {
          const tag = await blob.slice(4, 8).text();
          resolveVideo(tag === 'ftyp' && /^video\/mp4\b/i.test(recorder.mimeType) ? blob : null);
        } catch (_) { resolveVideo(null); }
        if (!stopped) onLimit('录制意外中止');
      };
      recorder.start(1000);
      // Keep the native encoder's clock moving even with no incoming dirty tiles.
      heartbeat = setInterval(() => {
        if (pausedAt === null) video.drawImage((scaled || crop).canvas, 0, 0);
      }, 200);
    }
    sample();
    return { sample, elapsed, pause, finish, dispose, paused: () => pausedAt !== null };
  } catch (error) {
    dispose();
    throw error;
  }
}
