"""Offline remote input regressions. Run with python3 scripts/test_input.py."""

import shutil
import unittest

from playwright.sync_api import sync_playwright

from test_web_ui import HTML


MOCK = r"""
window.streams = []; window.forbidden = [];
for (const key of ['clipboard', 'mediaDevices', 'permissions']) {
  Object.defineProperty(navigator, key, {get() { forbidden.push(key); throw Error(key); }});
}
window.fetch = async (url, opts) => {
  if (opts?.method && opts.method !== 'GET') forbidden.push(url);
  const data = {
    '/api/auth/status': {authenticated:true},
    '/api/plugins': {plugins:[{id:'clipboard.auto_sync', enabled:false}]},
    '/api/monitors': {monitors:[0,1].map(id=>({monitor:{id,name:'mock',width:640,height:360,x:id*640,y:0}}))}
  };
  return {json:async()=>data[url] || {}};
};
window.WebSocket = class {
  constructor() { streams.push(this); this.readyState=1; this.sent=[]; }
  send(msg) {
    if (this.readyState !== 1) throw Error('closed socket');
    this.sent.push(typeof msg==='string' ? JSON.parse(msg) : [...new Uint8Array(msg)]);
  }
  close() { this.readyState=3; this.onclose(); }
};
window.key = (type,key,code,keyCode,opts={},target=document.activeElement) => {
  const e=new KeyboardEvent('key'+type,{key,code,keyCode,bubbles:true,cancelable:true,...opts});
  target.dispatchEvent(e);
  return e.defaultPrevented;
};
window.compose = (field,type,data='') => field.dispatchEvent(
  new CompositionEvent('composition'+type,{bubbles:true,data}));
window.insert = (field,data,isComposing=false) => {
  if (field===ime) field.value=data;
  field.dispatchEvent(new InputEvent('input',{bubbles:true,data,isComposing}));
};
"""


def stroke(key, code, pressed):
    return dict(type="key", key=key, code=code, pressed=pressed)


def text(value):
    return dict(type="text", text=value)


class Input(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        pw = sync_playwright().start()
        cls.addClassCleanup(pw.stop)
        cls.browser = pw.chromium.launch(
            executable_path=shutil.which("google-chrome") or shutil.which("chromium"),
            args=["--disable-background-networking", "--disable-extensions"],
        )
        cls.addClassCleanup(cls.browser.close)

    def setUp(self):
        p = self.page = self.browser.new_page(offline=True)
        self.addCleanup(p.close)
        p.set_default_timeout(3000)
        self.errors = []
        p.on("pageerror", lambda e: self.errors.append(str(e)))
        p.route("**/*", lambda route: route.abort())
        p.evaluate("() => {" + MOCK + "}")
        p.set_content(HTML)
        p.wait_for_function("streams.length===1")
        p.evaluate("""() => {
          window.stageCanvas=document.getElementById('screen');
          window.ime=document.getElementById('mobile-ime');
          window.localField=document.body.appendChild(document.createElement('input'));
          stageCanvas.focus();
        }""")

    def tearDown(self):
        self.assertEqual(self.errors, [])
        self.assertEqual(self.page.evaluate("forbidden"), [])

    def sent(self, index=0):
        return self.page.evaluate("i => streams[i].sent", index)

    def test_retargeted_modifiers_release_before_local_field_input(self):
        p = self.page
        expected = []
        for name, code in [("Control", 17), ("Alt", 18), ("Meta", 91), ("Shift", 16)]:
            p.focus("#screen")
            p.keyboard.down(name)
            p.evaluate("localField.focus()")
            expected.extend([stroke(name, code, True), stroke(name, code, False)])
            self.assertEqual(self.sent(), expected)
            p.keyboard.up(name)
            p.keyboard.type("b")
            self.assertEqual(self.sent(), expected)
        self.assertEqual(p.evaluate("localField.value"), "bbbb")

    def test_redirected_keyup_without_blur_and_late_duplicate(self):
        self.assertFalse(
            self.page.evaluate("""() => {
          key('down','Control','ControlLeft',17);
          return key('up','Control','ControlLeft',17,{},localField);
        }""")
        )
        self.assertEqual(self.sent(), [stroke("Control", 17, x) for x in [True, False]])
        self.page.evaluate("key('up','Control','ControlLeft',17)")
        self.assertEqual(self.sent(), [stroke("Control", 17, x) for x in [True, False]])

    def test_two_control_keys_and_changed_shift_label(self):
        self.page.evaluate("""() => {
          key('down','Control','ControlLeft',17); key('down','Control','ControlRight',17);
          key('up','Control','ControlLeft',17);
          key('down','a','KeyA',65,{ctrlKey:true}); key('up','a','KeyA',65);
          key('up','Control','ControlRight',17);
          key('down','Shift','ShiftLeft',16); key('down','A','KeyA',65,{shiftKey:true});
          key('up','Shift','ShiftLeft',16); key('up','a','KeyA',65);
          localField.focus();
        }""")
        self.assertEqual(
            self.sent(),
            [
                stroke("Control", 17, True),
                stroke("a", 65, True),
                stroke("a", 65, False),
                stroke("Control", 17, False),
                stroke("Shift", 16, True),
                stroke("A", 65, True),
                stroke("Shift", 16, False),
                stroke("A", 65, False),
            ],
        )

    def test_unicode_keys_use_text_and_shortcuts_stay_keys(self):
        self.page.evaluate("""() => {
          for (const c of ['é','中','Ω','🙂','é','👩‍💻']) {
            key('down',c,'KeyE',69); key('up',c,'KeyE',69);
          }
          for (const mod of ['ctrlKey','altKey','metaKey']) {
            key('down','é','KeyE',69,{[mod]:true}); key('up','é','KeyE',69);
          }
        }""")
        self.assertEqual(
            self.sent(),
            [text(c) for c in ["é", "中", "Ω", "🙂", "e\u0301", "👩‍💻"]]
            + [stroke("é", 69, True), stroke("é", 69, False)] * 3,
        )

    def test_native_canvas_editcontext_and_plain_insertions(self):
        # Chromium's synthetic IME protocol, not an OS IME, app or clipboard.
        p = self.page
        self.assertTrue(p.evaluate("!!stageCanvas.editContext"))
        remote = p.context.new_cdp_session(p)
        for preedit in ["n", "ni"]:
            remote.send(
                "Input.imeSetComposition",
                dict(
                    text=preedit, selectionStart=len(preedit), selectionEnd=len(preedit)
                ),
            )
            self.assertEqual(self.sent(), [])
        p.keyboard.insert_text("你")
        p.keyboard.insert_text("好🙂e\u0301")
        p.keyboard.press("b")
        self.assertEqual(
            self.sent(),
            [
                text("你"),
                text("好🙂e\u0301"),
                stroke("b", 66, True),
                stroke("b", 66, False),
            ],
        )
        self.assertEqual(p.evaluate("stageCanvas.editContext.text"), "")

    def test_native_preedit_cancel_blur_and_monitor_switch(self):
        p = self.page
        remote = p.context.new_cdp_session(p)

        def preedit(value):
            remote.send(
                "Input.imeSetComposition",
                dict(text=value, selectionStart=len(value), selectionEnd=len(value)),
            )

        preedit("ni")
        preedit("")
        preedit("ni")
        p.evaluate("localField.focus(); stageCanvas.focus()")
        preedit("ni")
        p.evaluate(
            """document.querySelector('#hud-monitors [data-mon-id="1"]').click()"""
        )
        p.keyboard.insert_text("你")  # late final textupdate, then compositionend
        self.assertEqual(self.sent(), [])
        self.assertEqual(self.sent(1), [])
        p.keyboard.insert_text("新")
        self.assertEqual(self.sent(1), [text("新")])

    def test_cancel_is_not_a_commit_and_dead_key_is_not_a_raw_stroke(self):
        self.page.evaluate("""() => {
          key('down','Dead','Quote',222); key('up','Dead','Quote',222);
          compose(stageCanvas,'start'); insert(stageCanvas,'´',true);
          compose(stageCanvas,'end','é'); insert(stageCanvas,'é');
          document.getElementById('btn-kbd').click();
          compose(ime,'start'); insert(ime,'ni',true);
          document.getElementById('btn-ime-send').click();
          compose(ime,'end','');
          insert(ime,'下');
        }""")
        self.assertEqual(self.sent(), [text("é"), text("下")])

    def test_canvas_process_and_composition_echo(self):
        self.page.evaluate("""() => {
          key('down','Process','KeyN',229,{isComposing:true});
          compose(stageCanvas,'start'); insert(stageCanvas,'ni',true);
          key('down','Enter','Enter',13,{isComposing:true}); key('up','Enter','Enter',13);
          compose(stageCanvas,'end','你好'); insert(stageCanvas,'你好');
          key('up','Process','KeyN',229); insert(stageCanvas,'！');
          key('down','Dead','Quote',222); key('up','Dead','Quote',222);
        }""")
        self.assertEqual(self.sent(), [text("你好"), text("！")])

    def test_ime_commit_echo_distinct_input_and_repeat(self):
        self.page.evaluate("""() => {
          key('down','Control','ControlLeft',17);
          document.getElementById('btn-kbd').click(); key('up','Control','ControlLeft',17);
          let clock=1000; performance.now=()=>clock;
          compose(ime,'start'); insert(ime,'zhong',true); compose(ime,'end','中');
          clock+=20; insert(ime,'文');
          compose(ime,'start'); compose(ime,'end','好'); insert(ime,'好');
          insert(ime,'好'); compose(ime,'start'); compose(ime,'end','好');
          key('down','Backspace','Backspace',8);
        }""")
        self.assertEqual(
            self.sent(),
            [
                stroke("Control", 17, True),
                stroke("Control", 17, False),
                text("中"),
                text("文"),
                text("好"),
                text("好"),
                text("好"),
                stroke("Backspace", 8, True),
                stroke("Backspace", 8, False),
            ],
        )
        self.assertEqual(self.page.evaluate("ime.value"), "")

    def test_cancelled_composition_and_late_events_cannot_cross_streams(self):
        self.page.evaluate("""() => {
          compose(stageCanvas,'start'); localField.focus(); stageCanvas.focus();
          compose(stageCanvas,'end','旧'); insert(stageCanvas,'旧');
          key('down','Alt','AltLeft',18); compose(stageCanvas,'start');
          document.querySelector('#hud-monitors [data-mon-id="1"]').click();
          streams[0].onclose(); key('up','Alt','AltLeft',18);
          compose(stageCanvas,'end','迟'); insert(stageCanvas,'迟');
          key('down','a','KeyA',65,{repeat:true}); key('up','a','KeyA',65);
          compose(stageCanvas,'start'); compose(stageCanvas,'end','新');
        }""")
        self.assertEqual(
            self.sent(), [stroke("Alt", 18, True), stroke("Alt", 18, False)]
        )
        self.assertEqual(self.sent(1), [text("新")])


if __name__ == "__main__":
    unittest.main()
