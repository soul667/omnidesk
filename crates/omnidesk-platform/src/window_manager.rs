use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopWindowInfo {
    pub id: u32,
    pub id_hex: String,
    pub title: String,
    pub app_class: String,
    pub pid: Option<u32>,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub monitor_id: u32,
    pub is_active: bool,
    pub is_minimized: bool,
    pub is_maximized: bool,
    pub maximized_x: bool,
    pub maximized_y: bool,
    pub fullscreen: bool,
    pub desktop: Option<u32>,
    pub is_dialog: bool,
}

#[cfg(target_os = "linux")]
mod imp {
    use super::DesktopWindowInfo;
    use anyhow::{anyhow, Context, Result};
    use omnidesk_core::MonitorInfo;
    use std::collections::HashSet;
    use std::thread;
    use std::time::Duration;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{
        Atom, AtomEnum, ChangeWindowAttributesAux, ClientMessageEvent, ConfigureWindowAux,
        ConnectionExt, EventMask, StackMode, Window, CLIENT_MESSAGE_EVENT,
    };
    use x11rb::rust_connection::RustConnection;

    struct Atoms {
        net_client_list: Atom,
        net_client_list_stacking: Atom,
        net_active_window: Atom,
        net_wm_name: Atom,
        utf8_string: Atom,
        net_wm_pid: Atom,
        net_wm_window_type: Atom,
        net_wm_window_type_desktop: Atom,
        net_wm_window_type_dock: Atom,
        net_wm_window_type_toolbar: Atom,
        net_wm_window_type_menu: Atom,
        net_wm_window_type_splash: Atom,
        net_wm_window_type_notification: Atom,
        net_wm_window_type_dialog: Atom,
        net_wm_window_type_utility: Atom,
        net_wm_state: Atom,
        net_wm_state_hidden: Atom,
        net_wm_state_max_horz: Atom,
        net_wm_state_max_vert: Atom,
        net_wm_state_fullscreen: Atom,
        net_wm_state_skip_taskbar: Atom,
        net_moveresize_window: Atom,
        net_close_window: Atom,
        net_wm_desktop: Atom,
        wm_change_state: Atom,
        wm_state: Atom,
    }

    impl Atoms {
        fn intern_all(conn: &RustConnection) -> Result<Self> {
            let intern = |name: &[u8]| -> Result<Atom> {
                Ok(conn.intern_atom(false, name)?.reply()?.atom)
            };
            Ok(Self {
                net_client_list: intern(b"_NET_CLIENT_LIST")?,
                net_client_list_stacking: intern(b"_NET_CLIENT_LIST_STACKING")?,
                net_active_window: intern(b"_NET_ACTIVE_WINDOW")?,
                net_wm_name: intern(b"_NET_WM_NAME")?,
                utf8_string: intern(b"UTF8_STRING")?,
                net_wm_pid: intern(b"_NET_WM_PID")?,
                net_wm_window_type: intern(b"_NET_WM_WINDOW_TYPE")?,
                net_wm_window_type_desktop: intern(b"_NET_WM_WINDOW_TYPE_DESKTOP")?,
                net_wm_window_type_dock: intern(b"_NET_WM_WINDOW_TYPE_DOCK")?,
                net_wm_window_type_toolbar: intern(b"_NET_WM_WINDOW_TYPE_TOOLBAR")?,
                net_wm_window_type_menu: intern(b"_NET_WM_WINDOW_TYPE_MENU")?,
                net_wm_window_type_splash: intern(b"_NET_WM_WINDOW_TYPE_SPLASH")?,
                net_wm_window_type_notification: intern(b"_NET_WM_WINDOW_TYPE_NOTIFICATION")?,
                net_wm_window_type_dialog: intern(b"_NET_WM_WINDOW_TYPE_DIALOG")?,
                net_wm_window_type_utility: intern(b"_NET_WM_WINDOW_TYPE_UTILITY")?,
                net_wm_state: intern(b"_NET_WM_STATE")?,
                net_wm_state_hidden: intern(b"_NET_WM_STATE_HIDDEN")?,
                net_wm_state_max_horz: intern(b"_NET_WM_STATE_MAXIMIZED_HORZ")?,
                net_wm_state_max_vert: intern(b"_NET_WM_STATE_MAXIMIZED_VERT")?,
                net_wm_state_fullscreen: intern(b"_NET_WM_STATE_FULLSCREEN")?,
                net_wm_state_skip_taskbar: intern(b"_NET_WM_STATE_SKIP_TASKBAR")?,
                net_moveresize_window: intern(b"_NET_MOVERESIZE_WINDOW")?,
                net_close_window: intern(b"_NET_CLOSE_WINDOW")?,
                net_wm_desktop: intern(b"_NET_WM_DESKTOP")?,
                wm_change_state: intern(b"WM_CHANGE_STATE")?,
                wm_state: intern(b"WM_STATE")?,
            })
        }
    }

    fn connect() -> Result<(RustConnection, Window, Atoms)> {
        let (conn, screen_num) =
            RustConnection::connect(None).context("X11 connect for window manager")?;
        let root = conn.setup().roots[screen_num].root;
        let atoms = Atoms::intern_all(&conn)?;
        Ok((conn, root, atoms))
    }

    fn get_u32_list(conn: &RustConnection, win: Window, prop: Atom) -> Vec<u32> {
        conn.get_property(false, win, prop, AtomEnum::ANY, 0, 4096)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32().map(|it| it.collect()))
            .unwrap_or_default()
    }

    fn get_string_prop(conn: &RustConnection, win: Window, prop: Atom, ty: Atom) -> Option<String> {
        let reply = conn
            .get_property(false, win, prop, ty, 0, 2048)
            .ok()?
            .reply()
            .ok()?;
        if reply.value.is_empty() {
            return None;
        }
        let s = String::from_utf8_lossy(&reply.value)
            .trim_end_matches('\0')
            .to_string();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }

    fn get_window_title(conn: &RustConnection, win: Window, atoms: &Atoms) -> String {
        if let Some(t) = get_string_prop(conn, win, atoms.net_wm_name, atoms.utf8_string) {
            return t;
        }
        if let Some(t) = get_string_prop(
            conn,
            win,
            AtomEnum::WM_NAME.into(),
            AtomEnum::STRING.into(),
        ) {
            return t;
        }
        String::new()
    }

    fn get_window_class(conn: &RustConnection, win: Window) -> String {
        let Ok(cookie) = conn.get_property(
            false,
            win,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            0,
            256,
        ) else {
            return String::new();
        };
        let Ok(reply) = cookie.reply() else {
            return String::new();
        };
        let parts: Vec<String> = reply
            .value
            .split(|&b| b == 0)
            .filter(|s| !s.is_empty())
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .collect();
        parts
            .get(1)
            .or_else(|| parts.first())
            .cloned()
            .unwrap_or_default()
    }

    fn match_monitor_id(x: i32, y: i32, w: u32, h: u32, monitors: &[MonitorInfo]) -> u32 {
        if monitors.is_empty() {
            return 0;
        }
        let cx = x + (w as i32) / 2;
        let cy = y + (h as i32) / 2;
        for m in monitors {
            if cx >= m.x && cx < m.x + m.width as i32 && cy >= m.y && cy < m.y + m.height as i32 {
                return m.id;
            }
        }
        let mut best_id = monitors[0].id;
        let mut best_area: i64 = -1;
        let rx2 = x + w as i32;
        let ry2 = y + h as i32;
        for m in monitors {
            let ix1 = x.max(m.x);
            let iy1 = y.max(m.y);
            let ix2 = rx2.min(m.x + m.width as i32);
            let iy2 = ry2.min(m.y + m.height as i32);
            let area = (ix2 - ix1).max(0) as i64 * (iy2 - iy1).max(0) as i64;
            if area > best_area {
                best_area = area;
                best_id = m.id;
            }
        }
        best_id
    }

    fn send_client_message(
        conn: &RustConnection,
        root: Window,
        win: Window,
        type_: Atom,
        data: [u32; 5],
    ) -> Result<()> {
        let ev = ClientMessageEvent {
            response_type: CLIENT_MESSAGE_EVENT,
            format: 32,
            sequence: 0,
            window: win,
            type_,
            data: data.into(),
        };
        conn.send_event(
            false,
            root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            ev,
        )?;
        conn.flush()?;
        Ok(())
    }

    fn should_skip_window(title: &str, app_class: &str, w: u32, h: u32) -> bool {
        if w < 60 || h < 45 {
            return true;
        }
        if title.starts_with("@!") && title.contains(";BDHF") {
            return true;
        }
        if title.starts_with("屏幕切换器") || app_class.eq_ignore_ascii_case("screen-switcher.py") {
            return true;
        }
        if title.is_empty() && app_class.is_empty() {
            return true;
        }
        false
    }

    pub fn list_desktop_windows(monitors: &[MonitorInfo]) -> Result<Vec<DesktopWindowInfo>> {
        LayoutConnection::open()?.windows(monitors)
    }

    fn read_windows(
        conn: &RustConnection,
        root: Window,
        atoms: &Atoms,
        monitors: &[MonitorInfo],
    ) -> Result<Vec<DesktopWindowInfo>> {
        // An unreadable client list during a WM restart is not an empty desktop:
        // the latter would retire all pending restore records.
        let clients = |atom| -> Result<Vec<u32>> {
            let reply = conn
                .get_property(false, root, atom, AtomEnum::WINDOW, 0, u32::MAX)?
                .reply()?;
            let ids = reply
                .value32()
                .context("X11 client list unavailable")?
                .collect();
            Ok(ids)
        };
        let mut raw_ids = match clients(atoms.net_client_list_stacking) {
            Ok(ids) if !ids.is_empty() => ids,
            Ok(ids) => clients(atoms.net_client_list).unwrap_or(ids),
            Err(_) => clients(atoms.net_client_list)?,
        };
        // Reverse stacking order so topmost windows come first
        raw_ids.reverse();

        let active_win = get_u32_list(conn, root, atoms.net_active_window)
            .into_iter()
            .next()
            .unwrap_or(0);

        let mut seen = HashSet::with_capacity(raw_ids.len());
        let mut out = Vec::with_capacity(raw_ids.len());

        for win in raw_ids {
            if !seen.insert(win) {
                continue;
            }
            let types = get_u32_list(conn, win, atoms.net_wm_window_type);
            let is_excluded_type = types.iter().any(|&t| {
                t == atoms.net_wm_window_type_desktop
                    || t == atoms.net_wm_window_type_dock
                    || t == atoms.net_wm_window_type_toolbar
                    || t == atoms.net_wm_window_type_menu
                    || t == atoms.net_wm_window_type_splash
                    || t == atoms.net_wm_window_type_notification
            });
            if is_excluded_type {
                continue;
            }
            let is_dialog = types
                .iter()
                .any(|&t| t == atoms.net_wm_window_type_dialog || t == atoms.net_wm_window_type_utility);

            let states = get_u32_list(conn, win, atoms.net_wm_state);
            let skip_taskbar = states.contains(&atoms.net_wm_state_skip_taskbar);
            if skip_taskbar && !is_dialog {
                continue;
            }

            let Ok(geom) = conn.get_geometry(win)?.reply() else {
                continue;
            };
            // Frame-relative coordinates are not a valid restore position.
            let Ok(pos) = conn.translate_coordinates(win, root, 0, 0)?.reply() else {
                continue;
            };
            let (abs_x, abs_y) = (pos.dst_x as i32, pos.dst_y as i32);

            let width = geom.width as u32;
            let height = geom.height as u32;
            let title = get_window_title(conn, win, atoms);
            let app_class = get_window_class(conn, win);

            if should_skip_window(&title, &app_class, width, height) {
                continue;
            }

            let pid = get_u32_list(conn, win, atoms.net_wm_pid).into_iter().next();
            let is_minimized = is_iconic(conn, win, atoms, &states);
            let is_maximized = states.contains(&atoms.net_wm_state_max_horz)
                || states.contains(&atoms.net_wm_state_max_vert)
                || states.contains(&atoms.net_wm_state_fullscreen);
            let monitor_id = match_monitor_id(abs_x, abs_y, width, height, monitors);

            out.push(DesktopWindowInfo {
                id: win,
                id_hex: format!("0x{:08x}", win),
                title: if title.is_empty() {
                    app_class.clone()
                } else {
                    title
                },
                app_class,
                pid,
                x: abs_x,
                y: abs_y,
                width,
                height,
                monitor_id,
                is_active: win == active_win,
                is_minimized,
                is_maximized,
                maximized_x: states.contains(&atoms.net_wm_state_max_horz),
                maximized_y: states.contains(&atoms.net_wm_state_max_vert),
                fullscreen: states.contains(&atoms.net_wm_state_fullscreen),
                desktop: get_u32_list(conn, win, atoms.net_wm_desktop)
                    .first()
                    .copied(),
                is_dialog,
            });
        }

        Ok(out)
    }

    fn is_iconic(conn: &RustConnection, id: Window, atoms: &Atoms, states: &[u32]) -> bool {
        // WM_STATE distinguishes an iconified client from a different workspace.
        get_u32_list(conn, id, atoms.wm_state).first().map_or_else(
            || states.contains(&atoms.net_wm_state_hidden),
            |state| *state == 3,
        )
    }

    // Load icons on demand, never in the cage/layout scan or the polling list.
    // EWMH stores a sequence of width, height and ARGB cardinals. Bound reads
    // and validate each record before sampling; X clients control these bytes.
    pub fn window_icon_rgba(id: Window) -> Result<Vec<u8>> {
        let (conn, _) = RustConnection::connect(None)?;
        let atom = conn.intern_atom(true, b"_NET_WM_ICON")?.reply()?.atom;
        if atom == 0 {
            return Ok(Vec::new());
        }
        let reply = conn
            .get_property(false, id, atom, AtomEnum::CARDINAL, 0, 128 * 1024)?
            .reply()?;
        let Some(values) = reply.value32() else {
            return Ok(Vec::new());
        };
        Ok(sample_icon(&values.collect::<Vec<_>>()))
    }

    fn sample_icon(mut data: &[u32]) -> Vec<u8> {
        const SIDE: usize = 32;
        let mut best = None;
        let mut score = usize::MAX;
        while let [w, h, pixels @ ..] = data {
            let (w, h) = (*w as usize, *h as usize);
            if w == 0 || h == 0 || w > 512 || h > 512 || pixels.len() < w * h {
                break;
            }
            let cost = w.abs_diff(SIDE) + h.abs_diff(SIDE);
            if cost < score {
                best = Some((w, h, &pixels[..w * h]));
                score = cost;
                if score == 0 {
                    break;
                }
            }
            data = &pixels[w * h..];
        }
        let Some((w, h, pixels)) = best else {
            return Vec::new();
        };
        let mut rgba = Vec::with_capacity(SIDE * SIDE * 4);
        for y in 0..SIDE {
            for x in 0..SIDE {
                let [a, r, g, b] = pixels[(y * h / SIDE) * w + x * w / SIDE].to_be_bytes();
                rgba.extend_from_slice(&[r, g, b, a]);
            }
        }
        rgba
    }

    #[test]
    fn icon_selects_best_complete_image_and_rejects_invalid_sizes() {
        let mut data = vec![1, 1, 0, 2, 2, 0x8844ffaa, 0, 0, 0xffffffff];
        data.extend([32, 32, 1]); // incomplete last record
        let icon = sample_icon(&data);
        assert_eq!(icon.len(), 4096);
        assert_eq!(&icon[..4], &[0x44, 0xff, 0xaa, 0x88]);
        assert_eq!(&icon[4092..], &[255; 4]);
        assert!(sample_icon(&[u32::MAX, 2]).is_empty());
    }

    // X11 event selections belong to a particular (connection, window) pair.
    // Destroying a window clears its selection even if the same process creates
    // another window with the exact same XID and WM_CLASS between two polls.
    // Keep this connection for one gather only; never reconnect it on failure.
    pub struct LayoutConnection {
        conn: RustConnection,
        root: Window,
        atoms: Atoms,
    }

    impl LayoutConnection {
        pub fn open() -> Result<Self> {
            let (conn, root, atoms) = connect()?;
            Ok(Self { conn, root, atoms })
        }

        pub fn windows(&self, monitors: &[MonitorInfo]) -> Result<Vec<DesktopWindowInfo>> {
            read_windows(&self.conn, self.root, &self.atoms, monitors)
        }

        /// Strict, uncached RandR evidence from the connection holding our
        /// window selections. Never fall back to a root screen or another server.
        pub fn live_monitors(&self) -> Result<Vec<MonitorInfo>> {
            use x11rb::protocol::randr::ConnectionExt as _;
            let root = self.conn.get_geometry(self.root)?.reply()?;
            let reply = self.conn.randr_get_monitors(self.root, true)?.reply()?;
            let mut names = HashSet::new();
            let mut screens = Vec::new();
            for (id, m) in reply.monitors.iter().enumerate() {
                let name = String::from_utf8(self.conn.get_atom_name(m.name)?.reply()?.name)?;
                let (x, y) = (i32::from(m.x), i32::from(m.y));
                anyhow::ensure!(
                    !name.is_empty()
                        && names.insert(name.clone())
                        && x >= 0
                        && y >= 0
                        && x + i32::from(m.width) <= i32::from(root.width)
                        && y + i32::from(m.height) <= i32::from(root.height),
                    "ambiguous RandR topology"
                );
                screens.push(MonitorInfo {
                    id: id as u32,
                    x,
                    y,
                    width: m.width.into(),
                    height: m.height.into(),
                    refresh_hz: 60,
                    scale_milli: 1000,
                    is_primary: m.primary,
                    is_virtual: name.starts_with("OMNIDESK-VIRT"),
                    name,
                });
            }
            Ok(screens)
        }

        pub fn track(&self, id: Window) -> Result<()> {
            self.conn
                .change_window_attributes(
                    id,
                    &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY),
                )?
                .check()?;
            Ok(())
        }

        pub fn tracked(&self, id: Window) -> Result<bool> {
            use x11rb::{errors::ReplyError, protocol::ErrorKind};
            // Notifications are not the identity check; the server-side
            // selection is. Discard queued notifications to bound memory use.
            for _ in 0..128 {
                if self.conn.poll_for_event()?.is_none() {
                    break;
                }
            }
            match self.conn.get_window_attributes(id)?.reply() {
                Ok(r) => Ok(r.your_event_mask.contains(EventMask::STRUCTURE_NOTIFY)),
                Err(ReplyError::X11Error(e)) if e.error_kind == ErrorKind::Window => Ok(false),
                Err(e) => Err(e.into()),
            }
        }

        fn check(&self, expected: &DesktopWindowInfo) -> Result<()> {
            let id = expected.id;
            let pid = get_u32_list(&self.conn, id, self.atoms.net_wm_pid)
                .first()
                .copied();
            if pid != expected.pid
                || get_window_class(&self.conn, id) != expected.app_class
                || !self.tracked(id)?
            {
                return Err(anyhow!("window identity changed"));
            }
            Ok(())
        }

        pub fn focus(&self, expected: &DesktopWindowInfo) -> Result<()> {
            self.check(expected)?;
            send_client_message(
                &self.conn,
                self.root,
                expected.id,
                self.atoms.net_active_window,
                [2, 0, 0, 0, 0],
            )
        }
    }

    /// Unlike the interactive move, this never raises or activates the client.
    /// Save the underlying normal bounds when unwrapping a maximized/fullscreen
    /// window so that a future unmaximize also returns to the original screen.
    pub fn place_window(
        session: &LayoutConnection,
        expected: &DesktopWindowInfo,
        wanted: &DesktopWindowInfo,
        normal: &mut Option<(i32, i32, u32, u32)>,
        target: &MonitorInfo,
        restoring: bool,
    ) -> Result<()> {
        let (conn, root, a) = (&session.conn, session.root, &session.atoms);
        let id = expected.id;
        let send = |atom, data| {
            // Recheck after asynchronous WM transitions, not just at scan time.
            session.check(expected)?;
            send_client_message(conn, root, id, atom, data)
        };
        let state = |add: bool, one, two| send(a.net_wm_state, [add as u32, one, two, 2, 0]);
        let bounds = || -> Result<_> {
            let g = conn.get_geometry(id)?.reply()?;
            let p = conn.translate_coordinates(id, root, 0, 0)?.reply()?;
            Ok((
                p.dst_x as i32,
                p.dst_y as i32,
                g.width as u32,
                g.height as u32,
            ))
        };
        let wait = |test: &dyn Fn() -> bool| {
            for _ in 0..20 {
                if test() {
                    return true;
                }
                thread::sleep(Duration::from_millis(10));
            }
            test()
        };
        if let Some(desktop) = wanted
            .desktop
            .filter(|_| wanted.desktop != expected.desktop)
        {
            send(a.net_wm_desktop, [desktop, 2, 0, 0, 0])?;
        }
        if expected.fullscreen {
            state(false, a.net_wm_state_fullscreen, 0)?;
        }
        if expected.is_maximized {
            state(false, a.net_wm_state_max_horz, a.net_wm_state_max_vert)?;
        }
        if expected.is_minimized && !wanted.is_minimized {
            session.check(expected)?;
            conn.map_window(id)?.check()?;
        }
        let unwrapped = !expected.is_maximized
            || wait(&|| {
                let flags = get_u32_list(conn, id, a.net_wm_state);
                !flags.iter().any(|x| {
                    [
                        a.net_wm_state_fullscreen,
                        a.net_wm_state_max_horz,
                        a.net_wm_state_max_vert,
                    ]
                    .contains(x)
                })
            });
        let result = (|| -> Result<()> {
            if !unwrapped {
                return Err(anyhow!("window manager kept window maximized"));
            }
            if !restoring && expected.is_maximized && normal.is_none() {
                *normal = Some(bounds()?);
            }
            let rect = (wanted.x, wanted.y, wanted.width, wanted.height);
            let (x, y, w, h) = if restoring {
                normal.unwrap_or(rect)
            } else {
                rect
            };
            // StaticGravity: x/y refer to the client origin, as in translate_coordinates.
            send(
                a.net_moveresize_window,
                [10 | (15 << 8) | (2 << 12), x as u32, y as u32, w, h],
            )?;
            let placed = wait(&|| bounds().is_ok_and(|r| r == (x, y, w, h)));
            if restoring && normal.is_some() && !placed {
                return Err(anyhow!("underlying normal geometry was not restored"));
            }
            Ok(())
        })();
        // Reapply state even if the WM declined the geometry change.
        if wanted.maximized_x || wanted.maximized_y {
            let first = if wanted.maximized_x {
                a.net_wm_state_max_horz
            } else {
                a.net_wm_state_max_vert
            };
            let second = if wanted.maximized_x && wanted.maximized_y {
                a.net_wm_state_max_vert
            } else {
                0
            };
            state(true, first, second)?;
        }
        if wanted.fullscreen {
            state(true, a.net_wm_state_fullscreen, 0)?;
        }
        if wanted.is_minimized {
            send(a.wm_change_state, [3, 0, 0, 0, 0])?;
        }
        result?;
        let matches = wait(&|| {
            let flags = get_u32_list(conn, id, a.net_wm_state);
            flags.contains(&a.net_wm_state_max_horz) == wanted.maximized_x
                && flags.contains(&a.net_wm_state_max_vert) == wanted.maximized_y
                && flags.contains(&a.net_wm_state_fullscreen) == wanted.fullscreen
                && is_iconic(conn, id, a, &flags) == wanted.is_minimized
                && wanted
                    .desktop
                    .is_none_or(|d| get_u32_list(conn, id, a.net_wm_desktop).first() == Some(&d))
                && bounds().is_ok_and(|(x, y, w, h)| {
                    if restoring {
                        (x, y, w, h) == (wanted.x, wanted.y, wanted.width, wanted.height)
                    } else {
                        // Size-constrained terminals and maximized windows can be reflowed by the WM.
                        let cx = x + w as i32 / 2;
                        let cy = y + h as i32 / 2;
                        (target.x..target.x + target.width as i32).contains(&cx)
                            && (target.y..target.y + target.height as i32).contains(&cy)
                    }
                })
        });
        if !matches {
            return Err(anyhow!("window manager did not confirm placement"));
        }
        session.check(expected)
    }

    pub fn move_window_to_monitor(win_id: u32, target: &MonitorInfo, activate: bool) -> Result<()> {
        let (conn, root, atoms) = connect()?;

        let geom = conn
            .get_geometry(win_id)
            .context("get_geometry")?
            .reply()
            .map_err(|e| anyhow!("window 0x{:08x} no longer exists: {e}", win_id))?;

        let states = get_u32_list(&conn, win_id, atoms.net_wm_state);
        let was_max_h = states.contains(&atoms.net_wm_state_max_horz);
        let was_max_v = states.contains(&atoms.net_wm_state_max_vert);
        let was_fullscreen = states.contains(&atoms.net_wm_state_fullscreen);
        let was_hidden = states.contains(&atoms.net_wm_state_hidden);

        // Unmaximize / unfullscreen / unhide first so Mutter/KWin permits cross-monitor move
        if was_max_h || was_max_v {
            let _ = send_client_message(
                &conn,
                root,
                win_id,
                atoms.net_wm_state,
                [0, atoms.net_wm_state_max_horz, atoms.net_wm_state_max_vert, 2, 0],
            );
        }
        if was_fullscreen {
            let _ = send_client_message(
                &conn,
                root,
                win_id,
                atoms.net_wm_state,
                [0, atoms.net_wm_state_fullscreen, 0, 2, 0],
            );
        }
        if was_hidden {
            let _ = send_client_message(
                &conn,
                root,
                win_id,
                atoms.net_wm_state,
                [0, atoms.net_wm_state_hidden, 0, 2, 0],
            );
        }
        if was_max_h || was_max_v || was_fullscreen || was_hidden {
            thread::sleep(Duration::from_millis(35));
        }

        // Fit window neatly inside target monitor (leaving small margin for top bar)
        let top_pad = 36i32;
        let pad = 24i32;
        let avail_w = (target.width as i32 - pad * 2).max(320);
        let avail_h = (target.height as i32 - top_pad - pad).max(240);
        let cur_w = (geom.width as i32).max(200);
        let cur_h = (geom.height as i32).max(140);
        let new_w = if was_max_h || was_fullscreen {
            (avail_w as f64 * 0.86) as i32
        } else {
            cur_w.min(avail_w)
        };
        let new_h = if was_max_v || was_fullscreen {
            (avail_h as f64 * 0.86) as i32
        } else {
            cur_h.min(avail_h)
        };

        let new_x = target.x + ((target.width as i32 - new_w) / 2).max(pad);
        let new_y = target.y + top_pad + ((target.height as i32 - top_pad - new_h) / 2).max(0);

        // EWMH _NET_MOVERESIZE_WINDOW:
        // flags = NorthWest gravity (1) | X(1<<8) | Y(1<<9) | W(1<<10) | H(1<<11) | source=pager(2<<12)
        let flags: u32 = 1 | (1 << 8) | (1 << 9) | (1 << 10) | (1 << 11) | (2 << 12);
        let _ = send_client_message(
            &conn,
            root,
            win_id,
            atoms.net_moveresize_window,
            [flags, new_x as u32, new_y as u32, new_w as u32, new_h as u32],
        );

        let _ = conn.configure_window(
            win_id,
            &ConfigureWindowAux::new()
                .x(new_x)
                .y(new_y)
                .width(new_w as u32)
                .height(new_h as u32)
                .stack_mode(StackMode::ABOVE),
        );
        let _ = conn.flush();

        if was_max_h || was_max_v || was_fullscreen {
            thread::sleep(Duration::from_millis(35));
            if was_fullscreen {
                let _ = send_client_message(
                    &conn,
                    root,
                    win_id,
                    atoms.net_wm_state,
                    [1, atoms.net_wm_state_fullscreen, 0, 2, 0],
                );
            } else {
                let _ = send_client_message(
                    &conn,
                    root,
                    win_id,
                    atoms.net_wm_state,
                    [
                        1,
                        if was_max_h { atoms.net_wm_state_max_horz } else { 0 },
                        if was_max_v { atoms.net_wm_state_max_vert } else { 0 },
                        2,
                        0,
                    ],
                );
            }
        }

        if activate {
            let _ = send_client_message(&conn, root, win_id, atoms.net_active_window, [2, 0, 0, 0, 0]);
        }

        Ok(())
    }

    pub fn activate_desktop_window(win_id: u32) -> Result<()> {
        let (conn, root, atoms) = connect()?;
        let _ = send_client_message(
            &conn,
            root,
            win_id,
            atoms.net_wm_state,
            [0, atoms.net_wm_state_hidden, 0, 2, 0],
        );
        send_client_message(&conn, root, win_id, atoms.net_active_window, [2, 0, 0, 0, 0])
    }

    pub fn close_desktop_window(win_id: u32) -> Result<()> {
        let (conn, root, atoms) = connect()?;
        send_client_message(&conn, root, win_id, atoms.net_close_window, [0, 2, 0, 0, 0])
    }
}

#[cfg(not(target_os = "linux"))]
mod imp {
    use super::DesktopWindowInfo;
    use anyhow::{anyhow, Result};
    use omnidesk_core::MonitorInfo;

    pub fn list_desktop_windows(_monitors: &[MonitorInfo]) -> Result<Vec<DesktopWindowInfo>> {
        Ok(Vec::new())
    }

    pub fn window_icon_rgba(_: u32) -> Result<Vec<u8>> {
        Ok(Vec::new())
    }

    pub struct LayoutConnection;

    impl LayoutConnection {
        pub fn windows(&self, _: &[MonitorInfo]) -> Result<Vec<DesktopWindowInfo>> {
            Err(anyhow!("Linux X11 required"))
        }
        pub fn open() -> Result<Self> {
            Err(anyhow!("Linux X11 required"))
        }
        pub fn track(&self, _: u32) -> Result<()> {
            Err(anyhow!("Linux X11 required"))
        }
        pub fn tracked(&self, _: u32) -> Result<bool> {
            Ok(false)
        }
        pub fn focus(&self, _: &DesktopWindowInfo) -> Result<()> {
            Err(anyhow!("Linux X11 required"))
        }
    }

    pub fn place_window(
        _: &LayoutConnection,
        _: &DesktopWindowInfo,
        _: &DesktopWindowInfo,
        _: &mut Option<(i32, i32, u32, u32)>,
        _: &MonitorInfo,
        _: bool,
    ) -> Result<()> {
        Err(anyhow!("Window manager is currently supported on Linux X11"))
    }

    pub fn move_window_to_monitor(
        _win_id: u32,
        _target: &MonitorInfo,
        _activate: bool,
    ) -> Result<()> {
        Err(anyhow!("Window manager is currently supported on Linux X11"))
    }

    pub fn activate_desktop_window(_win_id: u32) -> Result<()> {
        Err(anyhow!(
            "Window manager is currently supported on Linux X11"
        ))
    }

    pub fn close_desktop_window(_win_id: u32) -> Result<()> {
        Err(anyhow!(
            "Window manager is currently supported on Linux X11"
        ))
    }
}

pub use imp::{
    activate_desktop_window, close_desktop_window, list_desktop_windows, move_window_to_monitor,
    place_window, window_icon_rgba, LayoutConnection,
};
