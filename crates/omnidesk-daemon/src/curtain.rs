use omnidesk_core::{MonitorInfo, PluginTelemetryNode};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    process::Stdio,
    sync::{atomic::Ordering, Arc},
    time::{Duration, Instant},
};
use tokio::{process::Command, sync::Mutex, time::timeout};

pub const ID: &str = "privacy.physical_curtain";

#[path = "curtain_journal.rs"]
mod journal;

// Preserve the decimal reported by RandR, not a rounded percentage or a guessed 1.0.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Output {
    crtc: u32,
    brightness: String,
    edid: Option<String>,
}
type Snapshot = BTreeMap<String, Output>;

fn level(raw: &str) -> Option<String> {
    let (whole, fraction) = raw.split_once('.').unwrap_or((raw, "0"));
    if fraction.is_empty() || fraction.len() > 6 || !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let digits = fraction.trim_end_matches('0');
    match (whole, digits) {
        ("0", "") => Some("0.0".into()),
        ("0", _) => Some(format!("0.{digits}")),
        ("1", "") => Some("1.0".into()),
        _ => None,
    }
}

// A monitor name is not necessarily an active RandR output. Refuse ambiguous names,
// disabled outputs, clones sharing a LUT, and (on first capture) non-neutral gamma.
fn read_output(text: &str, name: &str, initial: bool) -> Option<Output> {
    let mut matching = false;
    let mut found = false;
    let mut crtc = None;
    let mut brightness = None;
    let mut gamma = None;
    for line in text.lines() {
        if !line.starts_with(char::is_whitespace) {
            let mut fields = line.split_whitespace();
            matching = fields.next() == Some(name);
            if matching {
                if found || fields.next() != Some("connected") {
                    return None;
                }
                found = true;
            }
        } else if matching {
            let line = line.trim();
            if let Some(value) = line.strip_prefix("Brightness:") {
                if brightness.replace(level(value.trim())?).is_some() {
                    return None;
                }
            } else if let Some(value) = line.strip_prefix("CRTC:") {
                if crtc.replace(value.trim().parse::<u32>().ok()?).is_some() {
                    return None;
                }
            } else if let Some(value) = line.strip_prefix("Gamma:") {
                if gamma.replace(value.trim()).is_some() {
                    return None;
                }
            }
        }
    }
    let crtc = crtc?;
    let brightness = brightness?;
    if initial && gamma? != "1.0:1.0:1.0" {
        return None;
    }
    if text
        .lines()
        .filter_map(|line| {
            line.trim()
                .strip_prefix("CRTC:")?
                .trim()
                .parse::<u32>()
                .ok()
        })
        .filter(|&n| n == crtc)
        .count()
        != 1
    {
        return None;
    }
    Some(Output {
        crtc,
        brightness,
        edid: journal::edid(text, name),
    })
}

#[derive(Default)]
struct State {
    // Keep every potentially changed output until restoration is confirmed.
    restore: Snapshot,
    restored: bool,
    brightness: Option<u8>,
    error: Option<&'static str>,
    journal: Option<journal::Journal>,
    blocked: bool,
    stopping: bool,
}

pub struct Curtain {
    node: Arc<PluginTelemetryNode>,
    state: Mutex<State>,
    executable: Option<PathBuf>,
    limit: Duration,
}

impl Curtain {
    pub fn new(node: Arc<PluginTelemetryNode>) -> Self {
        Self {
            node,
            state: Mutex::default(),
            executable: cfg!(target_os = "linux").then(|| "xrandr".into()),
            limit: Duration::from_secs(2),
        }
    }

    fn report(&self, s: &State) -> Value {
        json!({"id": ID, "plugin_id": ID, "ok": s.error.is_none(),
            "enabled": self.node.enabled.load(Ordering::Acquire),
            "brightness": s.brightness, "error": s.error,
            "restored": s.restored,
            "restore_needed": s.blocked || !s.restore.is_empty()})
    }

    // Before accepting clients. A failed journal must not silently select RAM mode.
    async fn recover(&self, opened: std::io::Result<journal::Journal>) -> Value {
        let mut s = self.state.lock().await;
        self.node.enabled.store(false, Ordering::Release);
        match opened.and_then(|j| Ok((j.load()?, j))) {
            Ok((saved, journal)) => {
                s.journal = Some(journal);
                s.restore = saved;
                if s.restore.is_empty() {
                    return self.report(&s);
                }
                s.error = Some("restore_pending");
            }
            Err(_) => {
                s.blocked = true;
                s.error = Some("journal_unavailable");
                return self.report(&s);
            }
        }
        drop(s);
        self.sync(Some(false), || (false, vec![])).await
    }

    #[cfg(target_os = "linux")]
    pub async fn recover_if_configured(&self) {
        if let Some(dir) = std::env::var_os("OMNIDESK_CURTAIN_RECOVERY_DIR") {
            let opened =
                journal::Journal::after_writer(|| journal::Journal::configured(dir.clone().into()))
                    .await;
            let result = self.recover(opened).await;
            if result["ok"] != true {
                tracing::warn!(error = %result["error"], "curtain recovery not confirmed");
            }
        }
    }

    pub async fn status(&self) -> Value {
        let mut state = self.state.lock().await;
        self.checked_status(&mut state).await
    }

    async fn checked_status(&self, state: &mut State) -> Value {
        // An external change can invalidate a previous success. Status never writes outputs.
        if !state.restore.is_empty()
            && state.error.is_none()
            && self.verify(&state.restore, true).await.is_err()
        {
            state.brightness = None;
            state.error = Some("unverified");
            self.node.enabled.store(false, Ordering::Release);
            self.node.record_err();
        }
        self.report(state)
    }

    // Sample viewers after serialization: an older disconnect must not undo a reconnect.
    #[cfg(target_os = "linux")]
    pub async fn shutdown(&self) -> Value {
        // Fence queued toggles under the same lock that serializes RandR writes.
        self.state.lock().await.stopping = true;
        self.sync(Some(false), || (false, vec![])).await
    }

    pub async fn sync(
        &self,
        request: Option<bool>,
        current: impl FnOnce() -> (bool, Vec<MonitorInfo>),
    ) -> Value {
        let mut s = self.state.lock().await;
        if s.blocked {
            return self.report(&s);
        }
        if s.stopping && request != Some(false) {
            return self.report(&s);
        }
        let (viewing, monitors) = current();
        let enabled = request.unwrap_or_else(|| self.node.enabled.load(Ordering::Acquire));
        let dim = enabled && viewing;
        let mut names: Vec<_> = monitors
            .into_iter()
            .filter(|m| !m.is_virtual && m.id < 100)
            .map(|m| m.name)
            .collect();
        names.sort();
        names.dedup();
        if request.is_none()
            && ((dim && s.brightness == Some(0) && s.restore.keys().eq(names.iter()))
                || (!dim && s.restore.is_empty()))
        {
            // Same names do not prove the outputs are still dim after reconnect.
            return self.checked_status(&mut s).await;
        }
        let started = Instant::now();
        s.restored = false;
        s.brightness = None;
        let result = if request == Some(true) && !viewing {
            Err("no_viewer")
        } else if !dim && s.restore.is_empty() {
            // Already disabled: no output has been checked, so don't claim restoration.
            self.node.enabled.store(false, Ordering::Release);
            s.error = None;
            return self.report(&s);
        } else if self.executable.is_none() {
            Err("unsupported")
        } else if dim && (names.is_empty() || names.iter().any(|n| n.trim().is_empty())) {
            Err("no_outputs")
        } else if dim && s.error.is_some() && !s.restore.is_empty() {
            Err("restore_pending")
        } else if dim {
            self.dim(&mut s, &names).await
        } else {
            self.restore(&s).await
        };
        match result {
            Ok(()) => {
                if !dim {
                    s.restored = true;
                    // Maintain the legacy scalar only when it accurately describes every output.
                    if s.restore.values().all(|v| v.brightness == "1.0") {
                        s.brightness = Some(1);
                    }
                    s.restore.clear();
                } else {
                    s.brightness = Some(0);
                }
                s.error = None;
                self.node.enabled.store(enabled, Ordering::Release);
                self.node.record_ok(started.elapsed().as_micros() as u64);
            }
            Err(reason) => {
                // A failed multi-output command may still have changed some outputs.
                s.brightness = None;
                s.error = Some(reason);
                self.node.enabled.store(false, Ordering::Release);
                self.node.record_err();
            }
        }
        self.report(&s)
    }

    async fn run(&self, args: &[&str]) -> Result<String, &'static str> {
        self.write_outputs(args, None).await
    }

    async fn write_outputs(
        &self,
        args: &[&str],
        journal: Option<&journal::Journal>,
    ) -> Result<String, &'static str> {
        let mut cmd = Command::new(self.executable.as_ref().ok_or("unsupported")?);
        // A surviving writer retains the same advisory lock until it exits.
        let input = match journal {
            Some(j) => Stdio::from(j.lock.try_clone().map_err(|_| "journal_unavailable")?),
            None => Stdio::null(),
        };
        cmd.args(args)
            .env("LC_ALL", "C")
            .stdin(input)
            .kill_on_drop(true);
        let out = timeout(self.limit, cmd.output())
            .await
            .map_err(|_| "timeout")?
            .map_err(|_| "unavailable")?;
        if !out.status.success() || !out.stderr.is_empty() {
            return Err("command_failed");
        }
        String::from_utf8(out.stdout).map_err(|_| "unverified")
    }

    async fn dim(&self, state: &mut State, names: &[String]) -> Result<(), &'static str> {
        let saved = &mut state.restore;
        let before = self.run(&["--verbose"]).await?;
        let mut next = saved.clone();
        if saved.keys().any(|n| !names.contains(n)) {
            return Err("topology_changed");
        }
        for name in names {
            let mut v = read_output(&before, name, !saved.contains_key(name))
                .ok_or("snapshot_uncertain")?;
            if state.journal.is_none() {
                v.edid = None;
            }
            if let Some(original) = saved.get(name) {
                if original.crtc != v.crtc || (state.journal.is_some() && original.edid != v.edid) {
                    return Err("topology_changed");
                }
            } else {
                next.insert(name.clone(), v);
            }
        }
        // Commit the complete pre-image before a command that could partly succeed.
        if let Some(j) = &state.journal {
            j.save(&next).map_err(|_| "journal_unavailable")?;
        }
        *saved = next;
        let mut args = Vec::new();
        for n in names {
            args.extend(["--output", n, "--brightness", "0.0"]);
        }
        self.write_outputs(&args, state.journal.as_ref()).await?;
        self.verify(saved, true).await
    }

    async fn restore(&self, state: &State) -> Result<(), &'static str> {
        let saved = &state.restore;
        let before = self
            .run(&["--verbose"])
            .await
            .map_err(|_| "restore_uncertain")?;
        let mut args = Vec::new();
        let mut uncertain = false;
        for (name, original) in saved {
            match read_output(&before, name, false) {
                Some(v) if v.crtc == original.crtc => {
                    if state.journal.is_some()
                        && (v.edid != original.edid
                            || (v.brightness != "0.0" && v.brightness != original.brightness))
                    {
                        return Err("restore_uncertain");
                    }
                    if v.brightness != original.brightness {
                        args.extend([
                            "--output",
                            name.as_str(),
                            "--brightness",
                            &original.brightness,
                        ]);
                    }
                }
                _ => uncertain = true,
            }
        }
        // RAM mode can still restore identifiable peers. A journal may predate
        // this process: require every saved identity before writing any output.
        if uncertain && state.journal.is_some() {
            return Err("restore_uncertain");
        }
        if !args.is_empty() {
            self.write_outputs(&args, state.journal.as_ref())
                .await
                .map_err(|_| "restore_failed")?;
        }
        if uncertain {
            return Err("restore_uncertain");
        }
        self.verify(saved, false)
            .await
            .map_err(|_| "restore_incomplete")?;
        if let Some(j) = &state.journal {
            j.clear().map_err(|_| "journal_unavailable")?;
        }
        Ok(())
    }

    async fn verify(&self, saved: &Snapshot, dim: bool) -> Result<(), &'static str> {
        let text = self.run(&["--verbose"]).await.map_err(|_| "unverified")?;
        for (name, original) in saved {
            let v = read_output(&text, name, false).ok_or("unverified")?;
            let target = if dim {
                "0.0"
            } else {
                original.brightness.as_str()
            };
            if v.crtc != original.crtc
                || v.brightness != target
                || (original.edid.is_some() && v.edid != original.edid)
            {
                return Err("unverified");
            }
        }
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use omnidesk_core::PluginKind;
    use std::sync::OnceLock;

    #[cfg(target_os = "linux")]
    mod recovery {
        include!("curtain_recovery_tests.rs");
    }

    // Compile one private helper beside the test binary. Never resolve xrandr via PATH.
    fn mock(case: &str) -> Curtain {
        static DIR: OnceLock<PathBuf> = OnceLock::new();
        let dir = DIR.get_or_init(|| {
            let dir = std::env::current_exe()
                .unwrap()
                .parent()
                .unwrap()
                .join(format!("mock-randr-{}", std::process::id()));
            std::fs::create_dir(&dir).unwrap();
            assert!(std::process::Command::new("rustc")
                .arg("--edition=2021")
                .arg(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/tests/fixtures/mock_randr.rs"
                ))
                .arg("-o")
                .arg(dir.join("mock"))
                .status()
                .unwrap()
                .success());
            dir
        });
        let path = dir.join(case);
        if case != "missing" {
            std::os::unix::fs::symlink(dir.join("mock"), &path).unwrap();
        }
        let mut c = Curtain::new(PluginTelemetryNode::new(
            ID,
            "test",
            PluginKind::VirtualDisplay,
            "",
            false,
            json!({}),
        ));
        c.executable = (case != "unsupported").then_some(path);
        if case == "hang" {
            c.limit = Duration::from_millis(100);
        }
        c
    }

    fn viewers() -> (bool, Vec<MonitorInfo>) {
        (
            true,
            ["DP-2", "DP-1", "VIRTUAL", "reserved"]
                .iter()
                .enumerate()
                .map(|(i, n)| MonitorInfo {
                    id: if i == 3 { 100 } else { i as u32 },
                    name: n.to_string(),
                    is_virtual: i == 2,
                    x: 0,
                    y: 0,
                    width: 1,
                    height: 1,
                    refresh_hz: 60,
                    scale_milli: 1000,
                    is_primary: i == 0,
                })
                .collect(),
        )
    }

    #[tokio::test]
    async fn distinct_levels_survive_repeat_enable_disconnect_and_new_cycle() {
        let c = mock("distinct");
        let path = c.executable.as_ref().unwrap();
        let values = path.with_extension("value");
        std::fs::write(&values, "0.730 0.42").unwrap();
        for _ in 0..2 {
            assert_eq!(c.sync(Some(true), viewers).await["brightness"], 0);
            assert_eq!(std::fs::read_to_string(&values).unwrap(), "0.0 0.0");
        }
        let idle = c.sync(None, || (false, vec![])).await;
        assert_eq!(idle["restored"], true);
        assert_eq!(idle["enabled"], true);
        assert!(idle["brightness"].is_null());
        assert_eq!(std::fs::read_to_string(&values).unwrap(), "0.73 0.42");
        std::fs::write(&values, "0.0 0.88").unwrap();
        assert_eq!(c.sync(None, viewers).await["brightness"], 0);
        let off = c.sync(Some(false), viewers).await;
        assert_eq!(off["restored"], true);
        assert_eq!(off["restore_needed"], false);
        assert_eq!(std::fs::read_to_string(&values).unwrap(), "0.0 0.88");
        let log = std::fs::read_to_string(path.with_extension("writes")).unwrap();
        assert_eq!(
            log.lines().nth(2),
            Some("--output DP-1 --brightness 0.73 --output DP-2 --brightness 0.42")
        );
        assert_eq!(log.lines().last(), Some("--output DP-2 --brightness 0.88"));
    }

    #[tokio::test]
    #[cfg(target_os = "linux")]
    async fn shutdown_restores_even_with_viewers_and_fences_late_enables() {
        let c = mock("shutdown");
        let values = c.executable.as_ref().unwrap().with_extension("value");
        std::fs::write(&values, "0.8 0.4").unwrap();
        assert_eq!(c.sync(Some(true), viewers).await["brightness"], 0);
        assert_eq!(c.shutdown().await["restored"], true);
        assert_eq!(c.sync(Some(true), viewers).await["enabled"], false);
        assert_eq!(std::fs::read_to_string(values).unwrap(), "0.8 0.4");
    }

    #[tokio::test]
    async fn uncertain_preflight_never_writes() {
        let c = mock("preflight");
        let path = c.executable.as_ref().unwrap();
        for fault in [
            "duplicate",
            "ambiguous",
            "missing",
            "disconnected",
            "clone",
            "gamma",
            "query",
        ] {
            std::fs::write(path.with_extension("fault"), fault).unwrap();
            let r = c.sync(Some(true), viewers).await;
            assert_eq!(r["ok"], false, "{fault}: {r}");
            assert_eq!(r["restore_needed"], false);
        }
        std::fs::write(path.with_extension("fault"), "").unwrap();
        for level in ["NaN", "inf", "-0.5", "1.01", "0.1234567", "0.5x", "1e-2"] {
            std::fs::write(path.with_extension("value"), format!("0.6 {level}")).unwrap();
            let r = c.sync(Some(true), viewers).await;
            assert_eq!(r["error"], "snapshot_uncertain", "{level}: {r}");
        }
        assert!(!path.with_extension("writes").exists());
    }

    #[tokio::test]
    async fn partial_restores_preserve_snapshot_until_all_verified() {
        for (fault, reason) in [
            ("partial_exit", "restore_failed"),
            ("partial_ok", "restore_incomplete"),
            ("missing", "restore_uncertain"),
            ("remap", "restore_uncertain"),
            ("disconnected", "restore_uncertain"),
        ] {
            let c = mock(&format!("restore_{fault}"));
            let path = c.executable.as_ref().unwrap();
            let value = path.with_extension("value");
            let control = path.with_extension("fault");
            std::fs::write(&value, "0.6 0.95").unwrap();
            assert_eq!(c.sync(Some(true), viewers).await["brightness"], 0);
            std::fs::write(&control, fault).unwrap();
            let r = c.sync(Some(false), viewers).await;
            assert_eq!(r["error"], reason, "{fault}: {r}");
            assert_eq!(r["ok"], false);
            assert_eq!(r["restored"], false);
            assert_eq!(r["restore_needed"], true);
            assert_eq!(c.node.snapshot().calls, 1);
            assert_eq!(std::fs::read_to_string(&value).unwrap(), "0.6 0.0");
            assert_eq!(
                c.sync(Some(true), viewers).await["error"],
                "restore_pending"
            );
            std::fs::write(&control, "").unwrap();
            let r = c.sync(Some(false), viewers).await;
            assert_eq!(r["restored"], true);
            assert_eq!(std::fs::read_to_string(&value).unwrap(), "0.6 0.95");
            let log = std::fs::read_to_string(path.with_extension("writes")).unwrap();
            assert_eq!(log.lines().last(), Some("--output DP-2 --brightness 0.95"));
        }
    }

    #[tokio::test]
    async fn lost_restore_confirmation_requires_fresh_readback() {
        let c = mock("lost");
        let path = c.executable.as_ref().unwrap();
        let control = path.with_extension("fault");
        std::fs::write(path.with_extension("value"), "0.23 0.57").unwrap();
        assert_eq!(c.sync(Some(true), viewers).await["brightness"], 0);
        std::fs::write(&control, "lose_readback").unwrap();
        let r = c.sync(None, || (false, vec![])).await;
        assert_eq!(r["error"], "restore_incomplete");
        assert_eq!(r["restore_needed"], true);
        assert_eq!(
            c.sync(Some(false), viewers).await["error"],
            "restore_uncertain"
        );
        std::fs::write(&control, "").unwrap();
        assert_eq!(c.sync(Some(false), viewers).await["restored"], true);
        assert_eq!(
            std::fs::read_to_string(path.with_extension("writes"))
                .unwrap()
                .lines()
                .count(),
            2
        );
    }

    #[tokio::test]
    async fn partial_dim_still_has_original_levels() {
        let c = mock("partial_dim");
        let path = c.executable.as_ref().unwrap();
        let value = path.with_extension("value");
        let control = path.with_extension("fault");
        std::fs::write(&value, "0.9 0.66").unwrap();
        std::fs::write(&control, "partial_exit").unwrap();
        let r = c.sync(Some(true), viewers).await;
        assert_eq!(r["error"], "command_failed");
        assert_eq!(r["restore_needed"], true);
        assert_eq!(std::fs::read_to_string(&value).unwrap(), "0.0 0.66");
        std::fs::write(&control, "").unwrap();
        assert_eq!(c.sync(Some(false), viewers).await["restored"], true);
        assert_eq!(std::fs::read_to_string(&value).unwrap(), "0.9 0.66");
    }

    #[tokio::test]
    async fn fresh_instance_never_invents_a_restore_target() {
        let c = mock("memory_only");
        let path = c.executable.clone().unwrap();
        assert_eq!(c.sync(Some(true), viewers).await["brightness"], 0);
        drop(c);
        let mut fresh = mock("fresh");
        fresh.executable = Some(path.clone());
        let r = fresh.sync(Some(false), viewers).await;
        assert_eq!(r["restored"], false);
        assert!(r["brightness"].is_null());
        assert_eq!(
            std::fs::read_to_string(path.with_extension("value")).unwrap(),
            "0.0 0.0"
        );
    }

    #[tokio::test]
    async fn status_detects_drift_without_reapplying() {
        let c = mock("drift");
        assert_eq!(c.sync(Some(true), viewers).await["brightness"], 0);
        let file = c.executable.as_ref().unwrap().with_extension("value");
        std::fs::write(&file, "0.5").unwrap();
        let r = c.status().await;
        assert_eq!(r["ok"], false);
        assert!(r["brightness"].is_null());
        assert_eq!(std::fs::read_to_string(file).unwrap(), "0.5");
        assert_eq!(c.sync(Some(false), viewers).await["brightness"], 1);
    }

    #[tokio::test]
    async fn server_job_uses_live_viewer_count_and_survives_caller_drop() {
        use crate::{capture_scheduler::MonitorCaptureScheduler, server::curtain_job};
        use omnidesk_core::OmniKernel;
        use omnidesk_platform::fallback::SyntheticDisplayHub;
        let kernel = OmniKernel::new(1);
        kernel.set_monitors(viewers().1);
        let sched = MonitorCaptureScheduler::new(
            kernel.clone(),
            SyntheticDisplayHub::new_with_defaults(false),
            1,
        );
        let c = Arc::new(mock("server"));
        let run = |request| curtain_job(c.clone(), kernel.clone(), sched.clone(), request);
        assert_eq!(run(Some(true)).await.unwrap()["error"], "no_viewer");
        let a = sched.acquire_viewer(0);
        let b = sched.acquire_viewer(1);
        drop(run(Some(true)));
        timeout(Duration::from_secs(2), async {
            while !c.node.snapshot().enabled {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        drop(a);
        assert_eq!(run(None).await.unwrap()["brightness"], 0);
        drop(b);
        assert_eq!(run(None).await.unwrap()["brightness"], 1);
    }

    #[tokio::test]
    async fn failures_never_confirm() {
        for (case, reason) in [
            ("unsupported", "unsupported"),
            ("missing", "unavailable"),
            ("nonzero", "command_failed"),
            ("warning", "command_failed"),
            ("hang", "timeout"),
            ("partial", "unverified"),
            ("wrong", "unverified"),
            ("bad", "unverified"),
            ("disconnected", "unverified"),
            ("query_fail", "unverified"),
        ] {
            let c = mock(case);
            let r = c.sync(Some(true), viewers).await;
            assert_eq!(r["error"], reason, "{case}: {r}");
            assert_eq!(r["ok"], false);
            assert_eq!(r["enabled"], false);
            assert!(r["brightness"].is_null());
            assert_eq!(c.node.snapshot().calls, 0);
            assert_eq!(c.node.snapshot().errors, 1);
        }
    }

    #[tokio::test]
    async fn no_viewers_or_physical_outputs() {
        let c = mock("empty");
        assert_eq!(
            c.sync(Some(true), || (false, viewers().1)).await["error"],
            "no_viewer"
        );
        assert_eq!(
            c.sync(Some(true), || (true, vec![])).await["error"],
            "no_outputs"
        );
        assert_eq!(
            c.sync(Some(true), || (true, viewers().1.split_off(2)))
                .await["error"],
            "no_outputs"
        );
        assert!(c.sync(Some(false), viewers).await["brightness"].is_null());
    }

    #[tokio::test]
    async fn confirmed_cycle_and_last_viewer_restore() {
        let c = mock("cycle");
        let on = c.sync(Some(true), viewers).await;
        assert_eq!(on["enabled"], true);
        assert_eq!(on["brightness"], 0);
        assert_eq!(c.sync(None, viewers).await, on);
        assert_eq!(c.node.snapshot().calls, 1);
        let idle = c.sync(None, || (false, vec![])).await;
        assert_eq!(idle["enabled"], true);
        assert_eq!(idle["brightness"], 1);
        assert_eq!(c.sync(None, viewers).await, on);
        let off = c.sync(Some(false), viewers).await;
        assert_eq!(off["brightness"], 1);
        assert_eq!(off["enabled"], false);
        assert_eq!(c.node.snapshot().calls, 4);
    }

    #[tokio::test]
    async fn failed_restore_is_retryable() {
        let c = mock("retry");
        assert_eq!(c.sync(Some(true), viewers).await["brightness"], 0);
        let fail = c.sync(Some(false), viewers).await;
        assert_eq!(fail["ok"], false);
        assert!(fail["brightness"].is_null());
        assert_eq!(fail["restore_needed"], true);
        assert_eq!(c.sync(Some(false), viewers).await["brightness"], 1);
    }

    #[tokio::test]
    async fn reconnect_checks_both_outputs_before_reporting_dim() {
        let c = mock("reconnect_drift");
        let path = c.executable.as_ref().unwrap();
        let value = path.with_extension("value");
        std::fs::write(&value, "0.732 0.456").unwrap();
        assert_eq!(c.sync(Some(true), viewers).await["brightness"], 0);
        std::fs::write(&value, "0.0 0.3").unwrap();
        let r = c.sync(None, viewers).await;
        assert_eq!(r["error"], "unverified", "{r}");
        assert!(r["brightness"].is_null());
        assert_eq!(r["restore_needed"], true);
        assert_eq!(std::fs::read_to_string(&value).unwrap(), "0.0 0.3");
        assert_eq!(c.sync(Some(false), viewers).await["restored"], true);
        assert_eq!(std::fs::read_to_string(value).unwrap(), "0.732 0.456");
    }

    #[tokio::test]
    async fn timeout_between_outputs_retains_exact_preimage_for_retry() {
        for dim in [true, false] {
            let mut c = mock(&format!("timeout_{dim}"));
            c.limit = Duration::from_millis(350);
            let path = c.executable.as_ref().unwrap();
            let value = path.with_extension("value");
            let control = path.with_extension("fault");
            std::fs::write(&value, "0.123456 0.987654").unwrap();
            if !dim {
                assert_eq!(c.sync(Some(true), viewers).await["brightness"], 0);
            }
            std::fs::write(&control, "gate").unwrap();
            let r = c.sync(Some(dim), viewers).await;
            assert!(path.with_extension("waiting").exists());
            assert_eq!(r["error"], if dim { "timeout" } else { "restore_failed" });
            assert_eq!(r["restore_needed"], true);
            assert_eq!(r["restored"], false);
            assert!(r["brightness"].is_null());
            assert_eq!(
                std::fs::read_to_string(&value).unwrap(),
                if dim { "0.0 0.987654" } else { "0.123456 0.0" }
            );
            std::fs::write(control, "").unwrap();
            assert_eq!(c.sync(Some(false), viewers).await["restored"], true);
            assert_eq!(std::fs::read_to_string(value).unwrap(), "0.123456 0.987654");
            let log = std::fs::read_to_string(path.with_extension("writes")).unwrap();
            assert_eq!(
                log.lines().last(),
                Some(if dim {
                    "--output DP-1 --brightness 0.123456"
                } else {
                    "--output DP-2 --brightness 0.987654"
                })
            );
        }
    }

    #[tokio::test]
    async fn queued_disconnect_then_off_cannot_recapture_partial_dim() {
        let c = mock("queued_disconnect");
        let path = c.executable.as_ref().unwrap();
        let value = path.with_extension("value");
        let fault = path.with_extension("fault");
        std::fs::write(&value, "0.52 0.79").unwrap();
        std::fs::write(&fault, "gate").unwrap();
        let (on, last, retry, _) = tokio::join!(biased;
        c.sync(Some(true), viewers),
        c.sync(None, || (false, vec![])),
        c.sync(Some(false), viewers),
        async {
            timeout(Duration::from_secs(1), async {
                while !path.with_extension("waiting").exists() {
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
            }).await.unwrap();
            assert_eq!(std::fs::read_to_string(&value).unwrap(), "0.0 0.79");
            assert!(!c.node.snapshot().enabled);
            std::fs::write(&fault, "").unwrap();
        });
        assert_eq!(on["brightness"], 0);
        assert_eq!(last["restored"], true);
        assert_eq!(retry["restore_needed"], false);
        assert_eq!(retry["enabled"], false);
        assert_eq!(c.sync(None, viewers).await["enabled"], false);
        assert_eq!(std::fs::read_to_string(value).unwrap(), "0.52 0.79");
        let log = std::fs::read_to_string(path.with_extension("writes")).unwrap();
        assert_eq!(log.lines().count(), 2);
    }

    #[tokio::test]
    async fn concurrent_off_waits_for_completion() {
        let c = mock("slow");
        let (on, off) = tokio::join!(biased;
        c.sync(Some(true),viewers),
        async {
            assert!(!c.node.snapshot().enabled);
            assert_eq!(c.node.snapshot().calls,0);
            c.sync(Some(false),viewers).await
        });
        assert_eq!(on["brightness"], 0);
        assert_eq!(off["brightness"], 1);
        assert_eq!(c.status().await, off);
    }
}
