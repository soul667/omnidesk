"""Offline browser checks for input ownership across socket replacement."""

import shutil
import unittest

from playwright.sync_api import sync_playwright

from test_input import HTML, MOCK, text


class StreamInput(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        pw = sync_playwright().start()
        cls.addClassCleanup(pw.stop)
        cls.browser = pw.chromium.launch(
            executable_path=shutil.which("google-chrome") or shutil.which("chromium"),
            args=["--disable-background-networking", "--disable-extensions"],
        )
        cls.addClassCleanup(cls.browser.close)

    def boot(self, auto=False):
        p = self.browser.new_page(offline=True)
        self.addCleanup(p.close)
        p.set_default_timeout(4000)
        errors = []
        p.on("pageerror", lambda err: errors.append(str(err)))
        self.addCleanup(self.assertEqual, errors, [])
        p.route("**/*", lambda route: route.abort())
        p.evaluate("() => {" + MOCK + "}")
        p.evaluate(
            """auto => {
          const fetchMock = window.fetch;
          window.posts = [];
          window.fetch = async (url, opts) => {
            if (url === '/api/plugins') return Response.json({plugins:[
              {id:'input.clipboard_bridge',enabled:true}, {id:'clipboard.auto_sync',enabled:auto}]});
            if (url.startsWith('/api/clipboard?')) return Response.json({ok:true,
              seq:1, epoch:'mock', changed:true, text:'original', auto_sync:auto});
            if (url === '/api/clipboard' && opts.method === 'POST') {
              posts.push(JSON.parse(opts.body));
              await new Promise(done => window.ack = done);
              return Response.json({ok:true,seq:2,epoch:'mock',auto_sync:auto,synced_os:true});
            }
            return fetchMock(url,opts);
          };
          window.setInterval = () => 0;
        }""",
            auto,
        )
        p.set_content(HTML)
        p.wait_for_function("streams.length===1")
        self.addCleanup(lambda: self.assertEqual(p.evaluate("forbidden"), []))
        p.focus("#screen")
        return p

    def mobile(self):
        p = self.boot()
        p.evaluate(
            "document.getElementById('btn-kbd').click(); window.ime=document.activeElement"
        )
        self.assertEqual(p.evaluate("ime.id"), "mobile-ime")
        cdp = p.context.new_cdp_session(p)

        def preedit(value):
            cdp.send(
                "Input.imeSetComposition",
                dict(text=value, selectionStart=len(value), selectionEnd=len(value)),
            )

        return p, preedit

    def reconnect(self, p):
        p.evaluate("streams[0].close()")
        p.wait_for_function("streams.length===2")
        p.evaluate("streams[1].onopen(); streams[0].onclose()")

    def test_late_commit_then_identical_fresh_input(self):
        p, preedit = self.mobile()
        preedit("ni")
        self.reconnect(p)
        p.evaluate("""() => {
          let clock=1000; performance.now=()=>clock;
          window.ends=[]; ime.addEventListener('compositionend',e=>ends.push(e.data));
          document.getElementById('btn-ime-send').click();
        }""")
        p.keyboard.insert_text("你")
        self.assertEqual(p.evaluate("streams.map(s=>s.sent)"), [[], []])
        self.assertEqual(p.evaluate("ends"), ["你"])
        # A second insertion with its own beforeinput is not a trailing echo.
        p.keyboard.insert_text("你")
        preedit("zhong")
        p.keyboard.insert_text("中")
        p.keyboard.insert_text("中")
        p.keyboard.insert_text("文")
        self.assertEqual(
            p.evaluate("streams.map(s=>s.sent)"), [[], list(map(text, "你中中文"))]
        )

    def test_fresh_typing_during_retired_preedit_sends_only_delta(self):
        p, preedit = self.mobile()
        preedit("ni")
        self.reconnect(p)
        p.keyboard.type("az")
        self.assertEqual(
            p.evaluate("streams.map(s=>s.sent)"), [[], [text("a"), text("z")]]
        )
        self.assertEqual(p.evaluate("ime.value"), "")

    def test_cancel_then_new_composition_and_plain_text(self):
        p, preedit = self.mobile()
        preedit("ni")
        self.reconnect(p)
        preedit("")
        p.keyboard.insert_text("新")
        preedit("ni")
        p.keyboard.insert_text("你")
        self.assertEqual(
            p.evaluate("streams.map(s=>s.sent)"), [[], [text("新"), text("你")]]
        )

    def test_no_preedit_no_first_character_suppression(self):
        p, _ = self.mobile()
        self.reconnect(p)
        p.keyboard.insert_text("你")
        p.keyboard.insert_text("你")
        self.assertEqual(
            p.evaluate("streams.map(s=>s.sent)"), [[], [text("你"), text("你")]]
        )

    def test_tagged_echo_after_retry_or_long_delay(self):
        for finish_offline in [True, False]:
            with self.subTest(finish_offline=finish_offline):
                p, preedit = self.mobile()
                preedit("ni")
                p.evaluate(
                    "window.now=1000; performance.now=()=>now; streams[0].close()"
                )
                if finish_offline:
                    p.keyboard.insert_text("你")
                p.wait_for_function("streams.length===2")
                p.evaluate("streams[1].onopen()")
                if not finish_offline:
                    p.keyboard.insert_text("你")
                p.evaluate("""() => {
                  now+=700; ime.value='你';
                  ime.dispatchEvent(new InputEvent('input', {bubbles:true,
                    data:'你',inputType:'insertCompositionText',isComposing:false}));
                }""")
                self.assertEqual(p.evaluate("streams.map(s=>s.sent)"), [[], []])
                p.keyboard.insert_text("你")
                self.assertEqual(
                    p.evaluate("streams.map(s=>s.sent)"), [[], [text("你")]]
                )

    def test_update_without_new_start_is_not_silently_sent_or_lost(self):
        p, preedit = self.mobile()
        preedit("ni")
        self.reconnect(p)
        # Chromium can treat a complete replacement as an update to the old
        # composition. Without a new start the user's intention is unknowable.
        preedit("xin")
        p.keyboard.insert_text("新")
        self.assertEqual(p.evaluate("streams.map(s=>s.sent)"), [[], []])
        self.assertIn("未发送", p.locator("#toast.show").inner_text())
        preedit("xin")
        p.keyboard.insert_text("新")
        self.assertEqual(p.evaluate("streams.map(s=>s.sent)"), [[], [text("新")]])

    def test_missing_delta_does_not_forward_the_old_value_or_block_retry(self):
        p, preedit = self.mobile()
        preedit("ni")
        self.reconnect(p)
        p.evaluate("""() => {
          ime.value += 'a';
          ime.dispatchEvent(new InputEvent('input',{inputType:'insertText',bubbles:true}));
          document.getElementById('btn-ime-send').click();
        }""")
        self.assertEqual(p.evaluate("streams.map(s=>s.sent)"), [[], []])
        self.assertIn("未发送", p.locator("#toast.show").inner_text())
        p.keyboard.insert_text("a")
        self.assertEqual(p.evaluate("streams.map(s=>s.sent)"), [[], [text("a")]])

    def test_native_paste_requires_sharing_and_plain_text(self):
        for auto in [False, True]:
            with self.subTest(auto=auto):
                p = self.boot(auto)
                p.evaluate("""() => {
                  window.paste = data => {
                    const e=new Event('paste',{bubbles:true,cancelable:true});
                    Object.defineProperty(e,'clipboardData',{value:data});
                    document.activeElement.dispatchEvent(e);
                  };
                  const deny=()=>forbidden.push('read unsupported paste');
                  paste({getData:deny});
                  paste({types:['text/html'],getData:deny});
                  window.mixed='Aé中Ω🙂e\\u0301👩‍💻';
                  const data=new DataTransfer(); data.setData('text/plain', mixed);
                  document.activeElement.dispatchEvent(new ClipboardEvent('paste',
                    {bubbles:true,cancelable:true,clipboardData:data}));
                }""")
                p.evaluate("new Promise(done=>setTimeout(done,0))")
                self.assertEqual(p.evaluate("streams[0].sent"), [])
                expected = dict(
                    text="Aé中Ω🙂e\u0301👩‍💻",
                    type_into_focus=False,
                    automatic=True,
                    base=dict(epoch="mock", seq=1),
                )
                self.assertEqual(p.evaluate("posts"), [expected] if auto else [])
                if auto:
                    p.evaluate("ack()")
                    p.wait_for_function("streams[0].sent.length>=4")
                    self.assertEqual(
                        p.evaluate("streams[0].sent.map(e=>[e.key,e.pressed])"),
                        [
                            ["Control", True],
                            ["v", True],
                            ["v", False],
                            ["Control", False],
                        ],
                    )


if __name__ == "__main__":
    unittest.main(verbosity=2)
