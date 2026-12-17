"""Offline browser regression checks. Run with Python Playwright and Chromium:
python3 scripts/test_web_ui.py
"""

import re
import shutil
import unittest
from pathlib import Path

from playwright.sync_api import expect, sync_playwright


UI = Path(__file__).resolve().parents[1] / "crates/omnidesk-daemon/src/web_ui.rs"
# Expand the viewer's concat! fragments, including the region capture UI.
HTML = "".join(
    UI.with_name(asset).read_text(encoding="utf-8") if asset else literal
    for literal, asset in re.findall(
        r'r###"(.*?)"###|include_str!\("([^"]+)"\)',
        UI.read_text(encoding="utf-8"),
        re.S,
    )
)

# Run the embedded UI in a blank offline page. Only synthetic UI requests
# resolve; no app startup, real desktop, saved browser profile or daemon needed.
DESKTOP = """<script>
const monitors = [7, 0, 3].map(id => ({id, name: `DP-${id}`, x: id * 1920,
    y: 0, width: 1920, height: 1080}));
const windows = Array.from({length: 24}, (_, i) => ({
    id: 100 + i, monitor_id: i % 2 ? 3 : 0, is_active: i === 0,
    title: i === 1 ? 'Design <notes> & 设计稿' : 'Terminal ' + i + 'x'.repeat(120),
    app_class: i === 1 ? 'Editor' : 'Shell', width: 900, height: 700
}));
const requests = [], streams = [];
window.WebSocket = class { constructor(url) { streams.push(url); } close() {} };
window.fetch = async (url, options) => {
    if (url === '/api/windows') {
        if (window.failRefresh) return Response.json({ok:false, error:'offline'});
        return Response.json({ok: true, monitors, windows, cage_enabled:window.cage});
    }
    if (!url.startsWith('/api/windows/') && !['/api/plugins/chord', '/api/plugins/quick-dock',
        '/api/plugins/window.remote_screen_cage/toggle'].includes(url)) {
        return new Promise(() => {});
    }
    const body = JSON.parse(options.body);
    requests.push([url, options.method, body]);
    if (url.endsWith('/switch-app')) return Response.json({ok: true, monitor_id: 4, monitor_name: 'DP-4'});
    if (url.endsWith('/toggle')) window.cage = body.enabled;
    if (window.pause) await new Promise(resolve => window.resume = resolve);
    if (window.fail) return Response.json({ok: false, error: 'unavailable'});
    const w = windows.find(item => item.id === body.window_id);
    if (url.endsWith('/move') && !window.ignoreMove) w.monitor_id = body.monitor_id;
    if (url.endsWith('/close')) windows.splice(windows.indexOf(w), 1);
    return Response.json({ok: true});
};
</script>"""


class WebUI(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        pw = sync_playwright().start()
        cls.addClassCleanup(pw.stop)
        cls.browser = pw.chromium.launch(
            executable_path=shutil.which("google-chrome") or shutil.which("chromium")
        )
        cls.addClassCleanup(cls.browser.close)

    def setUp(self):
        page = self.page = self.browser.new_page(offline=True, has_touch=True)
        self.addCleanup(page.close)
        self.errors = []
        page.on("pageerror", lambda e: self.errors.append(str(e)))
        page.set_default_timeout(4000)
        page.set_content(HTML.replace("<head>", "<head>" + DESKTOP))
        page.keyboard.press("Alt+w")
        self.search = page.locator("#wm-filter")
        self.status = page.locator("#wm-status")
        self.editor = page.locator('[data-win-id="101"]')
        expect(self.editor).to_be_visible()

    def tearDown(self):
        self.assertEqual(self.errors, [])

    def test_stable_filter_and_readable_controls(self):
        page = self.page
        expect(page.locator(".wm-screen[data-mon-id] b")).to_have_text(
            ["DP-0", "DP-3", "DP-7"]
        )
        expect(self.editor.locator(".wm-win-title")).to_have_text(
            "Design <notes> & 设计稿"
        )
        frames = page.locator(".wm-box, .wm-head, #wm-grid, #wm-screens, .wm-foot")
        for width, height in [
            (1024, 640),
            (1280, 800),
            (1440, 900),
            (1920, 1080),
            (900, 600),
            (768, 600),
            (740, 360),
            (390, 844),
            (320, 568),
        ]:
            with self.subTest(width=width):
                page.set_viewport_size({"width": width, "height": height})
                bounds = frames.evaluate_all(
                    "els => els.map(el => el.getBoundingClientRect().toJSON())"
                )
                for text, count in [
                    (" eDiTor ", 1),
                    ("设计稿", 1),
                    ("no-results", 0),
                    ("", 24),
                ]:
                    self.search.fill(text)
                    expect(page.locator(".wm-win:visible")).to_have_count(count)
                    expect(page.locator(".wm-primary:visible")).to_have_count(
                        int(count > 0)
                    )
                    if count == 0:
                        expect(page.locator("#wm-no-results")).to_contain_text(
                            "没有找到"
                        )
                    self.assertEqual(
                        bounds,
                        frames.evaluate_all(
                            "els => els.map(el => el.getBoundingClientRect().toJSON())"
                        ),
                    )
                    expect(self.search).to_be_focused()
                self.assertTrue(
                    page.locator(
                        ".wm-box, #wm-grid, .wm-head, .wm-group, .wm-win, .wm-foot"
                    ).evaluate_all(
                        "els => els.every(e => e.scrollWidth <= e.clientWidth)"
                    )
                )
                self.assertTrue(
                    page.locator(".wm-op").evaluate_all(
                        """els => els.length > 0 && els.every(e => e.offsetHeight >= 44
                        && e.offsetWidth >= 44 && parseFloat(getComputedStyle(e).fontSize) >= 14)"""
                    )
                )
                self.assertTrue(
                    page.locator(".wm-win-title").evaluate_all(
                        """els => els.every(e => parseFloat(getComputedStyle(e).fontSize) >= 16
                        && e.clientHeight <= 2 * parseFloat(getComputedStyle(e).lineHeight) + 1)"""
                    )
                )

    def test_screen_filters_empty_and_recovery(self):
        page = self.page
        page.set_viewport_size({"width": 1024, "height": 640})
        page.locator('.wm-screen[data-mon-id="7"]').click()
        expect(page.locator(".wm-group:visible .wm-empty")).to_contain_text("暂无窗口")
        expect(page.locator(".wm-win:visible")).to_have_count(0)
        self.search.fill("editor")
        expect(page.locator("#wm-no-results")).to_contain_text("此屏幕没有匹配")
        page.locator("#wm-no-results button").click()
        expect(self.search).to_have_value("editor")
        expect(page.locator(".wm-win:visible")).to_have_count(1)
        self.search.fill("missing")
        page.locator("#wm-no-results button").click()
        expect(page.locator(".wm-win:visible")).to_have_count(24)
        self.assertEqual(page.evaluate("[streams, requests]"), [[], []])
        page.evaluate("windows.length = 0")
        page.locator("#btn-wm-refresh").click()
        expect(page.locator("#wm-no-results")).to_contain_text("暂无窗口")
        page.evaluate("monitors.length = 0")
        page.locator("#wm-no-results button").click()
        expect(page.locator("#wm-no-results")).to_contain_text("未检测到屏幕")

    def test_keyboard_search_actions_and_focus(self):
        page = self.page
        self.search.fill("terminal")
        expect(page.locator(".wm-win.chosen")).to_have_attribute("data-win-id", "100")
        page.keyboard.press("ArrowUp")
        expect(page.locator(".wm-win.chosen")).to_have_attribute("data-win-id", "123")
        expect(page.locator(".chosen .wm-open")).to_be_in_viewport(ratio=1)
        expect(
            page.locator('.wm-group[data-mon-id="3"] .wm-mon-label')
        ).to_be_in_viewport()
        page.keyboard.press("ArrowDown")
        page.keyboard.press("ArrowDown")
        expect(self.search).to_be_focused()
        page.keyboard.press("Shift+F10")
        menu = page.locator("#wm-actions")
        expect(menu).to_be_visible()
        expect(menu.locator('[data-target="3"]')).to_be_focused()
        page.keyboard.press("Shift+Tab")
        expect(menu.locator('[data-act="dismiss"]')).to_be_focused()
        page.keyboard.press("Shift+Tab")
        expect(menu.locator('[data-act="close"]')).to_be_focused()
        page.keyboard.press("ArrowDown")
        expect(menu.locator('[data-act="dismiss"]')).to_be_focused()
        page.keyboard.press("Escape")
        expect(menu).to_be_hidden()
        expect(page.locator(".chosen .wm-more")).to_be_focused()
        self.search.fill("editor")
        page.keyboard.press("Enter")
        expect(page.locator("#win-modal")).to_be_hidden()
        self.assertEqual(
            page.evaluate("requests"),
            [["/api/windows/activate", "POST", {"window_id": 101}]],
        )
        self.assertIn("/ws/stream/3?", page.evaluate("streams[0]"))

    def test_touch_menu_and_long_names(self):
        page = self.page
        page.evaluate("""() => {
            monitors[0].name = '显示器'.repeat(30) + ' HDMI-2';
            windows[1].title = '审阅 <notes> & '.repeat(40) + '最终版';
            windows[1].app_class = 'Editor'.repeat(40);
        }""")
        page.locator("#btn-wm-refresh").tap()
        self.search.fill("最终版")
        page.locator('.wm-screen[data-mon-id="3"]').tap()
        menu = page.locator("#wm-actions")
        for width, height in [(1024, 640), (390, 844), (320, 568), (740, 360)]:
            with self.subTest(width=width):
                page.set_viewport_size({"width": width, "height": height})
                self.editor.locator(".wm-more").tap()
                expect(menu).to_be_in_viewport(ratio=1)
                expect(menu.locator(".wm-details")).to_contain_text("最终版")
                self.assertTrue(menu.evaluate("el => el.scrollWidth <= el.clientWidth"))
                self.assertTrue(
                    menu.locator("button").evaluate_all(
                        """els => els.length > 0 && els.every(e => e.clientHeight >= 44
                        && parseFloat(getComputedStyle(e).fontSize) >= 14)"""
                    )
                )
                menu.locator('[data-act="dismiss"]').tap()
                expect(menu).to_be_hidden()
        page.set_viewport_size({"width": 390, "height": 844})
        self.editor.locator(".wm-more").tap()
        menu.locator('[data-target="7"]').tap()
        expect(self.status).to_contain_text("已移至")
        expect(page.locator('.wm-screen[data-mon-id="7"]')).to_have_attribute(
            "aria-pressed", "true"
        )
        expect(self.editor).to_be_in_viewport()
        expect(self.search).to_have_value("最终版")
        self.assertEqual(page.evaluate("requests[0][2].monitor_id"), 7)

    def test_context_actions_and_screen_switch(self):
        page = self.page
        self.search.fill("editor")
        menu = page.locator("#wm-actions")
        self.editor.locator(".wm-open").click(button="right")
        menu.locator('[data-act="pin"]').click()
        expect(page.locator("#qd-items .app-pin")).to_have_count(1)
        self.editor.locator(".wm-more").click()
        expect(menu.locator('[data-act="pin"]')).to_have_attribute(
            "aria-pressed", "true"
        )
        menu.locator('[data-act="pin"]').click()
        expect(page.locator("#qd-items .app-pin")).to_have_count(0)
        self.editor.locator(".wm-more").click()
        self.editor.locator(".wm-app-icon").click()
        expect(menu).to_be_hidden()
        self.assertEqual(page.evaluate("streams"), [])
        self.editor.locator(".wm-more").click()
        menu.locator('[data-act="close"]').click()
        expect(self.status).to_contain_text("已发送关闭请求")
        expect(self.editor).to_have_count(0)
        page.locator("#btn-wm-cage").click()
        expect(page.locator("#btn-wm-cage")).to_have_attribute("aria-pressed", "true")
        page.locator('.wm-screen[data-mon-id="7"]').click()
        page.locator(".wm-view:visible").click()
        self.assertIn("/ws/stream/7?", page.evaluate("streams[0]"))
        expect(page.locator("#screen")).to_be_focused()

    def test_move_drop_pull_and_focus(self):
        page = self.page
        self.search.fill("editor")
        target = page.locator('.wm-screen[data-mon-id="0"]')
        expect(target.locator(".wm-screen-count")).to_have_text("0")
        self.editor.locator(".wm-open").hover()
        page.mouse.down()
        rect = target.bounding_box()
        page.mouse.move(rect["x"] + 35, rect["y"] + 30, steps=12)
        page.mouse.move(rect["x"] + 34, rect["y"] + 31)
        expect(page.locator(".wm-screen.drag-over")).to_have_attribute(
            "data-mon-id", "0"
        )
        expect(self.status).to_contain_text("松开鼠标，移至 DP-0")
        self.assertEqual(page.evaluate("requests"), [])
        page.mouse.up()
        expect(page.locator('.wm-group[data-mon-id="0"] .arrived')).to_be_visible()
        expect(page.locator(".drag-over, .dragging, .moving")).to_have_count(0)
        expect(self.status).to_contain_text("已移至 DP-0")
        self.assertEqual(
            page.evaluate("requests[0]"),
            [
                "/api/windows/move",
                "POST",
                {"window_id": 101, "monitor_id": 0, "activate": True},
            ],
        )
        self.editor.locator(".wm-more").click()
        page.locator('#wm-actions [data-target="7"]').click()
        expect(self.status).to_contain_text("已移至 DP-7")
        self.editor.locator(".wm-more").click()
        page.locator('#wm-actions [data-act="pull"]').click()
        expect(self.status).to_contain_text("已移至 DP-0")
        expect(self.search).to_have_value("editor")
        self.assertEqual(page.evaluate("streams"), [])
        self.search.fill("")
        page.locator('[data-win-id="103"] [data-act="focus"]').click()
        expect(page.locator("#screen")).to_be_focused()
        expect(page.locator("#win-modal")).to_be_hidden()
        expect(page.locator("#toast")).to_contain_text("已聚焦 · DP-3")
        self.assertIn("/ws/stream/3?", page.evaluate("streams[0]"))

    def test_failed_unconfirmed_and_dismissed_actions(self):
        page = self.page
        focus = self.editor.locator('[data-act="focus"]')
        page.evaluate("window.failRefresh = true")
        page.locator("#btn-wm-refresh").click()
        expect(self.status).to_contain_text("刷新失败：offline")
        page.evaluate("window.failRefresh = false")
        page.evaluate("window.fail = true")
        focus.click()
        expect(self.status).to_contain_text("聚焦失败：unavailable")
        expect(focus).to_be_enabled()
        page.evaluate("window.fail = false; window.ignoreMove = true")
        self.editor.locator(".wm-more").click()
        page.locator('#wm-actions [data-act="pull"]').click()
        expect(self.status).to_contain_text("尚未确认")
        page.evaluate("window.pause = true")
        focus.click()
        expect(focus).to_be_disabled()
        page.keyboard.press("Escape")
        page.evaluate("window.resume()")
        expect(page.locator("#screen")).to_be_focused()
        self.assertEqual(page.evaluate("streams"), [])

    def test_toolbar_shortcuts_and_restore(self):
        page = self.page
        page.set_viewport_size({"width": 1024, "height": 640})
        page.keyboard.press("Escape")
        page.evaluate(
            "windows[1].app_class='Microsoft-edge'; monitors[2].name='DP-4'; monitors[2].id=windows[1].monitor_id=4"
        )
        edit = page.locator("#qd-edit")
        fold = page.locator("#qd-fold")
        picker = page.locator("#qd-picker")
        expect(edit).to_contain_text("添加")
        edit.locator("svg").click()
        expect(picker).to_be_visible()
        picker.locator('[data-item="alt_tab"]').click()
        edge = picker.locator('[data-app="microsoft-edge"]')
        edge.click()
        expect(edge).to_have_attribute("aria-pressed", "true")
        edit.locator("span").click()
        expect(picker).to_be_hidden()
        items = page.locator("#qd-items")
        self.assertTrue(items.evaluate("e => e.scrollHeight <= e.clientHeight"))
        self.assertTrue(
            items.locator("svg").evaluate_all(
                "els => els.every(el => el.clientWidth >= 20)"
            )
        )
        self.assertTrue(
            items.locator(".qbtn-lbl").evaluate_all(
                "els => els.every(e => parseFloat(getComputedStyle(e).fontSize) >= 13 && e.scrollWidth <= e.clientWidth)"
            )
        )
        fold.click()
        expect(fold).to_have_text("展开")
        expect(items).to_be_hidden()
        self.assertGreaterEqual(fold.bounding_box()["height"], 44)
        fold.click()
        expect(items).to_be_visible()
        items.locator('[data-item="alt_tab"]').click()
        self.assertEqual(
            page.evaluate("requests.at(-1)"),
            ["/api/plugins/chord", "POST", {"chord": "alt_tab"}],
        )
        items.locator(".app-pin").click()
        expect(page.locator("#toast")).to_contain_text("DP-4")
        self.assertEqual(
            page.evaluate("requests.at(-1)[2].app_class"), "Microsoft-edge"
        )
        self.assertIn("/ws/stream/4?", page.evaluate("streams[0]"))
        items.locator(".app-pin").click(button="right")
        expect(items.locator(".app-pin")).to_have_count(0)

    def test_short_viewport_keeps_toolbar_controls_reachable(self):
        page = self.page
        page.keyboard.press("Escape")
        page.set_viewport_size({"width": 740, "height": 360})
        page.locator("#qd-edit").click()
        picker = page.locator("#qd-picker")
        picker.locator(".qd-opt").last.click()
        for selector in ["#quick-dock", "#qd-edit", "#qd-fold", "#qd-picker"]:
            expect(page.locator(selector)).to_be_in_viewport(ratio=1)
        page.keyboard.press("Escape")
        expect(picker).to_be_hidden()
        items = page.locator("#qd-items")
        self.assertTrue(items.evaluate("e => e.scrollHeight > e.clientHeight"))
        items.locator(".qbtn").last.scroll_into_view_if_needed()
        expect(page.locator("#qd-fold")).to_be_in_viewport(ratio=1)

    def test_settings_transition(self):
        page = self.page
        page.set_viewport_size({"width": 1024, "height": 640})
        page.keyboard.press("Escape")
        overlap = page.evaluate("""async () => {
            const screen = document.querySelector('#screen');
            const panel = document.querySelector('#panel');
            screen.width = 2560;
            screen.height = 1440;
            const start = performance.now();
            document.querySelector('#btn-panel').click();
            let worst = 0;
            do {
                await new Promise(requestAnimationFrame);
                const rect = screen.getBoundingClientRect();
                worst = Math.max(worst, rect.right - panel.getBoundingClientRect().left);
            } while (performance.now() - start < 350);
            return worst;
        }""")
        self.assertLessEqual(overlap, 1)
        screen = page.locator("#screen").bounding_box()
        self.assertAlmostEqual(screen["width"] / screen["height"], 16 / 9, places=2)


if __name__ == "__main__":
    unittest.main()
