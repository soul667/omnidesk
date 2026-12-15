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
        Atom, AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt, EventMask,
        StackMode, Window, CLIENT_MESSAGE_EVENT,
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
        let (conn, root, atoms) = connect()?;

        let mut raw_ids = get_u32_list(&conn, root, atoms.net_client_list_stacking);
        if raw_ids.is_empty() {
            raw_ids = get_u32_list(&conn, root, atoms.net_client_list);
        }
        // Reverse stacking order so topmost windows come first
        raw_ids.reverse();

        let active_win = get_u32_list(&conn, root, atoms.net_active_window)
            .into_iter()
            .next()
            .unwrap_or(0);

        let mut seen = HashSet::with_capacity(raw_ids.len());
        let mut out = Vec::with_capacity(raw_ids.len());

        for win in raw_ids {
            if !seen.insert(win) {
                continue;
            }
            let types = get_u32_list(&conn, win, atoms.net_wm_window_type);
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

            let states = get_u32_list(&conn, win, atoms.net_wm_state);
            let skip_taskbar = states.contains(&atoms.net_wm_state_skip_taskbar);
            if skip_taskbar && !is_dialog {
                continue;
            }

            let Ok(geom) = conn.get_geometry(win).and_then(|c| Ok(c.reply())) else {
                continue;
            };
            let Ok(geom) = geom else {
                continue;
            };
            let (abs_x, abs_y) = conn
                .translate_coordinates(win, root, 0, 0)
                .ok()
                .and_then(|c| c.reply().ok())
                .map(|r| (r.dst_x as i32, r.dst_y as i32))
                .unwrap_or((geom.x as i32, geom.y as i32));

            let width = geom.width as u32;
            let height = geom.height as u32;
            let title = get_window_title(&conn, win, &atoms);
            let app_class = get_window_class(&conn, win);

            if should_skip_window(&title, &app_class, width, height) {
                continue;
            }

            let pid = get_u32_list(&conn, win, atoms.net_wm_pid)
                .into_iter()
                .next();
            let is_minimized = states.contains(&atoms.net_wm_state_hidden);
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
                is_dialog,
            });
        }

        Ok(out)
    }

    pub fn move_window_to_monitor(
        win_id: u32,
        target: &MonitorInfo,
        activate: bool,
    ) -> Result<()> {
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

    pub fn move_window_to_monitor(_win_id: u32, _target: &MonitorInfo, _activate: bool) -> Result<()> {
        Err(anyhow!("Window manager is currently supported on Linux X11"))
    }

    pub fn activate_desktop_window(_win_id: u32) -> Result<()> {
        Err(anyhow!("Window manager is currently supported on Linux X11"))
    }

    pub fn close_desktop_window(_win_id: u32) -> Result<()> {
        Err(anyhow!("Window manager is currently supported on Linux X11"))
    }
}

pub use imp::{
    activate_desktop_window, close_desktop_window, list_desktop_windows, move_window_to_monitor,
};
