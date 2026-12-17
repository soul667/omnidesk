use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::alloc::{alloc_zeroed, dealloc, Layout};
use std::ops::{Deref, DerefMut};
use std::ptr::NonNull;
use std::sync::{Arc, Weak};
use std::time::{SystemTime, UNIX_EPOCH};

pub type MonitorId = u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PixelFormat {
    Bgra8,
    Rgba8,
}

impl PixelFormat {
    #[inline]
    pub const fn bytes_per_pixel(self) -> usize {
        4
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    #[inline]
    pub fn clamp_to(self, max_w: u32, max_h: u32) -> Option<Self> {
        if self.x >= max_w || self.y >= max_h || self.w == 0 || self.h == 0 {
            return None;
        }
        let w = self.w.min(max_w - self.x);
        let h = self.h.min(max_h - self.y);
        Some(Self {
            x: self.x,
            y: self.y,
            w,
            h,
        })
    }

    #[inline]
    pub fn intersects(self, other: Self) -> bool {
        self.x < other.x.saturating_add(other.w)
            && self.x.saturating_add(self.w) > other.x
            && self.y < other.y.saturating_add(other.h)
            && self.y.saturating_add(self.h) > other.y
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonitorInfo {
    pub id: MonitorId,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub scale_milli: u32,
    pub is_primary: bool,
    pub is_virtual: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VirtualMonitorSpec {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub refresh_hz: u32,
}

/// 64-byte cache-line & AVX-512 aligned raw memory block.
/// Eliminates unaligned SIMD load penalties and returns to `FramePool` automatically on drop
/// to prevent Linux/macOS/Windows kernel page-fault (`clear_page_erms`) churn on 2K/4K frames.
pub struct AlignedRawBuf {
    ptr: NonNull<u8>,
    cap: usize,
    len: usize,
}

unsafe impl Send for AlignedRawBuf {}
unsafe impl Sync for AlignedRawBuf {}

impl AlignedRawBuf {
    pub const ALIGN: usize = 64;

    pub fn new_zeroed(len: usize) -> Self {
        let cap = len.max(Self::ALIGN).next_multiple_of(Self::ALIGN);
        let layout = Layout::from_size_align(cap, Self::ALIGN).expect("valid 64B aligned layout");
        let raw = unsafe { alloc_zeroed(layout) };
        let ptr = NonNull::new(raw).unwrap_or_else(|| std::alloc::handle_alloc_error(layout));
        Self { ptr, cap, len }
    }

    #[inline]
    pub fn capacity(&self) -> usize {
        self.cap
    }

    #[inline]
    pub fn resize_within_cap(&mut self, new_len: usize) {
        assert!(new_len <= self.cap);
        self.len = new_len;
    }

    #[inline]
    pub fn as_slice(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr(), self.len) }
    }

    #[inline]
    pub fn as_mut_slice(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.ptr.as_ptr(), self.len) }
    }
}

impl Drop for AlignedRawBuf {
    fn drop(&mut self) {
        let layout =
            Layout::from_size_align(self.cap, Self::ALIGN).expect("valid 64B aligned layout");
        unsafe { dealloc(self.ptr.as_ptr(), layout) };
    }
}

/// Bounded recycling pool of 64-byte aligned framebuffers.
/// Inspired by GStreamer `GstBufferPool` / FFmpeg `AVBufferPool` / Sunshine frame pool.
pub struct FramePool {
    max_cached: usize,
    free: Mutex<Vec<AlignedRawBuf>>,
    reused_count: std::sync::atomic::AtomicU64,
    alloc_count: std::sync::atomic::AtomicU64,
}

impl FramePool {
    pub fn new(max_cached: usize) -> Arc<Self> {
        Arc::new(Self {
            max_cached,
            free: Mutex::new(Vec::with_capacity(max_cached)),
            reused_count: std::sync::atomic::AtomicU64::new(0),
            alloc_count: std::sync::atomic::AtomicU64::new(0),
        })
    }

    pub fn checkout(self: &Arc<Self>, len: usize) -> PooledAlignedBytes {
        let mut guard = self.free.lock();
        if let Some(pos) = guard
            .iter()
            .position(|b| b.capacity() >= len && b.capacity() <= len * 2)
        {
            let mut buf = guard.swap_remove(pos);
            drop(guard);
            buf.resize_within_cap(len);
            // A backend can return a short/partial copy into a recycled buffer.
            // Unwritten rows must never inherit another capture's pixels.
            buf.as_mut_slice().fill(0);
            self.reused_count
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            return PooledAlignedBytes {
                buf: Some(buf),
                pool: Arc::downgrade(self),
            };
        }
        drop(guard);
        self.alloc_count
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        PooledAlignedBytes {
            buf: Some(AlignedRawBuf::new_zeroed(len)),
            pool: Arc::downgrade(self),
        }
    }

    pub fn stats(&self) -> (u64, u64, usize) {
        (
            self.reused_count.load(std::sync::atomic::Ordering::Relaxed),
            self.alloc_count.load(std::sync::atomic::Ordering::Relaxed),
            self.free.lock().len(),
        )
    }

    /// Releases excess cached framebuffers back to the OS during idle periods to minimize RSS memory.
    pub fn trim_to(&self, keep_max: usize) -> usize {
        let mut guard = self.free.lock();
        if guard.len() <= keep_max {
            return 0;
        }
        let dropped = guard.len() - keep_max;
        guard.truncate(keep_max);
        guard.shrink_to_fit();
        dropped
    }

    pub fn cached_bytes(&self) -> usize {
        self.free.lock().iter().map(|b| b.capacity()).sum()
    }
}

pub struct PooledAlignedBytes {
    buf: Option<AlignedRawBuf>,
    pool: Weak<FramePool>,
}

impl Deref for PooledAlignedBytes {
    type Target = [u8];
    #[inline]
    fn deref(&self) -> &[u8] {
        self.buf.as_ref().expect("buffer alive").as_slice()
    }
}

impl DerefMut for PooledAlignedBytes {
    #[inline]
    fn deref_mut(&mut self) -> &mut [u8] {
        self.buf.as_mut().expect("buffer alive").as_mut_slice()
    }
}

impl Drop for PooledAlignedBytes {
    fn drop(&mut self) {
        if let (Some(buf), Some(pool)) = (self.buf.take(), self.pool.upgrade()) {
            let mut guard = pool.free.lock();
            if guard.len() < pool.max_cached {
                guard.push(buf);
            }
        }
    }
}

impl std::fmt::Debug for PooledAlignedBytes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PooledAlignedBytes")
            .field("len", &self.len())
            .finish()
    }
}

/// Immutable-once-published zero-copy frame envelope shared via `Arc<FrameEnvelope>`.
#[derive(Debug)]
pub struct FrameEnvelope {
    pub monitor: MonitorInfo,
    pub format: PixelFormat,
    pub stride: usize,
    pub seq: u64,
    pub capture_ts_us: u64,
    pub capture_duration_us: u64,
    pub cursor: Option<(i32, i32)>,
    pub ai_roi_hints: Vec<Rect>,
    pub data: PooledAlignedBytes,
}

impl FrameEnvelope {
    #[inline]
    pub fn now_us() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_micros() as u64)
            .unwrap_or(0)
    }
}
