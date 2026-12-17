//! Opt-in Linux owner for exactly one gather. The daemon keeps the view lease;
//! only this child holds the original X connection, placements and receipts.
use super::*;
use rustix::event::{poll, PollFd, PollFlags};
use rustix::process::{geteuid, getppid, pidfd_open, PidfdFlags};
use rustix::time::{clock_gettime, ClockId};
use serde::{de::DeserializeOwned, Serialize};
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::{SocketAddr, UnixDatagram, UnixStream};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::{env, fs, thread};

const ARG: &str = "--internal-dock-guardian";
const BUDGET: Duration = Duration::from_secs(5);
const LIMIT: usize = 65536;
pub(super) type Screens = fn(&LayoutConnection) -> Result<Vec<MonitorInfo>>;

pub(crate) fn requested() -> bool {
    env::args_os().nth(1).is_some_and(|a| a == ARG)
}

// Serialize guarded instances even across a rapid restart. No filesystem
// entry, accept loop or commands on this socket. Deliberately one per uid.
pub(super) fn lease() -> Result<UnixDatagram> {
    let name = format!("omnidesk.layout.{}", geteuid().as_raw());
    let addr = SocketAddr::from_abstract_name(name.as_bytes())?;
    UnixDatagram::bind_addr(&addr).context("另一个布局操作尚未结束")
}

#[derive(Serialize, Deserialize)]
enum Request {
    Prepare(MonitorInfo),
    Gather,
    Restore { explicit: bool },
    Finish(Duration), // absolute CLOCK_BOOTTIME deadline, never a fresh budget
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Report {
    pub saved: usize,
    pub failed: usize,
    pub sources: BTreeSet<String>,
    retry: bool,
}

fn now() -> Duration {
    clock_gettime(ClockId::Boottime)
        .try_into()
        .expect("monotonic time")
}

fn send(io: &mut UnixStream, value: &impl Serialize) -> Result<()> {
    let data = serde_json::to_vec(value)?;
    ensure!(data.len() <= LIMIT, "layout message too large");
    io.write_all(&(data.len() as u32).to_be_bytes())?;
    io.write_all(&data)?;
    Ok(())
}

fn receive<T: DeserializeOwned>(io: &mut UnixStream) -> Result<T> {
    let mut len = [0; 4];
    io.read_exact(&mut len)?;
    let len = u32::from_be_bytes(len) as usize;
    ensure!(len <= LIMIT, "layout message too large");
    let mut data = vec![0; len];
    io.read_exact(&mut data)?;
    Ok(serde_json::from_slice(&data)?)
}

// Dedicated stop bit: a shutdown can race a blocking gather holding the
// session mutex. This socket never carries commands. A queued byte fences
// ordinary moves without waiting for the current transaction's reply.
#[derive(Default)]
pub(super) struct Fence(Mutex<std::sync::Weak<UnixDatagram>>);

impl Fence {
    pub fn close(&self) {
        if let Some(socket) = self.0.lock().upgrade() {
            let _ = socket.send(&[1]);
        }
    }
}

pub(super) struct Authority {
    pidfd: OwnedFd,
    fence: UnixDatagram,
}

impl Authority {
    pub(super) fn check(&self, pass: Pass<'_>) -> Result<()> {
        let mut fds = [
            PollFd::new(&self.pidfd, PollFlags::IN),
            PollFd::new(&self.fence, PollFlags::IN),
        ];
        poll(&mut fds, Some(&Duration::ZERO.try_into()?))?;
        if !matches!(pass, Pass::Shutdown(_)) {
            ensure!(fds[1].revents().is_empty(), "shutdown fenced");
        }
        if let Pass::Rescue(deadline, _) = pass {
            ensure!(
                fds[0].revents().contains(PollFlags::IN) && now() < deadline,
                "rescue expired"
            );
        } else {
            ensure!(fds[0].revents().is_empty(), "parent exited");
        }
        Ok(())
    }
}

pub(super) struct Handle {
    child: Child,
    io: UnixStream,
    _fence: Arc<UnixDatagram>,
    pub report: Report,
}

impl Handle {
    pub fn start(target: &MonitorInfo, fence: &Fence) -> Result<Self> {
        let display = env::var("DISPLAY")?;
        let number = display
            .strip_prefix(':')
            .map(|s| s.strip_suffix(".0").unwrap_or(s));
        ensure!(
            number.is_some_and(|n| n.parse::<u16>().is_ok()),
            "恢复进程仅支持本机 X11"
        );
        let (io, peer) = UnixStream::pair()?;
        let (signal, receiver) = UnixDatagram::pair()?;
        let signal = Arc::new(signal);
        *fence.0.lock() = Arc::downgrade(&signal);
        io.set_write_timeout(Some(BUDGET))?;
        io.set_read_timeout(Some(BUDGET))?;
        let mut command = Command::new("/proc/self/exe");
        command
            .arg(ARG)
            .env_clear()
            .env("DISPLAY", display)
            .stdin(OwnedFd::from(peer))
            .stdout(OwnedFd::from(receiver))
            .stderr(Stdio::null())
            .process_group(0);
        for key in ["HOME", "XAUTHORITY", "XAUTHLOCALHOSTNAME"] {
            if let Some(v) = env::var_os(key) {
                command.env(key, v);
            }
        }
        let child = command.spawn()?;
        drop(command);
        let mut handle = Self {
            child,
            io,
            _fence: signal,
            report: Report::default(),
        };
        send(&mut handle.io, &Request::Prepare(target.clone()))?;
        handle.report = receive(&mut handle.io).context("无法保护原布局，请检查屏幕和恢复进程")?;
        Ok(handle)
    }

    pub fn lost(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }

    fn disarm(&mut self) {
        // Only our own still-unreaped child. Forget and successful completion
        // must retire it before releasing the layout lock or reporting success.
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }

    pub fn request(&mut self, pass: Pass<'_>) -> Result<()> {
        ensure!(!self.lost(), "恢复进程已退出");
        let request = match pass {
            Pass::Gather(_, stop) => {
                ensure!(!stop.load(Ordering::Acquire), "stopping");
                Request::Gather
            }
            Pass::ExplicitRestore => Request::Restore { explicit: true },
            Pass::BackgroundRestore => Request::Restore { explicit: false },
            Pass::Shutdown(until) => {
                Request::Finish(now() + until.saturating_duration_since(Instant::now()))
            }
            Pass::Rescue(..) => unreachable!(),
        };
        let timeout = match request {
            Request::Finish(end) => end.saturating_sub(now()).max(Duration::from_millis(1)),
            _ => Duration::from_secs(30),
        };
        self.io.set_read_timeout(Some(timeout))?;
        match send(&mut self.io, &request).and_then(|_| receive(&mut self.io)) {
            Ok(report) => self.report = report,
            Err(error) => {
                self.disarm();
                return Err(error).context("布局保护中断，请手动检查窗口");
            }
        }
        ensure!(!self.report.retry, "无法确认屏幕或窗口，请检查后重试恢复");
        Ok(())
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.disarm();
    }
}

// A closed pipe is not proof of death. Pin the peer before opening X; reject
// standalone use, PID substitution and a parent from a different executable.
fn parent(io: &UnixStream) -> Result<OwnedFd> {
    let peer = rustix::net::sockopt::socket_peercred(io)?;
    ensure!(
        peer.uid == geteuid() && getppid() == Some(peer.pid),
        "invalid guardian peer"
    );
    let fd = pidfd_open(peer.pid, PidfdFlags::empty())?;
    let image = fs::metadata(format!("/proc/{}/exe", peer.pid.as_raw_nonzero()))?;
    let ours = fs::metadata("/proc/self/exe")?;
    ensure!(
        (image.dev(), image.ino()) == (ours.dev(), ours.ino()) && getppid() == Some(peer.pid),
        "wrong parent"
    );
    Ok(fd)
}

pub(crate) fn run(screens: Screens) -> Result<()> {
    let mut io = UnixStream::from(io::stdin().as_fd().try_clone_to_owned()?);
    let authority = Arc::new(Authority {
        pidfd: parent(&io)?,
        fence: UnixDatagram::from(io::stdout().as_fd().try_clone_to_owned()?),
    });
    let _lease = lease()?;
    let stopping = Arc::new(AtomicBool::new(false));
    let stop = stopping.clone();
    let wake = io.try_clone()?;
    let (tx, death) = std::sync::mpsc::channel();
    let watcher = authority.clone();
    let mut last_alive = now();
    thread::Builder::new()
        .name("dock-parent".into())
        .spawn(move || {
            let mut fds = [PollFd::new(&watcher.pidfd, PollFlags::IN)];
            let sample = Duration::from_millis(250).try_into().unwrap();
            loop {
                let started = now();
                match poll(&mut fds, Some(&sample)) {
                    Ok(0) => last_alive = started,
                    Err(rustix::io::Errno::INTR) => continue,
                    Ok(1) if fds[0].revents().contains(PollFlags::IN) => break,
                    _ => std::process::exit(2),
                }
            }
            // SIGSTOP, suspend or a starved watchdog must not start a fresh
            // recovery long after the user has resumed work.
            let observed = now();
            if observed.saturating_sub(last_alive) > Duration::from_secs(1) {
                std::process::exit(4);
            }
            let deadline = observed + BUDGET;
            stop.store(true, Ordering::Release);
            let _ = tx.send(deadline);
            let _ = wake.shutdown(std::net::Shutdown::Read);
            // Also bound a blocked X request on the orphan path.
            thread::sleep(deadline.saturating_sub(now()));
            std::process::exit(3);
        })?;

    let Request::Prepare(target) = receive(&mut io)? else {
        anyhow::bail!("unprepared")
    };
    let desktop = Arc::new(LayoutConnection::open()?);
    let initial = screens(&desktop)?;
    ensure!(
        usable(&target) && initial.contains(&target),
        "screen changed"
    );
    let mut session = Session::new("", &target);
    session.desktop = Some(desktop.clone());
    session.authority = Some(authority.clone());
    send(&mut io, &Report::default())?;
    let mut first = true;
    loop {
        // Check idle/pending sessions too. A dead X connection is terminal,
        // even if a new server immediately acquires the same display number.
        let mut fds = [PollFd::new(&io, PollFlags::IN)];
        if poll(&mut fds, Some(&Duration::from_secs(1).try_into()?))? == 0 {
            screens(&desktop)?;
            continue;
        }
        let Ok(request) = receive::<Request>(&mut io) else {
            break;
        };
        if stopping.load(Ordering::Acquire) {
            break;
        }
        let monitors = screens(&desktop)?;
        let pass = match request {
            Request::Prepare(_) => anyhow::bail!("already prepared"),
            Request::Gather if monitors.contains(&target) && !session.recovering => {
                Pass::Gather(&target, &stopping)
            }
            Request::Gather => Pass::BackgroundRestore,
            Request::Restore { explicit: true } => Pass::ExplicitRestore,
            Request::Restore { explicit: false } => Pass::BackgroundRestore,
            Request::Finish(end) => {
                Pass::Shutdown(Instant::now() + end.saturating_sub(now()).min(BUDGET))
            }
        };
        let retry = session.reconcile(&monitors, pass).is_err()
            || matches!((&request, pass), (Request::Gather, Pass::BackgroundRestore));
        if first {
            session.original_focus = session
                .saved
                .values()
                .find(|s| s.window.is_active)
                .map(|s| s.window.id);
            first = false;
        }
        let reply = Report {
            saved: session.saved.len(),
            failed: session.failed,
            retry,
            sources: session
                .saved
                .values()
                .map(|s| s.source.name.clone())
                .collect(),
        };
        let sent = send(&mut io, &reply);
        if matches!(request, Request::Finish(_)) {
            return sent;
        }
        if sent.is_err() {
            break;
        }
    }

    // EOF can precede pidfd readability during process teardown. Require both.
    let deadline = death.recv_timeout(Duration::from_secs(1))?;
    let rescue = Pass::Rescue(deadline, screens);
    authority.check(rescue)?;
    let live = screens(&desktop)?;
    ensure!(live == initial, "unsafe rescue topology");
    session.reconcile(&live, rescue)
}
