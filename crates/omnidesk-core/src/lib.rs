pub mod cursor_overlay;
pub mod frame;
pub mod plugin;
pub mod security;
pub mod simd_dirty;

pub use cursor_overlay::CursorOverlayPlugin;
pub use frame::{
    AlignedRawBuf, FrameEnvelope, FramePool, MonitorId, MonitorInfo, PixelFormat,
    PooledAlignedBytes, Rect, VirtualMonitorSpec,
};
pub use plugin::{
    CaptureBackend, CodecPlugin, CodecTag, EncodedPacket, FrameFilterPlugin, GuardedFrame, InputEvent,
    InputFilterPlugin, InputInjectorBackend, NetQualityProfile, OmniKernel, PluginKind,
    PluginStatusSnapshot, PluginTelemetryNode, VirtualDisplayBackend,
};
pub use security::{
    canonical_ip, is_loopback_ip, render_qr_svg, verify_totp_code, IpCidrRule, OnlineStreamGuard,
    SecurityConfig, SecurityGuard, TrustedDeviceIp, DEFAULT_INITIAL_PASSWORD,
};
pub use simd_dirty::{
    redact_rect_in_place, rows_equal_simd, scan_dirty_tiles, DirtyScanResult, DirtyTile, TILE_SIZE,
};
