use super::*;
use std::collections::VecDeque;
use std::net::Ipv4Addr;

const PEER: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1));
const OTHER: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 2));
const ORIGIN: &str = "https://desktop.example:8443";

fn enabled() -> Microphone {
    let mic = Microphone::new(Some(ORIGIN.into()));
    mic.plugin.enabled.store(true, Ordering::Relaxed);
    mic
}

#[test]
fn host_opt_in_and_plugin_off_by_default() {
    for origin in [
        None,
        Some("http://desktop.example"),
        Some("https://*"),
        Some("https://foo/path"),
    ] {
        let mic = Microphone::new(origin.map(str::to_owned));
        mic.plugin.enabled.store(true, Ordering::Relaxed);
        assert!(mic.issue(PEER, &mut None).is_none());
    }
    let mic = Microphone::new(Some(ORIGIN.into()));
    assert!(!mic.plugin.snapshot().enabled);
    assert!(mic.issue(PEER, &mut None).is_none());
}

#[test]
fn origin_and_host_must_match_exactly_once() {
    let mic = enabled();
    let mut h = HeaderMap::new();
    h.insert(header::HOST, "desktop.example:8443".parse().unwrap());
    assert!(!mic.same_origin(&h));
    for bad in [
        "null",
        "https://desktop.example",
        "https://desktop.example.invalid:8443",
        "http://desktop.example:8443",
    ] {
        h.insert(header::ORIGIN, bad.parse().unwrap());
        assert!(!mic.same_origin(&h));
    }
    h.insert(header::ORIGIN, ORIGIN.parse().unwrap());
    assert!(mic.same_origin(&h));
    h.append(header::ORIGIN, ORIGIN.parse().unwrap());
    assert!(!mic.same_origin(&h));
    h.insert(header::ORIGIN, ORIGIN.parse().unwrap());
    h.insert(header::HOST, "other.example".parse().unwrap());
    assert!(!mic.same_origin(&h));
}

#[test]
fn one_shot_bound_to_peer_and_live_monitor() {
    let mic = enabled();
    let mut parent = None;
    let key = mic.issue(PEER, &mut parent).unwrap();
    assert!(mic.claim(OTHER, &key).is_none());
    assert!(mic.claim(PEER, "bogus").is_none());
    let owner = mic.claim(PEER, &key).unwrap();
    assert!(mic.claim(PEER, &key).is_none());
    assert!(mic.issue(PEER, &mut None).is_none());
    assert!(mic.valid(&owner));
    drop(parent);
    assert!(!mic.valid(&owner));
    let mut next = None;
    let key = mic.issue(OTHER, &mut next).unwrap();
    let new_owner = mic.claim(OTHER, &key).unwrap();
    mic.finish(&owner);
    mic.revoke(Some(PEER));
    assert!(mic.valid(&new_owner));
    mic.revoke(Some(OTHER));
    assert!(!mic.valid(&new_owner));
}

#[test]
fn expiry_disable_and_parent_loss_during_handshake() {
    let mic = enabled();
    let mut parent = None;
    let expired = mic.issue(PEER, &mut parent).unwrap();
    mic.slot.lock().as_mut().unwrap().issued -= TICKET_TTL;
    assert!(mic.claim(PEER, &expired).is_none());
    let orphan = mic.issue(PEER, &mut parent).unwrap();
    drop(parent.take());
    assert!(mic.claim(PEER, &orphan).is_none());
    let current = mic.issue(PEER, &mut parent).unwrap();
    let owner = mic.claim(PEER, &current).unwrap();
    mic.plugin.enabled.store(false, Ordering::Relaxed);
    assert!(!mic.valid(&owner));
    mic.revoke(None);
    mic.plugin.enabled.store(true, Ordering::Relaxed);
    assert!(!mic.valid(&owner));
}

#[derive(Default)]
struct Fake {
    incoming: VecDeque<Message>,
    replies: Vec<String>,
}

impl Channel for Fake {
    async fn next(&mut self) -> Option<Message> {
        self.incoming.pop_front()
    }
    async fn notify(&mut self, text: &str) -> io::Result<()> {
        self.replies.push(text.into());
        Ok(())
    }
}

#[tokio::test]
async fn silent_channel_times_out_without_writing() {
    struct Silent;
    impl Channel for Silent {
        async fn next(&mut self) -> Option<Message> {
            std::future::pending().await
        }
        async fn notify(&mut self, text: &str) -> io::Result<()> {
            assert_eq!(text, "ready");
            Ok(())
        }
    }
    let mut sink = Vec::new();
    let result = timeout(
        IDLE + Duration::from_secs(2),
        pump(&mut Silent, &mut sink, || true),
    )
    .await
    .unwrap();
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::TimedOut);
    assert!(sink.is_empty());
}

#[tokio::test]
async fn synthetic_pcm_to_mock_writer_and_disconnect() {
    let pcm: Vec<u8> = (0..480_i16).flat_map(|i| (i - 240).to_le_bytes()).collect();
    let mut conn = Fake::default();
    conn.incoming.extend([
        Message::Binary(pcm.clone()),
        Message::Close(None),
        Message::Binary(pcm.clone()),
    ]);
    let mut sink = Vec::new();
    pump(&mut conn, &mut sink, || true).await.unwrap();
    assert_eq!(sink, pcm);
    assert_eq!(conn.replies, ["ready", "ack"]);
}

#[tokio::test]
async fn no_writes_if_revoked_before_setup_or_during_receive() {
    for allowed_checks in [0, 2] {
        let mut conn = Fake::default();
        conn.incoming.push_back(Message::Binary(vec![1; FRAME]));
        let mut sink = Vec::new();
        let count = std::cell::Cell::new(0);
        pump(&mut conn, &mut sink, || {
            count.set(count.get() + 1);
            count.get() <= allowed_checks
        })
        .await
        .unwrap();
        assert!(sink.is_empty());
        assert!(!conn.replies.iter().any(|s| s == "ack"));
    }
}

#[tokio::test]
async fn rejects_control_frames_wrong_sizes_and_floods() {
    for msg in [
        Message::Text("no".into()),
        Message::Binary(vec![]),
        Message::Binary(vec![0; FRAME - 1]),
        Message::Binary(vec![0; FRAME + 1]),
    ] {
        let mut conn = Fake::default();
        conn.incoming.push_back(msg);
        let mut sink = Vec::new();
        assert!(pump(&mut conn, &mut sink, || true).await.is_err());
        assert!(sink.is_empty());
    }
    let mut conn = Fake::default();
    conn.incoming
        .extend((0..50).map(|_| Message::Binary(vec![0; FRAME])));
    assert!(pump(&mut conn, &mut Vec::new(), || true).await.is_err());
}

#[tokio::test]
async fn backpressure_drops_old_frame_and_broken_pipe_fails_closed() {
    struct Full(bool);
    impl Write for Full {
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            if std::mem::take(&mut self.0) {
                Err(io::ErrorKind::WouldBlock.into())
            } else {
                Err(io::ErrorKind::BrokenPipe.into())
            }
        }
    }
    let mut conn = Fake::default();
    conn.incoming
        .extend((0..2).map(|_| Message::Binary(vec![0; FRAME])));
    let err = pump(&mut conn, &mut Full(true), || true).await.unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::BrokenPipe);
    assert_eq!(conn.replies, ["ready", "drop"]);
    assert!(conn.incoming.is_empty());
}
