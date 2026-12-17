"""Embedded UI, no daemon. Chromium is offline and both transports are mocks."""

import re
import shutil
import unittest
from pathlib import Path

from playwright.sync_api import expect, sync_playwright


UI = Path(__file__).resolve().parents[1] / "crates/omnidesk-daemon/src/web_ui.rs"
# The viewer is a Rust concat! of HTML and sibling region-capture assets.
HTML = "".join(
    UI.with_name(asset).read_text(encoding="utf-8") if asset else literal
    for literal, asset in re.findall(
        r'r###"(.*?)"###|include_str!\("([^"]+)"\)',
        UI.read_text(encoding="utf-8"),
        re.S,
    )
)
MOCK = """<script>
const monitors = [0,4].map(id=>({id,name:`DP-${id}`,width:1280,height:720,x:id*320,y:0}));
const windows = [
 {id:71, pid:123, app_class:'microsoft-edge', title:'Edge <script> & Notes', monitor_id:4},
 {id:72, app_class:'Terminal', title:'local', monitor_id:0, is_active:true},
 {id:73, app_class:'Terminal', title:'remote', monitor_id:4, is_minimized:true},
 {id:74, app_class:'', title:'No class', monitor_id:0}
].map(w=>({...w,width:620,height:400}));
let layout={mode:'multi'};
const calls=[], streams=[], icons=[];
window.WebSocket=class {
 constructor(url){streams.push(url); this.readyState=1; queueMicrotask(()=>this.onopen?.());}
 send(){} close(){this.readyState=3;}
};
window.fetch=async (path,opts={})=>{
 const reply=obj=>Response.json(obj);
 if(path==='/api/auth/status')return reply({authenticated:true});
 if(path==='/api/monitors')return reply({monitors:monitors.map(monitor=>({monitor}))});
 if(path==='/api/windows')return reply({ok:true,layout_supported:true,layout,monitors,windows});
 if(path.endsWith('/icon')) {
   icons.push(path);
   if(path!=='/api/windows/72/icon')return new Response(null,{status:204});
   const c=document.createElement('canvas');c.width=c.height=32;
   const ctx=c.getContext('2d');ctx.fillStyle='#30343c';ctx.beginPath();ctx.roundRect(0,2,32,28,6);ctx.fill();
   ctx.strokeStyle='#b0ffdb';ctx.lineWidth=2;ctx.beginPath();ctx.moveTo(7,10);ctx.lineTo(13,16);ctx.lineTo(7,22);ctx.moveTo(16,22);ctx.lineTo(24,22);ctx.stroke();
   return new Response(ctx.getImageData(0,0,32,32).data);
 }
 if(!path.startsWith('/api/windows/')) return reply({ok:true, plugins:[]});
 const body=JSON.parse(opts.body);
 calls.push({path,body,view:opts.headers['X-OmniDesk-View']});
 if(window.refuse) return reply({ok:false,error:'拒绝操作'});
 if(path.endsWith('/layout')) {
   if(body.action==='gather')layout={mode:'single',owner:true,target:body.name,monitor_id:body.monitor_id};
   else if(body.action==='restore' && window.unplugged)layout={mode:'pending',owner:true,failed:1};
   else layout={mode:'multi'};
   return reply({ok:true,layout});
 }
 const w=windows.find(w=>w.id===body.window_id);
 if(path.endsWith('/move')) w.monitor_id=body.monitor_id;
 return reply({ok:true,monitor_id:w.monitor_id});
};
</script>"""


class Dock(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        pw = sync_playwright().start()
        cls.addClassCleanup(pw.stop)
        cls.browser = pw.chromium.launch(
            executable_path=shutil.which("google-chrome") or shutil.which("chromium")
        )
        cls.addClassCleanup(cls.browser.close)

    def setUp(self):
        p = self.page = self.browser.new_page(offline=True)
        self.addCleanup(p.close)
        self.errors = []
        p.on("pageerror", lambda e: self.errors.append(str(e)))
        p.set_default_timeout(3000)
        p.set_content(HTML.replace("<head>", "<head>" + MOCK))
        self.edge = p.locator('[data-group="microsoft-edge"]')
        expect(self.edge).to_be_visible()

    def tearDown(self):
        self.assertEqual(self.errors, [])

    def test_unpinned_follow_and_keyboard(self):
        p = self.page
        expect(self.edge).to_contain_text("DP-4")
        self.edge.click()
        expect(p.locator("#screen")).to_be_focused()
        self.assertIn("/ws/stream/4?", p.evaluate("streams.at(-1)"))
        p.keyboard.press("Alt+Shift+d")
        terminals = p.locator('[data-group="terminal"]')
        expect(terminals).to_be_focused()
        terminals.press("Enter")
        p.keyboard.press("ArrowDown")
        expect(p.locator('[data-rail-key="w72"]')).to_be_focused()
        p.keyboard.press("Enter")
        expect(p.locator("#screen")).to_be_focused()
        self.assertEqual(p.evaluate("calls.map(c=>c.body.window_id)"), [71, 72])
        self.assertIn("/ws/stream/0?", p.evaluate("streams.at(-1)"))

    def test_drag_overview_and_drawer(self):
        p = self.page
        self.edge.drag_to(p.locator('#hud-monitors [data-mon-id="0"]'))
        expect(self.edge).to_contain_text("DP-0")
        self.assertEqual(
            p.evaluate("calls[0].body"),
            {
                "window_id": 71,
                "monitor_id": 0,
                "monitor_name": "DP-0",
                "activate": True,
                "app_class": "microsoft-edge",
                "pid": 123,
            },
        )
        self.assertEqual(p.evaluate("streams.length"), 1)
        p.locator("#rail-overview").click()
        expect(p.locator("#win-modal")).to_be_visible()
        p.keyboard.press("Escape")
        p.set_viewport_size({"width": 375, "height": 667})
        expect(p.locator("#rail-open")).to_be_visible()
        p.locator("#rail-open").click()
        expect(self.edge).to_be_visible()
        p.keyboard.press("Escape")
        expect(self.edge).to_be_hidden()

    def test_gather_cancel_restore_and_missing_screen(self):
        p = self.page
        single = p.locator("#rail-single")
        single.click()
        expect(p.locator("#layout-title")).to_contain_text("DP-0")
        expect(p.locator("#layout-warning")).to_be_visible()
        expect(p.locator("#layout-dialog")).to_have_accessible_description(
            re.compile("仅保存在内存中.*不保证成功.*强制结束会丢失恢复记录")
        )
        p.keyboard.press("Escape")
        self.assertEqual(p.evaluate("calls.length"), 0)
        single.click()
        p.locator("#layout-confirm").click()
        expect(single).to_have_attribute("aria-pressed", "true")
        expect(p.locator("#rail-recovery-note")).to_be_visible()
        self.assertEqual(
            p.evaluate("calls[0].body"),
            {"action": "gather", "name": "DP-0", "monitor_id": 0},
        )
        self.assertTrue(p.evaluate('streams[0].endsWith("view="+calls[0].view)'))
        self.edge.click()
        p.locator('#hud-monitors [data-mon-id="4"]').click()
        self.assertEqual(p.evaluate("streams.length"), 1)
        p.evaluate("window.unplugged=true")
        p.locator("#rail-multi").click()
        expect(p.locator("#rail-info")).to_contain_text("待恢复")
        expect(p.locator("#rail-recovery-note")).to_be_visible()
        expect(single).to_be_disabled()
        p.evaluate("window.unplugged=false")
        p.locator("#rail-restore").click()
        expect(single).to_be_enabled()
        expect(p.locator("#rail-recovery-note")).to_be_hidden()
        self.assertEqual(
            p.evaluate("calls.filter(c=>c.body.action).map(c=>c.body.action)"),
            ["gather", "restore", "restore"],
        )

    def test_failed_gather_and_foreign_owner(self):
        p = self.page
        p.evaluate("window.refuse=true")
        p.locator("#rail-single").click()
        p.locator("#layout-confirm").click()
        expect(p.locator("#toast")).to_contain_text("拒绝操作")
        expect(p.locator("#rail-multi")).to_have_attribute("aria-pressed", "true")
        p.evaluate("layout={mode:'single',owner:false,monitor_id:4,target:'DP-4'}")
        p.locator("#rail-refresh").click()
        expect(p.locator("#rail-restore")).to_be_disabled()
        expect(p.locator("#rail-info")).to_contain_text("其他视图")
        self.assertEqual(p.evaluate("streams.length"), 1)

    def test_new_window_focus_and_tools(self):
        p = self.page
        expect(p.locator('[data-group="terminal"] canvas.rail-icon')).to_be_visible()
        expect(self.edge.locator(".rail-icon")).to_have_text("E")
        p.locator('[data-group="terminal"]').click()
        remote = p.locator('[data-rail-key="w73"]')
        remote.focus()
        p.evaluate("windows.push({...windows[1], id:75, title:'<b>new client</b>'})")
        p.locator("#rail-refresh").evaluate("el=>el.click()")
        expect(p.locator('[data-rail-key="w75"]')).to_contain_text("<b>new client</b>")
        expect(remote).to_be_focused()
        self.assertEqual(p.evaluate("icons.length"), 3)
        p.keyboard.press("Escape")
        expect(p.locator('[data-group="terminal"]')).to_be_focused()
        p.locator("#rail-tools").click()
        expect(p.locator("#qd-picker")).to_be_visible()
        p.keyboard.press("Escape")
        p.locator("#btn-zen").click()
        expect(p.locator("#rail-open")).to_be_visible()

    def test_pending_retry_after_target_loss_and_explicit_discard(self):
        p = self.page
        self.edge.click()
        p.locator("#rail-single").click()
        expect(p.locator("#layout-title")).to_contain_text("DP-4")
        p.locator("#layout-confirm").click()
        expect(self.edge).to_have_attribute("draggable", "false")
        p.evaluate(
            "monitors.pop(); layout={mode:'pending', owner:true, failed:1, remaining_screens:['DP-4']}"
        )
        p.locator("#rail-refresh").click()
        expect(p.locator("#rail-info")).to_contain_text("待恢复")
        expect(p.locator("#rail-info")).to_contain_text("DP-4")
        self.assertIn("/ws/stream/0?", p.evaluate("streams.at(-1)"))
        p.locator("#rail-forget").click()
        p.keyboard.press("Escape")
        self.assertEqual(p.evaluate("calls.at(-1).body.action"), "gather")
        p.locator("#rail-forget").click()
        p.locator("#layout-confirm").click()
        expect(p.locator("#rail-multi")).to_have_attribute("aria-pressed", "true")
        self.assertEqual(p.evaluate("calls.at(-1).body.action"), "forget")

    def test_overview_respects_layout_until_restore(self):
        p = self.page
        p.locator("#rail-single").click()
        p.locator("#layout-confirm").click()
        expect(p.locator("#rail-restore")).to_be_enabled()
        row = p.locator('.wm-win[data-win-id="71"]')
        for mode in ("single", "pending", "multi"):
            with self.subTest(mode=mode):
                p.locator("#rail-overview").click()
                expect(row).to_be_visible()
                expect(row).to_have_attribute("draggable", str(mode == "multi").lower())
                cage = p.locator("#btn-wm-cage")
                if mode == "multi":
                    expect(cage).to_be_enabled()
                else:
                    expect(cage).to_be_disabled()
                    expect(p.locator("#wm-status")).to_contain_text("恢复原布局")
                row.locator(".wm-more").click()
                expect(p.locator('#wm-actions [data-act="pin"]')).to_be_visible()
                expect(p.locator('#wm-actions [data-act="close"]')).to_be_visible()
                expect(p.locator("#wm-actions [data-target]")).to_have_count(
                    int(mode == "multi")
                )
                p.keyboard.press("Escape")
                p.keyboard.press("Escape")
                expect(p.locator("#win-modal")).to_be_hidden()
                if mode != "multi":
                    p.evaluate("v => window.unplugged = v", mode == "single")
                    p.locator("#rail-restore").click()
                    if mode == "single":
                        expect(p.locator("#rail-info")).to_contain_text("待恢复")
                    else:
                        expect(p.locator("#rail-single")).to_be_enabled()
        self.assertEqual(
            p.evaluate("calls.map(c=>c.body.action)"), ["gather", "restore", "restore"]
        )
        self.assertEqual(p.evaluate("streams.length"), 1)


if __name__ == "__main__":
    unittest.main()
