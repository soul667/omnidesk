use std::time::Instant;

// A traced move extends the normal 16 bytes by one nonzero little-endian ID.
pub fn request(packet: &[u8]) -> Option<(u32, Instant)> {
    let id = u32::from_le_bytes(packet.get(16..)?.try_into().ok()?);
    (id != 0).then(|| (id, Instant::now()))
}

pub struct MoveTiming {
    pub id: u32,
    pub inject_us: u64,
    pub injected_us: u64,
    pub since: Instant,
}

impl MoveTiming {
    // Linux stamps the end of grab using wall time. Bound the inferred start
    // with monotonic elapsed time. This is temporal, not visual causality.
    pub fn match_frame(
        pending: &mut Option<Self>,
        capture_end_us: u64,
        duration_us: u64,
    ) -> Option<(Self, u64)> {
        let sample = pending.as_ref()?;
        let elapsed = sample.since.elapsed().as_micros() as u64;
        if elapsed > 1_000_000 {
            *pending = None;
            return None;
        }
        // An older capture can still be in the watch channel. Keep waiting.
        let end = capture_end_us.checked_sub(sample.injected_us)?;
        let wait = end.checked_sub(duration_us)?;
        let sample = pending.take()?;
        (end <= elapsed).then_some((sample, wait))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn opt_in_only() {
        let mut packet = [0; 20];
        assert!(request(&packet[..16]).is_none());
        assert!(request(&packet).is_none());
        packet[16..].copy_from_slice(&789u32.to_le_bytes());
        assert_eq!(request(&packet).unwrap().0, 789);
    }

    #[test]
    fn only_consume_once_after_injection() {
        let sample = |ms| {
            Some(MoveTiming {
                id: 7,
                inject_us: 12,
                injected_us: 500,
                since: Instant::now() - Duration::from_millis(ms),
            })
        };
        let mut p = sample(10);
        assert!(MoveTiming::match_frame(&mut p, 510, 20).is_none());
        let (matched, wait) = MoveTiming::match_frame(&mut p, 580, 20).unwrap();
        assert_eq!((matched.id, matched.inject_us, wait), (7, 12, 60));
        assert!(MoveTiming::match_frame(&mut p, 590, 20).is_none());
        assert!(MoveTiming::match_frame(&mut sample(1100), 580, 20).is_none());
        assert!(MoveTiming::match_frame(&mut sample(10), 9_000_000, 20).is_none());
    }
}
