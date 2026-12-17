use crate::capture_scheduler::MonitorCaptureScheduler;
use crate::clipboard::{Clipboard, Failure, Revision, System};
use crate::ime_plugin::{ImeSwitchMode, ImeSwitcherPlugin};
use crate::microphone::{self, Microphone};
use crate::practical_plugins::{
    curtain::{Curtain, ID as CURTAIN_ID},
    resolve_config_file_path, resolve_default_plugin_dir, PracticalPluginsHub, QuickDockPrefs,
};
use crate::web_ui::STUDIO_HTML;
use axum::body::{Body, Bytes};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, DefaultBodyLimit, Path, Query, State};
use axum::http::{header, HeaderMap, Request, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use omnidesk_ai::{
    encode_frame_jpeg_bytes, encode_frame_png_bytes, shm_path_for_monitor, AiActivityDigestPlugin,
    AiBridgeClient, JsonRpcRequest, McpServiceContext, ShmFrameTapPlugin,
};
use omnidesk_codecs::{probe_hardware_encoders, HwEncoderCapability, SimdAdaptiveTileCodec};
use omnidesk_core::{
    canonical_ip, is_loopback_ip, render_qr_svg, scan_dirty_tiles, CaptureBackend, CodecPlugin,
    CursorOverlayPlugin, FrameEnvelope, GuardedFrame, InputEvent, InputInjectorBackend, MonitorId,
    NetQualityProfile, OmniKernel, PluginKind, PluginTelemetryNode, SecurityGuard,
    VirtualDisplayBackend, VirtualMonitorSpec, DEFAULT_INITIAL_PASSWORD,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use tower_http::cors::CorsLayer;
use tracing::info;

mod keys;

#[derive(Clone)]
pub struct AppState {
    pub os_name: &'static str,
    pub kernel: Arc<OmniKernel>,
    pub security: Arc<SecurityGuard>,
    pub security_telemetry: Arc<PluginTelemetryNode>,
    pub scheduler: Arc<MonitorCaptureScheduler>,
    pub capture: Arc<dyn CaptureBackend>,
    pub virtual_display: Arc<dyn VirtualDisplayBackend>,
    pub input: Arc<dyn InputInjectorBackend>,
    pub shm_tap: Arc<ShmFrameTapPlugin>,
    pub digest_plugin: Arc<AiActivityDigestPlugin>,
    pub ai_bridge: AiBridgeClient,
    pub mcp_ctx: McpServiceContext,
    pub codec_telemetry: Arc<PluginTelemetryNode>,
    pub ime_plugin: Arc<ImeSwitcherPlugin>,
    pub microphone: Arc<Microphone>,
    pub practical: Arc<PracticalPluginsHub>,
    pub layout_supported: bool,
    pub clipboard_telemetry: Arc<PluginTelemetryNode>,
    clipboard: Arc<Mutex<Clipboard>>,
    pub hw_caps: HwEncoderCapability,
}

pub async fn run_http_server(state: AppState, bind: SocketAddr) -> anyhow::Result<()> {
    let cfg = state.security.config_snapshot();
    info!(
        "OmniDesk Device Auth ready: TOTP 2FA={}, Trusted IPs={}",
        cfg.totp_enabled,
        cfg.trusted_devices.len()
    );

    let app = Router::new()
        .route("/", get(index_html))
        .route("/api/auth/status", get(api_auth_status))
        .route("/api/auth/login", post(api_auth_login))
        .route("/api/auth/logout", post(api_auth_logout))
        .route("/api/security/overview", get(api_security_overview))
        .route("/api/security/password", post(api_security_password))
        .route("/api/security/flags", post(api_security_flags))
        .route("/api/security/device", post(api_security_device))
        .route("/api/security/rotate-totp", post(api_security_rotate_totp))
        .route("/api/stream/settings", post(api_stream_settings))
        .route("/api/status", get(api_status))
        .route("/api/monitors", get(api_monitors))
        .route("/api/monitors/:monitor_id/thumb", get(api_monitor_thumb))
        .route("/api/virtual-monitors", post(api_create_virtual_monitor))
        .route(
            "/api/virtual-monitors/:name",
            delete(api_delete_virtual_monitor),
        )
        .route("/api/plugins", get(api_list_plugins))
        .route("/api/plugins/curtain/status", get(api_curtain_status))
        .route("/api/plugins/:id/toggle", post(api_toggle_plugin))
        .route("/api/plugins/:id/config", post(api_config_plugin))
        .route("/api/plugins/snapshot/:monitor_id", get(api_plugin_snapshot))
        .route("/api/plugins/chord", post(api_plugin_chord))
        .route(
            "/api/plugins/quick-dock",
            get(api_quick_dock_get).post(api_quick_dock_set),
        )
        .route(
            "/api/plugins/files",
            get(api_plugin_files_list).post(api_plugin_file_upload),
        )
        .route("/api/plugins/files/:name", get(api_plugin_file_download))
        .route("/api/ime/status", get(api_ime_status))
        .route("/api/ime/switch", post(api_ime_switch))
        .route("/api/windows", get(api_windows_list))
        .route("/api/windows/:id/icon", get(api_window_icon))
        .route("/api/windows/layout", post(api_windows_layout))
        .route("/api/windows/move", post(api_windows_move))
        .route("/api/windows/activate", post(api_windows_activate))
        .route("/api/windows/close", post(api_windows_close))
        .route("/api/windows/switch-app", post(api_windows_switch_app))
        .route("/api/clipboard", get(api_clipboard_get).post(api_clipboard_set))
        .route("/api/ai/dx-mouse", post(api_dx_mouse_act))
        .route("/api/ai/vlm", post(api_vlm_inspect))
        .route("/mcp", post(api_mcp_rpc))
        .route("/ws/stream/:monitor_id", get(ws_stream_monitor))
        .route("/ws/microphone", get(microphone::upgrade))
        .layer(DefaultBodyLimit::max(256 * 1024 * 1024))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            trusted_ip_middleware,
        ))
        .layer(CorsLayer::permissive())
        .with_state(state.clone());

    info!("OmniDesk Studio (TCP_NODELAY) listening on http://{}", bind);
    let listener = tokio::net::TcpListener::bind(bind).await?;
    let server = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .tcp_nodelay(true);
    #[cfg(target_os = "linux")]
    if state.layout_supported {
        let result = state
            .practical
            .layouts
            .serve_until_shutdown(state.capture, std::future::IntoFuture::into_future(server))
            .await;
        // Active WebSockets may never reach their usual disconnect handlers.
        let curtain = state.practical.curtain.shutdown().await;
        if curtain["restore_needed"] == true {
            tracing::warn!(error = %curtain["error"], "curtain restoration not confirmed on exit");
        }
        return result;
    }
    server.await?;
    Ok(())
}

/// Stranger IPs may load `/` and `/api/auth/*` to complete Password + 2FA login;
/// once verified, their IP is added to `trusted_devices` and enters directly without re-prompting.
async fn trusted_ip_middleware(
    State(st): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    req: Request<Body>,
    next: Next,
) -> Response {
    let t0 = Instant::now();
    let peer_ip = canonical_ip(peer_addr.ip());
    let path = req.uri().path();

    if path == "/" || path.starts_with("/api/auth/") {
        st.security_telemetry
            .record_ok(t0.elapsed().as_micros() as u64);
        return next.run(req).await;
    }

    if !st.security.is_ip_trusted(peer_ip) {
        st.security_telemetry
            .record_ok(t0.elapsed().as_micros() as u64);
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({
                "ok": false,
                "requires_login": true,
                "client_ip": peer_ip.to_string(),
                "message": "Unfamiliar IP requires Password + 2FA login"
            })),
        )
            .into_response();
    }

    st.security_telemetry
        .record_ok(t0.elapsed().as_micros() as u64);
    next.run(req).await
}

async fn index_html() -> Html<&'static str> {
    Html(STUDIO_HTML)
}

async fn api_auth_status(
    State(st): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
) -> Json<Value> {
    let ip = canonical_ip(peer_addr.ip());
    let trusted = st.security.is_ip_trusted(ip);
    let cfg = st.security.config_snapshot();
    Json(json!({
        "ip": ip.to_string(),
        "is_loopback": is_loopback_ip(ip),
        "authenticated": trusted,
        "totp_enabled": cfg.totp_enabled,
    }))
}

#[derive(Deserialize)]
struct LoginReq {
    password: String,
    code: String,
}

async fn api_auth_login(
    State(st): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<LoginReq>,
) -> Response {
    let ip = canonical_ip(peer_addr.ip());
    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("Browser");

    match st
        .security
        .authenticate_and_whitelist_ip(ip, &req.password, &req.code, ua)
    {
        Ok(device) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "device": device })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn api_auth_logout(
    State(st): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
) -> Json<Value> {
    let ip = canonical_ip(peer_addr.ip());
    st.microphone.revoke(Some(ip));
    let _ = st.security.remove_trusted_ip(&ip.to_string());
    Json(json!({ "ok": true, "removed_ip": ip }))
}

async fn api_security_overview(
    State(st): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
) -> Json<Value> {
    let viewer_ip = canonical_ip(peer_addr.ip()).to_string();
    let cfg = st.security.config_snapshot();
    let uri = st.security.otpauth_uri();
    let qr_svg = render_qr_svg(&uri, "#09090b", "#ffffff").unwrap_or_default();
    let online_set = st.security.online_ips_set();

    let devices: Vec<Value> = cfg
        .trusted_devices
        .iter()
        .map(|d| {
            json!({
                "ip": d.ip,
                "platform_tag": d.platform_tag,
                "auth_method": d.auth_method,
                "first_seen_unix": d.first_seen_unix,
                "last_seen_unix": d.last_seen_unix,
                "connect_count": d.connect_count,
                "is_self": d.ip == viewer_ip,
                "is_online": online_set.contains(&d.ip),
            })
        })
        .collect();

    let pending: Vec<Value> = st
        .security
        .pending_stranger_ips()
        .into_iter()
        .map(|(ip, ts)| json!({ "ip": ip, "last_seen_unix": ts }))
        .collect();

    Json(json!({
        "your_ip": viewer_ip,
        "total_connected_devices": devices.len(),
        "online_devices_count": online_set.len(),
        "totp_enabled": cfg.totp_enabled,
        "require_auth_on_loopback": cfg.require_auth_on_loopback,
        "is_default_password": cfg.is_default_password,
        "default_password_hint": if cfg.is_default_password { Some(DEFAULT_INITIAL_PASSWORD) } else { None },
        "totp_secret_base32": cfg.totp_secret_base32,
        "otpauth_uri": uri,
        "totp_qr_svg": qr_svg,
        "trusted_devices": devices,
        "pending_stranger_ips": pending,
    }))
}

#[derive(Deserialize)]
struct UpdatePasswordReq {
    new_password: String,
}

async fn api_security_password(
    State(st): State<AppState>,
    Json(req): Json<UpdatePasswordReq>,
) -> impl IntoResponse {
    match st.security.update_password(&req.new_password) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e.to_string() })),
        ),
    }
}

#[derive(Deserialize)]
struct SecurityFlagsReq {
    totp_enabled: Option<bool>,
    require_auth_on_loopback: Option<bool>,
}

async fn api_security_flags(
    State(st): State<AppState>,
    Json(req): Json<SecurityFlagsReq>,
) -> Json<Value> {
    match st
        .security
        .update_flags(req.totp_enabled, req.require_auth_on_loopback)
    {
        Ok(()) => Json(json!({ "ok": true })),
        Err(e) => Json(json!({ "ok": false, "error": e.to_string() })),
    }
}

#[derive(Deserialize)]
struct DeviceIpOpReq {
    op: String,
    ip: String,
}

async fn api_security_device(
    State(st): State<AppState>,
    Json(req): Json<DeviceIpOpReq>,
) -> impl IntoResponse {
    let res = match req.op.as_str() {
        "add" => st.security.manual_add_ip(&req.ip),
        "remove" => st.security.remove_trusted_ip(&req.ip),
        other => Err(anyhow::anyhow!("unknown op '{other}'")),
    };
    match res {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e.to_string() })),
        ),
    }
}

async fn api_security_rotate_totp(State(st): State<AppState>) -> Json<Value> {
    match st.security.rotate_totp_secret() {
        Ok(secret) => Json(json!({ "ok": true, "totp_secret_base32": secret })),
        Err(e) => Json(json!({ "ok": false, "error": e.to_string() })),
    }
}

#[derive(Deserialize)]
struct StreamSettingsReq {
    fps: u32,
}

async fn api_stream_settings(
    State(st): State<AppState>,
    Json(req): Json<StreamSettingsReq>,
) -> Json<Value> {
    st.scheduler.set_target_fps(req.fps);
    Json(json!({ "ok": true, "target_fps": st.scheduler.target_fps() }))
}

async fn api_status(State(st): State<AppState>) -> Json<Value> {
    let (reused, allocated, cached) = st.kernel.frame_pool.stats();
    let dx_ready = st
        .ai_bridge
        .dx_mouse_status()
        .await
        .map(|v| v.get("status").and_then(|s| s.as_str()) == Some("ready"))
        .unwrap_or(false);

    let simd_backend = {
        #[cfg(target_arch = "x86_64")]
        {
            if std::arch::is_x86_feature_detected!("avx2") {
                "AVX2 256-bit"
            } else {
                "u64-wide"
            }
        }
        #[cfg(target_arch = "aarch64")]
        {
            "NEON 128-bit"
        }
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        {
            "u64-wide"
        }
    };

    Json(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "os": st.os_name,
        "arch": std::env::consts::ARCH,
        "simd_backend": simd_backend,
        "target_fps": st.scheduler.target_fps(),
        "active_viewers": st.scheduler.active_viewer_counts(),
        "frame_pool": {
            "reused": reused,
            "allocated": allocated,
            "free_cached": cached,
        },
        "hardware_encoders": st.hw_caps,
        "dx_mouse_ready": dx_ready,
        "mcp_http_endpoint": "/mcp",
    }))
}

async fn api_monitors(State(st): State<AppState>) -> Json<Value> {
    st.scheduler.sync_monitor_workers();
    let monitors = st.kernel.monitors();
    let digests = st.digest_plugin.snapshot();
    let shm_paths = st.shm_tap.active_paths();
    let viewers = st.scheduler.active_viewer_counts();

    let items: Vec<Value> = monitors
        .iter()
        .map(|m| {
            json!({
                "monitor": m,
                "active_viewers": viewers.get(&m.id).copied().unwrap_or(0),
                "shm_path": shm_paths.get(&m.id).cloned().unwrap_or_else(|| shm_path_for_monitor(m.id).display().to_string()),
                "ai_digest": digests.get(&m.id),
            })
        })
        .collect();

    Json(json!({ "monitors": items }))
}

async fn api_monitor_thumb(
    State(st): State<AppState>,
    Path(monitor_id): Path<MonitorId>,
) -> Response {
    // No independent JPEG cache: reuse only a current checked stream frame.
    let guarded = match st.kernel.export_frame(st.capture.clone(), monitor_id, false).await {
        Ok(f) => f,
        Err(e) => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "ok": false, "error": e.to_string() })),
            )
                .into_response();
        }
    };

    let Ok(frame) = guarded.pixels(&st.kernel).cloned() else {
        return StatusCode::CONFLICT.into_response();
    };
    let encoded =
        tokio::task::spawn_blocking(move || encode_frame_jpeg_bytes(&frame, None, 360, 74)).await;
    match encoded {
        Ok(Ok(_)) if guarded.pixels(&st.kernel).is_err() => StatusCode::CONFLICT.into_response(),
        Ok(Ok((jpeg_bytes, _, _))) => {
            (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, "image/jpeg"),
                    (header::CACHE_CONTROL, "no-store, max-age=0"),
                ],
                jpeg_bytes,
            )
                .into_response()
        }
        _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[derive(Deserialize)]
struct ClipboardSetReq {
    text: String,
    #[serde(default)]
    type_into_focus: bool,
    #[serde(default)]
    automatic: bool,
    base: Option<Revision>,
}

#[derive(Deserialize)]
struct ClipboardGetQuery {
    since: Option<u64>,
    epoch: Option<String>,
}

fn clipboard_allowed(st: &AppState, automatic: bool) -> bool {
    st.clipboard_telemetry.enabled.load(Ordering::Relaxed)
        && (!automatic || st.practical.clipboard_auto_sync.enabled.load(Ordering::Relaxed))
}

fn clipboard_error(st: &AppState, failure: Failure) -> Response {
    let (status, error) = match failure {
        Failure::Disabled => (StatusCode::FORBIDDEN, "剪贴板桥接或自动同步已关闭"),
        Failure::Conflict => (StatusCode::CONFLICT, "远端内容已变化，请重新同步"),
        Failure::Read => (StatusCode::BAD_GATEWAY, "无法读取或验证远端剪贴板"),
        Failure::Write => (StatusCode::BAD_GATEWAY, "未能确认远端剪贴板写入"),
    };
    st.clipboard_telemetry.record_err();
    (status, Json(json!({"ok": false, "synced_os": false, "error": error,
        "bridge": clipboard_allowed(st, false),
        "auto_sync": st.practical.clipboard_auto_sync.enabled.load(Ordering::Relaxed)
    }))).into_response()
}

async fn api_clipboard_get(
    State(st): State<AppState>,
    Query(q): Query<ClipboardGetQuery>,
) -> Response {
    let automatic = q.since.is_some();
    let t0 = Instant::now();
    let mut clipboard = st.clipboard.lock().await;
    if !clipboard_allowed(&st, automatic) {
        return clipboard_error(&st, Failure::Disabled);
    }
    // Read through instead of trusting a cached sequence while a watcher sleeps.
    let (rev, text) = match clipboard.observe().await {
        Ok(snapshot) => snapshot,
        Err(e) => return clipboard_error(&st, e),
    };
    if !clipboard_allowed(&st, automatic) {
        return clipboard_error(&st, Failure::Disabled);
    }
    let changed = q.since != Some(rev.seq) || q.epoch.as_ref() != Some(&rev.epoch);
    let mut body = json!({"ok": true, "changed": changed, "seq": rev.seq, "epoch": rev.epoch,
        "auto_sync": clipboard_allowed(&st, true)});
    if changed {
        body["text"] = json!(text);
    }
    st.clipboard_telemetry.record_ok(t0.elapsed().as_micros() as u64);
    ([(header::CACHE_CONTROL, "no-store")], Json(body)).into_response()
}

async fn api_clipboard_set(
    State(st): State<AppState>,
    Json(req): Json<ClipboardSetReq>,
) -> Response {
    if req.automatic && (req.base.is_none() || req.type_into_focus) {
        return clipboard_error(&st, Failure::Conflict);
    }
    let t0 = Instant::now();
    let mut clipboard = st.clipboard.lock().await;
    let allowed = || clipboard_allowed(&st, req.automatic);
    let rev = match clipboard.store(&req.text, req.base.as_ref(), allowed).await {
        Ok(rev) => rev,
        Err(e) => return clipboard_error(&st, e),
    };
    if !allowed() {
        return clipboard_error(&st, Failure::Disabled);
    }
    if req.type_into_focus {
        let mut ev = InputEvent::Text { text: req.text.clone() };
        if req.text.is_empty() || !st.kernel.run_input_filters(&mut ev)
            || st.input.inject(&ev, &st.kernel.monitors()).is_err()
        {
            st.clipboard_telemetry.record_err();
            return (StatusCode::BAD_GATEWAY, Json(json!({"ok": false, "synced_os": true,
                "error": "剪贴板已写入，但直接输入失败"}))).into_response();
        }
    }
    st.clipboard_telemetry.record_ok(t0.elapsed().as_micros() as u64);
    Json(json!({"ok": true, "synced_os": true, "seq": rev.seq, "epoch": rev.epoch,
        "auto_sync": clipboard_allowed(&st, true), "chars": req.text.chars().count()})).into_response()
}

async fn api_create_virtual_monitor(
    State(st): State<AppState>,
    Json(spec): Json<VirtualMonitorSpec>,
) -> impl IntoResponse {
    match st.virtual_display.create_virtual_monitor(spec) {
        Ok(info) => {
            st.scheduler.sync_monitor_workers();
            (StatusCode::OK, Json(json!({ "ok": true, "monitor": info })))
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e.to_string() })),
        ),
    }
}

async fn api_delete_virtual_monitor(
    State(st): State<AppState>,
    Path(name): Path<String>,
) -> impl IntoResponse {
    match st.virtual_display.remove_virtual_monitor(&name) {
        Ok(()) => {
            st.scheduler.sync_monitor_workers();
            (StatusCode::OK, Json(json!({ "ok": true })))
        }
        Err(e) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": e.to_string() })),
        ),
    }
}

async fn api_list_plugins(State(st): State<AppState>) -> Json<Value> {
    Json(json!({ "plugins": st.kernel.list_plugins() }))
}

async fn api_curtain_status(State(st): State<AppState>) -> Json<Value> {
    Json(st.practical.curtain.status().await)
}

// Run to completion even when the HTTP client goes away mid-command.
pub(crate) fn curtain_job(
    curtain: Arc<Curtain>,
    kernel: Arc<OmniKernel>,
    scheduler: Arc<MonitorCaptureScheduler>,
    request: Option<bool>,
) -> tokio::task::JoinHandle<Value> {
    tokio::spawn(async move {
        curtain.sync(request, || {
            (scheduler.total_active_viewers() > 0, kernel.monitors())
        }).await
    })
}

async fn sync_curtain(st: &AppState, request: Option<bool>) -> Value {
    curtain_job(
        st.practical.curtain.clone(),
        st.kernel.clone(),
        st.scheduler.clone(),
        request,
    )
    .await
    .unwrap_or_else(|_| json!({"id": CURTAIN_ID, "ok": false, "error": "unverified"}))
}

#[derive(Deserialize)]
struct ToggleReq {
    enabled: bool,
}

async fn api_toggle_plugin(
    State(st): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<ToggleReq>,
) -> Json<Value> {
    if id == CURTAIN_ID {
        return Json(sync_curtain(&st, Some(req.enabled)).await);
    }
    if id == microphone::ID && !st.microphone.same_origin(&headers) {
        return Json(json!({
            "ok": false, "error": "Microphone requires the configured HTTPS origin"
        }));
    }
    let ok = st.kernel.set_plugin_enabled(&id, req.enabled);
    if id == microphone::ID && !req.enabled {
        st.microphone.revoke(None);
    } else if id == "window.remote_screen_cage" {
        st.practical.reset_window_cage_baseline();
    }
    Json(json!({ "ok": ok, "id": id, "enabled": req.enabled }))
}

#[derive(Deserialize)]
struct WindowMoveReq {
    window_id: u32,
    monitor_id: u32,
    // Optional for existing overview clients. A polled dock row may be stale.
    monitor_name: Option<String>,
    app_class: Option<String>,
    pid: Option<u32>,
    #[serde(default = "default_true")]
    activate: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Deserialize)]
struct WindowIdReq {
    window_id: u32,
}

// Fixed 32×32 RGBA; no icon data is included in periodic window lists.
async fn api_window_icon(State(st): State<AppState>, Path(id): Path<u32>) -> impl IntoResponse {
    if st.layout_supported {
        let icon = tokio::task::spawn_blocking(move || {
            omnidesk_platform::window_manager::window_icon_rgba(id)
        }).await;
        if let Ok(Ok(bytes)) = icon {
            if !bytes.is_empty() {
                return ([(header::CACHE_CONTROL, "no-store")], bytes).into_response();
            }
        }
    }
    StatusCode::NO_CONTENT.into_response()
}

fn view_id(headers: &HeaderMap) -> &str {
    headers
        .get("x-omnidesk-view")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
}

async fn api_windows_layout(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(action): Json<crate::layout::Action>,
) -> Json<Value> {
    if !st.layout_supported {
        return Json(json!({"ok": false, "error": "单屏收拢需要 Linux X11"}));
    }
    let tab = view_id(&headers).to_owned();
    let result = tokio::task::spawn_blocking(move || {
        st.practical.layouts.change(&tab, action, st.capture.as_ref())
    })
    .await;
    match result {
        Ok(Ok(layout)) => Json(json!({"ok": true, "layout": layout})),
        Ok(Err(e)) => Json(json!({"ok": false, "error": e.to_string()})),
        Err(_) => Json(json!({"ok": false, "error": "布局操作中断，请刷新"})),
    }
}

async fn api_windows_list(State(st): State<AppState>, headers: HeaderMap) -> Json<Value> {
    let hub = st.practical.clone();
    let tab = view_id(&headers).to_owned();
    let scheduler = st.scheduler.clone();
    let kernel = st.kernel.clone();
    let res = tokio::task::spawn_blocking(move || {
        if st.layout_supported {
            scheduler.sync_monitor_workers();
        }
        let layout = hub.layouts.status(&tab);
        let monitors = kernel.monitors();
        (omnidesk_platform::list_desktop_windows(&monitors), layout, monitors)
    })
    .await;

    let cage_enabled = st
        .practical
        .window_cage
        .enabled
        .load(Ordering::Relaxed);
    let active_remote_monitor = st.practical.active_remote_monitor();
    let last_caged_title = st.practical.last_caged_title();

    match res {
        Ok((Ok(windows), layout, monitors)) => Json(json!({
            "ok": true,
            "layout": layout,
            "layout_supported": st.layout_supported,
            "monitors": monitors,
            "windows": windows,
            "cage_enabled": cage_enabled,
            "active_remote_monitor": active_remote_monitor,
            "last_caged_title": last_caged_title,
        })),
        Ok((Err(e), layout, _)) => Json(json!({
            "ok": false,
            "layout": layout,
            "error": e.to_string(),
            "monitors": st.kernel.monitors(),
            "windows": [],
            "cage_enabled": cage_enabled,
            "active_remote_monitor": active_remote_monitor,
        })),
        Err(e) => Json(json!({
            "ok": false,
            "error": e.to_string(),
            "monitors": st.kernel.monitors(),
            "windows": [],
            "cage_enabled": cage_enabled,
            "active_remote_monitor": active_remote_monitor,
        })),
    }
}

async fn api_windows_move(
    State(st): State<AppState>,
    Json(req): Json<WindowMoveReq>,
) -> Json<Value> {
    let monitors = st.kernel.monitors();
    let Some(target) = monitors.iter().find(|m| m.id == req.monitor_id).cloned() else {
        return Json(json!({ "ok": false, "error": "target monitor not found" }));
    };
    let wid = req.window_id;
    let act = req.activate;
    let res = tokio::task::spawn_blocking(move || {
        st.practical.layouts.manual_move(|| {
            if let (Some(name), Some(class)) = (req.monitor_name, req.app_class) {
                let monitors = st.capture.list_monitors()?;
                let live = monitors.iter().find(|m| m.id == target.id && m.name == name && !m.is_virtual)
                    .ok_or_else(|| anyhow::anyhow!("屏幕已改变，请刷新"))?;
                let windows = omnidesk_platform::list_desktop_windows(&monitors)?;
                anyhow::ensure!(windows.iter().any(|w| w.id == wid && w.app_class == class && w.pid == req.pid),
                    "窗口已改变，请刷新");
                return omnidesk_platform::move_window_to_monitor(wid, live, act);
            }
            omnidesk_platform::move_window_to_monitor(wid, &target, act)
        })
    })
    .await;
    match res {
        Ok(Ok(())) => Json(json!({ "ok": true, "window_id": wid, "monitor_id": req.monitor_id })),
        Ok(Err(e)) => Json(json!({ "ok": false, "error": e.to_string() })),
        Err(e) => Json(json!({ "ok": false, "error": e.to_string() })),
    }
}

async fn api_windows_activate(Json(req): Json<WindowIdReq>) -> Json<Value> {
    let wid = req.window_id;
    let res = tokio::task::spawn_blocking(move || omnidesk_platform::activate_desktop_window(wid)).await;
    match res {
        Ok(Ok(())) => Json(json!({ "ok": true, "window_id": wid })),
        Ok(Err(e)) => Json(json!({ "ok": false, "error": e.to_string() })),
        Err(e) => Json(json!({ "ok": false, "error": e.to_string() })),
    }
}

async fn api_windows_close(Json(req): Json<WindowIdReq>) -> Json<Value> {
    let wid = req.window_id;
    let res = tokio::task::spawn_blocking(move || omnidesk_platform::close_desktop_window(wid)).await;
    match res {
        Ok(Ok(())) => Json(json!({ "ok": true, "window_id": wid })),
        Ok(Err(e)) => Json(json!({ "ok": false, "error": e.to_string() })),
        Err(e) => Json(json!({ "ok": false, "error": e.to_string() })),
    }
}

#[derive(Deserialize)]
struct SwitchAppReq {
    app_class: String,
    pid: Option<u32>,
    #[serde(default)]
    title_hint: String,
    #[serde(default)]
    window_id: Option<u32>,
}

async fn api_windows_switch_app(
    State(st): State<AppState>,
    Json(req): Json<SwitchAppReq>,
) -> Json<Value> {
    let monitors = st.kernel.monitors();
    let mons_clone = monitors.clone();
    let app_q = req.app_class.trim().to_lowercase();
    let title_q = req.title_hint.trim().to_lowercase();
    let target_wid = req.window_id;

    let res = tokio::task::spawn_blocking(move || -> anyhow::Result<Option<omnidesk_platform::DesktopWindowInfo>> {
        let wins = omnidesk_platform::list_desktop_windows(&mons_clone)?;
        // An explicit selection must never fall through to a different window
        // of the same app when a stale row was clicked. Pins have no XID.
        if let Some(wid) = target_wid {
            let exact = wins.into_iter().find(|w| {
                w.id == wid && req.pid.is_none_or(|pid| w.pid == Some(pid))
                    && (app_q.is_empty() || w.app_class.to_lowercase() == app_q)
            });
            if let Some(w) = &exact {
                omnidesk_platform::activate_desktop_window(w.id)?;
            }
            return Ok(exact);
        }
        let picked = wins.iter()
            .find(|w| !title_q.is_empty() && w.app_class.to_lowercase() == app_q
                && w.title.to_lowercase().contains(&title_q))
            .cloned()
            .or_else(|| {
                wins.iter()
                    .find(|w| !app_q.is_empty() && w.app_class.to_lowercase() == app_q)
                    .cloned()
            })
            .or_else(|| {
                wins.iter()
                    .find(|w| {
                        !app_q.is_empty()
                            && (w.app_class.to_lowercase().contains(&app_q)
                                || w.title.to_lowercase().contains(&app_q))
                    })
                    .cloned()
            });

        if let Some(ref w) = picked {
            omnidesk_platform::activate_desktop_window(w.id)?;
        }
        Ok(picked)
    })
    .await;

    match res {
        Ok(Ok(Some(win))) => {
            let mon_name = monitors
                .iter()
                .find(|m| m.id == win.monitor_id)
                .map(|m| m.name.clone())
                .unwrap_or_else(|| format!("#{}", win.monitor_id));
            Json(json!({
                "ok": true,
                "window": win,
                "monitor_id": win.monitor_id,
                "monitor_name": mon_name,
            }))
        }
        Ok(Ok(None)) => Json(json!({
            "ok": false,
            "error": format!("未找到运行中的 {} 窗口", req.app_class),
        })),
        Ok(Err(e)) => Json(json!({ "ok": false, "error": e.to_string() })),
        Err(e) => Json(json!({ "ok": false, "error": e.to_string() })),
    }
}

async fn api_plugin_snapshot(
    State(st): State<AppState>,
    Path(monitor_id): Path<MonitorId>,
) -> Response {
    if !st.practical.lossless_snapshot.enabled.load(Ordering::Relaxed) {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "ok": false, "error": "原画截屏插件已停用" })),
        )
            .into_response();
    }
    let t0 = Instant::now();
    let guarded = match st.kernel.export_frame(st.capture.clone(), monitor_id, true).await {
        Ok(f) => f,
        Err(e) => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "ok": false, "error": e.to_string() })),
            )
                .into_response();
        }
    };
    let Ok(frame) = guarded.pixels(&st.kernel).cloned() else {
        return StatusCode::CONFLICT.into_response();
    };
    let res = tokio::task::spawn_blocking(move || {
        let mon_name = frame.monitor.name.clone();
        let png = encode_frame_png_bytes(&frame)?;
        Ok::<_, anyhow::Error>((mon_name, png))
    })
    .await;

    match res {
        Ok(Ok((mon_name, png))) => {
            if guarded.pixels(&st.kernel).is_err()
                || !st.practical.lossless_snapshot.enabled.load(Ordering::Relaxed)
            {
                return StatusCode::CONFLICT.into_response();
            }
            st.practical
                .lossless_snapshot
                .record_ok(t0.elapsed().as_micros() as u64);
            let fname = format!("omnidesk_{}.png", mon_name);
            (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, "image/png".to_string()),
                    (header::CACHE_CONTROL, "no-store".to_string()),
                    (
                        header::CONTENT_DISPOSITION,
                        format!("attachment; filename=\"{fname}\""),
                    ),
                ],
                png,
            )
                .into_response()
        }
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[derive(Deserialize)]
struct ChordReq {
    chord: String,
}

async fn api_plugin_chord(
    State(st): State<AppState>,
    Json(req): Json<ChordReq>,
) -> impl IntoResponse {
    st.scheduler.notify_user_activity(None);
    match st
        .practical
        .dispatch_chord(&req.chord, &st.input, &st.kernel.monitors())
    {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e.to_string() })),
        ),
    }
}

async fn api_plugin_files_list(State(st): State<AppState>) -> Json<Value> {
    Json(json!({
        "ok": true,
        "drop_dir": st.practical.drop_dir.display().to_string(),
        "files": st.practical.list_files(),
    }))
}

async fn api_quick_dock_get(State(st): State<AppState>) -> Json<Value> {
    Json(json!({
        "ok": true,
        "prefs": st.practical.get_quick_dock_prefs(),
    }))
}

async fn api_quick_dock_set(
    State(st): State<AppState>,
    Json(prefs): Json<QuickDockPrefs>,
) -> Json<Value> {
    let saved = st.practical.save_quick_dock_prefs(prefs);
    Json(json!({ "ok": true, "prefs": saved }))
}

async fn api_plugin_file_upload(
    State(st): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
    body: Bytes,
) -> impl IntoResponse {
    let raw_name = params
        .get("name")
        .cloned()
        .unwrap_or_else(|| "upload.bin".to_string());
    let copy_path = params.get("copy_path").map(|v| v == "1").unwrap_or(true);
    let prac = st.practical.clone();
    let res = tokio::task::spawn_blocking(move || prac.save_dropped_file(&raw_name, &body)).await;
    match res {
        Ok(Ok(item)) => {
            let copied_path = copy_path && st.clipboard.lock().await
                .store(&item.path, None, || clipboard_allowed(&st, false)).await.is_ok();
            (StatusCode::OK, Json(json!({ "ok": true, "file": item, "copied_path": copied_path })))
        }
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e.to_string() })),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": e.to_string() })),
        ),
    }
}

async fn api_plugin_file_download(
    State(st): State<AppState>,
    Path(name): Path<String>,
) -> Response {
    match st.practical.read_file_bytes(&name) {
        Ok((clean_name, bytes)) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/octet-stream".to_string()),
                (
                    header::CONTENT_DISPOSITION,
                    format!("attachment; filename=\"{clean_name}\""),
                ),
            ],
            bytes,
        )
            .into_response(),
        Err(e) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn api_config_plugin(
    State(st): State<AppState>,
    Path(id): Path<String>,
    Json(cfg): Json<Value>,
) -> Json<Value> {
    let ok = st.kernel.update_plugin_config(&id, cfg);
    Json(json!({ "ok": ok, "id": id }))
}

#[derive(Deserialize)]
struct ImeSwitchReq {
    #[serde(default = "default_ime_mode")]
    mode: ImeSwitchMode,
}

fn default_ime_mode() -> ImeSwitchMode {
    ImeSwitchMode::Toggle
}

async fn api_ime_status(State(st): State<AppState>) -> Json<Value> {
    Json(serde_json::to_value(st.ime_plugin.status()).unwrap())
}

async fn api_ime_switch(
    State(st): State<AppState>,
    Json(req): Json<ImeSwitchReq>,
) -> impl IntoResponse {
    match st
        .ime_plugin
        .switch(req.mode, &st.input, &st.kernel.monitors())
    {
        Ok(snap) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "ime": snap })),
        ),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e.to_string(), "ime": st.ime_plugin.status() })),
        ),
    }
}

#[derive(Deserialize)]
struct DxActReq {
    monitor_id: MonitorId,
    instruction: String,
    #[serde(default = "default_fires")]
    max_fires: u32,
    #[serde(default)]
    dry_run: bool,
}

fn default_fires() -> u32 {
    40
}

async fn api_dx_mouse_act(State(st): State<AppState>, Json(req): Json<DxActReq>) -> Json<Value> {
    let monitors = st.kernel.monitors();
    let Some(mon) = monitors.iter().find(|m| m.id == req.monitor_id) else {
        return Json(json!({ "ok": false, "error": "monitor not found" }));
    };
    match st
        .ai_bridge
        .dx_mouse_act(&req.instruction, mon, req.max_fires, req.dry_run)
        .await
    {
        Ok(res) => Json(res),
        Err(e) => Json(json!({ "ok": false, "error": e.to_string() })),
    }
}

#[derive(Deserialize)]
struct VlmReq {
    monitor_id: MonitorId,
    prompt: String,
    model: Option<String>,
}

async fn api_vlm_inspect(State(st): State<AppState>, Json(req): Json<VlmReq>) -> Json<Value> {
    let frame = match st.kernel.export_frame(st.capture.clone(), req.monitor_id, false).await {
        Ok(f) => f,
        Err(e) => return Json(json!({ "ok": false, "error": e.to_string() })),
    };
    match st
        .ai_bridge
        .vlm_inspect_frame(&st.kernel, &frame, &req.prompt, req.model.as_deref())
        .await
    {
        Ok(answer) => Json(json!({ "ok": true, "answer": answer })),
        Err(e) => Json(json!({ "ok": false, "error": e.to_string() })),
    }
}

async fn api_mcp_rpc(
    State(st): State<AppState>,
    Json(req): Json<JsonRpcRequest>,
) -> impl IntoResponse {
    match st.mcp_ctx.handle_rpc(req).await {
        Some(resp) => (StatusCode::OK, Json(serde_json::to_value(resp).unwrap())),
        None => (StatusCode::ACCEPTED, Json(json!({}))),
    }
}

async fn ws_stream_monitor(
    ws: WebSocketUpgrade,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(monitor_id): Path<MonitorId>,
    Query(params): Query<HashMap<String, String>>,
    State(st): State<AppState>,
) -> impl IntoResponse {
    let profile = match params.get("quality").map(|s| s.as_str()) {
        Some("adaptive") => NetQualityProfile::Balanced,
        Some("lowbw") => NetQualityProfile::LowBandwidth,
        _ => NetQualityProfile::Lossless,
    };
    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let peer_ip = canonical_ip(peer_addr.ip());
    let trace_moves = params.get("moveTiming").is_some_and(|v| v == "1");
    let mic_origin = st.microphone.same_origin(&headers);
    ws.on_upgrade(move |socket| {
        let view = params.get("view").filter(|id| !id.is_empty() && id.len() <= 64)
            .map(|id| st.practical.layouts.watch(id.clone(), monitor_id));
        let options = StreamOptions { profile, trace_moves, view, mic_origin };
        handle_monitor_ws(socket, peer_ip, ua, monitor_id, options, st)
    })
}

struct StreamOptions {
    profile: NetQualityProfile,
    trace_moves: bool,
    mic_origin: bool,
    view: Option<crate::layout::View>,
}

async fn handle_monitor_ws(
    mut socket: WebSocket,
    peer_ip: std::net::IpAddr,
    ua: String,
    monitor_id: MonitorId,
    options: StreamOptions,
    st: AppState,
) {
    // This monitor connection alone owns the strong reference. Closing it revokes audio.
    let mut mic_owner = None;
    let _online_guard = st.security.mark_stream_active(peer_ip, &ua);
    let viewer_guard = st.scheduler.acquire_viewer(monitor_id);
    st.practical.set_active_remote_monitor(Some(monitor_id));
    sync_curtain(&st, None).await;
    let mut rx = st.kernel.subscribe_monitor(monitor_id);

    let StreamOptions { profile, trace_moves, view, mic_origin } = options;
    let mut current_profile = profile;
    let mut heartbeat = tokio::time::interval(Duration::from_secs(5));
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let force_kf = Arc::new(AtomicBool::new(true));
    let mut prev_sent: Option<GuardedFrame> = None;
    let mut in_flight: VecDeque<(u32, Instant)> = VecDeque::with_capacity(8);
    let mut ewma_rtt_ms: f64 = 0.0;
    let mut last_encode_us: u64 = 0;
    let mut last_scan_us: u64 = 0;
    let mut last_tiles: u16 = 0;
    let mut last_telem_push = Instant::now();
    use crate::move_timing::MoveTiming;
    let mut pending_move: Option<MoveTiming> = None;
    // Anti-stuck-input state: auto-releases any held mouse buttons or modifier/regular keys on WS disconnect!
    let mut held_buttons_mask: u8 = 0;
    let mut keys = keys::StreamKeys::new(&st.kernel, st.input.as_ref());

    loop {
        tokio::select! {
            _ = heartbeat.tick(), if view.is_some() => {
                if socket.send(Message::Ping(Default::default())).await.is_err() {
                    break;
                }
            }
            changed = rx.changed() => {
                if changed.is_err() {
                    break;
                }
                let maybe_frame = rx.borrow_and_update().clone();
                let Some(guarded) = maybe_frame else { continue; };
                let Ok(curr) = guarded.pixels(&st.kernel) else { continue; };
                // Never delta against a frame from another mask policy or geometry.
                let prev_clone = prev_sent.as_ref()
                    .and_then(|old| old.pixels(&st.kernel).ok())
                    .filter(|old| old.monitor == curr.monitor && old.stride == curr.stride)
                    .cloned();

                // Evict stale un-ACKed frames (>260ms) and apply anti-bufferbloat window (MAX_IN_FLIGHT = 3)
                while in_flight.front().is_some_and(|(_, ts)| ts.elapsed().as_millis() > 260) {
                    in_flight.pop_front();
                }
                let kf = force_kf.swap(false, Ordering::Relaxed) || prev_clone.is_none();
                if !kf && in_flight.len() >= 3 {
                    // Coalesce intermediate frame into next VSync tick to keep end-to-end latency ultra-low
                    continue;
                }

                let profile_snap = current_profile;
                let curr_clone = curr.clone();
                let codec_telem = st.codec_telemetry.clone();

                let encoded = tokio::task::spawn_blocking(move || {
                    let dirty = scan_dirty_tiles(prev_clone.as_deref(), &curr_clone, kf);
                    if dirty.tiles.is_empty() && !kf {
                        return Ok::<_, anyhow::Error>(None);
                    }
                    let mut codec = SimdAdaptiveTileCodec::with_profile(profile_snap);
                    let pkt = codec.encode(prev_clone.as_deref(), &curr_clone, &dirty, kf)?;
                    if let Some(ref p) = pkt {
                        codec_telem.record_ok(p.encode_us + p.scan_us);
                    }
                    Ok(pkt)
                }).await;

                match encoded {
                    Ok(Ok(Some(pkt))) => {
                        if guarded.pixels(&st.kernel).is_err() {
                            force_kf.store(true, Ordering::Relaxed);
                            continue;
                        }
                        let pkt_seq = pkt.seq as u32;
                        last_encode_us = pkt.encode_us;
                        last_scan_us = pkt.scan_us;
                        last_tiles = pkt.tile_count;
                        in_flight.push_back((pkt_seq, Instant::now()));
                        if in_flight.len() > 16 {
                            in_flight.pop_front();
                        }
                        let timing = MoveTiming::match_frame(
                            &mut pending_move, curr.capture_ts_us, curr.capture_duration_us,
                        ).map(|pair| (pair, Instant::now()));
                        if socket.send(Message::Binary(pkt.payload)).await.is_err() {
                            break;
                        }
                        if let Some(((sample, wait), start)) = timing {
                            let trace = json!({
                                "event": "move_timing", "id": sample.id, "seq": pkt_seq,
                                "injectUs": sample.inject_us, "captureWaitUs": wait,
                                "captureUs": curr.capture_duration_us, "scanUs": pkt.scan_us,
                                "encodeUs": pkt.encode_us, "sendUs": start.elapsed().as_micros() as u64,
                            });
                            if socket.send(Message::Text(trace.to_string())).await.is_err() {
                                break;
                            }
                        }
                        prev_sent = Some(guarded);
                    }
                    Ok(Ok(None)) => {}
                    _ => {
                        st.codec_telemetry.record_err();
                    }
                }
            }

            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Binary(bin))) => {
                        if bin.is_empty() { continue; }
                        if bin[0] != 8 {
                            st.scheduler.notify_user_activity(Some(monitor_id));
                        }
                        match bin[0] {
                            1 if bin.len() >= 12 => {
                                pending_move = None;
                                let trace = if trace_moves { crate::move_timing::request(&bin) } else { None };
                                let mon = u16::from_le_bytes([bin[2], bin[3]]) as u32;
                                let x = i32::from_le_bytes([bin[4], bin[5], bin[6], bin[7]]) as f64;
                                let y = i32::from_le_bytes([bin[8], bin[9], bin[10], bin[11]]) as f64;
                                let mut ev = InputEvent::MouseMove {
                                    monitor_id: Some(mon),
                                    x,
                                    y,
                                    normalized: false,
                                };
                                if st.kernel.run_input_filters(&mut ev)
                                    && st.input.inject(&ev, &st.kernel.monitors()).is_ok()
                                {
                                    if let Some((id, start)) = trace {
                                        pending_move = Some(MoveTiming {
                                            id, inject_us: start.elapsed().as_micros() as u64,
                                            injected_us: FrameEnvelope::now_us(), since: Instant::now(),
                                        });
                                    }
                                }
                            }
                            2 if bin.len() >= 3 => {
                                let button = bin[1];
                                let pressed = bin[2] != 0;
                                if button < 8 {
                                    if pressed {
                                        held_buttons_mask |= 1 << button;
                                    } else {
                                        held_buttons_mask &= !(1 << button);
                                    }
                                }
                                let mut ev = InputEvent::MouseButton { button, pressed };
                                if st.kernel.run_input_filters(&mut ev) {
                                    let _ = st.input.inject(&ev, &st.kernel.monitors());
                                }
                            }
                            3 if bin.len() >= 6 => {
                                let dx = i16::from_le_bytes([bin[2], bin[3]]) as i32;
                                let dy = i16::from_le_bytes([bin[4], bin[5]]) as i32;
                                let mut ev = InputEvent::MouseScroll { dx, dy };
                                if st.kernel.run_input_filters(&mut ev) {
                                    let _ = st.input.inject(&ev, &st.kernel.monitors());
                                }
                            }
                            7 => {
                                force_kf.store(true, Ordering::Relaxed);
                            }
                            // Op 8: Client FrameAck (`[8, seq_u32_le, decode_us_u16_le]`) -> RTT & anti-bufferbloat telemetry
                            8 if bin.len() >= 7 => {
                                let ack_seq = u32::from_le_bytes([bin[1], bin[2], bin[3], bin[4]]);
                                let client_dec_us = u16::from_le_bytes([bin[5], bin[6]]) as u64;
                                if let Some(pos) = in_flight.iter().position(|(s, _)| *s == ack_seq) {
                                    let (_, sent_at) = in_flight.remove(pos).unwrap();
                                    // Pop any older frames implicitly superseded
                                    while in_flight.front().is_some_and(|(s, _)| *s < ack_seq) {
                                        in_flight.pop_front();
                                    }
                                    let sample_ms = sent_at.elapsed().as_secs_f64() * 1000.0;
                                    ewma_rtt_ms = if ewma_rtt_ms <= 0.01 {
                                        sample_ms
                                    } else {
                                        ewma_rtt_ms * 0.75 + sample_ms * 0.25
                                    };
                                }
                                if last_telem_push.elapsed().as_millis() >= 650 {
                                    last_telem_push = Instant::now();
                                    let p_name = match current_profile {
                                        NetQualityProfile::Lossless => "lossless",
                                        NetQualityProfile::Balanced => "adaptive",
                                        NetQualityProfile::LowBandwidth => "lowbw",
                                    };
                                    let msg = json!({
                                        "event": "stream_telemetry",
                                        "rtt_ms": (ewma_rtt_ms * 100.0).round() / 100.0,
                                        "encode_us": last_encode_us,
                                        "scan_us": last_scan_us,
                                        "client_dec_us": client_dec_us,
                                        "tiles": last_tiles,
                                        "profile": p_name,
                                    })
                                    .to_string();
                                    let _ = socket.send(Message::Text(msg)).await;
                                }
                            }
                            // Op 9: Zero-reconnect instant quality profile switch (`[9, 1=Balanced | 2=Lossless | 3=LowBw]`)
                            9 if bin.len() >= 2 => {
                                current_profile = match bin[1] {
                                    1 => NetQualityProfile::Balanced,
                                    3 => NetQualityProfile::LowBandwidth,
                                    _ => NetQualityProfile::Lossless,
                                };
                                force_kf.store(true, Ordering::Relaxed);
                            }
                            // Op 10: Cross-OS IME Switch (`[10, 0=Toggle | 1=English | 2=Chinese]`)
                            10 => {
                                let mode = ImeSwitchMode::from_u8(*bin.get(1).unwrap_or(&0));
                                let snap = match st.ime_plugin.switch(
                                    mode,
                                    &st.input,
                                    &st.kernel.monitors(),
                                ) {
                                    Ok(s) => s,
                                    Err(_) => st.ime_plugin.status(),
                                };
                                let ev_json = json!({
                                    "event": "ime_status",
                                    "ime": snap,
                                })
                                .to_string();
                                let _ = socket.send(Message::Text(ev_json)).await;
                            }
                            _ => {}
                        }
                    }
                    Some(Ok(Message::Text(txt))) if txt == "mic:request" => {
                        let ticket = if mic_origin && st.security.is_ip_trusted(peer_ip) {
                            st.microphone.issue(peer_ip, &mut mic_owner)
                        } else { None };
                        let reply = json!({"event": "mic_ticket", "ticket": ticket});
                        if socket.send(Message::Text(reply.to_string())).await.is_err() { break; }
                    }
                    Some(Ok(Message::Text(txt))) if txt == "mic:stop" => {
                        drop(mic_owner.take());
                    }
                    Some(Ok(Message::Text(txt))) => {
                        st.scheduler.notify_user_activity(Some(monitor_id));
                        if let Ok(ev) = serde_json::from_str::<InputEvent>(&txt) {
                            keys.dispatch(ev);
                        }
                    }
                    Some(Ok(Message::Pong(_))) => {
                        if let Some(view) = &view { view.pong(); }
                    }
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }

    drop(mic_owner);
    // Release this stream's buttons and post-filter keys before dropping its viewer.
    if held_buttons_mask != 0 {
        let mons = st.kernel.monitors();
        for btn in 0..8u8 {
            if (held_buttons_mask & (1 << btn)) != 0 {
                let _ = st.input.inject(
                    &InputEvent::MouseButton {
                        button: btn,
                        pressed: false,
                    },
                    &mons,
                );
            }
        }
    }
    drop(keys);
    drop(viewer_guard);
    let remaining_viewers = st.scheduler.active_viewer_counts();
    let fallback_mon = remaining_viewers
        .iter()
        .find_map(|(&mid, &cnt)| (cnt > 0).then_some(mid));
    st.practical.set_active_remote_monitor(fallback_mon);
    sync_curtain(&st, None).await;
}

pub fn build_app_state(
    force_synthetic: bool,
    fps: u32,
    plugin_dir: Option<&std::path::Path>,
    security_config_path: Option<&std::path::Path>,
) -> anyhow::Result<AppState> {
    let platform = omnidesk_platform::init_platform(force_synthetic);
    let kernel = OmniKernel::new(24);

    let sec_path = security_config_path
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| resolve_config_file_path("omnidesk_security.json"));
    let security = SecurityGuard::load_or_create(&sec_path)?;

    let security_telemetry = PluginTelemetryNode::new(
        "security.trusted_ip_2fa",
        "Password + 2FA Auto-Whitelist & Device Registry",
        PluginKind::Transport,
        "Authenticates unfamiliar IPs once via Password + RFC 6238 2FA, auto-whitelisting trusted IPs with device history",
        true,
        json!({ "config_file": sec_path.display().to_string() }),
    );
    kernel.register_telemetry_node(security_telemetry.clone());

    kernel.register_frame_filter(CursorOverlayPlugin::new(), true);
    let auto_plugin_dir = plugin_dir
        .map(|p| p.to_path_buf())
        .or_else(resolve_default_plugin_dir);
    omnidesk_wasm::register_wasm_plugins(&kernel, auto_plugin_dir.as_deref())?;

    let digest_plugin = AiActivityDigestPlugin::new();
    let shm_tap = ShmFrameTapPlugin::new();
    kernel.register_frame_filter(digest_plugin.clone(), true);
    kernel.register_frame_filter(shm_tap.clone(), true);

    let codec_telemetry = PluginTelemetryNode::new(
        "codec.simd_adaptive_qoi_lz4",
        "SIMD Dirty-Tile 4:4:4 QOI + Whole-Packet LZ4",
        PluginKind::Codec,
        "AVX2/NEON 64x64 dirty-block scanner + Rayon parallel 4:4:4 lossless QOI & Whole-Packet LZ4",
        true,
        json!({ "tile_size": 64, "default_quality": "lossless_444" }),
    );
    kernel.register_telemetry_node(codec_telemetry.clone());

    let vdisp_telemetry = PluginTelemetryNode::new(
        platform.virtual_display.id(),
        "Cross-OS Dynamic Virtual Monitor Manager",
        PluginKind::VirtualDisplay,
        "Creates and removes virtual screens across Linux, macOS, and Windows",
        true,
        json!({}),
    );
    kernel.register_telemetry_node(vdisp_telemetry);

    let ime_plugin = ImeSwitcherPlugin::register(&kernel);
    let microphone = Microphone::register(&kernel, force_synthetic || platform.is_synthetic_fallback);
    let practical = PracticalPluginsHub::register(&kernel);
    let layout_supported = cfg!(target_os = "linux") && !platform.is_synthetic_fallback;
    if layout_supported {
        let hub = practical.clone();
        let capture = platform.capture.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(800)).await;
                if !hub.layouts.active() { continue; }
                let hub = hub.clone();
                let capture = capture.clone();
                let _ = tokio::task::spawn_blocking(move || {
                    if let Err(e) = hub.layouts.tick(capture.as_ref()) {
                        tracing::warn!("single-screen reconciliation: {e}");
                    }
                }).await;
            }
        });
    }
    let clipboard_telemetry = PluginTelemetryNode::new(
        "input.clipboard_bridge",
        "Cross-OS Bidirectional Clipboard & Instant Paste",
        PluginKind::Input,
        "Syncs host X11/Wayland/macOS/Windows clipboard and types pasted text directly into focused remote apps",
        true,
        json!({ "backends": ["xsel", "xclip", "wl-clipboard", "pbcopy", "powershell"] }),
    );
    kernel.register_telemetry_node(clipboard_telemetry.clone());
    let clipboard = Arc::new(Mutex::new(Clipboard::new(System)));
    let scheduler = MonitorCaptureScheduler::new(kernel.clone(), platform.capture.clone(), fps);
    scheduler.sync_monitor_workers();

    let ai_bridge = AiBridgeClient::new();
    let mcp_ctx = McpServiceContext {
        curtain_toggle: {
            let curtain = practical.curtain.clone();
            let kernel = kernel.clone();
            let scheduler = scheduler.clone();
            Arc::new(move |on| {
                curtain_job(curtain.clone(), kernel.clone(), scheduler.clone(), Some(on))
            })
        },
        kernel: kernel.clone(),
        capture: platform.capture.clone(),
        virtual_display: platform.virtual_display.clone(),
        input: platform.input.clone(),
        shm_tap: shm_tap.clone(),
        digest_plugin: digest_plugin.clone(),
        ai_bridge: ai_bridge.clone(),
    };

    let hw_caps = probe_hardware_encoders();

    Ok(AppState {
        os_name: platform.os_name,
        kernel,
        security,
        security_telemetry,
        scheduler,
        capture: platform.capture,
        virtual_display: platform.virtual_display,
        input: platform.input,
        shm_tap,
        digest_plugin,
        ai_bridge,
        mcp_ctx,
        codec_telemetry,
        ime_plugin,
        microphone,
        practical,
        layout_supported,
        clipboard_telemetry,
        clipboard,
        hw_caps,
    })
}
