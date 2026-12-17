//! One consented browser -> one Linux virtual input. No audio on the desktop socket.
use crate::server::AppState;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, State};
use axum::http::{header, uri::Authority, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use omnidesk_core::{canonical_ip, OmniKernel, PluginKind, PluginTelemetryNode};
use parking_lot::Mutex;
use std::io::{self, Write};
use std::net::{IpAddr, SocketAddr};
use std::sync::{atomic::Ordering, Arc, Weak};
use std::time::{Duration, Instant};
use tokio::time::timeout;

#[cfg(target_os = "linux")]
mod pulse;
#[cfg(test)]
mod tests;

pub const ID: &str = "audio.remote_microphone";
const FRAME: usize = 480 * 2; // 20 ms, 24 kHz mono, signed little-endian 16-bit
const TICKET_TTL: Duration = Duration::from_secs(5);
const IDLE: Duration = Duration::from_secs(3);

struct Slot {
    peer: IpAddr,
    owner: Weak<()>,
    issued: Instant,
    ticket: Option<String>,
}

pub struct Microphone {
    origin: Option<String>,
    plugin: Arc<PluginTelemetryNode>,
    slot: Mutex<Option<Slot>>,
    // Includes device creation and teardown. A second viewer cannot replace a live input.
    device: tokio::sync::Mutex<()>,
}

fn nonce() -> Option<String> {
    let mut bytes = [0u8; 16];
    getrandom::getrandom(&mut bytes).ok()?;
    Some(format!("{:032x}", u128::from_ne_bytes(bytes)))
}

impl Microphone {
    pub fn register(kernel: &OmniKernel, synthetic: bool) -> Arc<Self> {
        let origin = if cfg!(target_os = "linux") && !synthetic {
            std::env::var("OMNIDESK_MIC_ORIGIN").ok()
        } else {
            None
        };
        let mic = Self::new(origin);
        if mic.origin.is_some() {
            kernel.register_telemetry_node(mic.plugin.clone());
        }
        Arc::new(mic)
    }

    fn new(origin: Option<String>) -> Self {
        let origin = origin.filter(|s| {
            s.strip_prefix("https://")
                .is_some_and(|host| !host.contains(['@', '*']) && host.parse::<Authority>().is_ok())
        });
        Self {
            origin,
            plugin: PluginTelemetryNode::new(
                ID, "允许麦克风映射", PluginKind::Input,
                "Allow a viewer to explicitly share a microphone. Enabling alone never starts capture.",
                false, serde_json::json!({}),
            ),
            slot: Mutex::new(None),
            device: tokio::sync::Mutex::new(()),
        }
    }

    pub fn same_origin(&self, headers: &HeaderMap) -> bool {
        let Some(origin) = &self.origin else {
            return false;
        };
        let mut origins = headers.get_all(header::ORIGIN).iter();
        let mut hosts = headers.get_all(header::HOST).iter();
        origins.next().and_then(|v| v.to_str().ok()) == Some(origin.as_str())
            && hosts.next().and_then(|v| v.to_str().ok()) == origin.strip_prefix("https://")
            && origins.next().is_none()
            && hosts.next().is_none()
    }

    fn enabled(&self) -> bool {
        self.origin.is_some() && self.plugin.enabled.load(Ordering::Relaxed)
    }

    pub fn issue(&self, peer: IpAddr, parent: &mut Option<Arc<()>>) -> Option<String> {
        let mut slot = self.slot.lock();
        if !self.enabled()
            || slot.as_ref().is_some_and(|s| {
                s.owner.strong_count() != 0
                    && (s.ticket.is_none() || s.issued.elapsed() < TICKET_TTL)
            })
        {
            return None;
        }
        let ticket = nonce()?;
        let owner = Arc::new(());
        *slot = Some(Slot {
            peer,
            owner: Arc::downgrade(&owner),
            issued: Instant::now(),
            ticket: Some(ticket.clone()),
        });
        *parent = Some(owner);
        Some(ticket)
    }

    fn claim(&self, peer: IpAddr, key: &str) -> Option<Weak<()>> {
        let mut slot = self.slot.lock();
        let s = slot.as_mut()?;
        if !self.enabled()
            || s.peer != peer
            || s.owner.strong_count() == 0
            || s.issued.elapsed() >= TICKET_TTL
            || s.ticket.as_deref() != Some(key)
        {
            return None;
        }
        s.ticket = None;
        Some(s.owner.clone())
    }

    fn valid(&self, owner: &Weak<()>) -> bool {
        self.enabled()
            && owner.strong_count() > 0
            && self
                .slot
                .lock()
                .as_ref()
                .is_some_and(|s| s.ticket.is_none() && s.owner.ptr_eq(owner))
    }

    pub fn revoke(&self, peer: Option<IpAddr>) {
        let mut slot = self.slot.lock();
        if slot
            .as_ref()
            .is_some_and(|s| peer.is_none() || peer == Some(s.peer))
        {
            *slot = None;
        }
    }

    fn finish(&self, owner: &Weak<()>) {
        let mut slot = self.slot.lock();
        if slot.as_ref().is_some_and(|s| s.owner.ptr_eq(owner)) {
            *slot = None;
        }
    }
}

pub async fn upgrade(
    ws: WebSocketUpgrade,
    State(st): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let peer = canonical_ip(addr.ip());
    if !st.microphone.same_origin(&headers)
        || !st.microphone.enabled()
        || !st.security.is_ip_trusted(peer)
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    ws.max_frame_size(FRAME)
        .max_message_size(FRAME)
        .on_upgrade(move |mut socket| async move {
            // The short-lived single-use ticket is never in a URL, cookie, log or telemetry.
            let Ok(Some(Ok(Message::Text(key)))) = timeout(TICKET_TTL, socket.recv()).await else {
                return;
            };
            let mic = &st.microphone;
            let Ok(_exclusive) = mic.device.try_lock() else {
                return;
            };
            let Some(owner) = mic.claim(peer, &key) else {
                return;
            };
            let allowed = || mic.valid(&owner) && st.security.is_ip_trusted(peer);
            #[cfg(target_os = "linux")]
            if allowed() {
                match pulse::Source::open(&allowed).await {
                    Ok(mut source) => {
                        if pump(&mut socket, &mut source.writer, allowed)
                            .await
                            .is_err()
                        {
                            mic.plugin.record_err();
                        }
                        // Close the browser side before waiting for the audio server.
                        drop(socket);
                        source.close().await;
                    }
                    Err(_) => {
                        mic.plugin.record_err();
                        let _ = socket.notify("backend-error").await;
                    }
                }
            }
            mic.finish(&owner);
        })
        .into_response()
}

trait Channel {
    async fn next(&mut self) -> Option<Message>;
    async fn notify(&mut self, text: &str) -> io::Result<()>;
}

impl Channel for WebSocket {
    async fn next(&mut self) -> Option<Message> {
        self.recv().await?.ok()
    }
    async fn notify(&mut self, text: &str) -> io::Result<()> {
        timeout(
            Duration::from_millis(500),
            self.send(Message::Text(text.into())),
        )
        .await
        .map_err(|_| io::ErrorKind::TimedOut)?
        .map_err(io::Error::other)
    }
}

async fn pump(
    conn: &mut impl Channel,
    sink: &mut impl Write,
    allowed: impl Fn() -> bool,
) -> io::Result<()> {
    if !allowed() {
        return Ok(());
    }
    conn.notify("ready").await?;
    let mut last = Instant::now();
    let mut credit = 10.0_f64;
    let mut last_write = last;
    while allowed() {
        let frame = match timeout(Duration::from_millis(200), conn.next()).await {
            Err(_) if last.elapsed() < IDLE => continue,
            Err(_) => return Err(io::ErrorKind::TimedOut.into()),
            Ok(Some(Message::Binary(data))) if data.len() == FRAME => data,
            Ok(None | Some(Message::Close(_))) => break,
            _ => return Err(io::ErrorKind::InvalidData.into()),
        };
        // No user-space queue. Short bursts are fine, sustained faster-than-real-time input isn't.
        let now = Instant::now();
        credit = (credit + now.duration_since(last).as_secs_f64() * 52.0).min(10.0);
        if credit < 1.0 || now.duration_since(last) > IDLE {
            return Err(io::ErrorKind::InvalidData.into());
        }
        credit -= 1.0;
        last = now;
        if !allowed() {
            break;
        }
        // One atomic non-blocking FIFO write (< PIPE_BUF); never retry stale speech.
        match sink.write(&frame) {
            Ok(FRAME) => {
                last_write = now;
                conn.notify("ack").await?;
            }
            Ok(_) => return Err(io::ErrorKind::WriteZero.into()),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock && last_write.elapsed() < IDLE => {
                conn.notify("drop").await?;
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
