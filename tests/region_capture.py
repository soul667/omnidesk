"""Offline integration tests. Only synthetic tiles reach the bundled viewer."""

import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

from PIL import Image
from playwright.sync_api import sync_playwright


SRC = Path(__file__).resolve().parents[1] / "crates/omnidesk-daemon/src"
MOCK = r"""
window.sent = []; window.requests = []; window.blobs = new Map(); window.tracks = [];
const makeURL = URL.createObjectURL.bind(URL), revoke = URL.revokeObjectURL.bind(URL);
URL.createObjectURL = blob => { const url = makeURL(blob); blobs.set(url, blob); return url; };
URL.revokeObjectURL = url => { blobs.delete(url); revoke(url); };
Object.defineProperty(navigator, 'clipboard', {value: undefined});
Object.defineProperty(navigator, 'mediaDevices', {value: new Proxy({}, {
  get() { requests.push('media device'); throw Error('device access forbidden'); }
})});
const canvasStream = HTMLCanvasElement.prototype.captureStream;
HTMLCanvasElement.prototype.captureStream = function(...args) {
  if (this.isConnected) throw Error('expected a detached synthetic crop');
  const stream = canvasStream.apply(this, args);
  tracks.push(...stream.getTracks());
  return stream;
};
window.fetch = async (path, opts) => {
  requests.push([path, opts?.method || 'GET']);
  const data = {
    '/api/auth/status': {authenticated:true},
    '/api/plugins/quick-dock': {ok:true, prefs:{items:['snapshot']}},
    '/api/plugins': {plugins:[{id:'capture.lossless_snapshot',enabled:!window.disabled},
                               {id:'clipboard.auto_sync',enabled:false}]},
    '/api/monitors': {monitors:[{monitor:{id:0,name:'synthetic',x:0,y:0,width:640,height:360}}]}
  };
  return {json: async () => data[path] || {}};
};
window.WebSocket = class {
  constructor() { window.socket = this; this.readyState = 1; }
  close() { this.readyState = 3; this.onclose(); }
  send(data) {
    const type = typeof data === 'string' ? JSON.parse(data).type : new Uint8Array(data)[0];
    if (type !== 8) sent.push(type); // ignore stream ACKs
  }
};
// Actual protocol: a frame composed of synthetic RGB solid tiles (mode 4).
window.paint = async (tiles, w=640, h=360) => {
  const data = new ArrayBuffer(24 + 15 * tiles.length), dv = new DataView(data);
  const u16 = (p,n) => dv.setUint16(p,n,true);
  u16(0,0x4d4f); u16(6,tiles.length); u16(8,w); u16(10,h);
  let p = 24;
  for (const [x,y,tw,th,r,g,b] of tiles) {
    u16(p,x); u16(p+2,y); u16(p+4,tw); u16(p+6,th);
    dv.setUint8(p+8,4); u16(p+10,3);
    new Uint8Array(data, p+12, 3).set([r,g,b]); p += 15;
  }
  socket.onmessage({data});
  await new Promise(requestAnimationFrame);
};
"""


class Region(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        # Compile only the HTML constant. No daemon, sockets or display providers.
        with tempfile.TemporaryDirectory() as tmp:
            exe = Path(tmp) / "ui"
            subprocess.run(
                ["rustc", "--edition=2021", "-", "-o", exe],
                cwd=SRC,
                check=True,
                input=f'include!({json.dumps(str(SRC / "web_ui.rs"), ensure_ascii=False)}); fn main() {{print!("{{}}",STUDIO_HTML);}}',
                text=True,
            )
            cls.html = subprocess.check_output([exe], text=True)
        cls.pw = sync_playwright().start()
        cls.browser = cls.pw.chromium.launch(
            headless=True,
            executable_path=os.getenv("CHROME") or shutil.which("google-chrome"),
            args=["--disable-background-networking", "--disable-extensions"],
        )

    @classmethod
    def tearDownClass(cls):
        cls.browser.close()
        cls.pw.stop()

    def setUp(self):
        self.errors = []
        self.context = self.browser.new_context(
            offline=True,
            has_touch=True,
            device_scale_factor=2,
            viewport={"width": 1200, "height": 800},
        )
        self.addCleanup(self.context.close)
        self.p = self.context.new_page()
        self.p.set_default_timeout(4000)
        self.p.on("pageerror", lambda error: self.errors.append(str(error)))
        self.p.route("**/*", lambda route: route.abort())
        self.p.evaluate("() => {" + MOCK + "}")

    def load(self):
        p = self.p
        p.set_content(self.html)
        p.wait_for_function("!!window.socket")
        p.evaluate(
            "paint([[0,0,640,360,255,0,255],[80,40,320,180,20,30,40],[80,40,1,1,255,255,255],[399,219,1,1,0,255,0]])"
        )

    def tearDown(self):
        self.assertFalse(self.errors)
        self.assertFalse(
            self.p.evaluate(
                'requests.some(x => x[1] !== "GET" || /upload|vision|snapshot|vlm/.test(x[0]))'
            )
        )
        self.assertTrue(
            self.p.evaluate(
                'tracks.every(t => t.kind === "video" && t.readyState === "ended")'
            )
        )

    def select(self, scale=1, end=(400, 220), start=(80, 40), letterbox=0):
        p = self.p
        p.click("#quick-dock .qbtn")
        p.wait_for_selector("#rc[open]")
        # Fixed box including optional letterboxing. Actual #screen is still
        # the production canvas, with contain applied and DPR 2.
        p.evaluate(
            """([scale, bars]) => {
          const s=document.getElementById('screen');
          s.style.width=s.width*scale+'px'; s.style.height=s.height*scale+bars+'px';
        }""",
            [scale, letterbox],
        )
        box = p.locator("#screen").bounding_box()
        self.xy = lambda x, y: (
            box["x"] + scale * x,
            box["y"] + letterbox / 2 + scale * y,
        )
        if letterbox:
            p.mouse.move(box["x"] + 10, box["y"] + 2)
            p.mouse.down()
            p.mouse.move(*self.xy(40, 50))
            p.mouse.up()
            self.assertFalse(p.is_visible("#rc-start"))
        p.mouse.move(*self.xy(*end))
        p.mouse.down()
        p.mouse.move(*self.xy(*start), steps=3)
        p.mouse.up()
        self.assertFalse(p.is_visible("#rc-live"))

    def exported(self, selector="#rc-download"):
        link = self.p.locator(selector)
        link.wait_for()
        with self.p.expect_download() as dl:
            link.click()
        return dl.value.suggested_filename, dl.value.path().read_bytes()

    def test_scaled_png_and_cancel(self):
        self.load()
        p = self.p
        for scale, bars in [(0.5, 80), (1.25, 0), (1.5, 40)]:
            self.select(scale, letterbox=bars)
            self.assertEqual(p.inner_text("#rc-size"), "320 × 180")
            p.mouse.wheel(0, 90)
            p.keyboard.press("ArrowLeft")
            p.keyboard.press("ArrowRight")
            p.click("#rc-shot")
            name, data = self.exported()
            self.assertTrue(name.endswith(".png"))
            image = Image.open(io.BytesIO(data)).convert("RGB")
            self.assertEqual(image.size, (320, 180))
            self.assertEqual(image.getpixel((0, 0)), (255, 255, 255))
            self.assertEqual(image.getpixel((319, 179)), (0, 255, 0))
            self.assertIn((320 * 180 - 2, (20, 30, 40)), image.getcolors(3))
            p.click("#rc-again")
            p.click("#rc-reset")
            self.assertFalse(p.is_visible("#rc-start"))
            p.keyboard.press("Escape")
            self.assertFalse(p.is_visible("#rc"))
            self.assertEqual(p.evaluate("blobs.size"), 0)
        self.assertEqual(p.evaluate("sent"), [])
        p.mouse.click(*self.xy(150, 110))
        self.assertIn(2, p.evaluate("sent"))

    def test_zoom_clip_and_pointer_cancel(self):
        self.load()
        p = self.p
        p.click("#quick-dock .qbtn")
        p.eval_on_selector(
            "#screen", "s=>s.style.transform='translate(-80px,-40px) scale(2)'"
        )
        box = p.locator("#canvas-frame").bounding_box()
        x, y = box["x"] + 1, box["y"] + 1
        p.mouse.move(x + 40, y + 20)
        p.mouse.down()
        p.mouse.move(x + 800, y + 500)
        p.mouse.up()
        self.assertEqual(p.inner_text("#rc-size"), "300 × 170")
        p.mouse.move(x + 100, y + 100)
        p.mouse.down()
        p.mouse.move(x + 160, y + 150)
        p.dispatch_event("#rc-area", "pointercancel", {"pointerId": 1})
        p.mouse.up()
        self.assertAlmostEqual(p.locator("#rc-box").bounding_box()["x"], x + 40)
        p.click("#rc-cancel")
        self.assertEqual(p.evaluate("sent"), [])

    def test_touch_adjust_and_original_snapshot(self):
        self.load()
        p = self.p
        p.click("#quick-dock .qbtn")
        box = p.locator("#screen").bounding_box()
        cdp = self.context.new_cdp_session(p)

        def touch(kind, x=0, y=0):
            points = (
                [] if kind == "touchEnd" else [{"x": box["x"] + x, "y": box["y"] + y}]
            )
            cdp.send("Input.dispatchTouchEvent", {"type": kind, "touchPoints": points})

        touch("touchStart", 120, 80)
        touch("touchMove", 320, 180)
        touch("touchEnd")
        self.assertEqual(p.inner_text("#rc-size"), "200 × 100")
        touch("touchStart", 320, 180)
        touch("touchMove", 400, 220)
        touch("touchEnd")
        self.assertEqual(p.inner_text("#rc-size"), "280 × 140")
        self.assertEqual(p.evaluate("sent"), [])
        p.click("#rc-reset")
        # Intercept the legacy download itself: never follow the snapshot URL.
        p.evaluate(
            "() => { HTMLAnchorElement.prototype.click = function(){window.link=this.getAttribute('href')}; }"
        )
        p.click("#rc-full")
        self.assertEqual(p.evaluate("window.link"), "/api/plugins/snapshot/0")
        self.assertFalse(p.is_visible("#rc"))

    def test_compact_recording_preserves_crop_boundary(self):
        self.load()
        p = self.p
        p.evaluate(
            "paint([[0,0,1280,720,255,0,255],[80,40,1120,560,20,30,40]],1280,720)"
        )
        self.select(scale=0.5, end=(1200, 600))
        p.select_option("#rc-scale", "960")
        p.click("#rc-start")
        p.click("#rc-stop")
        _, data = self.exported()
        img = Image.open(io.BytesIO(data)).convert("RGB")
        self.assertEqual(img.size, (960, 480))
        self.assertEqual(img.getcolors(1), [(960 * 480, (20, 30, 40))])

    def test_gif_flash_pause_and_keys(self):
        self.load()
        self.select()
        p = self.p
        p.click("#rc-start")
        self.assertTrue(p.is_visible("#rc-live"))
        p.mouse.click(*self.xy(210, 90))
        self.assertIn(2, p.evaluate("sent"))
        p.evaluate("paint([[0,0,20,20,0,255,0],[100,100,1,1,20,30,40]])")
        p.click("#rc-pause")
        p.evaluate("paint([[100,100,1,1,0,0,255]])")
        p.evaluate("paint([[100,100,1,1,20,30,40]])")
        p.click("#rc-pause")
        p.evaluate("paint([[100,100,1,1,255,0,0]])")
        p.evaluate("paint([[100,100,1,1,20,30,40]])")
        p.click("#rc-stop")
        p.wait_for_function("document.querySelectorAll('#rc-keys a').length === 3")
        name, data = self.exported()
        self.assertTrue(name.endswith(".gif"))
        image = Image.open(io.BytesIO(data))
        self.assertEqual(image.n_frames, 3)
        self.assertEqual(image.size, (320, 180))
        for index, color in enumerate([(20, 30, 40), (255, 0, 0), (20, 30, 40)]):
            image.seek(index)
            self.assertEqual(image.convert("RGB").getpixel((20, 60)), color)
        _, key = self.exported("#rc-keys a:nth-child(2)")
        self.assertEqual(
            Image.open(io.BytesIO(key)).convert("RGB").getpixel((20, 60)), (255, 0, 0)
        )
        p.click("#rc-close")
        self.assertEqual(p.evaluate("blobs.size"), 0)

    def test_gif_timing_palette_and_dictionary_reset(self):
        # Exercise the encoder directly with deterministic timestamps. Rich
        # noise forces palette fallback, many LZW code-width changes and resets.
        source = (SRC / "region-worker.js").read_text()
        encoded = self.p.evaluate(
            """async code => {
          const url = URL.createObjectURL(new Blob([code+'\\nregionWorker();'], {type:'text/javascript'}));
          const worker = new Worker(url);
          const output = new Promise((ok,fail) => {
            worker.onmessage = e => { if (e.data.type === 'done') ok(e.data.blob); };
            worker.onerror = e => fail(Error(e.message));
          });
          worker.postMessage({type:'init',width:320,height:180,gif:true});
          const rgba = new Uint8Array(320*180*4);
          let seed = 123;
          for (let i=0; i<rgba.length; i++) {
            seed = (Math.imul(seed,1664525)+1013904223) >>> 0;
            rgba[i] = i%4 === 3 ? 255 : seed>>>24;
          }
          const frame = ms => worker.postMessage({type:'frame',ms,buffer:rgba.buffer});
          for (let ms=0; ms<500; ms+=50) frame(ms);
          rgba.set([254,27,6,255], rgba.length-4); frame(500);
          rgba.set([10,14,220,255], rgba.length-4); frame(550);
          worker.postMessage({type:'finish',ms:2080});
          const result = await output;
          worker.terminate(); URL.revokeObjectURL(url);
          return Array.from(new Uint8Array(await result.arrayBuffer()));
        }""",
            source,
        )
        image = Image.open(io.BytesIO(bytes(encoded)))
        self.assertEqual(image.n_frames, 3)
        self.assertEqual(image.info["duration"], 500)
        # Decode all pixels and compare against the seeded input independently.
        seed = 123
        pixels = image.convert("RGB").tobytes()
        max_error = 0
        for i in range(320 * 180 * 4):
            seed = (1664525 * seed + 1013904223) & 0xFFFFFFFF
            if i % 4 != 3:
                max_error = max(max_error, abs((seed >> 24) - pixels[i - i // 4]))
        self.assertLessEqual(max_error, 26)
        for index, duration, color in [(1, 50, (254, 27, 6)), (2, 1530, (10, 14, 220))]:
            image.seek(index)
            self.assertEqual(image.info["duration"], duration)
            self.assertEqual(image.convert("RGB").getpixel((319, 179)), color)

    def test_invalid_mp4_not_relabelled(self):
        self.p.evaluate("""() => {
          window.MediaRecorder = class {
            static isTypeSupported() { return true; }
            start() { this.state='recording'; this.mimeType='video/mp4'; }
            stop() {
              this.state='inactive';
              this.ondataavailable({data:new Blob(['invalid stream'])});
              this.onstop();
            }
          };
        }""")
        self.load()
        self.select()
        p = self.p
        p.select_option("#rc-format", "MP4")
        p.click("#rc-start")
        p.click("#rc-stop")
        p.wait_for_selector("#rc-keys a")
        self.assertFalse(p.is_visible("#rc-download"))
        self.assertIn("MP4", p.inner_text("#rc-info"))
        p.click("#rc-close")

    def test_high_rate_motion_coalesces_without_losing_final_pixels(self):
        # Run the worker handler against a synthetic 100 Hz timeline. Changes
        # touch disjoint pixels, so missing an intermediate dirty union is visible.
        source = (SRC / "region-worker.js").read_text()
        encoded = self.p.evaluate(
            """async () => {
          let result;
          const self = {postMessage: response => {result = response;}};
          """
            + source
            + """
          regionWorker();
          const send = data => self.onmessage({data});
          send({type:'init',width:100,height:2,gif:true});
          const pixels = new Uint32Array(200).fill(0xff000000);
          for(let ms=0; ms<1000; ms+=10) {
            pixels[ms/10]=0xff141414;
            send({type:'frame',ms,buffer:pixels.slice().buffer});
          }
          send({type:'finish',ms:1000});
          return Array.from(new Uint8Array(await result.blob.arrayBuffer()));
        }"""
        )
        image = Image.open(io.BytesIO(bytes(encoded)))
        self.assertLess(image.n_frames, 40)
        duration = 0
        for i in range(image.n_frames):
            image.seek(i)
            duration += image.info["duration"]
        self.assertAlmostEqual(duration, 1000, delta=20)
        self.assertEqual(
            image.convert("RGB").crop((0, 0, 100, 1)).getcolors(1),
            [(100, (20, 20, 20))],
        )

    def test_mp4_if_available(self):
        self.load()
        self.select(end=(399, 219))
        p = self.p
        if not p.locator("#rc-format option[value=MP4]").count():
            self.skipTest("MP4 not advertised by this browser")
        p.select_option("#rc-format", "MP4")
        p.click("#rc-start")
        for i in range(24):
            p.evaluate("(i)=>paint([[120+i,60,50,50,200,100,0]])", i)
        p.click("#rc-stop")
        name, data = self.exported()
        self.assertTrue(name.endswith(".mp4"))
        self.assertEqual(data[4:8], b"ftyp")
        p.wait_for_function(
            "document.querySelector('#rc-media video')?.readyState >= 1"
        )
        if shutil.which("ffprobe"):
            info = subprocess.check_output(
                ["ffprobe", "-v", "error", "-show_streams", "-of", "json", "pipe:0"],
                input=data,
            )
            streams = json.loads(info)["streams"]
            self.assertEqual([s["codec_type"] for s in streams], ["video"])
            self.assertEqual((streams[0]["width"], streams[0]["height"]), (320, 180))
        p.click("#rc-close")

    def test_unsupported_and_interrupted(self):
        self.p.evaluate("window.MediaRecorder = undefined")
        self.load()
        self.select()
        p = self.p
        self.assertEqual(p.locator("#rc-format option").all_text_contents(), ["GIF"])
        p.click("#rc-start")
        p.evaluate("paint([[0,0,16,16,255,0,0]],16,16)")
        _, data = self.exported()
        image = Image.open(io.BytesIO(data))
        self.assertEqual(image.n_frames, 1)
        self.assertEqual(image.convert("RGB").getpixel((10, 10)), (20, 30, 40))
        self.assertFalse(p.is_visible("#rc-again"))

    def test_discard_and_disconnect(self):
        self.load()
        self.select()
        p = self.p
        p.click("#rc-start")
        p.once("dialog", lambda d: d.accept())
        p.click("#rc-discard")
        self.assertFalse(p.is_visible("#rc"))
        self.assertEqual(p.evaluate("blobs.size"), 0)
        self.select()
        p.evaluate("socket.close()")
        self.assertFalse(p.is_visible("#rc"))

    def test_disabled(self):
        self.p.evaluate("window.disabled=true")
        self.load()
        self.p.click("#quick-dock .qbtn")
        self.assertFalse(self.p.is_visible("#rc"))
        self.assertFalse(self.p.evaluate("tracks.length"))


if __name__ == "__main__":
    unittest.main(verbosity=2)
