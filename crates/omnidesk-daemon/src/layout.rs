//! One shared physical desktop, one reversible gather at a time. The client
//! supplies a destination, never the restore coordinates or the list of XIDs.
use anyhow::{ensure, Context, Result};
use omnidesk_core::{CaptureBackend, MonitorInfo};
use omnidesk_platform::{
    window_manager::{place_window, LayoutConnection},
    DesktopWindowInfo as Win,
};
use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

#[cfg(all(target_os = "linux", feature = "dock-guardian"))]
#[path = "layout_guardian.rs"]
pub(crate) mod guardian;

const GUARDED: bool = cfg!(all(target_os = "linux", feature = "dock-guardian"));
const GRACE: Duration = Duration::from_secs(15);
type Rect = (i32, i32, u32, u32);

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    Gather { monitor_id: u32, name: String },
    Restore,
    Forget,
}

struct Saved {
    window: Win,
    source: MonitorInfo,
    normal: Option<Rect>,
    attempts: u8,
    // Only a confirmed movement is eligible for unattended crash recovery.
    #[cfg(all(target_os = "linux", feature = "dock-guardian"))]
    receipt: Option<Win>,
}

fn same_client(a: &Win, b: &Win) -> bool {
    a.id == b.id && a.pid == b.pid && a.app_class == b.app_class
}

// Keep *all* monitors for X11 window classification. Dropping a virtual screen
// beforehand would misclassify its clients as belonging to the first output.
fn usable(m: &MonitorInfo) -> bool {
    !m.is_virtual && m.name != "X11-ROOT-0" && m.width > 16 && m.height > 16
}

fn rect(w: &Win) -> Rect {
    (w.x, w.y, w.width, w.height)
}

fn unchanged(a: &Win, b: &Win) -> bool {
    rect(a) == rect(b)
        && a.desktop == b.desktop
        && a.fullscreen == b.fullscreen
        && a.maximized_x == b.maximized_x
        && a.maximized_y == b.maximized_y
        && a.is_minimized == b.is_minimized
}

// Preserve exact geometry on an unchanged screen; otherwise translate relative
// to the connector's new origin and keep the client reachable after a resize.
fn remap((x, y, w, h): Rect, from: &MonitorInfo, to: &MonitorInfo) -> Rect {
    if (from.x, from.y, from.width, from.height, &from.name)
        == (to.x, to.y, to.width, to.height, &to.name)
    {
        return (x, y, w, h);
    }
    let w = w.min(to.width);
    let h = h.min(to.height);
    (
        to.x + (x - from.x).clamp(0, (to.width - w) as i32),
        to.y + (y - from.y).clamp(0, (to.height - h) as i32),
        w,
        h,
    )
}

fn positioned(w: &Win, from: &MonitorInfo, to: &MonitorInfo) -> Win {
    let (x, y, width, height) = remap(rect(w), from, to);
    Win {
        monitor_id: to.id,
        x,
        y,
        width,
        height,
        ..w.clone()
    }
}

#[derive(Clone, Copy)]
enum Pass<'a> {
    Gather(&'a MonitorInfo, &'a AtomicBool),
    ExplicitRestore,
    BackgroundRestore,
    #[cfg(target_os = "linux")]
    Shutdown(Instant),
    #[cfg(all(target_os = "linux", feature = "dock-guardian"))]
    Rescue(Duration, guardian::Screens),
}

struct Session {
    // Installed once, before the first real scan. Pure placement tests can
    // supply their own window list and placement function without opening X.
    desktop: Option<Arc<LayoutConnection>>,
    #[cfg(all(target_os = "linux", feature = "dock-guardian"))]
    worker: Option<guardian::Handle>,
    #[cfg(all(target_os = "linux", feature = "dock-guardian"))]
    authority: Option<Arc<guardian::Authority>>,
    owner: String,
    target: String,
    id: u32,
    original_focus: Option<u32>,
    saved: HashMap<u32, Saved>,
    disconnected: Option<Instant>,
    recovering: bool,
    failed: usize,
}

impl Session {
    fn new(owner: &str, target: &MonitorInfo) -> Self {
        Self {
            desktop: None,
            #[cfg(all(target_os = "linux", feature = "dock-guardian"))]
            worker: None,
            #[cfg(all(target_os = "linux", feature = "dock-guardian"))]
            authority: None,
            owner: owner.into(),
            target: target.name.clone(),
            id: target.id,
            original_focus: None,
            saved: HashMap::new(),
            disconnected: None,
            recovering: false,
            failed: 0,
        }
    }

    fn count(&self) -> usize {
        #[cfg(all(target_os = "linux", feature = "dock-guardian"))]
        if let Some(worker) = &self.worker {
            return worker.report.saved;
        }
        self.saved.len()
    }

    fn lost(&mut self) -> bool {
        #[cfg(all(target_os = "linux", feature = "dock-guardian"))]
        if self.worker.as_mut().is_some_and(guardian::Handle::lost) {
            self.recovering = true;
            self.failed = self.count();
            return true;
        }
        false
    }

    fn drive(&mut self, monitors: &[MonitorInfo], pass: Pass<'_>) -> Result<()> {
        #[cfg(all(target_os = "linux", feature = "dock-guardian"))]
        if let Some(worker) = &mut self.worker {
            let result = worker.request(pass);
            self.failed = worker.report.failed;
            if result.is_err() {
                self.recovering = true;
                self.failed = worker.report.saved;
            }
            return result;
        }
        self.reconcile(monitors, pass)
    }

    fn reconcile(&mut self, monitors: &[MonitorInfo], pass: Pass<'_>) -> Result<()> {
        let desktop = self.desktop.clone().context("missing layout connection")?;
        let mut windows = desktop.windows(monitors)?;
        // Retire destroyed windows before selecting events on any new window.
        // A replacement reusing the same XID must never inherit a snapshot.
        for id in self.saved.keys().copied().collect::<Vec<_>>() {
            if !desktop.tracked(id)? {
                self.saved.remove(&id);
                if self.original_focus == Some(id) {
                    self.original_focus = None;
                }
            }
        }
        #[cfg(all(target_os = "linux", feature = "dock-guardian"))]
        if matches!(pass, Pass::Rescue(..)) {
            // Do not undo subsequent edits or move a window just because it
            // was present in the snapshot. Refuse changed or missing outputs.
            windows.retain(|w| self.saved.get(&w.id).is_some_and(|s| {
                monitors.contains(&s.source) && s.receipt.as_ref().is_some_and(|dest| {
                    w.monitor_id == dest.monitor_id && unchanged(w, dest)
                })
            }));
        }
        #[cfg(all(target_os = "linux", feature = "dock-guardian"))]
        let authority = self.authority.clone();
        let authorized = || -> Result<()> {
            #[cfg(all(target_os = "linux", feature = "dock-guardian"))]
            if let Some(authority) = &authority {
                authority.check(pass)?;
            }
            Ok(())
        };
        let place = |w: &Win, dest: &Win, normal: &mut Option<Rect>, to: &MonitorInfo, restore| {
            // Finish the current WM transition, but don't start another gather
            // after shutdown begins or another move after the rescue deadline.
            match pass {
                Pass::Gather(_, stopping) => ensure!(!stopping.load(Ordering::Acquire), "stopping"),
                #[cfg(target_os = "linux")]
                Pass::Shutdown(deadline) => ensure!(Instant::now() < deadline, "recovery timed out"),
                #[cfg(all(target_os = "linux", feature = "dock-guardian"))]
                Pass::Rescue(_, screens) => {
                    ensure!(screens(&desktop)? == monitors, "screen layout changed");
                    let current = desktop.windows(monitors)?.into_iter().find(|c| c.id == w.id);
                    ensure!(current.is_some_and(|c| same_client(&c, w) && unchanged(&c, w)), "client changed");
                }
                _ => {}
            }
            authorized()?;
            place_window(&desktop, w, dest, normal, to, restore)
        };
        if let Pass::Gather(target, _) = pass {
            let mut new_ids = HashSet::new();
            for w in &windows {
                if !self.saved.contains_key(&w.id)
                    && monitors.iter().any(|m| m.id == w.monitor_id && usable(m))
                {
                    desktop.track(w.id)?;
                    new_ids.insert(w.id);
                }
            }
            if !new_ids.is_empty() {
                // Only trust geometry read *after* selecting events. Clients
                // created during this scan are enrolled on the next pass.
                windows = desktop.windows(monitors)?;
                windows.retain(|w| self.saved.contains_key(&w.id) || new_ids.contains(&w.id));
            }
            self.gather(monitors, &windows, target, place);
        } else if let Some(id) = self.restore(monitors, &windows, place) {
            // Explicit exit only. Never activate a bare XID after a slow restore.
            if matches!(pass, Pass::ExplicitRestore) && authorized().is_ok() {
                if let Some(w) = windows.iter().find(|w| w.id == id) {
                    let _ = desktop.focus(w);
                }
            }
        }
        Ok(())
    }

    fn retire_unlisted(&mut self, windows: &[Win]) {
        // A live X connection can distinguish a temporarily filtered client
        // from a closed one. Without it, only the supplied list is authoritative.
        if self.desktop.is_none() {
            let live: HashMap<_, _> = windows.iter().map(|w| (w.id, w)).collect();
            self.saved.retain(|id, s| live.get(id).is_some_and(|w| same_client(&s.window, w)));
        }
        self.original_focus = self.original_focus.filter(|id| self.saved.contains_key(id));
    }

    fn gather(
        &mut self,
        monitors: &[MonitorInfo],
        windows: &[Win],
        target: &MonitorInfo,
        place: impl Fn(&Win, &Win, &mut Option<Rect>, &MonitorInfo, bool) -> Result<()>,
    ) {
        self.failed = 0;
        self.retire_unlisted(windows);
        // Snapshot the whole batch before touching a parent or one of its dialogs.
        for w in windows {
            let Some(source) = monitors.iter().find(|m| m.id == w.monitor_id && usable(m)) else {
                continue;
            };
            self.saved.entry(w.id).or_insert_with(|| Saved {
                window: w.clone(),
                source: source.clone(),
                normal: None,
                attempts: 0,
                #[cfg(all(target_os = "linux", feature = "dock-guardian"))]
                receipt: None,
            });
        }
        for w in windows.iter().rev() {
            let Some(saved) = self.saved.get_mut(&w.id) else {
                continue;
            };
            #[cfg(all(target_os = "linux", feature = "dock-guardian"))]
            if saved.receipt.as_ref().is_some_and(|dest| !unchanged(dest, w) || !same_client(dest, w)) {
                saved.receipt = None;
            }
            if !same_client(&saved.window, w) {
                self.failed += 1;
                continue;
            }
            if w.monitor_id == target.id {
                saved.attempts = 0;
                continue;
            }
            // Do not fight a WM indefinitely if an application refuses to move.
            if saved.attempts >= 3 {
                self.failed += 1;
                continue;
            }
            saved.attempts += 1;
            let Some(source) = monitors.iter().find(|m| m.id == w.monitor_id && usable(m)) else {
                self.failed += 1;
                continue;
            };
            let dest = positioned(w, source, target);
            if place(w, &dest, &mut saved.normal, target, false).is_err() {
                self.failed += 1;
            } else {
                #[cfg(all(target_os = "linux", feature = "dock-guardian"))]
                if source == &saved.source && unchanged(w, &saved.window) {
                    saved.receipt = Some(dest);
                }
            }
            if !saved.window.is_maximized {
                saved.normal = None;
            }
        }
    }

    fn restore(
        &mut self,
        monitors: &[MonitorInfo],
        windows: &[Win],
        place: impl Fn(&Win, &Win, &mut Option<Rect>, &MonitorInfo, bool) -> Result<()>,
    ) -> Option<u32> {
        self.recovering = true;
        let mut focus = None;
        // Closed windows are gone. Never guess by title, app class or display index.
        self.retire_unlisted(windows);
        for w in windows.iter().rev() {
            let Some(saved) = self.saved.get(&w.id) else {
                continue;
            };
            if !same_client(w, &saved.window) {
                continue;
            }
            let Some(to) = monitors
                .iter()
                .find(|m| m.name == saved.source.name && usable(m))
            else {
                // Keep the snapshot for an explicit retry after reconnecting the display.
                continue;
            };
            let wanted = positioned(&saved.window, &saved.source, to);
            let mut normal = saved.normal.map(|r| remap(r, &saved.source, to));
            if (unchanged(w, &wanted) && normal.is_none())
                || place(w, &wanted, &mut normal, to, true).is_ok()
            {
                if Some(w.id) == self.original_focus && !wanted.is_minimized && !w.is_active {
                    focus = Some(w.id);
                }
                self.saved.remove(&w.id);
            }
        }
        self.failed = self.saved.len();
        focus
    }

    fn should_restore(&mut self, connected: bool, now: Instant, monitors: &[MonitorInfo]) -> bool {
        if !monitors
            .iter()
            .any(|m| m.name == self.target && m.id == self.id && usable(m))
        {
            return true;
        }
        if connected {
            self.disconnected = None;
            return false;
        }
        now.duration_since(*self.disconnected.get_or_insert(now)) >= GRACE
    }
}

// A short reconnect or a stream quality change must not destroy the snapshot.
// Track the initiating tab's stream, not the last viewer of any monitor.
struct Stream {
    count: usize,
    seen: Instant,
}
type Views = Arc<Mutex<HashMap<(String, u32), Stream>>>;
pub struct View(Views, (String, u32));
impl View {
    pub fn pong(&self) {
        if let Some(stream) = self.0.lock().get_mut(&self.1) {
            stream.seen = Instant::now();
        }
    }
}
impl Drop for View {
    fn drop(&mut self) {
        let mut views = self.0.lock();
        if let Some(stream) = views.get_mut(&self.1) {
            stream.count -= 1;
            if stream.count == 0 {
                views.remove(&self.1);
            }
        }
    }
}

#[derive(Default)]
pub struct Layouts {
    views: Views,
    session: Mutex<Option<Session>>,
    stopping: AtomicBool,
    #[cfg(all(target_os = "linux", feature = "dock-guardian"))]
    fence: guardian::Fence,
}

impl Layouts {
    // Install both handlers before accepting requests. Pending WebSockets must
    // not delay a last attempt to restore while this X connection is still live.
    #[cfg(target_os = "linux")]
    pub async fn serve_until_shutdown(
        self: &Arc<Self>,
        capture: Arc<dyn CaptureBackend>,
        serve: impl std::future::Future<Output = std::io::Result<()>>,
    ) -> Result<()> {
        use tokio::signal::unix::{signal, SignalKind};
        let mut term = signal(SignalKind::terminate())?;
        let mut interrupt = signal(SignalKind::interrupt())?;
        let result = tokio::select! {
            _ = term.recv() => Ok(()),
            _ = interrupt.recv() => Ok(()),
            result = serve => result,
        };

        // Fence the cage, in-flight API requests and the periodic worker before
        // taking the session. Never reopen the display or replay IDs on startup.
        self.stopping.store(true, Ordering::Release);
        #[cfg(all(target_os = "linux", feature = "dock-guardian"))]
        self.fence.close();
        let deadline = Instant::now() + Duration::from_secs(5);
        let layouts = self.clone();
        let (tx, rx) = tokio::sync::oneshot::channel();
        // A stuck X server must not make Tokio wait for this blocking job on
        // runtime drop. Only this final pass runs on a dedicated thread.
        std::thread::Builder::new().name("layout-exit".into()).spawn(move || {
            let _ = tx.send(layouts.restore_on_exit(capture.as_ref(), deadline));
        })?;
        tokio::select! {
            outcome = rx => match outcome {
                Ok(Ok(0)) => {},
                Ok(Ok(n)) => tracing::warn!(remaining = n, "unrestored window records lost at shutdown"),
                Ok(Err(e)) => tracing::warn!("layout recovery failed at shutdown: {e}"),
                Err(_) => tracing::warn!("layout recovery worker stopped unexpectedly"),
            },
            _ = tokio::time::sleep_until(deadline.into()) => tracing::warn!("layout recovery timed out at shutdown"),
        }
        Ok(result?)
    }

    #[cfg(target_os = "linux")]
    fn restore_on_exit(&self, capture: &dyn CaptureBackend, deadline: Instant) -> Result<usize> {
        let session = self.session.try_lock_until(deadline).context("layout busy at shutdown")?.take();
        let Some(mut session) = session else {
            return Ok(0);
        };
        let monitors = if GUARDED { Vec::new() } else { capture.list_monitors()? };
        session.drive(&monitors, Pass::Shutdown(deadline))?;
        Ok(session.count())
    }

    pub fn watch(&self, tab: String, monitor: u32) -> View {
        let key = (tab, monitor);
        let mut views = self.views.lock();
        let now = Instant::now();
        let stream = views.entry(key.clone()).or_insert(Stream {
            count: 0,
            seen: now,
        });
        stream.count += 1;
        stream.seen = now;
        View(self.views.clone(), key)
    }

    fn connected(&self, tab: &str, monitor: u32) -> bool {
        // TCP may stay half-open after a network loss, even during a blocked
        // frame write. Three missed five-second WebSocket pongs expire the view.
        self.views
            .lock()
            .get(&(tab.into(), monitor))
            .is_some_and(|s| s.seen.elapsed() < GRACE)
    }

    fn can_restore(&self, s: &Session, tab: &str) -> bool {
        // An owner whose output disappeared may already be on a fallback
        // stream. Only offer takeover if the entire view has gone away.
        tab == s.owner
            || (s.recovering
                && !self
                    .views
                    .lock()
                    .iter()
                    .any(|((id, _), stream)| *id == s.owner && stream.seen.elapsed() < GRACE))
    }

    pub fn active(&self) -> bool {
        self.stopping.load(Ordering::Acquire) || self.session.try_lock().is_none_or(|s| s.is_some())
    }

    pub fn manual_move(&self, op: impl FnOnce() -> Result<()>) -> Result<()> {
        let session = self.session.lock();
        ensure!(!self.stopping.load(Ordering::Acquire), "服务正在停止");
        ensure!(session.is_none(), "请先恢复多屏布局");
        #[cfg(all(target_os = "linux", feature = "dock-guardian"))]
        let _lease = guardian::lease()?;
        op()
    }

    // Calls holding the layout mutex run on the blocking pool, never on a WS task.
    pub fn status(&self, tab: &str) -> Value {
        let mut guard = self.session.lock();
        let Some(s) = guard.as_mut() else {
            return json!({"mode": "multi", "guarded": GUARDED});
        };
        let lost = s.lost();
        let remaining: BTreeSet<_> = s
            .saved
            .values()
            .filter(|_| s.recovering)
            .map(|w| &w.source.name)
            .collect();
        #[cfg(all(target_os = "linux", feature = "dock-guardian"))]
        let remaining = s.worker.as_ref().filter(|_| s.recovering)
            .map_or(remaining, |w| w.report.sources.iter().collect());
        json!({"mode": if s.recovering {"pending"} else {"single"}, "remaining_screens": remaining,
            "guarded": GUARDED, "recovery_lost": lost,
            "target": s.target, "monitor_id": s.id, "saved": s.count(), "failed": s.failed,
            "owner": self.can_restore(s, tab)})
    }

    pub fn change(&self, tab: &str, action: Action, capture: &dyn CaptureBackend) -> Result<Value> {
        let mut guard = self.session.lock();
        ensure!(!self.stopping.load(Ordering::Acquire), "服务正在停止");
        ensure!(!tab.is_empty(), "缺少当前视图");
        match action {
            Action::Gather { monitor_id, name } => {
                ensure!(guard.is_none(), "已有单屏布局，请先恢复");
                ensure!(self.connected(tab, monitor_id), "请先连接目标屏幕");
                let monitors = capture.list_monitors()?;
                let target = monitors
                    .iter()
                    .find(|m| m.id == monitor_id && m.name == name && usable(m))
                    .ok_or_else(|| anyhow::anyhow!("屏幕布局已改变，请刷新"))?;
                let mut session = Session::new(tab, target);
                #[cfg(all(target_os = "linux", feature = "dock-guardian"))]
                { session.worker = Some(guardian::Handle::start(target, &self.fence)?); }
                #[cfg(not(all(target_os = "linux", feature = "dock-guardian")))]
                { session.desktop = Some(Arc::new(LayoutConnection::open()?)); }
                if let Err(error) = session.drive(&monitors, Pass::Gather(target, &self.stopping)) {
                    // A lost reply can follow a partial move. Block new gathers
                    // until the owner has acknowledged the loss or restored.
                    if GUARDED { *guard = Some(session); }
                    return Err(error);
                }
                session.original_focus = session
                    .saved
                    .values()
                    .find(|s| s.window.is_active)
                    .map(|s| s.window.id);
                *guard = Some(session);
            }
            Action::Restore | Action::Forget => {
                let s = guard
                    .as_mut()
                    .ok_or_else(|| anyhow::anyhow!("当前已是多屏模式"))?;
                ensure!(self.can_restore(s, tab), "请在发起单屏模式的视图中恢复");
                if matches!(action, Action::Forget) {
                    ensure!(s.recovering, "请先尝试恢复");
                    *guard = None;
                } else {
                    // A failed query (e.g. a lost X connection) must leave a
                    // retryable/discardable session, never resume gathering.
                    s.recovering = true;
                    s.failed = s.count();
                    ensure!(!s.lost(), "恢复连接已丢失，无法安全重试");
                    let monitors = if GUARDED { Vec::new() } else { capture.list_monitors()? };
                    s.drive(&monitors, Pass::ExplicitRestore)?;
                    if s.count() == 0 {
                        *guard = None;
                    }
                }
            }
        }
        drop(guard);
        Ok(self.status(tab))
    }

    pub fn tick(&self, capture: &dyn CaptureBackend) -> Result<()> {
        let Some(mut guard) = self.session.try_lock() else {
            return Ok(());
        };
        let Some(s) = guard.as_mut() else {
            return Ok(());
        };
        if s.lost() || s.recovering || self.stopping.load(Ordering::Acquire) {
            return Ok(());
        }
        let monitors = capture.list_monitors()?;
        let connected = self.connected(&s.owner, s.id);
        if s.should_restore(connected, Instant::now(), &monitors) {
            s.recovering = true;
            s.failed = s.count();
            s.drive(&monitors, Pass::BackgroundRestore)?;
            if s.count() == 0 {
                *guard = None;
            }
        } else if connected {
            let target = monitors
                .iter()
                .find(|m| m.id == s.id && m.name == s.target)
                .unwrap();
            s.drive(&monitors, Pass::Gather(target, &self.stopping))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    // No display connection in these tests. Record the actual placements the
    // controller requests, including underlying normal bounds and state.
    thread_local! {
        static MOVES: RefCell<Vec<(Win, Option<Rect>)>> = const { RefCell::new(Vec::new()) };
    }
    fn take() -> Vec<(Win, Option<Rect>)> {
        MOVES.with(|m| m.take())
    }

    fn record(
        w: &Win,
        to: &Win,
        normal: &mut Option<Rect>,
        _: &MonitorInfo,
        restore: bool,
    ) -> Result<()> {
        if !restore && w.is_maximized {
            *normal = Some((1400, 120, 640, 400));
        }
        MOVES.with(|m| m.borrow_mut().push((to.clone(), *normal)));
        Ok(())
    }
    fn reject(_: &Win, _: &Win, _: &mut Option<Rect>, _: &MonitorInfo, _: bool) -> Result<()> {
        anyhow::bail!("mock WM refused")
    }

    fn monitors() -> Vec<MonitorInfo> {
        ["DP-0", "DP-4"]
            .iter()
            .enumerate()
            .map(|(i, name)| MonitorInfo {
                id: i as u32,
                name: name.to_string(),
                x: i as i32 * 1280,
                y: 0,
                width: 1280,
                height: 720,
                is_primary: i == 0,
                is_virtual: false,
                scale_milli: 1000,
                refresh_hz: 60,
            })
            .collect()
    }
    fn win(id: u32) -> Win {
        Win {
            id,
            id_hex: format!("0x{id:x}"),
            pid: Some(id),
            app_class: "Browser".into(),
            title: "One".into(),
            x: 1350,
            y: 80,
            width: 870,
            height: 500,
            monitor_id: 1,
            is_active: false,
            is_minimized: false,
            is_maximized: false,
            maximized_x: false,
            maximized_y: false,
            fullscreen: false,
            is_dialog: false,
            desktop: Some(3),
        }
    }

    #[test]
    fn snapshots_once_and_preserves_new_windows_and_states() {
        let mons = monitors();
        let mut session = Session::new("owner", &mons[0]);
        let original = Win {
            is_maximized: true,
            maximized_x: true,
            fullscreen: true,
            ..win(1)
        };
        let mut kept = Win {
            monitor_id: 0,
            x: 20,
            is_active: true,
            ..win(2)
        };
        session.gather(&mons, &[original.clone(), kept.clone()], &mons[0], record);
        session.original_focus = Some(kept.id);
        kept.is_active = false;
        let moves = take();
        assert_eq!(moves.len(), 1);
        assert_eq!(moves[0].0.x, 70);
        let mut moved = moves[0].0.clone();
        moved.title = "different tab".into();
        moved.x = 312;
        moved.fullscreen = false;
        moved.desktop = Some(2);
        let late = Win {
            is_minimized: true,
            ..win(3)
        };
        session.gather(
            &mons,
            &[moved.clone(), late.clone(), kept.clone()],
            &mons[0],
            record,
        );
        let mut new_window = take().pop().unwrap().0;
        assert!(new_window.is_minimized);
        new_window.is_minimized = false;
        assert_eq!(
            session.restore(&mons, &[moved, new_window, kept], record),
            Some(2)
        );
        let restored = take();
        assert_eq!(restored.len(), 2);
        assert!(unchanged(&restored[0].0, &late));
        assert!(unchanged(&restored[1].0, &original));
        assert_eq!(restored[1].1, Some((1400, 120, 640, 400)));
        assert!(session.saved.is_empty());
    }

    #[test]
    fn missing_connector_failed_restore_and_reused_ids() {
        let mut mons = monitors();
        let mut session = Session::new("owner", &mons[0]);
        session.gather(&mons, &[win(4), win(5), win(6)], &mons[0], record);
        let _ = take();
        let live = [
            Win {
                monitor_id: 0,
                x: 70,
                ..win(4)
            },
            Win {
                pid: Some(100),
                ..win(5)
            },
        ];
        session.restore(&mons[..1], &live, record);
        assert!(take().is_empty());
        assert_eq!(session.failed, 1); // window 5 replaced; 6 closed
        mons[1].id = 9;
        mons[1].x = 2100;
        mons[1].width = 600;
        session.restore(&mons, &live, reject);
        assert_eq!(session.saved.len(), 1);
        session.restore(&mons, &live, record);
        let restored = take().pop().unwrap().0;
        assert_eq!(
            (restored.monitor_id, restored.x, restored.width),
            (9, 2100, 600)
        );
        assert!(session.saved.is_empty());
    }

    #[test]
    fn ignores_virtual_windows_and_retires_closed_ids_before_reuse() {
        let mut mons = monitors();
        mons.push(MonitorInfo {
            id: 100,
            is_virtual: true,
            ..mons[0].clone()
        });
        let mut session = Session::new("owner", &mons[0]);
        let virtual_win = Win {
            monitor_id: 100,
            ..win(2)
        };
        session.gather(&mons, &[win(1), virtual_win.clone()], &mons[0], record);
        assert_eq!(take().len(), 1);
        assert_eq!(session.saved.len(), 1);
        session.gather(&mons, &[virtual_win], &mons[0], record);
        assert!(session.saved.is_empty());
        // The same application may reuse an XID after an observed close.
        let replacement = Win { x: 1420, ..win(1) };
        session.gather(&mons, &[replacement], &mons[0], record);
        let moved = take().pop().unwrap().0;
        mons[1].height = 1;
        session.restore(&mons, std::slice::from_ref(&moved), record);
        assert_eq!(session.failed, 1);
        assert!(take().is_empty());
        mons[1].height = 720;
        session.restore(&mons, &[moved], record);
        assert_eq!(take().pop().unwrap().0.x, 1420);
    }

    #[test]
    fn lost_network_expires_even_if_socket_is_still_open() {
        let views = Layouts::default();
        let owner = views.watch("owner".into(), 1);
        let _other = views.watch("other".into(), 1);
        let mut session = Session::new("owner", &monitors()[1]);
        session.recovering = true;
        *views.session.lock() = Some(session);
        assert_eq!(views.status("other")["owner"], false);
        views.views.lock().get_mut(&owner.1).unwrap().seen -= GRACE;
        assert!(!views.connected("owner", 1));
        assert_eq!(views.status("other")["owner"], true);
        let fallback = views.watch("owner".into(), 0);
        assert_eq!(views.status("other")["owner"], false);
        drop(fallback);
        owner.pong();
        assert!(views.connected("owner", 1));
        assert_eq!(views.status("other")["owner"], false);
    }

    #[test]
    fn reconnect_grace_is_per_view_and_missing_target_exits_immediately() {
        let views = Layouts::default();
        let mons = monitors();
        let mut session = Session::new("A", &mons[1]);
        let t = Instant::now();
        let first = views.watch("A".into(), 1);
        let second = views.watch("A".into(), 1);
        let _other = views.watch("B".into(), 1);
        drop(first);
        assert!(views.connected("A", 1));
        drop(second);
        assert!(!views.connected("A", 1));
        assert!(!session.should_restore(false, t, &mons));
        assert!(!session.should_restore(true, t + Duration::from_secs(10), &mons));
        assert!(!session.should_restore(false, t + GRACE, &mons));
        assert!(session.should_restore(false, t + GRACE * 2, &mons));
        assert!(session.should_restore(true, t, &mons[..1]));
        *views.session.lock() = Some(session);
        assert_eq!(views.status("B")["owner"], false);
        assert!(views.manual_move(|| panic!("must not move")).is_err());
    }
}
