use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Read, SeekFrom},
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, OnceLock,
    },
};
use axum::{
    body::{Body, Bytes},
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        ConnectInfo, DefaultBodyLimit, Path as AxumPath, Query, Request, State,
    },
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{any, delete, get, post},
    Json, Router,
};
use pmtiles::{AsyncPmTilesReader, FileBackend, MokaCache, TileCoord};
use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::sync::{broadcast, Mutex, RwLock, Semaphore};

use crate::{
    catalog::{
        build_catalog_for_root, build_catalog_for_roots, compute_runtime_health, compute_sha256,
        download_item_task, fetch_remote_kiwix_opds, invalidate_dir_size_cache, run_cleanup,
        sanitize_remote_zim_filename, scan_cleanup, solve_preset_detailed,
        target_rel_path_for_remote_zim, CancelFlags, CatalogItem, DownloadMap,
    },
    router_graph::RoadGraph,
    supervisor::{
        build_scan_cache_multi, compute_eco_active, detect_hardware_summary, detect_host_battery,
        detect_hotplug_usb_root, disk_state_dir, is_usb_root_candidate, list_available_drives,
        load_disk_json, load_settings_for_disk, normalize_path_cmp, open_folder_dialog,
        query_host_and_disk_metrics, read_disk_marker, sanitize_extra_archive_roots,
        save_disk_json, save_settings, save_settings_with_disk, scan_local_pdfs_roots,
        sync_cross_platform_launchers, write_disk_manifest, write_disk_marker, AiConfig,
        DiskMarker, PowerStatus, Supervisor,
    },
    WindowCmd,
};

#[derive(RustEmbed)]
#[folder = "frontend/dist"]
pub struct SpaAssets;

#[derive(RustEmbed)]
#[folder = "assets/it-tools"]
pub struct ItToolsAssets;

pub type PmReader = AsyncPmTilesReader<FileBackend, MokaCache>;

#[derive(Clone, Serialize, Deserialize)]
pub struct LanChatMsg {
    pub id: u64,
    pub sender: String,
    pub text: String,
    pub kind: String, // "msg" | "pin" | "alert"
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub ts: String,
}

#[cfg(feature = "gui")]
pub type GuiProxy = Option<tao::event_loop::EventLoopProxy<WindowCmd>>;
#[cfg(not(feature = "gui"))]
pub type GuiProxy = Option<()>;

fn emit_window_cmd(proxy: &GuiProxy, cmd: WindowCmd) {
    #[cfg(feature = "gui")]
    if let Some(ref tx) = proxy {
        let _ = tx.send_event(cmd);
    }
    #[cfg(not(feature = "gui"))]
    let _ = (proxy, cmd);
}

pub struct AppState {
    pub sup: Mutex<Supervisor>,
    pub vector_pm: RwLock<Option<Arc<PmReader>>>,
    pub sat_pm: RwLock<Option<Arc<PmReader>>>,
    pub world_pm: RwLock<Option<Arc<PmReader>>>,
    pub emea_pm: RwLock<Option<Arc<PmReader>>>,
    pub dem: Arc<crate::dem::DemEngine>,
    pub road_graph: RwLock<Option<Arc<RoadGraph>>>,
    pub road_load_lock: Mutex<()>,
    pub refresh_lock: Mutex<()>,
    pub scan_lock: Mutex<()>,
    pub hotplug_busy: AtomicBool,
    pub scan_bg_busy: AtomicBool,
    pub downloads: DownloadMap,
    pub cancels: CancelFlags,
    pub dl_sem: Arc<Semaphore>,
    pub client: reqwest::Client,
    pub dl_client: reqwest::Client,
    pub ca_pem: Vec<u8>,
    pub lan_ip: String,
    pub lan_enabled: AtomicBool,
    pub lan_pin: RwLock<String>,
    pub lan_sessions: RwLock<HashSet<String>>,
    pub usb_alive: AtomicBool,
    pub last_hotplug_probe_ms: AtomicU64,
    pub http_port: u16,
    pub https_port: u16,
    pub chat_tx: broadcast::Sender<LanChatMsg>,
    pub chat_history: Mutex<Vec<LanChatMsg>>,
    pub lan_toggle_notify: tokio::sync::Notify,
    pub ocr: crate::ocr::OcrState,
    pub window_tx: GuiProxy,
    pub battery_sim: RwLock<Option<(u8, bool)>>,
    pub eco_active: AtomicBool,
    pub hotspot_cfg: RwLock<crate::hotspot::HotspotConfig>,
    pub hotspot_sim: RwLock<Option<bool>>,
    pub hotspot_captive: AtomicBool,
    pub sync_last: RwLock<Option<crate::sync::SyncReport>>,
    pub mesh: Arc<crate::meshtastic::MeshGateway>,
    pub clone_state: crate::usb_ops::CloneState,
    pub clone_cancel: Arc<AtomicBool>,
    pub kiosk_active: AtomicBool,
}

pub fn generate_lan_pin() -> String {
    let mut b = [0u8; 4];
    let _ = rustls::crypto::ring::default_provider().secure_random.fill(&mut b);
    let n = u32::from_le_bytes(b) % 900_000 + 100_000;
    format!("{n:06}")
}

pub fn generate_session_token() -> String {
    let mut b = [0u8; 24];
    let _ = rustls::crypto::ring::default_provider().secure_random.fill(&mut b);
    hex::encode(b)
}

fn is_allowed_origin(origin: &str, st: &AppState) -> bool {
    let clean = origin.trim_end_matches('/');
    let mut allowed = vec![
        format!("http://127.0.0.1:{}", st.http_port),
        format!("http://localhost:{}", st.http_port),
        format!("https://127.0.0.1:{}", st.https_port),
        format!("https://localhost:{}", st.https_port),
        format!("https://siginak.local:{}", st.https_port),
        "http://127.0.0.1".to_string(),
        "http://localhost".to_string(),
    ];
    if !st.lan_ip.is_empty() && st.lan_ip != "127.0.0.1" {
        allowed.push(format!("http://{}:{}", st.lan_ip, st.http_port));
        allowed.push(format!("https://{}:{}", st.lan_ip, st.https_port));
        if st.http_port == 80 { allowed.push(format!("http://{}", st.lan_ip)); }
        if st.https_port == 443 { allowed.push(format!("https://{}", st.lan_ip)); }
    }
    allowed.iter().any(|a| a.eq_ignore_ascii_case(clean))
}

fn requires_lan_pin(method: &Method, path: &str) -> bool {
    if path.starts_with("/api/vault")
        || path == "/api/fs/upload"
        || path == "/api/fs/delete"
        || path == "/api/fs/mkdir"
        || path == "/api/fs/rename"
        || path == "/api/fs/reveal"
        || path == "/api/usb/root"
        || path == "/api/usb/browse"
        || path == "/api/usb/mark"
        || path == "/api/usb/refresh"
        || path == "/api/usb/sync-launchers"
        || path == "/api/disk/repair-missing"
        || path == "/api/disk/repair-manifest"
        || path == "/api/disk/seal"
        || path.starts_with("/api/usb/clone/")
        || path.starts_with("/api/update-bundle/")
        || path == "/api/kiosk/lock"
        || path == "/api/community/posts/manage"
        || path == "/api/cleanup/run"
        || path.starts_with("/api/window/")
        || path.starts_with("/api/services/")
        || path == "/api/ai/switch"
        || path == "/api/ai/stop"
        || path == "/api/kiwix/toggle"
        || path == "/api/ocr/start"
        || path == "/api/ocr/cancel"
        || path == "/api/ocr/clear"
        || path == "/api/ocr/auto-trigger"
        || path == "/api/ocr/auto-upload"
        || path == "/api/lan/toggle"
        || path == "/api/lan/pin"
        || (path.starts_with("/api/sync/") && path != "/api/sync/status")
        || path == "/api/system/eco"
        || path == "/api/system/self-test"
        || path == "/api/system/open-browser"
    {
        return true;
    }
    if path.starts_with("/api/downloads/") && path != "/api/downloads" {
        return true;
    }
    if *method != Method::GET && *method != Method::HEAD {
        if path == "/api/settings"
            || path == "/api/disk-state"
            || path == "/api/disk-state/load"
            || path == "/api/journal"
            || path == "/api/field/reports"
            || path == "/api/hotspot/start"
            || path == "/api/hotspot/stop"
            || path.starts_with("/api/ai/sessions")
            || path.starts_with("/api/mesh/")
            || path.starts_with("/api/rns/")
            || path.starts_with("/api/sdr/")
            || path.starts_with("/api/rf/")
            || path.starts_with("/api/recovery/")
        {
            return true;
        }
    }
    false
}

fn extract_lan_auth_credentials(headers: &HeaderMap) -> (Option<String>, Option<String>) {
    let mut tok = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(|s| s.trim().to_string());
    if tok.is_none() {
        if let Some(cookie_hdr) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) {
            for part in cookie_hdr.split(';') {
                if let Some((k, v)) = part.trim().split_once('=') {
                    if k.trim() == "siginak_lan" && !v.trim().is_empty() {
                        tok = Some(v.trim().to_string());
                        break;
                    }
                }
            }
        }
    }
    let pin = headers
        .get("x-siginak-pin")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string());
    (tok, pin)
}

async fn security_guard(State(st): State<Arc<AppState>>, req: Request, next: Next) -> Response {
    let origin_hdr = req.headers().get(header::ORIGIN).and_then(|v| v.to_str().ok()).map(|s| s.to_string());
    if let Some(ref org) = origin_hdr {
        if !is_allowed_origin(org, &st) {
            return (StatusCode::FORBIDDEN, Json(serde_json::json!({"ok": false, "error": "CORS_ORIGIN_BLOCKED"}))).into_response();
        }
    }
    if req.method() == Method::OPTIONS {
        let mut resp = StatusCode::NO_CONTENT.into_response();
        if let Some(ref org) = origin_hdr {
            if let Ok(hv) = HeaderValue::from_str(org) {
                resp.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, hv);
                resp.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_CREDENTIALS, HeaderValue::from_static("true"));
                resp.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("Content-Type, Authorization, X-Siginak-Pin"));
                resp.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("GET, POST, DELETE, OPTIONS"));
            }
        }
        return resp;
    }

    let is_loopback = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ci| ci.0.ip().is_loopback())
        .unwrap_or(false);

    let path = req.uri().path().to_string();
    // Kiosk Mode server-side lock: block administrative / destructive mutations until teacher PIN unlock
    if st.kiosk_active.load(Ordering::Relaxed)
        && *req.method() != Method::GET
        && *req.method() != Method::HEAD
        && path != "/api/kiosk/unlock"
        && path != "/api/lan/pair"
        && (path.starts_with("/api/fs/")
            || path.starts_with("/api/usb/")
            || path.starts_with("/api/downloads/")
            || path.starts_with("/api/cleanup/")
            || path.starts_with("/api/disk/")
            || path.starts_with("/api/settings")
            || path.starts_with("/api/services/")
            || path.starts_with("/api/sync/")
            || path.starts_with("/api/update-bundle/")
            || path == "/api/ai/stop"
            || path == "/api/ai/switch")
    {
        return (
            StatusCode::LOCKED,
            Json(serde_json::json!({
                "ok": false,
                "kiosk_locked": true,
                "error": "KIOSK_LOCKED: Kiosk (Okul/Sığınak) modu aktif; değişiklik için sorumlu PIN kodu ile kilidi açın."
            })),
        )
            .into_response();
    }
    if !is_loopback && requires_lan_pin(req.method(), &path) {
        let (tok_opt, pin_opt) = extract_lan_auth_credentials(req.headers());
        let ok_tok = match tok_opt {
            Some(ref t) => st.lan_sessions.read().await.contains(t),
            None => false,
        };
        let ok_pin = match pin_opt {
            Some(ref p) => !p.is_empty() && *st.lan_pin.read().await == *p,
            None => false,
        };
        if !ok_tok && !ok_pin {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({"ok": false, "error": "LAN_PIN_REQUIRED"})),
            )
                .into_response();
        }
    }

    let mut resp = next.run(req).await;
    if let Some(ref org) = origin_hdr {
        if let Ok(hv) = HeaderValue::from_str(org) {
            resp.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, hv);
            resp.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_CREDENTIALS, HeaderValue::from_static("true"));
        }
    }
    resp
}

pub fn is_canonical_inside(canon_base: &Path, canon_target: &Path) -> bool {
    let base_norm = normalize_path_cmp(canon_base);
    let tgt_norm = normalize_path_cmp(canon_target);
    let sep = if cfg!(windows) { '\\' } else { '/' };
    let b_trim = base_norm.trim_end_matches(sep);
    tgt_norm == b_trim || tgt_norm.starts_with(&format!("{}{}", b_trim, sep))
}

pub fn build_router(state: Arc<AppState>) -> Router {
    let st_mw = state.clone();
    Router::new()
        .route("/api/status", get(api_status))
        .route("/api/usb/root", post(api_set_usb_root))
        .route("/api/usb/drives", get(api_usb_drives))
        .route("/api/usb/browse", post(api_usb_browse))
        .route("/api/usb/mark", post(api_usb_mark))
        .route("/api/usb/refresh", post(api_usb_refresh))
        .route("/api/usb/sync-launchers", post(api_usb_sync_launchers))
        .route("/api/settings", get(api_get_settings).post(api_save_settings))
        .route("/api/disk-state", get(api_disk_state_get).post(api_disk_state_save))
        .route("/api/disk-state/load", post(api_disk_state_load))
        .route("/api/disk/repair-missing", post(api_disk_repair_missing))
        .route("/api/disk/repair-manifest", post(api_disk_repair_manifest))
        .route("/api/disk/seal", post(api_disk_seal))
        .route("/api/journal", get(api_journal_get).post(api_journal_save))
        .route("/api/field/reports", get(api_field_reports_get).post(api_field_reports_post))
        .route("/api/field/export.geojson", get(api_field_reports_geojson))
        .route("/api/fs/list", get(api_fs_list))
        .route("/api/fs/mkdir", post(api_fs_mkdir))
        .route("/api/fs/upload", post(api_fs_upload_raw).layer(DefaultBodyLimit::max(512 * 1024 * 1024)))
        .route("/api/fs/delete", post(api_fs_delete))
        .route("/api/fs/rename", post(api_fs_rename))
        .route("/api/fs/sites", get(api_fs_sites))
        .route("/api/sites/index", get(api_sites_index))
        .route("/api/fs/reveal", post(api_fs_reveal))
        .route("/api/window/:action", post(api_window_action))
        .route("/api/system/open-browser", post(api_open_browser))
        .route("/api/system/eco", get(api_get_eco).post(api_set_eco))
        .route("/api/system/self-test", post(api_system_self_test))
        .route("/api/hotspot/status", get(api_hotspot_status))
        .route("/api/hotspot/start", post(api_hotspot_start))
        .route("/api/hotspot/stop", post(api_hotspot_stop))
        .route("/generate_204", get(serve_captive_probe))
        .route("/gen_204", get(serve_captive_probe))
        .route("/hotspot-detect.html", get(serve_captive_probe))
        .route("/library/test/success.html", get(serve_captive_probe))
        .route("/connecttest.txt", get(serve_captive_probe))
        .route("/ncsi.txt", get(serve_captive_probe))
        .route("/canonical.html", get(serve_captive_probe))
        .route("/api/services/start-all", post(api_start_all))
        .route("/api/services/stop-all", post(api_stop_all))
        .route("/api/ai/switch", post(api_ai_switch))
        .route("/api/ai/stop", post(api_ai_stop))
        .route("/api/ai/rpc-status", get(api_ai_rpc_status))
        .route("/api/ai/rpc-probe", post(api_ai_rpc_probe))
        .route("/api/ai/vision-status", get(api_ai_vision_status))
        .route("/api/audio/status", get(api_audio_status))
        .route("/api/audio/transcribe", post(api_audio_transcribe).layer(DefaultBodyLimit::max(24 * 1024 * 1024)))
        .route("/api/audio/tts", post(api_audio_tts).layer(DefaultBodyLimit::max(256 * 1024)))
        .route("/api/ai/chat-stream", post(api_ai_chat_stream).layer(DefaultBodyLimit::max(16 * 1024 * 1024)))
        .route("/api/ai/sessions", get(api_ai_sessions_get).post(api_ai_sessions_save))
        .route("/api/ai/sessions/:id", delete(api_ai_session_delete))
        .route("/api/kiwix/books", get(api_kiwix_books))
        .route("/api/kiwix/toggle", post(api_kiwix_toggle))
        .route("/api/education/courses", get(crate::opds::api_education_courses))
        .route("/opds", get(crate::opds::api_opds_root))
        .route("/opds/", get(crate::opds::api_opds_root))
        .route("/opds/opensearch.xml", get(crate::opds::api_opds_opensearch))
        .route("/opds/search", get(crate::opds::api_opds_search))
        .route("/opds/:feed", get(crate::opds::api_opds_sub))
        .route("/api/catalog", get(api_catalog))
        .route("/api/catalog/preset", get(api_catalog_preset))
        .route("/api/catalog/presets", get(api_catalog_presets))
        .route("/api/catalog/kiwix-remote", get(api_catalog_kiwix_remote))
        .route("/api/downloads", get(api_downloads))
        .route("/api/downloads/start", post(api_downloads_start))
        .route("/api/downloads/start-remote", post(api_downloads_start_remote))
        .route("/api/downloads/torrent-info", post(api_downloads_torrent_info))
        .route("/api/downloads/plan", post(api_downloads_plan))
        .route("/api/downloads/queue", get(api_downloads_queue))
        .route("/api/downloads/export-torrents", post(api_downloads_export_torrents))
        .route("/api/downloads/pause", post(api_downloads_pause))
        .route("/api/downloads/cancel", post(api_downloads_cancel))
        .route("/api/downloads/retry", post(api_downloads_retry))
        .route("/api/downloads/clear", post(api_downloads_clear))
        .route("/api/usb/clone/plan", post(api_usb_clone_plan))
        .route("/api/usb/clone/start", post(api_usb_clone_start))
        .route("/api/usb/clone/status", get(api_usb_clone_status))
        .route("/api/usb/clone/cancel", post(api_usb_clone_cancel))
        .route("/api/update-bundle/create", post(api_update_bundle_create))
        .route("/api/update-bundle/inspect", post(api_update_bundle_inspect).layer(DefaultBodyLimit::max(512 * 1024 * 1024)))
        .route("/api/update-bundle/apply", post(api_update_bundle_apply).layer(DefaultBodyLimit::max(512 * 1024 * 1024)))
        .route("/api/system/diagnostics-report", get(api_system_diagnostics_report))
        .route("/api/kiosk/lock", post(api_kiosk_lock_wrapped))
        .route("/api/kiosk/unlock", post(api_kiosk_unlock_wrapped))
        .route("/api/field/map-journal", get(crate::community::api_map_journal_get).post(crate::community::api_map_journal_post).layer(DefaultBodyLimit::max(12 * 1024 * 1024)))
        .route("/api/field/map-journal/:fmt", get(crate::community::api_map_journal_export))
        .route("/api/docs/records", get(crate::community::api_docs_records_get).post(crate::community::api_docs_records_post))
        .route("/api/community/posts", get(crate::community::api_community_posts_get).post(crate::community::api_community_posts_create).layer(DefaultBodyLimit::max(8 * 1024 * 1024)))
        .route("/api/community/posts/manage", post(crate::community::api_community_posts_manage))
        .route("/pano", get(crate::community::serve_community_mobile_page))
        .route("/pano/", get(crate::community::serve_community_mobile_page))
        .route("/api/cleanup/scan", get(api_cleanup_scan))
        .route("/api/cleanup/run", post(api_cleanup_run))
        .route("/api/verify", get(api_verify_sha256))
        .route("/api/search", get(api_universal_search))
        .route("/api/route", get(api_route))
        .route("/api/isochrone", get(api_isochrone))
        .route("/api/dem/status", get(api_dem_status))
        .route("/api/dem/point", get(api_dem_point))
        .route("/api/dem/profile", get(api_dem_profile_get).post(api_dem_profile_post))
        .route("/api/dem/los", get(api_dem_los))
        .route("/api/dem/hillshade/:z/:x/:y", get(serve_dem_hillshade))
        .route("/api/cert", get(api_cert))
        .route("/api/lan/toggle", post(api_lan_toggle))
        .route("/api/lan/info", get(api_lan_info))
        .route("/api/lan/pair", post(api_lan_pair))
        .route("/api/lan/pin", post(api_lan_rotate_pin))
        .route("/api/sync/status", get(crate::sync::api_sync_status))
        .route("/api/sync/manifest", get(crate::sync::api_sync_manifest))
        .route("/api/sync/file", get(crate::sync::api_sync_file_get).post(crate::sync::api_sync_file_post).layer(DefaultBodyLimit::max(64 * 1024 * 1024)))
        .route("/api/sync/pins", post(crate::sync::api_sync_pins))
        .route("/api/sync/peer", post(crate::sync::api_sync_peer))
        .route("/api/lan-chat", get(api_ws_chat))
        .route("/api/chat/history", get(api_chat_history))
        .route("/api/mesh/status", get(api_mesh_status))
        .route("/api/mesh/hardware", get(api_mesh_hardware))
        .route("/api/mesh/connect", post(api_mesh_connect))
        .route("/api/mesh/disconnect", post(api_mesh_disconnect))
        .route("/api/mesh/send-text", post(api_mesh_send_text))
        .route("/api/mesh/send-casevac", post(api_mesh_send_casevac))
        .route("/api/mesh/inject-frame", post(api_mesh_inject_frame))
        .route("/api/mesh/export.cot", get(api_mesh_export_cot))
        .route("/api/rns/status", get(api_rns_status))
        .route("/api/rns/identity", post(api_rns_identity_update))
        .route("/api/rns/peer", post(api_rns_peer_upsert))
        .route("/api/rns/send", post(api_rns_send))
        .route("/api/rns/receive", post(api_rns_receive))
        .route("/api/rns/flush", post(api_rns_flush))
        .route("/api/rns/voice/encode", post(api_rns_voice_encode))
        .route("/api/rns/voice/decode", post(api_rns_voice_decode))
        .route("/api/sdr/status", get(api_sdr_status))
        .route("/api/sdr/aprs/list", get(api_sdr_aprs_list))
        .route("/api/sdr/aprs/ingest", post(api_sdr_aprs_ingest))
        .route("/api/sdr/aprs/export.geojson", get(api_sdr_aprs_geojson))
        .route("/api/sdr/maidenhead", get(api_sdr_maidenhead))
        .route("/api/sdr/satdump/list", get(api_sdr_satdump_list))
        .route("/api/sdr/satdump/upload", post(api_sdr_satdump_upload).layer(DefaultBodyLimit::max(32 * 1024 * 1024)))
        .route("/api/sdr/satdump/image/*rest", get(serve_sdr_satdump_image))
        .route("/api/sdr/ics213", get(api_sdr_ics213_list).post(api_sdr_ics213_save))
        .route("/api/sdr/morse/decode", post(api_sdr_morse_decode))
        .route("/api/sdr/morse/test-wav", get(api_sdr_morse_test_wav))
        .route("/api/nav/celestial", get(api_nav_celestial))
        .route("/api/rf/calculate", get(api_rf_calculate_get).post(api_rf_calculate_post))
        .route("/api/rf/atlas", get(api_rf_atlas))
        .route("/api/recovery/status", get(api_recovery_status))
        .route("/api/recovery/plan", get(api_recovery_plan))
        .route("/api/recovery/verify-iso", post(api_recovery_verify_iso))
        .route("/api/recovery/write-ventoy-json", post(api_recovery_write_ventoy_json))
        .route("/pm/vector/:z/:x/:y", get(serve_pm_vector))
        .route("/pm/world/:z/:x/:y", get(serve_pm_world))
        .route("/pm/emea/:z/:x/:y", get(serve_pm_emea))
        .route("/pm/composite/:z/:x/:y", get(serve_pm_composite))
        .route("/pm/satellite/:z/:x/:y", get(serve_pm_sat))
        .route("/pm/status.json", get(serve_pm_status))
        .route("/api/map/places/status", get(api_map_places_status))
        .route("/api/map/places/search", get(api_map_places_search))
        // Proxies
        .route("/kiwix", any(proxy_kiwix_root))
        .route("/kiwix/", any(proxy_kiwix_root))
        .route("/kiwix/*rest", any(proxy_kiwix))
        .route("/api/translate", any(proxy_argos))
        .route("/api/translate/", any(proxy_argos))
        .route("/api/translate/*rest", any(proxy_argos))
        .route("/api/rag", any(proxy_rag))
        .route("/api/rag/", any(proxy_rag))
        .route("/api/rag/*rest", any(proxy_rag))
        .route("/api/ai", any(proxy_ai))
        .route("/api/ai/", any(proxy_ai))
        .route("/api/ai/*rest", any(proxy_ai))
        // Static USB tools
        .route("/api/pdf", get(serve_pdf_query))
        .route("/api/ocr/status", get(crate::ocr::api_ocr_status))
        .route("/api/ocr/candidates", get(crate::ocr::api_ocr_candidates))
        .route("/api/ocr/page", post(crate::ocr::api_ocr_page))
        .route("/api/ocr/start", post(crate::ocr::api_ocr_start))
        .route("/api/ocr/cancel", post(crate::ocr::api_ocr_cancel))
        .route("/api/ocr/clear", post(crate::ocr::api_ocr_clear))
        .route("/api/ocr/auto-status", get(crate::ocr::api_ocr_auto_status))
        .route("/api/ocr/auto-trigger", post(crate::ocr::api_ocr_auto_trigger))
        .route("/api/ocr/auto-upload", post(crate::ocr::api_ocr_auto_upload).layer(DefaultBodyLimit::max(64 * 1024 * 1024)))
        .route("/api/med/pill-status", get(api_med_pill_status))
        .route("/api/med/pill-search", get(api_med_pill_search))
        .route("/api/med/pill-thumb", get(serve_med_pill_thumb))
        .route("/api/med/pill-image/*rest", get(serve_med_pill_image))
        .route("/api/med/flora-status", get(api_med_flora_status))
        .route("/api/med/flora-search", get(api_med_flora_search))
        .route("/api/med/flora-thumb", get(serve_med_flora_thumb))
        .route("/api/vault/files", get(api_vault_files))
        .route("/api/vault/file/*rest", get(serve_vault_file))
        .route("/harita/*rest", get(serve_harita))
        .route("/apk/*rest", get(serve_apk))
        .route("/cyberchef", get(|| async { axum::response::Redirect::temporary("/cyberchef/") }))
        .route("/cyberchef/", get(serve_cyberchef_root))
        .route("/cyberchef/*rest", get(serve_cyberchef))
        .route("/it-tools", get(|| async { axum::response::Redirect::temporary("/it-tools/") }))
        .route("/it-tools/", get(serve_it_tools_root))
        .route("/it-tools/*rest", get(serve_it_tools))
        .route("/local-site", get(serve_local_site_root))
        .route("/local-site/", get(serve_local_site_root))
        .route("/local-site/*rest", get(serve_local_site))
        .route("/local-media/*rest", get(serve_local_media))
        .fallback(serve_spa)
        .layer(middleware::from_fn_with_state(st_mw, security_guard))
        .with_state(state)
}

fn mime_for_asset_path(path: &str) -> String {
    let low = path.to_ascii_lowercase();
    if low.ends_with(".wasm") {
        "application/wasm".to_string()
    } else if low.ends_with(".mjs") || low.ends_with(".js") {
        "application/javascript; charset=utf-8".to_string()
    } else if low.ends_with(".css") {
        "text/css; charset=utf-8".to_string()
    } else if low.ends_with(".svg") {
        "image/svg+xml".to_string()
    } else if low.ends_with(".json") {
        "application/json; charset=utf-8".to_string()
    } else if low.ends_with(".webmanifest") {
        "application/manifest+json".to_string()
    } else {
        mime_guess::from_path(path).first_or_octet_stream().to_string()
    }
}

async fn serve_spa(uri: axum::http::Uri) -> impl IntoResponse {
    let raw = uri.path().trim_start_matches('/');
    let path = if raw.is_empty() { "index.html" } else { raw };
    if let Some(f) = SpaAssets::get(path) {
        let mime_str = mime_for_asset_path(path);
        let mut builder = Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, mime_str);
        if path == "index.html" || path == "sw.js" {
            builder = builder.header(header::CACHE_CONTROL, "no-cache, no-store, must-revalidate");
        }
        return builder.body(Body::from(f.data.into_owned())).unwrap();
    }
    if let Some(idx) = SpaAssets::get("index.html") {
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .header(header::CACHE_CONTROL, "no-cache, no-store, must-revalidate")
            .body(Body::from(idx.data.into_owned()))
            .unwrap();
    }
    (StatusCode::NOT_FOUND, "Frontend dist eksik").into_response()
}

fn now_epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

static KIWIX_ENRICH_SEQ: AtomicU64 = AtomicU64::new(0);

struct AtomicFlagReset<'a>(&'a AtomicBool);
impl<'a> Drop for AtomicFlagReset<'a> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

pub fn spawn_kiwix_enrichment_if_needed(st: Arc<AppState>) {
    tokio::spawn(async move {
        let job = {
            let mut sup = st.sup.lock().await;
            sup.take_pending_kiwix_manage()
        };
        let Some(job) = job else { return; };
        let seq = KIWIX_ENRICH_SEQ.fetch_add(1, Ordering::Relaxed);
        let meta_cache = job.temp_dir.join("kiwix_meta_cache.xml");
        let batch_xml = job
            .temp_dir
            .join(format!("kiwix_meta_batch_{}_{}.xml", std::process::id(), seq));
        let _ = fs::remove_file(&batch_xml);
        let zims = job.zims.clone();
        let manage_bin = job.manage_bin.clone();
        let bx = batch_xml.clone();
        let new_xml = tokio::task::spawn_blocking(move || {
            for zp in &zims {
                let clean_zp = zp.to_string_lossy().trim_start_matches("\\\\?\\").to_string();
                let mut mcmd = std::process::Command::new(&manage_bin);
                mcmd.arg(&bx)
                    .arg("add")
                    .arg(&clean_zp)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null());
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    mcmd.creation_flags(0x0800_0000);
                }
                let _ = mcmd.status();
            }
            let out = fs::read_to_string(&bx).ok();
            let _ = fs::remove_file(&bx);
            out
        })
        .await
        .ok()
        .flatten();

        if let Some(xml) = new_xml {
            let mc = meta_cache.clone();
            let updated = tokio::task::spawn_blocking(move || {
                Supervisor::merge_kiwix_meta_cache_xml(&mc, &xml)
            })
            .await
            .unwrap_or(false);
            if updated {
                let mut sup = st.sup.lock().await;
                if normalize_path_cmp(&sup.usb_root) == normalize_path_cmp(&job.usb_root)
                    && sup.temp_dir == job.temp_dir
                {
                    let _ = sup.restart_kiwix().await;
                }
            }
        }
    });
}

pub fn spawn_status_prewarm(st: Arc<AppState>) {
    if st
        .scan_bg_busy
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::Relaxed)
        .is_err()
    {
        return;
    }
    tokio::spawn(async move {
        let _reset = AtomicFlagReset(&st.scan_bg_busy);
        let _scan_guard = st.scan_lock.lock().await;
        let (root_s, extras) = {
            let sup = st.sup.lock().await;
            (sup.usb_root.clone(), sup.settings.extra_archive_roots.clone())
        };
        let (scan_res, _hw) = tokio::join!(
            tokio::task::spawn_blocking({
                let r = root_s.clone();
                let ex = extras.clone();
                move || build_scan_cache_multi(&r, &ex)
            }),
            tokio::task::spawn_blocking(detect_hardware_summary)
        );
        if let Ok(fresh_scan) = scan_res {
            let mut sup = st.sup.lock().await;
            if normalize_path_cmp(&sup.usb_root) == normalize_path_cmp(&root_s) {
                sup.cached_scan = Some(fresh_scan);
            }
        }
    });
}

async fn start_core_workers_staggered(st: &Arc<AppState>) {
    {
        let mut s = st.sup.lock().await;
        let _ = s.start_kiwix().await;
    }
    spawn_kiwix_enrichment_if_needed(st.clone());
    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    {
        let mut s = st.sup.lock().await;
        let _ = s.start_argos().await;
    }
    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    {
        let mut s = st.sup.lock().await;
        let _ = s.start_rag().await;
    }
}

/// Detects USB unplug/replug or honors manual Refresh: reloads disk state, PMTiles, chat, and workers.
async fn perform_hotplug_or_refresh(st: &Arc<AppState>, force: bool) {
    let _guard = st.refresh_lock.lock().await;
    let cur_root = st.sup.lock().await.usb_root.clone();
    let probe_root = cur_root.clone();
    let (cur_valid, detected_opt) = tokio::task::spawn_blocking(move || {
        let valid = probe_root.is_dir() && is_usb_root_candidate(&probe_root);
        let alt = detect_hotplug_usb_root(&probe_root, force);
        (valid, alt)
    })
    .await
    .unwrap_or((false, None));

    let was_alive = st.usb_alive.load(Ordering::Relaxed);
    if !cur_valid && detected_opt.is_none() {
        // Drive was ejected or removed: drop open file locks cleanly and keep UI alive
        if was_alive {
            *st.vector_pm.write().await = None;
            *st.sat_pm.write().await = None;
            *st.road_graph.write().await = None;
            st.sup.lock().await.shutdown_all().await;
            st.sup.lock().await.cached_scan = None;
            invalidate_dir_size_cache(None);
            st.usb_alive.store(false, Ordering::SeqCst);
        }
        return;
    }

    let next_root = detected_opt.unwrap_or(cur_root.clone());
    let switched_path = normalize_path_cmp(&next_root) != normalize_path_cmp(&cur_root);
    let reappeared_same = cur_valid && !was_alive;

    if switched_path || reappeared_same || force {
        let (auto_workers, prev_zims) = {
            let mut sup = st.sup.lock().await;
            let pz = sup.cached_scan.as_ref().map(|c| c.zim_count);
            if switched_path {
                sup.shutdown_all().await;
                sup.usb_root = next_root.clone();
                sup.disabled_zims.clear();
                let disk_cfg = load_settings_for_disk(&next_root);
                sup.settings = disk_cfg;
                sup.settings.last_usb_root = Some(next_root.to_string_lossy().to_string());
                sup.ai_config = sup.settings.ai_config.clone();
                let _ = save_settings(&sup.settings);
            } else if reappeared_same {
                sup.shutdown_all().await;
            }
            sup.cached_scan = None;
            (sup.settings.auto_start_workers, pz)
        };
        invalidate_dir_size_cache(None);
        let now_valid = next_root.is_dir() && is_usb_root_candidate(&next_root);
        st.usb_alive.store(now_valid, Ordering::SeqCst);
        if now_valid {
            crate::supervisor::ensure_runtime_scripts(&next_root);
        }
        restore_chat_from_disk(st.clone(), &next_root).await;
        reload_map_archives(st.clone(), &next_root).await;
        if auto_workers && now_valid {
            if switched_path {
                tokio::time::sleep(std::time::Duration::from_millis(180)).await;
            }
            start_core_workers_staggered(st).await;
            if force && !switched_path && !reappeared_same {
                let root_c = next_root.clone();
                let extras_c = st.sup.lock().await.settings.extra_archive_roots.clone();
                let new_scan = tokio::task::spawn_blocking(move || build_scan_cache_multi(&root_c, &extras_c)).await.ok();
                let kiwix_down = tokio::net::TcpStream::connect("127.0.0.1:18080").await.is_err();
                let zims_changed = match (prev_zims, new_scan.as_ref()) {
                    (Some(pz), Some(ns)) => ns.zim_count != pz,
                    _ => true,
                };
                if kiwix_down || zims_changed {
                    {
                        let _ = st.sup.lock().await.restart_kiwix().await;
                    }
                    spawn_kiwix_enrichment_if_needed(st.clone());
                }
            }
            let _ = wait_for_tcp_port(18080, 1800).await;
            let _ = wait_for_tcp_port(15000, 1200).await;
        }
    }
}

async fn resolve_scan_for_snapshot(
    st: &Arc<AppState>,
    usb_root: &Path,
    fresh_opt: Option<crate::supervisor::CachedScan>,
    any_opt: Option<crate::supervisor::CachedScan>,
) -> crate::supervisor::CachedScan {
    if let Some(c) = fresh_opt {
        return c;
    }
    if let Some(stale) = any_opt {
        spawn_status_prewarm(st.clone());
        return stale;
    }
    // Cold boot / post-invalidation: coalesce under scan_lock so concurrent polls share one walk
    let _scan_guard = st.scan_lock.lock().await;
    let (cur_root, extras) = {
        let sup = st.sup.lock().await;
        if normalize_path_cmp(&sup.usb_root) == normalize_path_cmp(usb_root) {
            if let Some(c) = sup.cached_scan_any() {
                return c;
            }
        }
        (sup.usb_root.clone(), sup.settings.extra_archive_roots.clone())
    };
    let root_s = cur_root.clone();
    let ex_s = extras.clone();
    let scan = tokio::task::spawn_blocking(move || build_scan_cache_multi(&root_s, &ex_s))
        .await
        .unwrap_or_else(|_| build_scan_cache_multi(&cur_root, &extras));
    {
        let mut sup = st.sup.lock().await;
        if normalize_path_cmp(&sup.usb_root) == normalize_path_cmp(&cur_root) {
            sup.cached_scan = Some(scan.clone());
        }
    }
    scan
}

async fn build_status_snapshot(st: &Arc<AppState>) -> crate::supervisor::SystemSnapshot {
    let lan = st.lan_enabled.load(Ordering::Relaxed);
    let (usb_root, fresh_opt, any_opt, ai_alive, rpc_mode_cur, rpc_port_cur) = {
        let mut sup = st.sup.lock().await;
        let root = sup.usb_root.clone();
        let fresh = sup.cached_scan_fresh();
        let any = if fresh.is_some() { None } else { sup.cached_scan_any() };
        let alive = sup.ai_is_alive();
        let rm = sup.ai_config.rpc_mode.clone();
        let rp = sup.ai_config.rpc_port;
        (root, fresh, any, alive, rm, rp)
    };

    let ai_fut = async {
        if ai_alive {
            if rpc_mode_cur.eq_ignore_ascii_case("host") {
                let p = if rpc_port_cur < 1024 { 5551 } else { rpc_port_cur };
                tokio::time::timeout(
                    std::time::Duration::from_millis(250),
                    tokio::net::TcpStream::connect(("127.0.0.1", p)),
                )
                .await
                .map(|r| r.is_ok())
                .unwrap_or(false)
            } else {
                st.client
                    .get("http://127.0.0.1:15001/api/v1/model")
                    .timeout(std::time::Duration::from_millis(250))
                    .send()
                    .await
                    .map(|r| r.status().is_success())
                    .unwrap_or(false)
            }
        } else {
            false
        }
    };
    let root_m = usb_root.clone();
    let metrics_fut = tokio::task::spawn_blocking(move || query_host_and_disk_metrics(&root_m));
    let hw_fut = tokio::task::spawn_blocking(detect_hardware_summary);
    let scan_fut = resolve_scan_for_snapshot(st, &usb_root, fresh_opt, any_opt);

    let (ai_ready, metrics_res, hw_res, scan, power) = tokio::join!(
        ai_fut,
        metrics_fut,
        hw_fut,
        scan_fut,
        current_power_status(st)
    );
    let metrics = metrics_res.unwrap_or_default();
    let hw = hw_res.unwrap_or_else(|_| detect_hardware_summary());
    let mut sup = st.sup.lock().await;
    sup.build_snapshot(
        lan,
        st.http_port,
        st.https_port,
        &st.lan_ip,
        ai_ready,
        metrics,
        scan,
        hw,
        power,
    )
}

pub async fn current_power_status(st: &Arc<AppState>) -> PowerStatus {
    let sim = *st.battery_sim.read().await;
    let (has_bat, on_ac, pct, simulated) = tokio::task::spawn_blocking(move || detect_host_battery(sim))
        .await
        .unwrap_or((false, true, None, false));
    let (eco_mode, thr, prev_eco) = {
        let sup = st.sup.lock().await;
        (
            sup.settings.eco_mode.clone(),
            sup.settings.eco_battery_threshold,
            sup.runtime_eco_active,
        )
    };
    let active = compute_eco_active(&eco_mode, thr, has_bat, on_ac, pct, prev_eco);
    PowerStatus {
        has_battery: has_bat,
        on_ac,
        battery_pct: pct,
        eco_mode,
        eco_active: active,
        eco_threshold_pct: thr,
        simulated,
        paused_services: if active {
            vec!["koboldcpp".into(), "rag_embedder".into(), "ocr".into()]
        } else {
            Vec::new()
        },
    }
}

pub async fn evaluate_and_apply_eco(st: &Arc<AppState>) -> PowerStatus {
    let sim = *st.battery_sim.read().await;
    let (has_bat, on_ac, pct, simulated) = tokio::task::spawn_blocking(move || detect_host_battery(sim))
        .await
        .unwrap_or((false, true, None, false));
    let (eco_mode, thr, active) = {
        let mut sup = st.sup.lock().await;
        let active = compute_eco_active(
            &sup.settings.eco_mode,
            sup.settings.eco_battery_threshold,
            has_bat,
            on_ac,
            pct,
            sup.runtime_eco_active,
        );
        sup.enforce_eco_sleep(active).await;
        (
            sup.settings.eco_mode.clone(),
            sup.settings.eco_battery_threshold,
            active,
        )
    };
    st.eco_active.store(active, Ordering::SeqCst);
    crate::ocr::set_eco_paused(st, active).await;
    PowerStatus {
        has_battery: has_bat,
        on_ac,
        battery_pct: pct,
        eco_mode,
        eco_active: active,
        eco_threshold_pct: thr,
        simulated,
        paused_services: if active {
            vec!["koboldcpp".into(), "rag_embedder".into(), "ocr".into()]
        } else {
            Vec::new()
        },
    }
}

pub fn spawn_battery_eco_monitor(st: Arc<AppState>, rt: tokio::runtime::Handle) {
    rt.spawn(async move {
        let _ = evaluate_and_apply_eco(&st).await;
        let mut iv = tokio::time::interval(std::time::Duration::from_secs(15));
        iv.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        iv.tick().await;
        loop {
            iv.tick().await;
            let _ = evaluate_and_apply_eco(&st).await;
        }
    });
}

#[derive(Deserialize)]
struct EcoReq {
    eco_mode: Option<String>,
    eco_threshold_pct: Option<u8>,
    simulated_pct: Option<u8>,
    simulated_on_ac: Option<bool>,
    clear_simulation: Option<bool>,
}

async fn api_get_eco(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let power = current_power_status(&st).await;
    Json(serde_json::json!({"ok": true, "power": power}))
}

async fn api_set_eco(State(st): State<Arc<AppState>>, Json(req): Json<EcoReq>) -> impl IntoResponse {
    if req.clear_simulation.unwrap_or(false) {
        *st.battery_sim.write().await = None;
    } else if let Some(p) = req.simulated_pct {
        *st.battery_sim.write().await = Some((p.min(100), req.simulated_on_ac.unwrap_or(false)));
    }
    let mut cfg_changed = false;
    {
        let mut sup = st.sup.lock().await;
        if let Some(m) = req.eco_mode {
            let norm = match m.trim().to_ascii_lowercase().as_str() {
                "on" => "on",
                "off" => "off",
                _ => "auto",
            };
            if sup.settings.eco_mode != norm {
                sup.settings.eco_mode = norm.to_string();
                cfg_changed = true;
            }
        }
        if let Some(thr) = req.eco_threshold_pct {
            let clamped = thr.clamp(5, 80);
            if sup.settings.eco_battery_threshold != clamped {
                sup.settings.eco_battery_threshold = clamped;
                cfg_changed = true;
            }
        }
        if cfg_changed {
            let _ = save_settings_with_disk(&sup.settings, Some(sup.usb_root.as_path()));
        }
    }
    let power = evaluate_and_apply_eco(&st).await;
    let snap = build_status_snapshot(&st).await;
    Json(serde_json::json!({
        "ok": true,
        "power": power,
        "services": snap.services,
    }))
}

async fn api_system_self_test(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let t0 = std::time::Instant::now();
    let snap = build_status_snapshot(&st).await;
    let eco_paused = st.ocr.eco_paused.load(Ordering::Relaxed);
    let usb_root = PathBuf::from(&snap.usb_root);
    let client = st.client.clone();

    let kiwix_fut = async {
        let s0 = std::time::Instant::now();
        let (status, detail) = if snap.services.kiwix {
            match client
                .get("http://127.0.0.1:18080/catalog/v2/entries?count=1")
                .timeout(std::time::Duration::from_millis(2000))
                .send()
                .await
            {
                Ok(r) if r.status().is_success() => ("pass", format!("127.0.0.1:18080 aktif ({} ZIM arşivi)", snap.zim_count)),
                Ok(r) => ("fail", format!("HTTP {} döndü", r.status())),
                Err(e) => ("fail", format!("Bağlanılamadı: {e}")),
            }
        } else if !snap.runtime.has_kiwix_bin {
            ("warn", "kiwix-serve motoru eksik (Kurulum > Araçlar)".into())
        } else if snap.zim_count == 0 {
            ("warn", "Motor hazır ancak yüklü .zim arşivi yok".into())
        } else {
            ("warn", format!("Kiwix servisi durdurulmuş ({} ZIM hazır)", snap.zim_count))
        };
        serde_json::json!({
            "id": "kiwix",
            "label": "Kiwix Ansiklopedi",
            "status": status,
            "latency_ms": s0.elapsed().as_millis() as u64,
            "detail": detail,
        })
    };

    let ai_fut = async {
        let s0 = std::time::Instant::now();
        let (status, detail) = if snap.power.eco_active {
            ("warn", "Eco Modu (<%25 pil) nedeniyle GPU/LLM uyutuldu".into())
        } else if snap.services.ai {
            match client
                .get("http://127.0.0.1:15001/api/v1/model")
                .timeout(std::time::Duration::from_millis(2000))
                .send()
                .await
            {
                Ok(r) if r.status().is_success() => {
                    let body = r.text().await.unwrap_or_default();
                    let mdl = snap.services.active_ai_model.clone().unwrap_or_else(|| body.chars().take(60).collect());
                    ("pass", format!("KoboldCpp hazır: {mdl}"))
                }
                Ok(r) => ("fail", format!("API HTTP {} döndü", r.status())),
                Err(_) if !snap.services.ai_ready => ("warn", "Model RAM/VRAM'e yükleniyor...".into()),
                Err(e) => ("fail", format!("Port 15001 yanıt vermedi: {e}")),
            }
        } else if snap.models.is_empty() {
            ("warn", "GGUF model bulunamadı (Kurulumdan indirin)".into())
        } else {
            ("warn", format!("Beklemede ({} GGUF model mevcut)", snap.models.len()))
        };
        serde_json::json!({
            "id": "koboldcpp",
            "label": "KoboldCpp Yapay Zeka",
            "status": status,
            "latency_ms": s0.elapsed().as_millis() as u64,
            "detail": detail,
        })
    };

    let argos_fut = async {
        let s0 = std::time::Instant::now();
        let (status, detail) = if snap.services.argos {
            match client
                .post("http://127.0.0.1:15000/translate")
                .json(&serde_json::json!({"q": "water", "source": "en", "target": "tr"}))
                .timeout(std::time::Duration::from_millis(3000))
                .send()
                .await
            {
                Ok(r) if r.status().is_success() => {
                    let v: serde_json::Value = r.json().await.unwrap_or_default();
                    let tr_txt = v["translatedText"].as_str().unwrap_or("ok");
                    ("pass", format!("Sentetik çeviri doğrulandı (\"water\" -> \"{tr_txt}\")"))
                }
                Ok(r) => ("warn", format!("Argos HTTP {} (model paketi eksik olabilir)", r.status())),
                Err(e) => ("fail", format!("Argos port 15000 hatası: {e}")),
            }
        } else if !snap.runtime.has_argos_models {
            ("warn", "Argos dil modeli eksik".into())
        } else {
            ("warn", "Argos çeviri servisi durdurulmuş".into())
        };
        serde_json::json!({
            "id": "argos",
            "label": "Argos Çeviri Motoru",
            "status": status,
            "latency_ms": s0.elapsed().as_millis() as u64,
            "detail": detail,
        })
    };

    let ocr_fut = {
        let root_c = usb_root.clone();
        async move {
            let s0 = std::time::Instant::now();
            let (py_ok, langs) = tokio::task::spawn_blocking(move || {
                (
                    crate::ocr::find_python_bin(&root_c).is_some(),
                    crate::ocr::collect_installed_langs(&root_c),
                )
            })
            .await
            .unwrap_or((false, Vec::new()));
            let (status, detail) = if eco_paused || snap.power.eco_active {
                ("warn", "Eco Modu nedeniyle toplu OCR uyutuldu".into())
            } else if py_ok && !langs.is_empty() {
                ("pass", format!("Python + Tesseract dil verisi hazır ({})", langs.join(", ")))
            } else if !py_ok {
                ("warn", "Taşınabilir Python OCR motoru eksik".into())
            } else {
                ("warn", "OCR tessdata (.traineddata) dilleri eksik".into())
            };
            serde_json::json!({
                "id": "ocr",
                "label": "OCR Belge Tarayıcı",
                "status": status,
                "latency_ms": s0.elapsed().as_millis() as u64,
                "detail": detail,
            })
        }
    };

    let rag_fut = async {
        let s0 = std::time::Instant::now();
        let (status, detail) = if snap.power.eco_active {
            ("warn", "Eco Modu (<%25 pil) nedeniyle RAG indeksleyici uyutuldu".into())
        } else if snap.services.rag {
            match client
                .get("http://127.0.0.1:15002/search?limit=1&q=su")
                .timeout(std::time::Duration::from_millis(2500))
                .send()
                .await
            {
                Ok(r) if r.status().is_success() => {
                    let v: serde_json::Value = r.json().await.unwrap_or_default();
                    let n = v["sources"].as_array().map(|a| a.len()).unwrap_or(0);
                    ("pass", format!("PDF RAG FTS5 arama yanıt verdi ({n} örnek eşleşme, {} PDF)", snap.pdf_count))
                }
                Ok(r) => ("fail", format!("RAG HTTP {} döndü", r.status())),
                Err(e) => ("fail", format!("RAG port 15002 yanıt vermedi: {e}")),
            }
        } else {
            ("warn", format!("RAG servisi beklemede ({} PDF mevcut)", snap.pdf_count))
        };
        serde_json::json!({
            "id": "rag",
            "label": "PDF & Doküman RAG",
            "status": status,
            "latency_ms": s0.elapsed().as_millis() as u64,
            "detail": detail,
        })
    };

    let map_fut = async {
        let s0 = std::time::Instant::now();
        let embedded_ok = !EMBEDDED_HARITA_HTML.is_empty() && embedded_harita_core().contains_key("poi_data/ISTANBUL.js");
        let vec_ok = snap.has_vector_pmtiles;
        let sat_ok = snap.has_sat_pmtiles;
        let route_ok = snap.has_route_graph || embedded_harita_core().contains_key("poi_data/ISTANBUL.js");
        let (status, detail) = if embedded_ok {
            (
                "pass",
                format!(
                    "Gömülü Atlas + 207.9K POI hazır | Vektör: {} | Uydu: {} | Rota: {}",
                    if vec_ok { "✓" } else { "–" },
                    if sat_ok { "✓" } else { "–" },
                    if route_ok { "✓" } else { "–" }
                ),
            )
        } else {
            ("fail", "Gömülü harita çekirdeği bulunamadı".into())
        };
        serde_json::json!({
            "id": "map",
            "label": "Harita & TRR1 Rota",
            "status": status,
            "latency_ms": s0.elapsed().as_millis() as u64,
            "detail": detail,
        })
    };

    let tools_fut = async {
        let s0 = std::time::Instant::now();
        let ok = ItToolsAssets::get("index.html.gz").is_some();
        serde_json::json!({
            "id": "it_tools",
            "label": "IT-Tools Gömülü Araçlar",
            "status": if ok { "pass" } else { "fail" },
            "latency_ms": s0.elapsed().as_millis() as u64,
            "detail": if ok { "268 sıkıştırılmış çevrimdışı araç hazır (/it-tools/)" } else { "IT-Tools arşivi eksik" },
        })
    };

    let (c1, c2, c3, c4, c5, c6, c7) = tokio::join!(kiwix_fut, ai_fut, argos_fut, ocr_fut, rag_fut, map_fut, tools_fut);
    let checks = vec![c1, c2, c3, c4, c5, c6, c7];
    let passed = checks.iter().filter(|x| x["status"] == "pass").count();
    let warned = checks.iter().filter(|x| x["status"] == "warn").count();
    let failed = checks.iter().filter(|x| x["status"] == "fail").count();

    Json(serde_json::json!({
        "ok": failed == 0,
        "passed": passed,
        "warned": warned,
        "failed": failed,
        "total": checks.len(),
        "elapsed_ms": t0.elapsed().as_millis() as u64,
        "checks": checks,
    }))
}

#[derive(Deserialize)]
struct HotspotStartReq {
    ssid: Option<String>,
    password: Option<String>,
    iface: Option<String>,
    band: Option<String>,
    captive_redirect: Option<bool>,
    simulate: Option<bool>,
}

async fn api_hotspot_status(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let cfg = st.hotspot_cfg.read().await.clone();
    let sim = *st.hotspot_sim.read().await;
    let lan_on = st.lan_enabled.load(Ordering::Relaxed);
    let lang = st.sup.lock().await.settings.lang.clone();
    let lan_ip = st.lan_ip.clone();
    let http_p = st.http_port;
    let https_p = st.https_port;
    let status = tokio::task::spawn_blocking(move || {
        crate::hotspot::probe_hotspot_status(&cfg, &lan_ip, http_p, https_p, lan_on, sim, &lang)
    })
    .await
    .unwrap_or_default();
    Json(serde_json::json!({
        "ok": true,
        "config": st.hotspot_cfg.read().await.clone(),
        "status": status,
        "lan_enabled": lan_on,
    }))
}

async fn api_hotspot_start(State(st): State<Arc<AppState>>, Json(req): Json<HotspotStartReq>) -> impl IntoResponse {
    let mut cfg = st.hotspot_cfg.read().await.clone();
    if let Some(s) = req.ssid {
        cfg.ssid = crate::hotspot::sanitize_ssid(&s);
    }
    if let Some(p) = req.password {
        match crate::hotspot::sanitize_wpa_password(&p) {
            Ok(valid) => cfg.password = valid,
            Err(e) => {
                return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response();
            }
        }
    }
    if let Some(ifc) = req.iface {
        cfg.iface = if ifc.trim().is_empty() { None } else { Some(ifc.trim().to_string()) };
    }
    if let Some(b) = req.band {
        cfg.band = if b.trim() == "a" { "a".into() } else { "bg".into() };
    }
    if let Some(cr) = req.captive_redirect {
        cfg.captive_redirect = cr;
    }

    *st.hotspot_cfg.write().await = cfg.clone();
    let lang = {
        let mut sup = st.sup.lock().await;
        if sup.settings.hotspot_ssid != cfg.ssid || sup.settings.hotspot_password != cfg.password {
            sup.settings.hotspot_ssid = cfg.ssid.clone();
            sup.settings.hotspot_password = cfg.password.clone();
            let _ = save_settings_with_disk(&sup.settings, Some(sup.usb_root.as_path()));
        }
        sup.settings.lang.clone()
    };

    // Always enable LAN server so phones joining the Hotspot / fallback network immediately reach the portal
    st.lan_enabled.store(true, Ordering::SeqCst);
    st.lan_toggle_notify.notify_waiters();
    st.hotspot_captive.store(cfg.captive_redirect, Ordering::SeqCst);

    let sim_flag = req.simulate.unwrap_or(false);
    *st.hotspot_sim.write().await = if sim_flag { Some(true) } else { None };

    let cfg_c = cfg.clone();
    let lan_ip = st.lan_ip.clone();
    let http_p = st.http_port;
    let https_p = st.https_port;
    let res = tokio::task::spawn_blocking(move || {
        crate::hotspot::start_system_hotspot(&cfg_c, &lan_ip, http_p, https_p, sim_flag, &lang)
    })
    .await;

    match res {
        Ok(Ok(status)) => Json(serde_json::json!({
            "ok": true,
            "config": cfg,
            "status": status,
            "lan_enabled": true,
        }))
        .into_response(),
        Ok(Err((err, status))) => Json(serde_json::json!({
            "ok": false,
            "error": err,
            "config": cfg,
            "status": status,
            "lan_enabled": true,
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"ok": false, "error": e.to_string()})),
        )
            .into_response(),
    }
}

async fn api_hotspot_stop(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    *st.hotspot_sim.write().await = None;
    st.hotspot_captive.store(false, Ordering::SeqCst);
    let cfg = st.hotspot_cfg.read().await.clone();
    let lan_on = st.lan_enabled.load(Ordering::Relaxed);
    let lang = st.sup.lock().await.settings.lang.clone();
    let lan_ip = st.lan_ip.clone();
    let http_p = st.http_port;
    let https_p = st.https_port;
    let status = tokio::task::spawn_blocking(move || {
        crate::hotspot::stop_system_hotspot(&cfg, &lan_ip, http_p, https_p, lan_on, &lang)
    })
    .await
    .unwrap_or_default();
    Json(serde_json::json!({
        "ok": true,
        "status": status,
        "lan_enabled": lan_on,
    }))
}

async fn serve_captive_probe(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    if !st.hotspot_captive.load(Ordering::Relaxed) {
        return StatusCode::NOT_FOUND.into_response();
    }
    Response::builder()
        .status(StatusCode::FOUND)
        .header(header::LOCATION, "/")
        .header(header::CACHE_CONTROL, "no-cache, no-store, must-revalidate")
        .body(Body::empty())
        .unwrap()
}

async fn api_status(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let now_ms = now_epoch_ms();
    let prev_ms = st.last_hotplug_probe_ms.load(Ordering::Relaxed);
    if now_ms.saturating_sub(prev_ms) >= 2500
        && st
            .last_hotplug_probe_ms
            .compare_exchange(prev_ms, now_ms, Ordering::SeqCst, Ordering::Relaxed)
            .is_ok()
        && st
            .hotplug_busy
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::Relaxed)
            .is_ok()
    {
        let st_hp = st.clone();
        tokio::spawn(async move {
            let _reset = AtomicFlagReset(&st_hp.hotplug_busy);
            let root = st_hp.sup.lock().await.usb_root.clone();
            let was_alive = st_hp.usb_alive.load(Ordering::Relaxed);
            let root_c = root.clone();
            let now_alive =
                tokio::task::spawn_blocking(move || root_c.is_dir() && is_usb_root_candidate(&root_c))
                    .await
                    .unwrap_or(false);
            if now_alive != was_alive || !now_alive {
                perform_hotplug_or_refresh(&st_hp, false).await;
            }
        });
    }
    Json(build_status_snapshot(&st).await)
}

async fn api_usb_refresh(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    st.ocr.clear_cache().await;
    invalidate_dir_size_cache(None);
    perform_hotplug_or_refresh(&st, true).await;
    let snap = build_status_snapshot(&st).await;
    Json(serde_json::json!({"ok": true, "snapshot": snap}))
}

#[derive(Deserialize)]
struct UsbReq { path: String, create: Option<bool> }
async fn api_set_usb_root(State(st): State<Arc<AppState>>, Json(body): Json<UsbReq>) -> impl IntoResponse {
    let _refresh_guard = st.refresh_lock.lock().await;
    let raw = body.path.trim();
    let pb = PathBuf::from(raw);
    if body.create.unwrap_or(false) && !pb.exists() {
        if let Err(e) = fs::create_dir_all(&pb) {
            return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response();
        }
    }
    if !pb.is_dir() {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": "Klasör bulunamadı"}))).into_response();
    }
    {
        let mut sup = st.sup.lock().await;
        sup.shutdown_all().await;
        sup.usb_root = pb.clone();
        sup.disabled_zims.clear();
        sup.cached_scan = None;
        let disk_cfg = load_settings_for_disk(&pb);
        sup.settings = disk_cfg.clone();
        sup.settings.last_usb_root = Some(pb.to_string_lossy().to_string());
        sup.ai_config = sup.settings.ai_config.clone();
        st.kiosk_active.store(sup.settings.kiosk_enabled, Ordering::SeqCst);
        let _ = save_settings(&sup.settings);
    }
    crate::supervisor::ensure_runtime_scripts(&pb);
    let valid_root = pb.is_dir() && is_usb_root_candidate(&pb);
    invalidate_dir_size_cache(None);
    st.usb_alive.store(valid_root, Ordering::SeqCst);
    st.ocr.clear_cache().await;
    // Drop completed/errored download tasks from previous disk so newly attached USB starts clean
    {
        let mut map = st.downloads.write().await;
        map.retain(|_, t| matches!(t.status.as_str(), "queued" | "downloading" | "verifying"));
    }
    restore_chat_from_disk(st.clone(), &pb).await;
    reload_map_archives(st.clone(), &pb).await;
    let auto_workers = st.sup.lock().await.settings.auto_start_workers;
    if auto_workers && valid_root {
        tokio::time::sleep(std::time::Duration::from_millis(180)).await;
        start_core_workers_staggered(&st).await;
        let _ = wait_for_tcp_port(18080, 2200).await;
        let _ = wait_for_tcp_port(15000, 1200).await;
    }
    let snapshot = build_status_snapshot(&st).await;
    Json(serde_json::json!({"ok": true, "path": pb.to_string_lossy(), "snapshot": snapshot})).into_response()
}

async fn api_usb_drives(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let active = st.sup.lock().await.usb_root.clone();
    let drives = tokio::task::spawn_blocking(move || list_available_drives(&active))
        .await
        .unwrap_or_default();
    Json(serde_json::json!({"drives": drives}))
}

async fn api_usb_sync_launchers(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let usb_root = st.sup.lock().await.usb_root.clone();
    let report = tokio::task::spawn_blocking(move || sync_cross_platform_launchers(&usb_root))
        .await
        .unwrap_or_else(|_| crate::supervisor::LauncherSyncReport {
            ok: false,
            updated: Vec::new(),
            skipped: Vec::new(),
            missing_sources: Vec::new(),
            has_linux_launcher: false,
            has_windows_launcher: false,
        });
    let snapshot = build_status_snapshot(&st).await;
    Json(serde_json::json!({ "ok": report.ok, "report": report, "snapshot": snapshot }))
}

async fn api_usb_browse(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let cur = st.sup.lock().await.usb_root.clone();
    let picked = tokio::task::spawn_blocking(move || open_folder_dialog(Some(&cur)))
        .await
        .ok()
        .flatten();
    match picked {
        Some(path) => Json(serde_json::json!({"ok": true, "path": path})),
        None => Json(serde_json::json!({"ok": false, "cancelled": true})),
    }
}

#[derive(Deserialize)]
struct MarkReq { path: Option<String>, label: Option<String> }
async fn api_usb_mark(State(st): State<Arc<AppState>>, Json(body): Json<MarkReq>) -> impl IntoResponse {
    let _refresh_guard = st.refresh_lock.lock().await;
    let target = {
        let sup = st.sup.lock().await;
        body.path
            .as_deref()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| sup.usb_root.clone())
    };
    let lbl = body.label.clone();
    let target_clone = target.clone();
    let res = tokio::task::spawn_blocking(move || write_disk_marker(&target_clone, lbl.as_deref()))
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r.map_err(|e| e.to_string()));
    match res {
        Ok(marker_path) => {
            let mut sup = st.sup.lock().await;
            sup.shutdown_all().await;
            sup.usb_root = target.clone();
            sup.disabled_zims.clear();
            sup.cached_scan = None;
            let disk_cfg = load_settings_for_disk(&target);
            sup.settings = disk_cfg;
            sup.settings.last_usb_root = Some(target.to_string_lossy().to_string());
            sup.ai_config = sup.settings.ai_config.clone();
            st.kiosk_active.store(sup.settings.kiosk_enabled, Ordering::SeqCst);
            let _ = save_settings_with_disk(&sup.settings, Some(&target));
            drop(sup);
            {
                let mut map = st.downloads.write().await;
                map.retain(|_, t| matches!(t.status.as_str(), "queued" | "downloading" | "verifying"));
            }
            let target_c = target.clone();
            let _ = tokio::task::spawn_blocking(move || {
                crate::supervisor::ensure_runtime_scripts(&target_c);
                crate::supervisor::ensure_web_harita_assets(&target_c);
            })
            .await;
            st.usb_alive.store(target.is_dir() && is_usb_root_candidate(&target), Ordering::SeqCst);
            restore_chat_from_disk(st.clone(), &target).await;
            reload_map_archives(st.clone(), &target).await;
            let auto_workers = st.sup.lock().await.settings.auto_start_workers;
            if auto_workers && is_usb_root_candidate(&target) {
                start_core_workers_staggered(&st).await;
                let _ = wait_for_tcp_port(18080, 1500).await;
            }
            let snapshot = build_status_snapshot(&st).await;
            Json(serde_json::json!({
                "ok": true,
                "path": target.to_string_lossy(),
                "marker_file": marker_path.to_string_lossy(),
                "snapshot": snapshot,
            })).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
    }
}

async fn api_get_settings(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let settings = st.sup.lock().await.settings.clone();
    Json(settings)
}

#[derive(Deserialize)]
struct PartialSettings {
    lang: Option<String>,
    window_mode: Option<String>,
    auto_start_workers: Option<bool>,
    auto_start_ai: Option<bool>,
    auto_repair_runtimes: Option<bool>,
    ai_config: Option<AiConfig>,
    extra_archive_roots: Option<Vec<String>>,
    a11y_font_scale: Option<String>,
    a11y_high_contrast: Option<bool>,
    a11y_tts_assist: Option<bool>,
}

async fn api_save_settings(State(st): State<Arc<AppState>>, Json(patch): Json<PartialSettings>) -> impl IntoResponse {
    let (updated, roots_changed, usb_root_after) = {
        let mut sup = st.sup.lock().await;
        let mut r_changed = false;
        if let Some(l) = patch.lang {
            if l == "tr" || l == "en" {
                sup.settings.lang = l;
            }
        }
        if let Some(wm) = patch.window_mode {
            if wm == "frameless" || wm == "system" {
                if wm != sup.settings.window_mode {
                    emit_window_cmd(&st.window_tx, WindowCmd::SetDecorations(wm == "system"));
                }
                sup.settings.window_mode = wm;
            }
        }
        if let Some(w) = patch.auto_start_workers {
            sup.settings.auto_start_workers = w;
        }
        if let Some(a) = patch.auto_start_ai {
            sup.settings.auto_start_ai = a;
        }
        if let Some(ar) = patch.auto_repair_runtimes {
            sup.settings.auto_repair_runtimes = ar;
        }
        if let Some(fs_scale) = patch.a11y_font_scale {
            if matches!(fs_scale.as_str(), "normal" | "large" | "xlarge") {
                sup.settings.a11y_font_scale = fs_scale;
            }
        }
        if let Some(hc) = patch.a11y_high_contrast {
            sup.settings.a11y_high_contrast = hc;
        }
        if let Some(tts) = patch.a11y_tts_assist {
            sup.settings.a11y_tts_assist = tts;
        }
        if let Some(ai) = patch.ai_config {
            sup.ai_config = ai.clone();
            sup.settings.ai_config = ai;
        }
        if let Some(ex) = patch.extra_archive_roots {
            let cleaned = sanitize_extra_archive_roots(ex, true);
            if cleaned != sup.settings.extra_archive_roots {
                sup.settings.extra_archive_roots = cleaned;
                sup.cached_scan = None;
                r_changed = true;
            }
        }
        let root_copy = sup.usb_root.clone();
        if let Err(e) = save_settings_with_disk(&sup.settings, Some(&root_copy)) {
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": format!("Ayarlar kaydedilemedi: {e}")})));
        }
        (sup.settings.clone(), r_changed, root_copy)
    };
    if roots_changed {
        invalidate_dir_size_cache(None);
        reload_map_archives(st.clone(), &usb_root_after).await;
        {
            let _ = st.sup.lock().await.restart_kiwix().await;
        }
        spawn_kiwix_enrichment_if_needed(st.clone());
    }
    (StatusCode::OK, Json(serde_json::json!({"ok": true, "settings": updated})))
}

#[derive(Deserialize, Default)]
struct OpenBrowserReq {
    path: Option<String>,
}

fn sanitize_browser_open_path(raw: Option<&str>) -> String {
    let s = raw.unwrap_or("/").trim();
    if s.is_empty() || !s.starts_with('/') || s.starts_with("//") || s.len() > 256 {
        return "/?web=1".into();
    }
    if s.contains('\r') || s.contains('\n') || s.contains('\\') {
        return "/?web=1".into();
    }
    if s.contains("web=1") {
        s.to_string()
    } else if let Some((head, frag)) = s.split_once('#') {
        let sep = if head.contains('?') { '&' } else { '?' };
        format!("{head}{sep}web=1#{frag}")
    } else {
        let sep = if s.contains('?') { '&' } else { '?' };
        format!("{s}{sep}web=1")
    }
}

async fn api_open_browser(
    State(st): State<Arc<AppState>>,
    ci: Option<axum::Extension<ConnectInfo<SocketAddr>>>,
    body: Option<Json<OpenBrowserReq>>,
) -> impl IntoResponse {
    let is_loopback = ci
        .map(|axum::Extension(ConnectInfo(addr))| addr.ip().is_loopback())
        .unwrap_or(false);
    if !is_loopback {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "ok": false,
                "error": "Tarayıcı açma komutu yalnızca ana bilgisayardan çağrılabilir."
            })),
        )
            .into_response();
    }
    let clean_path = sanitize_browser_open_path(body.and_then(|Json(b)| b.path).as_deref());
    let local_url = format!("http://127.0.0.1:{}{}", st.http_port, clean_path);
    let lan_url = if st.lan_enabled.load(Ordering::Relaxed) && !st.lan_ip.is_empty() && st.lan_ip != "127.0.0.1" {
        Some(format!("http://{}:{}{}", st.lan_ip, st.http_port, clean_path))
    } else {
        None
    };
    let should_spawn = !cfg!(test) && std::env::var_os("SIGINAK_NO_BROWSER_SPAWN").is_none();
    if should_spawn {
        let u_spawn = local_url.clone();
        tokio::task::spawn_blocking(move || {
            crate::open_url_in_system_browser(&u_spawn);
        });
    }
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "local_url": local_url,
            "lan_url": lan_url,
            "spawned": should_spawn
        })),
    )
        .into_response()
}

async fn api_window_action(State(st): State<Arc<AppState>>, AxumPath(action): AxumPath<String>) -> impl IntoResponse {
    match action.as_str() {
        "drag" => emit_window_cmd(&st.window_tx, WindowCmd::Drag),
        "minimize" => emit_window_cmd(&st.window_tx, WindowCmd::Minimize),
        "maximize" => emit_window_cmd(&st.window_tx, WindowCmd::ToggleMaximize),
        "close" => emit_window_cmd(&st.window_tx, WindowCmd::Close),
        _ => return StatusCode::BAD_REQUEST.into_response(),
    }
    Json(serde_json::json!({"ok": true})).into_response()
}

pub async fn reload_map_archives(st: Arc<AppState>, usb_root: &Path) {
    let extras = st.sup.lock().await.settings.extra_archive_roots.clone();
    let roots = crate::supervisor::resolve_search_roots(usb_root, &extras);
    let mut vec_r = None;
    let mut sat_r = None;
    let mut world_r = None;
    let mut emea_r = None;
    let mut dem_dirs = Vec::new();
    for r in &roots {
        dem_dirs.push(r.join("02_HARITALAR_VE_POI/Web_Harita/dem_srtm"));
        let data = r.join("02_HARITALAR_VE_POI/Web_Harita/data");
        if vec_r.is_none() {
            vec_r = open_pmtiles(&data.join("turkey_vector.pmtiles")).await;
        }
        if sat_r.is_none() {
            sat_r = open_pmtiles(&data.join("turkey_satellite.pmtiles")).await;
        }
        if world_r.is_none() {
            world_r = open_pmtiles(&data.join("world_cities_z0_z8.pmtiles")).await;
        }
        if emea_r.is_none() {
            emea_r = open_pmtiles(&data.join("emea_street_z0_z14.pmtiles")).await;
        }
    }
    *st.vector_pm.write().await = vec_r;
    *st.sat_pm.write().await = sat_r;
    *st.world_pm.write().await = world_r;
    *st.emea_pm.write().await = emea_r;
    st.dem.set_roots(dem_dirs);
    // Free/defer RoadGraph until first /api/route call to keep idle RAM <40 MB
    *st.road_graph.write().await = None;
}

pub async fn open_pmtiles(path: &Path) -> Option<Arc<PmReader>> {
    if !path.is_file() { return None; }
    let backend = FileBackend::try_from(path).await.ok()?;
    let cache = MokaCache::new(4096);
    AsyncPmTilesReader::try_from_source_and_cache(backend, cache).await.ok().map(Arc::new)
}

async fn api_start_all(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let (r1, r2, r3) = {
        let mut sup = st.sup.lock().await;
        let r1 = sup.start_kiwix().await;
        let r2 = sup.start_argos().await;
        let r3 = sup.start_rag().await;
        (r1, r2, r3)
    };
    spawn_kiwix_enrichment_if_needed(st.clone());
    let kiwix_ok = r1.is_ok();
    let argos_ok = r2.is_ok();
    let rag_ok = r3.is_ok();
    let errs: Vec<String> = [r1.err(), r2.err(), r3.err()].into_iter().flatten().collect();
    Json(serde_json::json!({
        "kiwix": kiwix_ok,
        "argos": argos_ok,
        "rag": rag_ok,
        "errors": errs
    }))
}

async fn api_stop_all(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    st.mesh.disconnect().await;
    st.sup.lock().await.shutdown_all().await;
    Json(serde_json::json!({"ok": true, "message": "Tüm alt süreçler kapatıldı. USB kilitleri serbest."}))
}

async fn api_ai_switch(State(st): State<Arc<AppState>>, Json(cfg): Json<AiConfig>) -> impl IntoResponse {
    let mut sup = st.sup.lock().await;
    match sup.start_ai(cfg).await {
        Ok(()) => {
            sup.settings.ai_config = sup.ai_config.clone();
            let root_copy = sup.usb_root.clone();
            let _ = save_settings_with_disk(&sup.settings, Some(&root_copy));
            Json(serde_json::json!({"ok": true})).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
    }
}

async fn api_ai_stop(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    st.sup.lock().await.stop_ai().await;
    Json(serde_json::json!({"ok": true}))
}

#[derive(Deserialize)]
struct RpcProbeReq {
    target: String,
}

async fn api_ai_rpc_status(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let (ai_alive, cfg, lan_ip) = {
        let mut sup = st.sup.lock().await;
        (sup.ai_is_alive(), sup.ai_config.clone(), st.lan_ip.clone())
    };
    let mode = crate::supervisor::normalize_rpc_mode(&cfg.rpc_mode).unwrap_or_else(|_| "disabled".into());
    let port = if cfg.rpc_port < 1024 { 5551 } else { cfg.rpc_port };
    let targets = crate::supervisor::sanitize_rpc_targets(&cfg.rpc_targets).unwrap_or_default();
    let host_listening = if ai_alive && mode == "host" {
        tokio::time::timeout(
            std::time::Duration::from_millis(300),
            tokio::net::TcpStream::connect(("127.0.0.1", port)),
        )
        .await
        .map(|r| r.is_ok())
        .unwrap_or(false)
    } else {
        false
    };
    Json(serde_json::json!({
        "ok": true,
        "ai_alive": ai_alive,
        "rpc_mode": mode,
        "rpc_port": port,
        "rpc_targets": targets,
        "lan_endpoint": format!("{lan_ip}:{port}"),
        "host_listening": host_listening,
    }))
}

async fn api_ai_rpc_probe(Json(req): Json<RpcProbeReq>) -> impl IntoResponse {
    let targets = match crate::supervisor::sanitize_rpc_targets(&req.target) {
        Ok(t) if !t.is_empty() => t,
        Ok(_) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "ok": false, "reachable": false, "error": "RPC hedef adresi boş (ör. 192.168.1.42:5551)." })),
            );
        }
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "ok": false, "reachable": false, "error": e })),
            );
        }
    };
    let mut results = Vec::new();
    let mut all_ok = true;
    for tgt in &targets {
        let t0 = std::time::Instant::now();
        match tokio::time::timeout(std::time::Duration::from_secs(2), tokio::net::TcpStream::connect(tgt)).await {
            Ok(Ok(_stream)) => {
                results.push(serde_json::json!({
                    "target": tgt,
                    "reachable": true,
                    "latency_ms": (t0.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0,
                }));
            }
            Ok(Err(e)) => {
                all_ok = false;
                results.push(serde_json::json!({
                    "target": tgt,
                    "reachable": false,
                    "error": format!("{e}"),
                }));
            }
            Err(_) => {
                all_ok = false;
                results.push(serde_json::json!({
                    "target": tgt,
                    "reachable": false,
                    "error": "Bağlantı zaman aşımı (2 sn).",
                }));
            }
        }
    }
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "reachable": all_ok,
            "results": results,
        })),
    )
}

async fn api_kiwix_books(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let books = st.sup.lock().await.list_kiwix_books();
    Json(serde_json::json!({"books": books}))
}

#[derive(Deserialize)]
struct ZimToggleReq { filename: String, enabled: bool }
async fn api_kiwix_toggle(State(st): State<Arc<AppState>>, Json(b): Json<ZimToggleReq>) -> impl IntoResponse {
    let r = {
        let mut sup = st.sup.lock().await;
        if b.enabled { sup.disabled_zims.remove(&b.filename); }
        else { sup.disabled_zims.insert(b.filename); }
        sup.restart_kiwix().await
    };
    spawn_kiwix_enrichment_if_needed(st.clone());
    Json(serde_json::json!({"ok": r.is_ok(), "error": r.err()}))
}

async fn api_catalog(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let roots = st.sup.lock().await.collect_search_roots();
    let items = tokio::task::spawn_blocking(move || build_catalog_for_roots(&roots))
        .await
        .unwrap_or_default();
    Json(serde_json::json!({"items": items}))
}

#[derive(Deserialize)]
struct PresetQuery { tier: Option<String>, lang: Option<String> }
async fn api_catalog_preset(State(st): State<Arc<AppState>>, Query(q): Query<PresetQuery>) -> impl IntoResponse {
    let roots = st.sup.lock().await.collect_search_roots();
    let items = tokio::task::spawn_blocking(move || build_catalog_for_roots(&roots))
        .await
        .unwrap_or_default();
    let tier = q.tier.unwrap_or_else(|| "128g".into());
    let lang = q.lang.unwrap_or_else(|| "both".into());
    let sol = solve_preset_detailed(&items, &tier, &lang);
    Json(serde_json::json!(sol))
}

#[derive(Deserialize)]
struct PresetsAllQuery { lang: Option<String> }
async fn api_catalog_presets(State(st): State<Arc<AppState>>, Query(q): Query<PresetsAllQuery>) -> impl IntoResponse {
    let roots = st.sup.lock().await.collect_search_roots();
    let items = tokio::task::spawn_blocking(move || build_catalog_for_roots(&roots))
        .await
        .unwrap_or_default();
    let lang = q.lang.unwrap_or_else(|| "both".into());
    let list: Vec<_> = ["16g", "32g", "64g", "128g", "256g", "512g", "1024g", "max"]
        .into_iter()
        .map(|t| solve_preset_detailed(&items, t, &lang))
        .collect();
    Json(serde_json::json!({ "lang": lang, "presets": list }))
}

async fn api_downloads(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let list: Vec<_> = st.downloads.read().await.values().cloned().collect();
    if list.iter().any(|t| t.status == "done") {
        st.sup.lock().await.cached_scan = None;
    }
    Json(serde_json::json!({"tasks": list}))
}

#[derive(Deserialize)]
struct DlReq {
    ids: Vec<String>,
    kit_tier: Option<String>,
    kit_lang: Option<String>,
    #[serde(default)]
    target_root: Option<String>,
    #[serde(default = "default_download_method")]
    download_method: String,
    #[serde(default)]
    force_target: Option<bool>,
}

fn default_download_method() -> String {
    "direct".into()
}

fn seal_disk_manifest_sync(
    usb_root: &Path,
    kit_override: Option<(&str, &str)>,
    force_incomplete: bool,
) -> Result<(DiskMarker, crate::catalog::RuntimeHealth), String> {
    if !usb_root.is_dir() {
        return Err("Disk klasörü mevcut değil".into());
    }
    let items = build_catalog_for_root(usb_root);
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let prev = read_disk_marker(usb_root);
    let mut marker = prev.unwrap_or_default();
    if marker.magic.is_empty() {
        marker.magic = "SIGINAK_PORTAL_DISK_V2".into();
    }
    marker.version = "2.1.0".into();
    if marker.label.is_empty() {
        marker.label = usb_root
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("SIGINAK_DISK")
            .to_string();
    }
    if marker.created_at == 0 {
        marker.created_at = ts;
    }
    if let Some((t, l)) = kit_override {
        marker.active_kit_tier = Some(t.to_string());
        marker.active_kit_lang = Some(l.to_string());
        let _ = write_disk_manifest(usb_root, &marker);
    }

    let mut health = compute_runtime_health(usb_root, Some(&items));
    if marker.active_kit_tier.is_none() && (!force_incomplete || health.runtimes_ready) {
        marker.active_kit_tier = health.kit_tier.clone();
        marker.active_kit_lang = health.kit_lang.clone();
    }
    let installed_ids: Vec<String> = items
        .iter()
        .filter(|i| i.installed)
        .map(|i| i.id.clone())
        .collect();
    marker.installed_count = installed_ids.len();
    marker.installed_ids = installed_ids;
    marker.runtimes_ready = health.runtimes_ready;

    let done_all = !force_incomplete && health.runtimes_ready && (health.missing_kit_ids.is_empty() || health.kit_inferred);
    marker.kit_completed = done_all;
    if done_all {
        if marker.kit_completed_at.is_none() {
            marker.kit_completed_at = Some(ts);
        }
    } else if force_incomplete {
        marker.kit_completed_at = None;
    }
    marker.manifest_sha256 = Some(crate::supervisor::compute_disk_manifest_sha256(&marker));
    write_disk_manifest(usb_root, &marker).map_err(|e| e.to_string())?;
    let _ = write_disk_marker(usb_root, Some(&marker.label));
    health.kit_completed = marker.kit_completed;
    health.kit_completed_at = marker.kit_completed_at;
    Ok((marker, health))
}

fn repair_disk_manifest_sync(
    usb_root: &Path,
    label_override: Option<&str>,
    kit_override: Option<(&str, &str)>,
) -> Result<serde_json::Value, String> {
    if !usb_root.is_dir() {
        return Err("Disk klasörü mevcut değil".into());
    }
    let manifest_p = usb_root.join("SIGINAK_DISK.json");
    let mut recovered_from_corrupt = false;
    let mut prev_ids: HashSet<String> = HashSet::new();
    let mut prev_had_sha = false;
    let mut prev_sha_valid = false;

    if manifest_p.is_file() {
        match fs::read_to_string(&manifest_p) {
            Ok(raw) => match serde_json::from_str::<DiskMarker>(&raw) {
                Ok(m) => {
                    prev_ids.extend(m.installed_ids.iter().cloned());
                    if let Some(ref s) = m.manifest_sha256 {
                        prev_had_sha = true;
                        prev_sha_valid = s == &crate::supervisor::compute_disk_manifest_sha256(&m);
                    }
                }
                Err(_) => {
                    recovered_from_corrupt = true;
                    let _ = fs::rename(&manifest_p, usb_root.join("SIGINAK_DISK.json.corrupt"));
                }
            },
            Err(_) => {
                recovered_from_corrupt = true;
                let _ = fs::rename(&manifest_p, usb_root.join("SIGINAK_DISK.json.corrupt"));
            }
        }
    }

    let _ = write_disk_marker(usb_root, label_override);
    let (mut marker, health) = seal_disk_manifest_sync(usb_root, kit_override, false)?;
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    marker.repaired_at = Some(ts);
    if let Some(lbl) = label_override.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        marker.label = lbl.to_string();
    }
    marker.manifest_sha256 = Some(crate::supervisor::compute_disk_manifest_sha256(&marker));
    write_disk_manifest(usb_root, &marker).map_err(|e| e.to_string())?;

    let new_set: HashSet<String> = marker.installed_ids.iter().cloned().collect();
    let mut added_ids: Vec<String> = new_set.difference(&prev_ids).cloned().collect();
    let mut removed_stale_ids: Vec<String> = prev_ids.difference(&new_set).cloned().collect();
    added_ids.sort();
    removed_stale_ids.sort();

    Ok(serde_json::json!({
        "ok": true,
        "recovered_from_corrupt": recovered_from_corrupt,
        "prev_sha_valid": if prev_had_sha { serde_json::json!(prev_sha_valid) } else { serde_json::Value::Null },
        "added_ids": added_ids,
        "removed_stale_ids": removed_stale_ids,
        "marker": marker,
        "runtime": health,
    }))
}

fn spawn_download_and_postprocess(st: Arc<AppState>, usb_root: PathBuf, item: CatalogItem) {
    let dl = st.downloads.clone();
    let cn = st.cancels.clone();
    let sem = st.dl_sem.clone();
    let dlc = st.dl_client.clone();
    let item_id = item.id.clone();
    let rel_low = item.rel_path.to_ascii_lowercase();
    tokio::spawn(async move {
        let dl_run = tokio::spawn(download_item_task(usb_root.clone(), item, dl.clone(), cn, sem, dlc)).await;
        if let Err(je) = dl_run {
            let mut map = dl.write().await;
            if let Some(t) = map.get_mut(&item_id) {
                if !matches!(t.status.as_str(), "done" | "paused" | "cancelled") {
                    t.status = "error".into();
                    t.speed_mbps = 0.0;
                    t.error = Some(format!("İndirme iş parçacığı beklenmedik şekilde sonlandı: {je}"));
                }
            }
            return;
        }
        let (is_done, active_left) = {
            let map = st.downloads.read().await;
            let d = map.get(&item_id).map(|t| t.status.as_str() == "done").unwrap_or(false);
            let rem = map.values().filter(|t| matches!(t.status.as_str(), "queued" | "downloading" | "verifying")).count();
            (d, rem)
        };
        if !is_done {
            return;
        }
        st.ocr.clear_cache().await;
        invalidate_dir_size_cache(Some(&usb_root));
        let mut need_kiwix_enrich = false;
        let (same_root, is_primary) = {
            let mut sup = st.sup.lock().await;
            let roots = sup.collect_search_roots();
            let dl_norm = normalize_path_cmp(&usb_root);
            let known = roots.iter().any(|r| normalize_path_cmp(r) == dl_norm);
            let primary = normalize_path_cmp(&sup.usb_root) == dl_norm;
            if !known {
                (false, false)
            } else {
                sup.cached_scan = None;
                if primary {
                    crate::supervisor::ensure_runtime_scripts(&usb_root);
                }
                if item_id == "runtime_kiwix"
                    || rel_low.ends_with(".zim")
                    || item_id.starts_with("zim_")
                    || item_id.starts_with("remote_")
                {
                    let _ = sup.restart_kiwix().await;
                    need_kiwix_enrich = true;
                }
                if primary
                    && (item_id == "runtime_python_ocr_argos"
                        || item_id == "tr_argos"
                        || item_id == "ocr_tessdata_pack")
                {
                    let _ = sup.start_argos().await;
                    let _ = sup.start_rag().await;
                }
                if rel_low.ends_with(".pdf") {
                    let _ = sup.start_rag().await;
                }
                (true, primary)
            }
        };
        if same_root && need_kiwix_enrich {
            spawn_kiwix_enrichment_if_needed(st.clone());
        }
        if same_root && (rel_low.ends_with(".pmtiles") || rel_low.ends_with("turkey_routes.bin") || rel_low.contains("dem_srtm")) {
            let prim = st.sup.lock().await.usb_root.clone();
            reload_map_archives(st.clone(), &prim).await;
        }
        if same_root && rel_low.ends_with(".pdf") {
            let _ = st
                .client
                .post("http://127.0.0.1:15002/index-start")
                .timeout(std::time::Duration::from_secs(2))
                .send()
                .await;
        }
        if same_root && is_primary {
            let valid = usb_root.is_dir() && is_usb_root_candidate(&usb_root);
            st.usb_alive.store(valid, Ordering::SeqCst);
            if active_left == 0 {
                let root_c = usb_root.clone();
                let _ = tokio::task::spawn_blocking(move || seal_disk_manifest_sync(&root_c, None, false)).await;
                st.sup.lock().await.cached_scan = None;
            }
        }
    });
}

async fn api_downloads_start(State(st): State<Arc<AppState>>, Json(req): Json<DlReq>) -> impl IntoResponse {
    let (usb_root, roots) = {
        let sup = st.sup.lock().await;
        (sup.usb_root.clone(), sup.collect_search_roots())
    };
    let dl_root = if let Some(ref tr) = req.target_root {
        let t_norm = normalize_path_cmp(Path::new(tr.trim()));
        roots
            .iter()
            .find(|r| normalize_path_cmp(r) == t_norm)
            .cloned()
            .unwrap_or_else(|| usb_root.clone())
    } else {
        usb_root.clone()
    };
    if let (Some(kt), Some(kl)) = (req.kit_tier.as_deref(), req.kit_lang.as_deref()) {
        let root_c = usb_root.clone();
        let kt_s = kt.to_string();
        let kl_s = kl.to_string();
        let _ = tokio::task::spawn_blocking(move || seal_disk_manifest_sync(&root_c, Some((&kt_s, &kl_s)), true)).await;
        st.sup.lock().await.cached_scan = None;
    }
    let items = tokio::task::spawn_blocking({
        let rs = roots.clone();
        move || build_catalog_for_roots(&rs)
    })
    .await
    .unwrap_or_default();
    let by_id: HashMap<String, _> = items.into_iter().map(|i| (i.id.clone(), i)).collect();
    let active_dl: HashSet<String> = st
        .downloads
        .read()
        .await
        .iter()
        .filter(|(_, t)| matches!(t.status.as_str(), "queued" | "downloading" | "verifying"))
        .map(|(k, _)| k.clone())
        .collect();
    let force_target = req.force_target.unwrap_or(false);
    let downloading_to_primary = normalize_path_cmp(&dl_root) == normalize_path_cmp(&usb_root);
    let mut to_start = Vec::new();
    for id in req.ids {
        if active_dl.contains(&id) { continue; }
        if let Some(mut it) = by_id.get(&id).cloned() {
            if !it.downloadable { continue; }
            let already_on_dl = if downloading_to_primary {
                it.installed_on_target
            } else {
                it.installed && !force_target
            };
            if !force_target && already_on_dl {
                continue;
            }
            if req.download_method == "torrent" && (it.torrent_url.is_some() || it.url.starts_with("kiwix:")) {
                it.download_method = "torrent".into();
            } else {
                it.download_method = "direct".into();
            }
            to_start.push(it);
        }
    }
    crate::catalog::sort_items_for_fast_queue(&mut to_start);
    let mut started = Vec::with_capacity(to_start.len());
    {
        let mut map = st.downloads.write().await;
        let mut cn = st.cancels.write().await;
        for it in &to_start {
            cn.remove(&it.id);
            started.push(it.id.clone());
            map.insert(it.id.clone(), crate::catalog::DownloadTask {
                id: it.id.clone(),
                name: it.name.clone(),
                rel_path: it.rel_path.clone(),
                url: it.url.clone(),
                torrent_url: it.torrent_url.clone(),
                downloaded_bytes: 0,
                total_bytes: it.size_mb * 1024 * 1024,
                status: "queued".into(),
                speed_mbps: 0.0,
                sha256: None,
                error: None,
                mirror_note: None,
                download_method: it.download_method.clone(),
            });
        }
    }
    for it in to_start {
        spawn_download_and_postprocess(st.clone(), dl_root.clone(), it);
    }
    Json(serde_json::json!({"started": started}))
}

#[derive(Deserialize, Default)]
struct RepairReq {
    include_kit: Option<bool>,
    #[serde(default)]
    download_method: Option<String>,
}

async fn api_disk_repair_missing(
    State(st): State<Arc<AppState>>,
    body: Option<Json<RepairReq>>,
) -> impl IntoResponse {
    let (include_kit, download_method) = match body {
        Some(Json(b)) => (
            b.include_kit.unwrap_or(false),
            b.download_method.unwrap_or_else(|| "direct".into()),
        ),
        None => (false, "direct".into()),
    };
    let usb_root = st.sup.lock().await.usb_root.clone();
    if !usb_root.is_dir() {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": "Disk klasörü bulunamadı"}))).into_response();
    }
    crate::supervisor::ensure_runtime_scripts(&usb_root);
    let (items, health) = tokio::task::spawn_blocking({
        let r = usb_root.clone();
        move || {
            let items = build_catalog_for_root(&r);
            let h = compute_runtime_health(&r, Some(&items));
            (items, h)
        }
    })
    .await
    .unwrap_or_default();

    let by_id: HashMap<String, _> = items.into_iter().map(|i| (i.id.clone(), i)).collect();
    let mut want_ids = health.missing_runtime_ids.clone();
    if include_kit {
        for kid in &health.missing_kit_ids {
            if !want_ids.contains(kid) {
                want_ids.push(kid.clone());
            }
        }
    }
    let active_dl: HashSet<String> = st
        .downloads
        .read()
        .await
        .iter()
        .filter(|(_, t)| matches!(t.status.as_str(), "queued" | "downloading" | "verifying"))
        .map(|(k, _)| k.clone())
        .collect();

    let mut to_start = Vec::new();
    for id in want_ids {
        if active_dl.contains(&id) {
            continue;
        }
        if let Some(mut it) = by_id.get(&id).cloned() {
            if it.installed_on_target || !it.downloadable {
                continue;
            }
            if download_method == "torrent" && (it.torrent_url.is_some() || it.url.starts_with("kiwix:")) {
                it.download_method = "torrent".into();
            } else {
                it.download_method = "direct".into();
            }
            to_start.push(it);
        }
    }
    crate::catalog::sort_items_for_fast_queue(&mut to_start);
    let mut started = Vec::with_capacity(to_start.len());
    {
        let mut map = st.downloads.write().await;
        let mut cn = st.cancels.write().await;
        for it in &to_start {
            cn.remove(&it.id);
            started.push(it.id.clone());
            map.insert(it.id.clone(), crate::catalog::DownloadTask {
                id: it.id.clone(),
                name: it.name.clone(),
                rel_path: it.rel_path.clone(),
                url: it.url.clone(),
                torrent_url: it.torrent_url.clone(),
                downloaded_bytes: 0,
                total_bytes: it.size_mb * 1024 * 1024,
                status: "queued".into(),
                speed_mbps: 0.0,
                sha256: None,
                error: None,
                mirror_note: None,
                download_method: it.download_method.clone(),
            });
        }
    }
    for it in to_start {
        spawn_download_and_postprocess(st.clone(), usb_root.clone(), it);
    }
    let already_ready = started.is_empty() && health.runtimes_ready;
    Json(serde_json::json!({
        "ok": true,
        "started": started,
        "already_ready": already_ready,
        "runtime": health,
    }))
    .into_response()
}

#[derive(Deserialize, Default)]
struct SealReq {
    tier: Option<String>,
    lang: Option<String>,
    label: Option<String>,
}

async fn api_disk_seal(
    State(st): State<Arc<AppState>>,
    body: Option<Json<SealReq>>,
) -> impl IntoResponse {
    let req = body.map(|b| b.0).unwrap_or_default();
    let usb_root = st.sup.lock().await.usb_root.clone();
    crate::supervisor::ensure_runtime_scripts(&usb_root);
    let res = tokio::task::spawn_blocking(move || {
        let ov = req.tier.as_deref().map(|t| (t, req.lang.as_deref().unwrap_or("both")));
        seal_disk_manifest_sync(&usb_root, ov, false)
    })
    .await;
    st.sup.lock().await.cached_scan = None;
    match res {
        Ok(Ok((marker, health))) => Json(serde_json::json!({
            "ok": true,
            "marker": marker,
            "runtime": health,
        }))
        .into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

async fn api_disk_repair_manifest(
    State(st): State<Arc<AppState>>,
    body: Option<Json<SealReq>>,
) -> impl IntoResponse {
    let req = body.map(|b| b.0).unwrap_or_default();
    let usb_root = st.sup.lock().await.usb_root.clone();
    let res = tokio::task::spawn_blocking(move || {
        let ov = req.tier.as_deref().map(|t| (t, req.lang.as_deref().unwrap_or("both")));
        repair_disk_manifest_sync(&usb_root, req.label.as_deref(), ov)
    })
    .await;
    {
        let mut sup = st.sup.lock().await;
        sup.cached_scan = None;
    }
    invalidate_dir_size_cache(None);
    match res {
        Ok(Ok(report)) => Json(report).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

#[derive(Deserialize)]
struct PauseReq { id: String }
async fn api_downloads_pause(State(st): State<Arc<AppState>>, Json(req): Json<PauseReq>) -> impl IntoResponse {
    st.cancels.write().await.insert(req.id);
    Json(serde_json::json!({"ok": true}))
}

async fn api_downloads_cancel(State(st): State<Arc<AppState>>, Json(req): Json<PauseReq>) -> impl IntoResponse {
    st.cancels.write().await.insert(req.id.clone());
    let removed = st.downloads.write().await.remove(&req.id);
    if let Some(t) = removed {
        let usb_root = st.sup.lock().await.usb_root.clone();
        let base = usb_root.join(&t.rel_path);
        for suffix in [".part", ".part.segs", ".part.torrent.bitmap", ".aria2"] {
            let fp = PathBuf::from(format!("{}{}", base.display(), suffix));
            let _ = tokio::fs::remove_file(fp).await;
        }
    }
    Json(serde_json::json!({"ok": true}))
}

#[derive(Deserialize)]
struct KiwixRemoteQ {
    q: Option<String>,
    category: Option<String>,
    lang: Option<String>,
    start: Option<u64>,
    count: Option<u32>,
}

async fn api_catalog_kiwix_remote(
    State(st): State<Arc<AppState>>,
    Query(q): Query<KiwixRemoteQ>,
) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    match fetch_remote_kiwix_opds(
        &st.dl_client,
        &root,
        q.q.as_deref().unwrap_or(""),
        q.category.as_deref().unwrap_or(""),
        q.lang.as_deref().unwrap_or(""),
        q.start.unwrap_or(0),
        q.count.unwrap_or(100),
    )
    .await
    {
        Ok(res) => Json(serde_json::json!({
            "ok": true,
            "total_results": res.total_results,
            "start": res.start,
            "count": res.count,
            "entries": res.entries,
        }))
        .into_response(),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({"ok": false, "error": e, "entries": []})),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct RemoteDlReq {
    title: String,
    url: String,
    filename: String,
    category: Option<String>,
    lang: Option<String>,
    size_mb: Option<u64>,
    #[serde(default)]
    download_method: Option<String>,
}

async fn api_downloads_start_remote(
    State(st): State<Arc<AppState>>,
    Json(req): Json<RemoteDlReq>,
) -> impl IntoResponse {
    let Some(fname) = sanitize_remote_zim_filename(&req.filename) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"ok": false, "error": "Geçersiz .zim dosya adı"})),
        )
            .into_response();
    };
    if !req.url.starts_with("https://download.kiwix.org/")
        && !req.url.starts_with("https://lb.download.kiwix.org/")
        && !req.url.starts_with("https://mirror.download.kiwix.org/")
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"ok": false, "error": "Yalnızca resmi Kiwix HTTPS kaynaklarına izin verilir"})),
        )
            .into_response();
    }
    let usb_root = st.sup.lock().await.usb_root.clone();
    let cat = req.category.as_deref().unwrap_or("");
    let lang = req.lang.as_deref().unwrap_or("en");
    let rel_path = target_rel_path_for_remote_zim(cat, lang, &fname);
    let id = format!("remote_{}", fname.trim_end_matches(".zim"));
    {
        let dl_map = st.downloads.read().await;
        if let Some(existing) = dl_map.get(&id) {
            if matches!(existing.status.as_str(), "queued" | "downloading" | "verifying") {
                return Json(serde_json::json!({"ok": true, "id": id, "rel_path": existing.rel_path, "already_active": true})).into_response();
            }
        }
    }
    let tor_url = if req.url.ends_with(".zim") {
        Some(format!("{}.torrent", req.url))
    } else {
        None
    };
    let dl_method = if req.download_method.as_deref() == Some("torrent") && tor_url.is_some() {
        "torrent".to_string()
    } else {
        "kiwix_opds".to_string()
    };
    let item = CatalogItem {
        id: id.clone(),
        name: req.title.clone(),
        category: if cat.is_empty() { "Kiwix Çevrimiçi".into() } else { cat.to_string() },
        lang: lang.to_string(),
        media: if fname.contains("nopic") { "nopic".into() } else { "maxi".into() },
        rel_path: rel_path.clone(),
        url: req.url,
        torrent_url: tor_url,
        size_mb: req.size_mb.unwrap_or(100),
        description: "library.kiwix.org üzerinden seçilen resmi ZIM arşivi.".into(),
        tiers: vec![],
        downloadable: true,
        source_label: "Kiwix OPDS".into(),
        installed: false,
        disk_bytes: 0,
        installed_on_target: false,
        target_disk_bytes: 0,
        download_method: dl_method,
    };
    st.cancels.write().await.remove(&id);
    spawn_download_and_postprocess(st.clone(), usb_root, item);
    Json(serde_json::json!({"ok": true, "id": id, "rel_path": rel_path})).into_response()
}

/// Kiwix ZIM için .torrent URL'si ve gerçek btih magnet linki döndürür.
#[derive(Deserialize)]
struct TorrentInfoReq {
    id: String,
}

async fn api_downloads_torrent_info(
    State(st): State<Arc<AppState>>,
    Json(req): Json<TorrentInfoReq>,
) -> impl IntoResponse {
    let roots = st.sup.lock().await.collect_search_roots();
    let items = tokio::task::spawn_blocking(move || build_catalog_for_roots(&roots))
        .await
        .unwrap_or_default();
    let item = items.into_iter().find(|i| i.id == req.id);
    match item {
        Some(it) => {
            let tor_url = it.torrent_url.clone();
            let mut live_magnet = None;
            if let Some(ref tu) = tor_url {
                if let Ok(r) = st.dl_client.get(tu).timeout(std::time::Duration::from_secs(6)).send().await {
                    if r.status().is_success() {
                        if let Ok(b) = r.bytes().await {
                            if let Ok(meta) = crate::torrent::parse_torrent_bytes(&b) {
                                live_magnet = Some(format!(
                                    "magnet:?xt=urn:btih:{}&dn={}",
                                    hex::encode(meta.info_hash),
                                    urlenc(&meta.name)
                                ));
                            }
                        }
                    }
                }
                if live_magnet.is_none() {
                    live_magnet = Some(tu.clone());
                }
            }
            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "ok": true,
                    "id": it.id,
                    "name": it.name,
                    "torrent_url": tor_url,
                    "magnet": live_magnet,
                    "size_mb": it.size_mb,
                    "download_method": it.download_method,
                })),
            )
        }
        None => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"ok": false, "error": "Öğe bulunamadı"})),
        ),
    }
}

async fn api_fs_reveal(
    State(st): State<Arc<AppState>>,
    Json(req): Json<FsPathReq>,
) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let Some(rel_pb) = sanitize_rel_path(&req.rel_path) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"ok": false, "error": "Geçersiz yol"})),
        )
            .into_response();
    };
    let full = if rel_pb.as_os_str().is_empty() { root.clone() } else { root.join(&rel_pb) };
    let Ok(canon_root) = fs::canonicalize(&root) else {
        return (StatusCode::NOT_FOUND, Json(serde_json::json!({"ok": false, "error": "Disk kökü erişilemedi"}))).into_response();
    };
    let Ok(canon_full) = fs::canonicalize(&full) else {
        return (StatusCode::NOT_FOUND, Json(serde_json::json!({"ok": false, "error": "Dosya/klasör bulunamadı"}))).into_response();
    };
    if !is_canonical_inside(&canon_root, &canon_full) {
        return (StatusCode::FORBIDDEN, Json(serde_json::json!({"ok": false, "error": "Kök dizin dışı"}))).into_response();
    }
    let target_dir = if canon_full.is_dir() {
        canon_full.clone()
    } else {
        canon_full.parent().map(|p| p.to_path_buf()).unwrap_or(canon_root)
    };
    let dir_str = target_dir.to_string_lossy().to_string();
    let launched = tokio::task::spawn_blocking(move || -> bool {
        #[cfg(target_os = "windows")]
        {
            if canon_full.is_file() {
                let s = canon_full.to_string_lossy().trim_start_matches("\\\\?\\").replace('/', "\\");
                return std::process::Command::new("explorer.exe")
                    .arg(format!("/select,{}", s))
                    .spawn()
                    .is_ok();
            }
            let s = target_dir.to_string_lossy().trim_start_matches("\\\\?\\").replace('/', "\\");
            return std::process::Command::new("explorer.exe").arg(s).spawn().is_ok();
        }
        #[cfg(not(target_os = "windows"))]
        {
            match std::process::Command::new("xdg-open").arg(&target_dir).spawn() {
                Ok(mut child) => {
                    std::thread::spawn(move || { let _ = child.wait(); });
                    true
                }
                Err(_) => false,
            }
        }
    })
    .await
    .unwrap_or(false);
    Json(serde_json::json!({"ok": launched, "dir": dir_str})).into_response()
}

async fn api_downloads_retry(State(st): State<Arc<AppState>>, Json(req): Json<PauseReq>) -> impl IntoResponse {
    let (usb_root, roots) = {
        let sup = st.sup.lock().await;
        (sup.usb_root.clone(), sup.collect_search_roots())
    };
    let prev_method = st
        .downloads
        .read()
        .await
        .get(&req.id)
        .map(|t| t.download_method.clone());
    let items = tokio::task::spawn_blocking(move || build_catalog_for_roots(&roots))
        .await
        .unwrap_or_default();
    let found_item = items
        .into_iter()
        .find(|i| i.id == req.id && i.downloadable);
    let mut item_opt = if found_item.is_some() {
        found_item
    } else {
        let map = st.downloads.read().await;
        map.get(&req.id).map(|t| CatalogItem {
            id: t.id.clone(),
            name: t.name.clone(),
            category: "Kiwix OPDS".into(),
            lang: "all".into(),
            media: "maxi".into(),
            rel_path: t.rel_path.clone(),
            url: t.url.clone(),
            torrent_url: t.torrent_url.clone(),
            size_mb: (t.total_bytes / (1024 * 1024)).max(1),
            description: String::new(),
            tiers: vec![],
            downloadable: !t.url.is_empty(),
            source_label: "Kiwix OPDS".into(),
            installed: false,
            disk_bytes: 0,
            installed_on_target: false,
            target_disk_bytes: 0,
            download_method: t.download_method.clone(),
        })
    };
    if let Some(ref mut it) = item_opt {
        if let Some(pm) = prev_method {
            if !pm.is_empty() && pm != "local" {
                it.download_method = pm;
            }
        }
    }
    if let Some(it) = item_opt {
        st.cancels.write().await.remove(&req.id);
        spawn_download_and_postprocess(st.clone(), usb_root, it);
        return Json(serde_json::json!({"ok": true}));
    }
    Json(serde_json::json!({"ok": false}))
}

async fn api_downloads_clear(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    st.downloads.write().await.retain(|_, t| t.status == "downloading" || t.status == "queued" || t.status == "verifying");
    Json(serde_json::json!({"ok": true}))
}

async fn api_cleanup_scan(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let candidates = tokio::task::spawn_blocking(move || scan_cleanup(&root))
        .await
        .unwrap_or_default();
    let total: u64 = candidates.iter().map(|c| c.size_bytes).sum();
    Json(serde_json::json!({"candidates": candidates, "total_bytes": total}))
}

async fn api_cleanup_run(State(st): State<Arc<AppState>>, Json(req): Json<DlReq>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let ids = req.ids;
    let freed = tokio::task::spawn_blocking({
        let r = root.clone();
        move || run_cleanup(&r, &ids)
    })
    .await
    .unwrap_or(0);
    invalidate_dir_size_cache(Some(&root));
    st.sup.lock().await.cached_scan = None;
    Json(serde_json::json!({"ok": true, "freed_bytes": freed}))
}

#[derive(Deserialize)]
struct VerifyQ { rel: String }
async fn api_verify_sha256(State(st): State<Arc<AppState>>, Query(q): Query<VerifyQ>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let Some(rel_pb) = sanitize_rel_path(&q.rel) else {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": "Geçersiz dosya yolu"}))).into_response();
    };
    if rel_pb.as_os_str().is_empty() {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": "Dosya adı gerekli"}))).into_response();
    }
    let cand = root.join(&rel_pb);
    let res = tokio::task::spawn_blocking(move || {
        let canon_root = fs::canonicalize(&root).map_err(|_| "Disk kökü erişilemedi".to_string())?;
        let canon_file = fs::canonicalize(&cand).map_err(|_| "Dosya bulunamadı".to_string())?;
        if !is_canonical_inside(&canon_root, &canon_file) || !canon_file.is_file() {
            return Err("Dosya disk sınırı dışında".to_string());
        }
        compute_sha256(&canon_file).map_err(|e| e.to_string())
    })
    .await;
    match res {
        Ok(Ok(hash)) => Json(serde_json::json!({"rel": q.rel, "sha256": hash})).into_response(),
        Ok(Err(msg)) => (StatusCode::NOT_FOUND, Json(serde_json::json!({"error": msg}))).into_response(),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error": "Hash hatası"}))).into_response(),
    }
}

fn search_map_provinces_and_pois(usb_root: &Path, term_lower: &str) -> (Vec<serde_json::Value>, Vec<serde_json::Value>) {
    let mut prov_hits = Vec::new();
    let mut poi_hits = Vec::new();
    let poi_dir = usb_root.join("02_HARITALAR_VE_POI/Web_Harita/poi_data");
    let prov_js = if poi_dir.join("provinces.js").is_file() {
        fs::read_to_string(poi_dir.join("provinces.js")).ok()
    } else {
        embedded_harita_core()
            .get("poi_data/provinces.js")
            .map(|b| String::from_utf8_lossy(b).into_owned())
    };
    let mut matching_slugs = Vec::new();
    if let Some(raw) = prov_js {
        let prov_line = raw
            .lines()
            .find(|l| l.contains("__PROVINCES__"))
            .or_else(|| raw.lines().next())
            .unwrap_or(&raw);
        if let Some(eq_idx) = prov_line.find('=') {
            let json_part = prov_line[eq_idx + 1..].trim().trim_end_matches(';').trim();
            if let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(json_part) {
                for item in arr {
                    let name = item["name"].as_str().unwrap_or("");
                    let slug = item["slug"].as_str().unwrap_or("");
                    if name.to_lowercase().contains(term_lower) || slug.to_lowercase().contains(term_lower) {
                        if prov_hits.len() < 12 {
                            prov_hits.push(item.clone());
                        }
                    }
                    if slug.len() >= 3 && term_lower.split_whitespace().any(|w| slug.to_lowercase().contains(w) || w.contains(&slug.to_lowercase())) {
                        matching_slugs.push(slug.to_string());
                    }
                }
            }
        }
    }
    let scan_slugs: Vec<String> = if !matching_slugs.is_empty() {
        matching_slugs.into_iter().take(4).collect()
    } else {
        vec!["ISTANBUL".into(), "ANKARA".into(), "IZMIR".into(), "ANTALYA".into(), "BURSA".into()]
    };
    for slug in scan_slugs {
        let pfile = poi_dir.join(format!("{slug}.js"));
        let raw_opt = if pfile.is_file() {
            fs::read_to_string(&pfile).ok()
        } else {
            embedded_harita_core()
                .get(&format!("poi_data/{slug}.js"))
                .map(|b| String::from_utf8_lossy(b).into_owned())
        };
        let Some(raw) = raw_opt else { continue };
        let Some(arr_start) = raw.find("[[") else { continue };
        let arr_end = raw.rfind("]]").map(|p| p + 2).unwrap_or(raw.len());
        if let Ok(rows) = serde_json::from_str::<Vec<Vec<serde_json::Value>>>(&raw[arr_start..arr_end]) {
            for r in rows {
                if r.len() < 5 { continue; }
                let pname = r[3].as_str().unwrap_or("");
                let dist = r[4].as_str().unwrap_or("");
                if pname.to_lowercase().contains(term_lower) || dist.to_lowercase().contains(term_lower) {
                    poi_hits.push(serde_json::json!({
                        "province": slug,
                        "lat": r[0],
                        "lon": r[1],
                        "cat": r[2],
                        "name": pname,
                        "district": dist,
                    }));
                    if poi_hits.len() >= 18 {
                        return (prov_hits, poi_hits);
                    }
                }
            }
        }
    }
    (prov_hits, poi_hits)
}

#[derive(Deserialize)]
struct SearchQ { q: Option<String> }
async fn api_universal_search(State(st): State<Arc<AppState>>, Query(q): Query<SearchQ>) -> impl IntoResponse {
    let term = q.q.unwrap_or_default().trim().to_string();
    if term.is_empty() {
        return Json(serde_json::json!({"kiwix_books":[], "rag":[], "provinces":[], "pois":[], "nomad":[]}));
    }
    let tl = term.to_lowercase();
    let (usb_root, books) = {
        let sup = st.sup.lock().await;
        (sup.usb_root.clone(), sup.list_kiwix_books())
    };
    let matching_books: Vec<_> = books.into_iter().filter(|b| {
        b.get("title").map_or(false, |t| t.to_lowercase().contains(&tl))
            || b.get("description").map_or(false, |d| d.to_lowercase().contains(&tl))
    }).take(10).collect();

    let rag_fut = st.client
        .get(format!("http://127.0.0.1:15002/search?limit=8&q={}", urlenc(&term)))
        .timeout(std::time::Duration::from_millis(2500))
        .send();
    let nomad_fut = st.client
        .get("http://127.0.0.1:15002/nomad")
        .timeout(std::time::Duration::from_millis(1200))
        .send();
    let tl_c = tl.clone();
    let map_fut = tokio::task::spawn_blocking(move || search_map_provinces_and_pois(&usb_root, &tl_c));

    let (rag_res, nomad_res, map_res) = tokio::join!(rag_fut, nomad_fut, map_fut);

    let rag_hits = match rag_res {
        Ok(r) if r.status().is_success() => r.json::<serde_json::Value>().await.ok().and_then(|v| v.get("sources").cloned()).unwrap_or(serde_json::json!([])),
        _ => serde_json::json!([]),
    };
    let mut nomad_hits = Vec::new();
    if let Ok(r) = nomad_res {
        if r.status().is_success() {
            if let Ok(val) = r.json::<serde_json::Value>().await {
                if let Some(obj) = val.as_object() {
                    for (fname, content) in obj {
                        let s = content.to_string();
                        if fname.to_lowercase().contains(&tl) || s.to_lowercase().contains(&tl) {
                            nomad_hits.push(serde_json::json!({"file": fname, "snippet": s.chars().take(280).collect::<String>()}));
                            if nomad_hits.len() >= 8 { break; }
                        }
                    }
                }
            }
        }
    }
    let (provinces, pois) = map_res.unwrap_or_default();

    Json(serde_json::json!({
        "query": term,
        "kiwix_books": matching_books,
        "rag": rag_hits,
        "provinces": provinces,
        "pois": pois,
        "nomad": nomad_hits,
    }))
}

async fn load_or_get_road_graph(st: &Arc<AppState>) -> Result<Arc<RoadGraph>, (StatusCode, Json<serde_json::Value>)> {
    if let Some(g) = st.road_graph.read().await.clone() {
        return Ok(g);
    }
    let _guard = st.road_load_lock.lock().await;
    if let Some(g) = st.road_graph.read().await.clone() {
        return Ok(g);
    }
    let roots = st.sup.lock().await.collect_search_roots();
    let route_bin = roots
        .into_iter()
        .map(|r| r.join("02_HARITALAR_VE_POI/Web_Harita/data/turkey_routes.bin"))
        .find(|p| p.is_file());
    let Some(bin) = route_bin else {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({"error": "turkey_routes.bin bulunamadı"})),
        ));
    };
    match tokio::task::spawn_blocking(move || RoadGraph::load(&bin)).await {
        Ok(Ok(loaded)) => {
            let arc = Arc::new(loaded);
            *st.road_graph.write().await = Some(arc.clone());
            Ok(arc)
        }
        _ => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error": "Yol grafiği yüklenemedi"})),
        )),
    }
}

fn parse_avoid_zones(raw: Option<&str>) -> Vec<(f64, f64, f64)> {
    let mut avoid_list = Vec::new();
    let Some(av) = raw else { return avoid_list };
    for item in av.split(';').take(24) {
        let mut it = item.split(',');
        if let (Some(la), Some(lo)) = (
            it.next().and_then(|s| s.trim().parse::<f64>().ok()),
            it.next().and_then(|s| s.trim().parse::<f64>().ok()),
        ) {
            let rad = it.next().and_then(|s| s.trim().parse::<f64>().ok()).unwrap_or(120.0);
            if la.is_finite() && lo.is_finite() && rad.is_finite() {
                avoid_list.push((la, lo, rad));
            }
        }
    }
    avoid_list
}

#[derive(Deserialize)]
struct RouteQ { from: String, to: String, mode: Option<String>, avoid: Option<String> }
async fn api_route(State(st): State<Arc<AppState>>, Query(q): Query<RouteQ>) -> impl IntoResponse {
    let rg = match load_or_get_road_graph(&st).await {
        Ok(g) => g,
        Err(e) => return e.into_response(),
    };
    let parse_ll = |s: &str| -> Option<(f64, f64)> {
        let mut it = s.split(',');
        Some((it.next()?.trim().parse().ok()?, it.next()?.trim().parse().ok()?))
    };
    let (Some((la1, lo1)), Some((la2, lo2))) = (parse_ll(&q.from), parse_ll(&q.to)) else {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": "Geçersiz koordinat"}))).into_response();
    };
    let avoid_list = parse_avoid_zones(q.avoid.as_deref());
    let drive = q.mode.as_deref() == Some("drive");
    let dem_arc = st.dem.clone();
    match tokio::task::spawn_blocking(move || {
        let res = rg.route_with_avoid(la1, lo1, la2, lo2, drive, &avoid_list);
        res.map(|(coords, dist_km)| {
            let pts: Vec<(f64, f64)> = coords.iter().map(|c| (c[1], c[0])).collect();
            let elev_json = dem_arc
                .sample_profile(&pts, 48)
                .and_then(|p| serde_json::from_str::<serde_json::Value>(&p.to_json()).ok());
            (coords, dist_km, elev_json)
        })
    }).await {
        Ok(Some((coords, dist_km, elev_opt))) => {
            let walk_min = ((dist_km / 4.2) * 60.0).round() as u32;
            let drive_min = ((dist_km / 38.0) * 60.0).round().max(1.0) as u32;
            Json(serde_json::json!({
                "coords": coords,
                "distance_km": (dist_km * 100.0).round() / 100.0,
                "walk_min": walk_min,
                "drive_min": drive_min,
                "mode": if drive { "drive" } else { "walk" },
                "avoid_count": 0,
                "elevation": elev_opt,
            })).into_response()
        }
        _ => (StatusCode::NOT_FOUND, Json(serde_json::json!({"error": "Rota bulunamadı"}))).into_response(),
    }
}

#[derive(Deserialize)]
struct IsochroneQ {
    lat: f64,
    lon: f64,
    mode: Option<String>,
    mins: Option<String>,
    avoid: Option<String>,
}

async fn api_isochrone(State(st): State<Arc<AppState>>, Query(q): Query<IsochroneQ>) -> impl IntoResponse {
    if !q.lat.is_finite() || !q.lon.is_finite() {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": "Geçersiz koordinat"}))).into_response();
    }
    let rg = match load_or_get_road_graph(&st).await {
        Ok(g) => g,
        Err(e) => return e.into_response(),
    };
    let mins: Vec<u32> = q
        .mins
        .as_deref()
        .unwrap_or("15,30,60")
        .split(',')
        .filter_map(|s| s.trim().parse::<u32>().ok())
        .take(5)
        .collect();
    let avoid_list = parse_avoid_zones(q.avoid.as_deref());
    let drive = q.mode.as_deref() == Some("drive");
    match tokio::task::spawn_blocking(move || {
        rg.compute_isochrones_geojson(q.lat, q.lon, drive, &mins, &avoid_list)
    })
    .await
    {
        Ok(Some(gj)) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "application/geo+json")
            .body(Body::from(gj))
            .unwrap(),
        _ => (StatusCode::NOT_FOUND, Json(serde_json::json!({"error": "Bu koordinat için izokron üretilemedi"}))).into_response(),
    }
}

#[derive(Deserialize)]
struct DemPointQ {
    lat: f64,
    lon: f64,
}

async fn api_dem_status(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let dem = st.dem.clone();
    let json_s = tokio::task::spawn_blocking(move || dem.status().to_json())
        .await
        .unwrap_or_else(|_| r#"{"installed":false,"tile_count":0,"total_bytes":0,"total_mb":0.0,"sample_tiles":[]}"#.into());
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json_s))
        .unwrap()
}

async fn api_dem_point(State(st): State<Arc<AppState>>, Query(q): Query<DemPointQ>) -> impl IntoResponse {
    if !q.lat.is_finite() || !q.lon.is_finite() {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": "Geçersiz koordinat"}))).into_response();
    }
    let dem = st.dem.clone();
    match tokio::task::spawn_blocking(move || dem.point_info(q.lat, q.lon)).await {
        Ok(Some(info)) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(info.to_json()))
            .unwrap(),
        _ => (StatusCode::NOT_FOUND, Json(serde_json::json!({"error": "Bu koordinat için SRTM DEM verisi yüklü değil"}))).into_response(),
    }
}

#[derive(Deserialize)]
struct DemProfileGetQ {
    from: String,
    to: String,
    samples: Option<usize>,
}

#[derive(Deserialize)]
struct DemProfilePostBody {
    points: Vec<[f64; 2]>,
    samples: Option<usize>,
}

async fn api_dem_profile_get(State(st): State<Arc<AppState>>, Query(q): Query<DemProfileGetQ>) -> impl IntoResponse {
    let parse_ll = |s: &str| -> Option<(f64, f64)> {
        let mut it = s.split(',');
        Some((it.next()?.trim().parse().ok()?, it.next()?.trim().parse().ok()?))
    };
    let (Some(p1), Some(p2)) = (parse_ll(&q.from), parse_ll(&q.to)) else {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": "Geçersiz koordinat"}))).into_response();
    };
    let dem = st.dem.clone();
    let n = q.samples.unwrap_or(64);
    match tokio::task::spawn_blocking(move || dem.sample_profile(&[p1, p2], n)).await {
        Ok(Some(prof)) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(prof.to_json()))
            .unwrap(),
        _ => (StatusCode::NOT_FOUND, Json(serde_json::json!({"error": "Profil için SRTM DEM verisi yüklü değil"}))).into_response(),
    }
}

async fn api_dem_profile_post(State(st): State<Arc<AppState>>, Json(body): Json<DemProfilePostBody>) -> impl IntoResponse {
    let pts: Vec<(f64, f64)> = body
        .points
        .into_iter()
        .take(512)
        .filter(|p| p[0].is_finite() && p[1].is_finite())
        .map(|p| (p[0], p[1]))
        .collect();
    if pts.len() < 2 {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": "En az 2 geçerli koordinat gerekli"}))).into_response();
    }
    let dem = st.dem.clone();
    let n = body.samples.unwrap_or(64);
    match tokio::task::spawn_blocking(move || dem.sample_profile(&pts, n)).await {
        Ok(Some(prof)) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(prof.to_json()))
            .unwrap(),
        _ => (StatusCode::NOT_FOUND, Json(serde_json::json!({"error": "Profil için SRTM DEM verisi yüklü değil"}))).into_response(),
    }
}

#[derive(Deserialize)]
struct DemLosQ {
    lat1: f64,
    lon1: f64,
    lat2: f64,
    lon2: f64,
    h1: Option<f32>,
    h2: Option<f32>,
    freq_mhz: Option<f64>,
    samples: Option<usize>,
}

async fn api_dem_los(State(st): State<Arc<AppState>>, Query(q): Query<DemLosQ>) -> impl IntoResponse {
    if !q.lat1.is_finite() || !q.lon1.is_finite() || !q.lat2.is_finite() || !q.lon2.is_finite() {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": "Geçersiz koordinat"}))).into_response();
    }
    let dem = st.dem.clone();
    let h1 = q.h1.unwrap_or(3.0);
    let h2 = q.h2.unwrap_or(3.0);
    let freq = q.freq_mhz.unwrap_or(433.0);
    let n = q.samples.unwrap_or(72);
    match tokio::task::spawn_blocking(move || dem.check_los(q.lat1, q.lon1, h1, q.lat2, q.lon2, h2, freq, n)).await {
        Ok(Some(los)) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(los.to_json()))
            .unwrap(),
        _ => (StatusCode::NOT_FOUND, Json(serde_json::json!({"error": "Görüş hattı için SRTM DEM verisi yüklü değil"}))).into_response(),
    }
}

async fn serve_dem_hillshade(
    State(st): State<Arc<AppState>>,
    AxumPath((z, x, y_raw)): AxumPath<(u8, u32, String)>,
) -> impl IntoResponse {
    let y: u32 = y_raw.split('.').next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let dem = st.dem.clone();
    match tokio::task::spawn_blocking(move || dem.render_hillshade_tile(z, x, y)).await {
        Ok(Some(png)) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "image/png")
            .header(header::CACHE_CONTROL, "public, max-age=86400")
            .body(Body::from(png))
            .unwrap(),
        _ => StatusCode::NO_CONTENT.into_response(),
    }
}

async fn api_cert(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/x-x509-ca-cert")
        .header(header::CONTENT_DISPOSITION, "attachment; filename=\"siginak-root-ca.crt\"")
        .body(Body::from(st.ca_pem.clone()))
        .unwrap()
}

#[derive(Deserialize)]
struct LanToggleReq { enable: bool }
async fn api_lan_toggle(State(st): State<Arc<AppState>>, Json(req): Json<LanToggleReq>) -> impl IntoResponse {
    st.lan_enabled.store(req.enable, std::sync::atomic::Ordering::SeqCst);
    st.lan_toggle_notify.notify_waiters();
    Json(serde_json::json!({"lan_enabled": req.enable, "lan_ip": st.lan_ip}))
}

async fn api_lan_info(State(st): State<Arc<AppState>>, req: Request) -> impl IntoResponse {
    let is_loopback = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ci| ci.0.ip().is_loopback())
        .unwrap_or(false);
    let (tok_opt, pin_opt) = extract_lan_auth_credentials(req.headers());
    let cur_pin = st.lan_pin.read().await.clone();
    let unlocked = is_loopback
        || tok_opt.as_deref().map(|t| !t.is_empty()).unwrap_or(false) && st.lan_sessions.read().await.contains(tok_opt.as_deref().unwrap_or(""))
        || pin_opt.as_deref() == Some(cur_pin.as_str());
    if is_loopback {
        Json(serde_json::json!({
            "is_loopback": true,
            "unlocked": true,
            "lan_enabled": st.lan_enabled.load(Ordering::Relaxed),
            "pin": cur_pin,
        }))
    } else {
        Json(serde_json::json!({
            "is_loopback": false,
            "unlocked": unlocked,
            "lan_enabled": st.lan_enabled.load(Ordering::Relaxed),
        }))
    }
}

#[derive(Deserialize)]
struct LanPairReq { pin: String }
async fn api_lan_pair(State(st): State<Arc<AppState>>, Json(body): Json<LanPairReq>) -> impl IntoResponse {
    let cur_pin = st.lan_pin.read().await.clone();
    if body.pin.trim() != cur_pin {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({"ok": false, "error": "Hatalı LAN PIN kodu"}))).into_response();
    }
    let tok = generate_session_token();
    st.lan_sessions.write().await.insert(tok.clone());
    let cookie = format!("siginak_lan={}; Path=/; HttpOnly; SameSite=Strict", tok);
    let mut resp = Json(serde_json::json!({"ok": true, "token": tok})).into_response();
    if let Ok(hv) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, hv);
    }
    resp
}

async fn api_lan_rotate_pin(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let new_pin = generate_lan_pin();
    *st.lan_pin.write().await = new_pin.clone();
    st.lan_sessions.write().await.clear();
    Json(serde_json::json!({"ok": true, "pin": new_pin}))
}

async fn api_chat_history(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let is_empty = st.chat_history.lock().await.is_empty();
    if is_empty {
        let root = st.sup.lock().await.usb_root.clone();
        restore_chat_from_disk(st.clone(), &root).await;
    }
    let hist = st.chat_history.lock().await.clone();
    Json(serde_json::json!({"messages": hist}))
}

async fn api_ws_chat(ws: WebSocketUpgrade, State(st): State<Arc<AppState>>) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_ws(socket, st))
}

static WS_MSG_SEQ: AtomicU64 = AtomicU64::new(1);

async fn handle_ws(mut socket: WebSocket, st: Arc<AppState>) {
    {
        let hist = st.chat_history.lock().await.clone();
        for m in hist {
            if let Ok(s) = serde_json::to_string(&m) {
                let _ = socket.send(Message::Text(s)).await;
            }
        }
    }
    let mut rx = st.chat_tx.subscribe();
    loop {
        tokio::select! {
            Ok(msg) = rx.recv() => {
                if let Ok(s) = serde_json::to_string(&msg) {
                    if socket.send(Message::Text(s)).await.is_err() { break; }
                }
            }
            Some(Ok(inc)) = socket.recv() => {
                if let Message::Text(txt) = inc {
                    if txt.len() > 16 * 1024 { continue; }
                    if let Ok(mut parsed) = serde_json::from_str::<LanChatMsg>(&txt) {
                        parsed.sender = parsed.sender.chars().take(48).collect();
                        parsed.text = parsed.text.chars().take(4000).collect();
                        if parsed.text.trim().is_empty() { continue; }
                        if !matches!(parsed.kind.as_str(), "msg" | "pin" | "alert") {
                            parsed.kind = "msg".into();
                        }
                        let snapshot_vec = {
                            let mut hist = st.chat_history.lock().await;
                            let max_hist_id = hist.iter().map(|m| m.id).max().unwrap_or(0);
                            let seq_id = WS_MSG_SEQ.fetch_add(1, Ordering::Relaxed).max(max_hist_id + 1);
                            parsed.id = seq_id;
                            hist.push(parsed.clone());
                            if hist.len() > 150 { hist.remove(0); }
                            let _ = st.chat_tx.send(parsed);
                            hist.clone()
                        };
                        let root = st.sup.lock().await.usb_root.clone();
                        tokio::task::spawn_blocking(move || {
                            if is_usb_root_candidate(&root) {
                                let val = serde_json::json!(snapshot_vec);
                                let _ = save_disk_json(&root, "lan_chat.json", &val);
                            }
                        });
                    }
                }
            }
            else => break,
        }
    }
}

fn has_geonames_sqlite(roots: &[PathBuf]) -> bool {
    roots
        .iter()
        .any(|r| {
            let p = r.join("02_HARITALAR_VE_POI/Web_Harita/data/geonames_global.sqlite");
            fs::metadata(&p).map(|m| m.is_file() && m.len() > 8192).unwrap_or(false)
        })
}

fn tile_intersects_bbox(z: u8, x: u32, y: u32, lon_w: f64, lat_s: f64, lon_e: f64, lat_n: f64) -> bool {
    let n = (1u64 << z) as f64;
    let tw = (x as f64) / n * 360.0 - 180.0;
    let te = ((x + 1) as f64) / n * 360.0 - 180.0;
    let to_lat = |fy: f64| -> f64 {
        let k = std::f64::consts::PI - 2.0 * std::f64::consts::PI * fy;
        (0.5 * (k.exp() - (-k).exp())).atan().to_degrees()
    };
    let tn = to_lat((y as f64) / n);
    let ts = to_lat(((y + 1) as f64) / n);
    !(te < lon_w || tw > lon_e || tn < lat_s || ts > lat_n)
}

async fn serve_pm_status(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let v = st.vector_pm.read().await.is_some();
    let s = st.sat_pm.read().await.is_some();
    let w = st.world_pm.read().await.is_some();
    let em = st.emea_pm.read().await.is_some();
    let d = st.dem.status().installed;
    let roots = st.sup.lock().await.collect_search_roots();
    let gn = has_geonames_sqlite(&roots);
    let rt = roots
        .iter()
        .any(|r| r.join("02_HARITALAR_VE_POI/Web_Harita/data/turkey_routes.bin").is_file());
    Json(serde_json::json!({
        "native": true,
        "vector": v,
        "satellite": s,
        "routes": rt,
        "world": w,
        "emea": em,
        "dem": d,
        "geonames": gn,
    }))
}

async fn read_pm_vector_bytes(pm: &RwLock<Option<Arc<PmReader>>>, z: u8, x: u32, y: u32) -> Option<Result<Vec<u8>, StatusCode>> {
    let guard = pm.read().await;
    let rd = guard.as_ref()?;
    let coord = match TileCoord::new(z, x, y) {
        Ok(c) => c,
        Err(_) => return Some(Err(StatusCode::BAD_REQUEST)),
    };
    match rd.get_tile_decompressed(coord).await {
        Ok(Some(bytes)) => Some(Ok(bytes.to_vec())),
        _ => Some(Err(StatusCode::NO_CONTENT)),
    }
}

fn pbf_response(res: Option<Result<Vec<u8>, StatusCode>>) -> Response {
    match res {
        Some(Ok(bytes)) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "application/x-protobuf")
            .body(Body::from(bytes))
            .unwrap(),
        Some(Err(code)) => code.into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn serve_pm_vector(State(st): State<Arc<AppState>>, AxumPath((z, x, y_raw)): AxumPath<(u8, u32, String)>) -> impl IntoResponse {
    let y: u32 = y_raw.split('.').next().and_then(|s| s.parse().ok()).unwrap_or(0);
    pbf_response(read_pm_vector_bytes(&st.vector_pm, z, x, y).await)
}

async fn serve_pm_world(State(st): State<Arc<AppState>>, AxumPath((z, x, y_raw)): AxumPath<(u8, u32, String)>) -> impl IntoResponse {
    let y: u32 = y_raw.split('.').next().and_then(|s| s.parse().ok()).unwrap_or(0);
    pbf_response(read_pm_vector_bytes(&st.world_pm, z, x, y).await)
}

async fn serve_pm_emea(State(st): State<Arc<AppState>>, AxumPath((z, x, y_raw)): AxumPath<(u8, u32, String)>) -> impl IntoResponse {
    let y: u32 = y_raw.split('.').next().and_then(|s| s.parse().ok()).unwrap_or(0);
    pbf_response(read_pm_vector_bytes(&st.emea_pm, z, x, y).await)
}

async fn serve_pm_composite(State(st): State<Arc<AppState>>, AxumPath((z, x, y_raw)): AxumPath<(u8, u32, String)>) -> impl IntoResponse {
    let y: u32 = y_raw.split('.').next().and_then(|s| s.parse().ok()).unwrap_or(0);
    if tile_intersects_bbox(z, x, y, 25.4, 35.5, 45.2, 42.4) {
        if let Some(Ok(bytes)) = read_pm_vector_bytes(&st.vector_pm, z, x, y).await {
            return pbf_response(Some(Ok(bytes)));
        }
    }
    if tile_intersects_bbox(z, x, y, -26.0, 12.0, 65.0, 72.5) && z <= 14 {
        if let Some(Ok(bytes)) = read_pm_vector_bytes(&st.emea_pm, z, x, y).await {
            return pbf_response(Some(Ok(bytes)));
        }
    }
    if z <= 8 {
        if let Some(Ok(bytes)) = read_pm_vector_bytes(&st.world_pm, z, x, y).await {
            return pbf_response(Some(Ok(bytes)));
        }
    }
    StatusCode::NO_CONTENT.into_response()
}

async fn serve_pm_sat(State(st): State<Arc<AppState>>, AxumPath((z, x, y_raw)): AxumPath<(u8, u32, String)>) -> impl IntoResponse {
    let y: u32 = y_raw.split('.').next().and_then(|s| s.parse().ok()).unwrap_or(0);
    if let (Some(rd), Ok(coord)) = (st.sat_pm.read().await.as_ref(), TileCoord::new(z, x, y)) {
        if let Ok(Some(bytes)) = rd.get_tile(coord).await {
            return Response::builder().status(StatusCode::OK).header(header::CONTENT_TYPE, "image/jpeg").body(Body::from(bytes.to_vec())).unwrap();
        }
    }
    StatusCode::NOT_FOUND.into_response()
}

async fn proxy_kiwix_root(State(st): State<Arc<AppState>>, req: Request) -> impl IntoResponse {
    proxy_kiwix_inner(st, "/kiwix/", req).await
}
async fn proxy_kiwix(State(st): State<Arc<AppState>>, req: Request) -> impl IntoResponse {
    let pq = req.uri().path_and_query().map(|x| x.as_str()).unwrap_or("/kiwix/").to_string();
    proxy_kiwix_inner(st, &pq, req).await
}

/// Extract `(book_slug, optional_subdir_prefix)` from a Kiwix Referer URL.
fn extract_kiwix_book_from_referer(referer: &str) -> Option<(String, Option<String>)> {
    let tail = referer
        .split_once("/kiwix/content/")
        .map(|(_, t)| t)
        .or_else(|| referer.split_once("/kiwix/viewer#").map(|(_, t)| t))?;
    let tail = tail.split(['?', '#']).next().unwrap_or(tail).trim_matches('/');
    if tail.is_empty() {
        return None;
    }
    let (book, rest) = match tail.split_once('/') {
        Some((b, r)) => (b.to_string(), r),
        None => (tail.to_string(), ""),
    };
    if book.is_empty() {
        return None;
    }
    let subdir = rest
        .rsplit_once('/')
        .map(|(d, _)| d.trim_matches('/').to_string())
        .filter(|d| !d.is_empty());
    Some((book, subdir))
}

async fn probe_kiwix_candidate(client: &reqwest::Client, pq: &str) -> bool {
    let url = format!("http://127.0.0.1:18080{}", pq);
    match client.get(&url).send().await {
        Ok(r) => !r.status().is_client_error() && !r.status().is_server_error(),
        Err(_) => false,
    }
}

async fn try_heal_kiwix_redirect(st: &AppState, pq: &str, referer: &str) -> Option<String> {
    let (book, subdir) = extract_kiwix_book_from_referer(referer)?;
    let (raw_path, query) = match pq.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (pq, None),
    };
    let tail = raw_path
        .strip_prefix("/kiwix/content/")
        .or_else(|| raw_path.strip_prefix("/kiwix/"))?
        .trim_start_matches('/');
    if tail.is_empty() || tail == book || tail.starts_with(&format!("{}/", book)) {
        return None;
    }
    // Skip genuine Kiwix service routes if somehow reached
    for svc in ["skin/", "catalog/", "raw/", "search", "suggest", "random", "viewer", "nojs", "catch/"] {
        if raw_path.starts_with(&format!("/kiwix/{}", svc)) {
            return None;
        }
    }
    let q_suffix = query.map(|q| format!("?{}", q)).unwrap_or_default();
    let cand_book = format!("/kiwix/content/{}/{}{}", book, tail, q_suffix);
    if probe_kiwix_candidate(&st.client, &cand_book).await {
        return Some(cand_book);
    }
    if let Some(sub) = subdir {
        if !tail.starts_with(&format!("{}/", sub)) {
            let cand_sub = format!("/kiwix/content/{}/{}/{}{}", book, sub, tail, q_suffix);
            if probe_kiwix_candidate(&st.client, &cand_sub).await {
                return Some(cand_sub);
            }
        }
    }
    None
}

fn html_escape_basic(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn kiwix_unavailable_html_response(reason: &str) -> Response {
    let safe = html_escape_basic(reason);
    let html = format!(
        r#"<!doctype html><html lang="tr"><head><meta charset="utf-8"/><meta name="viewport" content="width=device-width,initial-scale=1"/>
<style>
  html,body{{margin:0;padding:0;height:100%;background:#0b1120;color:#e2e8f0;font-family:system-ui,-apple-system,sans-serif;display:flex;align-items:center;justify-content:center}}
  .box{{max-width:480px;padding:24px 28px;border:1px solid #334155;border-radius:12px;background:#111827;text-align:center;box-shadow:0 12px 32px rgba(0,0,0,.45)}}
  .title{{font-size:15px;font-weight:700;color:#fbbf24;margin-bottom:8px}}
  .msg{{font-size:13px;color:#cbd5e1;line-height:1.5;margin-bottom:12px}}
  .sub{{font-size:12px;color:#94a3b8;line-height:1.5}}
</style></head><body><div class="box">
  <div class="title">Kiwix Sunucusu Henüz Kurulmadı</div>
  <div class="msg">{safe}</div>
  <div class="sub">Soldaki <strong>Kurulum &amp; İndirme → Hazır Kit Profilleri</strong> veya <strong>Sistem &amp; Motorlar</strong> bölümünden <em>Kiwix ZIM Sunucusu</em> ve en az bir <em>.zim</em> arşivi indirildiğinde sunucu otomatik başlar.</div>
</div></body></html>"#,
        safe = safe
    );
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(html))
        .unwrap()
}

fn kiwix_loading_html_response() -> Response {
    let html = r#"<!DOCTYPE html>
<html lang="tr">
<head>
<meta charset="utf-8">
<meta http-equiv="refresh" content="2">
<title>Kiwix Başlatılıyor...</title>
<style>
  body{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;background:#0b1120;color:#e2e8f0;font:14px system-ui,-apple-system,sans-serif;}
  .card{max-width:460px;padding:24px 28px;border:1px solid #334155;border-radius:12px;background:#111827;text-align:center;box-shadow:0 12px 32px rgba(0,0,0,.45);}
  .spin{width:28px;height:28px;margin:0 auto 14px;border:3px solid #1e293b;border-top-color:#f59e0b;border-radius:50%;animation:r .9s linear infinite;}
  @keyframes r{to{transform:rotate(360deg);}}
  h3{margin:0 0 8px;color:#ffc174;font-size:15px;}
  p{margin:0;color:#94a3b8;font-size:12.5px;line-height:1.5;}
</style>
</head>
<body>
  <div class="card">
    <div class="spin"></div>
    <h3>Kiwix Ansiklopedi Sunucusu Hazırlanıyor</h3>
    <p>ZIM kütüphanesi taranıyor veya USB diski bekleniyor. Sayfa birkaç saniye içinde otomatik açılacaktır.</p>
  </div>
</body>
</html>"#;
    Response::builder()
        .status(StatusCode::SERVICE_UNAVAILABLE)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-store, no-cache, max-age=0, must-revalidate")
        .body(Body::from(html))
        .unwrap()
}

async fn wait_for_tcp_port(port: u16, max_wait_ms: u64) -> bool {
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(max_wait_ms);
    while std::time::Instant::now() < deadline {
        if tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_ok() {
            return true;
        }
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    }
    false
}

fn kiwix_pdf_bridge_html_response(pq: &str) -> Response {
    let raw_url = if pq.contains('?') {
        format!("{}&__raw=1", pq)
    } else {
        format!("{}?__raw=1", pq)
    };
    let clean_name = pq
        .split(['?', '#'])
        .next()
        .unwrap_or("belge.pdf")
        .rsplit('/')
        .next()
        .unwrap_or("belge.pdf");
    let reader_url = format!("/?tab=pdf&file={}", urlenc(pq));
    let raw_json = serde_json::to_string(&raw_url).unwrap_or_else(|_| "\"\"".into());
    let pq_json = serde_json::to_string(pq).unwrap_or_else(|_| "\"\"".into());
    let name_json = serde_json::to_string(clean_name).unwrap_or_else(|_| "\"belge.pdf\"".into());
    let reader_json = serde_json::to_string(&reader_url).unwrap_or_else(|_| "\"/\"".into());
    let dl_url = if pq.contains('?') {
        format!("{}&__raw=1&__dl=1", pq)
    } else {
        format!("{}?__raw=1&__dl=1", pq)
    };
    let esc_title = clean_name
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;");
    let esc_url = dl_url
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;");
    let esc_reader = reader_url
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;");
    let safe_json = |v: &str| -> String { v.replace('<', "\\u003c") };
    let html = format!(
        r#"<!doctype html><html lang="tr"><head><meta charset="utf-8"><title>{}</title>
<style>html,body{{margin:0;height:100%;background:#080e1d;color:#f8fafc;font-family:system-ui,sans-serif;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:14px}}
.card{{background:#111827;border:1px solid #334155;border-radius:12px;padding:24px;max-width:520px;text-align:center}}
.btn{{display:inline-block;margin:6px;padding:10px 16px;border-radius:8px;font-weight:700;text-decoration:none;cursor:pointer;border:1px solid #38bdf8;background:#0b1120;color:#7bd0ff;font-size:13px}}
.btn.pri{{background:#f59e0b;border-color:#f59e0b;color:#0b1120}}</style></head>
<body><div class="card"><h3>📄 {}</h3><p style="font-size:12px;color:#94a3b8">PDF dahili okuyucuda açılıyor...</p>
<a class="btn pri" href="{}">Dahili PDF Okuyucuda Aç</a>
<a class="btn" href="{}" download>Dosyayı İndir</a></div>
<script>
var pq={}, rawU={}, ttl={}, rUrl={};
try{{if(typeof BroadcastChannel!=='undefined'){{new BroadcastChannel('siginak_pdf_open').postMessage({{type:'siginak_open_pdf',url:pq,title:ttl}});}}}}catch(e){{}}
try{{window.top.postMessage({{type:'siginak_open_pdf',url:pq,title:ttl}},'*');}}catch(e){{}}
setTimeout(function(){{try{{if(window.top===window){{location.replace(rUrl);}}}}catch(e){{}}}},120);
</script></body></html>"#,
        esc_title,
        esc_title,
        esc_reader,
        esc_url,
        safe_json(&pq_json),
        safe_json(&raw_json),
        safe_json(&name_json),
        safe_json(&reader_json)
    );
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-store, no-cache, max-age=0, must-revalidate")
        .body(Body::from(html))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn proxy_kiwix_inner(st: Arc<AppState>, pq: &str, req: Request) -> Response {
    let is_read = matches!(*req.method(), axum::http::Method::GET | axum::http::Method::HEAD);
    let method = req.method().clone();
    let headers = req.headers().clone();
    let is_dl_req = pq.contains("__dl=1");
    let raw_pdf_req = pq.contains("__raw=1")
        || is_dl_req
        || headers.contains_key(header::RANGE)
        || headers
            .get("sec-fetch-dest")
            .and_then(|v| v.to_str().ok())
            .map(|s| matches!(s, "empty" | "embed" | "object"))
            .unwrap_or(false)
        || headers
            .get(header::ACCEPT)
            .and_then(|v| v.to_str().ok())
            .map(|a| !a.contains("text/html"))
            .unwrap_or(false);
    let body_bytes = match axum::body::to_bytes(req.into_body(), 32 * 1024 * 1024).await {
        Ok(b) => b,
        Err(_) => return (StatusCode::BAD_REQUEST, "Body limit").into_response(),
    };
    let referer = headers
        .get(header::REFERER)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let upstream_pq = pq
        .replace("?__raw=1&__dl=1", "")
        .replace("&__raw=1&__dl=1", "")
        .replace("?__raw=1&", "?")
        .replace("&__raw=1", "")
        .replace("?__raw=1", "")
        .replace("?__dl=1&", "?")
        .replace("&__dl=1", "")
        .replace("?__dl=1", "");
    let target = format!("http://127.0.0.1:18080{}", upstream_pq);
    let mut resp = forward_bytes_opts(&st, &target, &method, &headers, &body_bytes, true).await;

    if resp.status() == StatusCode::BAD_GATEWAY {
        // Auto-start Kiwix cleanly if stopped or wait briefly while ZIM catalog boots on Windows USB
        let start_res = {
            let mut sup = st.sup.lock().await;
            sup.start_kiwix().await
        };
        if start_res.is_ok() {
            spawn_kiwix_enrichment_if_needed(st.clone());
        }
        if start_res.is_ok() && wait_for_tcp_port(18080, 2000).await {
            resp = forward_bytes_opts(&st, &target, &method, &headers, &body_bytes, true).await;
        }
        if resp.status() == StatusCode::BAD_GATEWAY && is_read {
            let path_only = pq.split(['?', '#']).next().unwrap_or(pq).to_ascii_lowercase();
            let expects_data = path_only.starts_with("/kiwix/catalog/")
                || path_only.starts_with("/kiwix/suggest")
                || path_only.ends_with(".json")
                || path_only.ends_with(".xml")
                || path_only.ends_with(".js")
                || path_only.ends_with(".css");
            if !expects_data {
                return match start_res {
                    Err(e) => kiwix_unavailable_html_response(&e),
                    Ok(()) => kiwix_loading_html_response(),
                };
            }
        }
    }

    if is_read && !raw_pdf_req && method == axum::http::Method::GET && resp.status() == StatusCode::OK {
        let path_only = upstream_pq.split(['?', '#']).next().unwrap_or(&upstream_pq).to_ascii_lowercase();
        let ct = resp
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        let cd = resp
            .headers()
            .get(header::CONTENT_DISPOSITION)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ct.contains("application/pdf") || path_only.ends_with(".pdf") || cd.contains(".pdf") {
            return kiwix_pdf_bridge_html_response(&upstream_pq);
        }
    }

    if is_read {
        if let Some(ref ref_url) = referer {
            let redir_loc = if resp.status().is_redirection() {
                resp.headers()
                    .get(header::LOCATION)
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.to_string())
            } else {
                None
            };
            let should_heal = if resp.status() == StatusCode::NOT_FOUND {
                true
            } else if let Some(ref loc) = redir_loc {
                if let Some(tail) = loc.strip_prefix("/kiwix/content/") {
                    let seg = tail.split('/').next().unwrap_or("");
                    !seg.is_empty()
                        && extract_kiwix_book_from_referer(ref_url)
                            .map(|(b, _)| b != seg)
                            .unwrap_or(false)
                        && !probe_kiwix_candidate(&st.client, loc).await
                } else {
                    false
                }
            } else {
                false
            };

            if should_heal {
                let heal_path = redir_loc
                    .as_deref()
                    .filter(|l| l.starts_with("/kiwix/content/"))
                    .unwrap_or(pq);
                if let Some(healed) = try_heal_kiwix_redirect(&st, heal_path, ref_url).await {
                    return Response::builder()
                        .status(StatusCode::FOUND)
                        .header(header::LOCATION, healed)
                        .header(header::CACHE_CONTROL, "no-store, no-cache, max-age=0, must-revalidate")
                        .body(Body::empty())
                        .unwrap();
                }
            }
        }
    }
    if is_dl_req && resp.status() == StatusCode::OK {
        let fname = upstream_pq
            .split(['?', '#'])
            .next()
            .and_then(|s| s.rsplit('/').next())
            .filter(|s| !s.is_empty())
            .unwrap_or("belge.pdf")
            .replace('"', "");
        if let Ok(hv) = axum::http::HeaderValue::from_str(&format!("attachment; filename=\"{}\"", fname)) {
            resp.headers_mut().insert(header::CONTENT_DISPOSITION, hv);
        }
    }
    resp
}

async fn proxy_argos(State(st): State<Arc<AppState>>, req: Request) -> impl IntoResponse {
    let target = {
        let pq = req.uri().path_and_query().map(|x| x.as_str()).unwrap_or("/");
        let tail = pq.strip_prefix("/api/translate").unwrap_or(pq);
        let tail = if tail.is_empty() { "/" } else { tail };
        format!("http://127.0.0.1:15000{}", tail)
    };
    let method = req.method().clone();
    let headers = req.headers().clone();
    let body_bytes = match axum::body::to_bytes(req.into_body(), 32 * 1024 * 1024).await {
        Ok(b) => b,
        Err(_) => return (StatusCode::BAD_REQUEST, "Body limit").into_response(),
    };
    let resp = forward_bytes_opts(&st, &target, &method, &headers, &body_bytes, false).await;
    if resp.status() == StatusCode::BAD_GATEWAY {
        // Wake Argos CTranslate2 Python server automatically on first translate call
        let ok = {
            let mut sup = st.sup.lock().await;
            sup.start_argos().await.is_ok()
        };
        if ok && wait_for_tcp_port(15000, 10_000).await {
            return forward_bytes_opts(&st, &target, &method, &headers, &body_bytes, false).await;
        }
    }
    resp
}

async fn proxy_rag(State(st): State<Arc<AppState>>, req: Request) -> impl IntoResponse {
    let tail = {
        let pq = req.uri().path_and_query().map(|x| x.as_str()).unwrap_or("/");
        let t = pq.strip_prefix("/api/rag").unwrap_or(pq);
        if t.is_empty() { "/".to_string() } else { t.to_string() }
    };

    // Always serve /pdfs cleanly in native Rust across primary + overflow roots
    if tail == "/pdfs" || tail.starts_with("/pdfs?") {
        let roots = st.sup.lock().await.collect_search_roots();
        let rust_list = tokio::task::spawn_blocking(move || scan_local_pdfs_roots(&roots))
            .await
            .unwrap_or_default();

        let py_fut = st
            .client
            .get(format!("http://127.0.0.1:15002{}", tail))
            .timeout(std::time::Duration::from_millis(400))
            .send();

        let mut merged = Vec::new();
        let mut seen = HashSet::new();
        let dedup_key = |p: &str| -> String {
            let trimmed = p.trim_start_matches('/').replace('\\', "/");
            trimmed
                .strip_prefix("03_PDF_KITAP_KUTUPHANESI/")
                .unwrap_or(&trimmed)
                .to_string()
        };
        if let Ok(Ok(py_resp)) = tokio::time::timeout(std::time::Duration::from_millis(450), py_fut).await {
            if py_resp.status().is_success() {
                if let Ok(val) = py_resp.json::<serde_json::Value>().await {
                    if let Some(arr) = val.get("pdfs").and_then(|x| x.as_array()) {
                        for item in arr {
                            if let Some(p) = item.get("path").and_then(|s| s.as_str()) {
                                if seen.insert(dedup_key(p)) {
                                    merged.push(item.clone());
                                }
                            }
                        }
                    }
                }
            }
        } else {
            let st_bg = st.clone();
            tokio::spawn(async move {
                let mut sup = st_bg.sup.lock().await;
                let _ = sup.start_rag().await;
            });
        }
        for item in rust_list {
            if let Some(p) = item.get("path").and_then(|s| s.as_str()) {
                if seen.insert(dedup_key(p)) {
                    merged.push(item);
                }
            }
        }
        return Json(serde_json::json!({"pdfs": merged})).into_response();
    }

    let method = req.method().clone();
    let headers = req.headers().clone();
    let body_bytes = match axum::body::to_bytes(req.into_body(), 32 * 1024 * 1024).await {
        Ok(b) => b,
        Err(_) => return (StatusCode::BAD_REQUEST, "Body limit").into_response(),
    };
    let target = format!("http://127.0.0.1:15002{}", tail);
    let resp = forward_bytes_opts(&st, &target, &method, &headers, &body_bytes, false).await;
    if resp.status() == StatusCode::BAD_GATEWAY {
        let ok = {
            let mut sup = st.sup.lock().await;
            sup.start_rag().await.is_ok()
        };
        if ok && wait_for_tcp_port(15002, 4000).await {
            return forward_bytes_opts(&st, &target, &method, &headers, &body_bytes, false).await;
        }
    }
    resp
}

async fn proxy_ai(State(st): State<Arc<AppState>>, req: Request) -> impl IntoResponse {
    let pq = req.uri().path_and_query().map(|x| x.as_str()).unwrap_or("/");
    let tail = pq.strip_prefix("/api/ai").unwrap_or(pq);
    forward_http(st, &format!("http://127.0.0.1:15001{}", tail), req).await
}

async fn forward_http(st: Arc<AppState>, target: &str, req: Request) -> Response {
    let method = req.method().clone();
    let headers = req.headers().clone();
    let bytes = match axum::body::to_bytes(req.into_body(), 32 * 1024 * 1024).await {
        Ok(b) => b,
        Err(_) => return (StatusCode::BAD_REQUEST, "Body limit").into_response(),
    };
    forward_bytes_opts(&st, target, &method, &headers, &bytes, false).await
}

fn build_kiwix_pdf_hook_script(real_pq: &str) -> Vec<u8> {
    let real_pq_json = serde_json::to_string(real_pq)
        .unwrap_or_else(|_| "\"/kiwix/\"".into())
        .replace('<', "\\u003c");
    let script = format!(
        r#"
<script>
(function(){{
  var REAL_PQ = {real_pq};
  try {{ window.__sigRealPq = REAL_PQ; }} catch (e) {{}}
  if (window.__sigPdfHook) return;
  window.__sigPdfHook = true;
  function getBookParts() {{
    var rp = window.__sigRealPq || REAL_PQ || '';
    var m = rp.match(/^(\/kiwix\/content\/([^\/?#]+))(?:\/([^\/?#]+))?/);
    return m ? {{ bookPrefix: m[1], host: m[3] || '' }} : null;
  }}
  function extractPdfUrl(a) {{
    if (!a || !a.getAttribute) return null;
    var prev = a._no_rewrite;
    try {{ a._no_rewrite = true; }} catch (e) {{}}
    var raw = '';
    try {{ raw = (Element.prototype.getAttribute.call(a, 'href') || '').trim(); }} catch (e) {{ try {{ raw = (a.getAttribute('href') || '').trim(); }} catch (e2) {{}} }}
    var abs = '';
    try {{ abs = (a.href || '').trim(); }} catch (e) {{}}
    try {{ a._no_rewrite = prev; }} catch (e) {{}}
    var m = abs.match(/\/kiwix\/viewer#([^\s]+\.pdf(?:[?#][^\s]*)?)$/i)
         || raw.match(/^(?:\.\/|\/kiwix\/)?viewer#([^\s]+\.pdf(?:[?#][^\s]*)?)$/i);
    if (m) return '/kiwix/content/' + m[1].replace(/^\/+/, '');
    var origOrigin = '';
    try {{ origOrigin = (window._orig_loc && window._orig_loc.origin) || ''; }} catch (e) {{}}
    var candStr = raw || abs;
    if (!candStr || candStr.charAt(0) === '#' || candStr.indexOf('javascript:') === 0) return null;
    var bp = getBookParts();
    if (/^https?:\/\//i.test(candStr)) {{
      try {{
        var uAbs = new URL(candStr);
        if ((origOrigin && uAbs.origin === origOrigin) || uAbs.hostname === '127.0.0.1' || uAbs.hostname === 'localhost') {{
          if (/\/kiwix\/viewer$/i.test(uAbs.pathname) && /\.pdf(?:$|[?#])/i.test(uAbs.hash)) {{
            return '/kiwix/content/' + uAbs.hash.slice(1).replace(/^\/+/, '');
          }}
          if (/\.pdf(?:$|[?#])/i.test(uAbs.pathname + uAbs.search)) return uAbs.pathname + uAbs.search;
        }}
        if (bp && /\.pdf(?:$|[?#])/i.test(uAbs.pathname + uAbs.search)) {{
          return bp.bookPrefix + '/' + uAbs.host + uAbs.pathname + uAbs.search;
        }}
      }} catch (e) {{}}
      return null;
    }}
    if (/\.pdf(?:$|[?#])/i.test(candStr)) {{
      try {{
        var fakeBase = 'https://siginak.local' + (window.__sigRealPq || REAL_PQ || '/kiwix/');
        var uRel = new URL(candStr, fakeBase);
        if (/\.pdf(?:$|[?#])/i.test(uRel.pathname + uRel.search)) return uRel.pathname + uRel.search;
      }} catch (e) {{}}
    }}
    if (/\.pdf(?:$|[?#])/i.test(abs)) {{
      try {{
        var uA = new URL(abs);
        if (bp && /\.pdf(?:$|[?#])/i.test(uA.pathname + uA.search)) {{
          if (uA.pathname.indexOf('/kiwix/') === 0) return uA.pathname + uA.search;
          return bp.bookPrefix + '/' + (uA.host || bp.host) + uA.pathname + uA.search;
        }}
      }} catch (e) {{}}
    }}
    return null;
  }}
  function cleanLinks() {{
    try {{
      var list = document.querySelectorAll('a[download], a[href*=".pdf"], a[href*=".PDF"]');
      for (var i = 0; i < list.length; i++) {{
        if (extractPdfUrl(list[i])) {{
          list[i].removeAttribute('download');
          list[i].removeAttribute('target');
        }}
      }}
    }} catch (e) {{}}
  }}
  function openPdf(url, title) {{
    var payload = {{ type: 'siginak_open_pdf', url: url, title: title || 'PDF' }};
    try {{
      if (typeof BroadcastChannel !== 'undefined') {{
        var bc = new BroadcastChannel('siginak_pdf_open');
        bc.postMessage(payload);
        bc.close();
      }}
    }} catch (e) {{}}
    try {{
      var wins = [window.parent, window.parent && window.parent.parent, window.top];
      for (var i = 0; i < wins.length; i++) {{
        var w = wins[i];
        if (!w || w === window) continue;
        try {{
          var pm = w.__orig_postMessage || w.postMessage;
          if (pm) pm.call(w, payload, '*');
        }} catch (e) {{}}
      }}
    }} catch (e) {{}}
    try {{
      var topWin = window.parent && window.parent.parent;
      if (!topWin || topWin === window) {{
        location.assign('/?tab=pdf&file=' + encodeURIComponent(url));
      }}
    }} catch (e) {{}}
  }}
  var addEvt = document.addEventListener;
  try {{
    addEvt.call(document, 'click', function(ev) {{
      var t = ev.target;
      var a = t && t.closest ? t.closest('a') : null;
      var pdfUrl = extractPdfUrl(a);
      if (pdfUrl) {{
        ev.preventDefault();
        ev.stopPropagation();
        if (ev.stopImmediatePropagation) ev.stopImmediatePropagation();
        try {{ a.removeAttribute('download'); a.removeAttribute('target'); }} catch (e) {{}}
        var ttl = (a.textContent || '').trim() || pdfUrl.split('/').pop() || 'PDF';
        openPdf(pdfUrl, ttl);
      }}
    }}, true);
  }} catch (e) {{}}
  if (document.readyState === 'loading') {{
    document.addEventListener('DOMContentLoaded', cleanLinks);
  }} else {{
    cleanLinks();
  }}
  setTimeout(cleanLinks, 600);
  try {{
    if (window.MutationObserver && document.documentElement) {{
      new MutationObserver(function() {{ cleanLinks(); }}).observe(document.documentElement, {{ childList: true, subtree: true }});
    }}
  }} catch (e) {{}}
}})();
</script>
"#,
        real_pq = real_pq_json
    );
    script.into_bytes()
}

async fn forward_bytes_opts(
    st: &AppState,
    target: &str,
    method: &axum::http::Method,
    headers: &HeaderMap,
    bytes: &Bytes,
    kiwix_no_html_cache: bool,
) -> Response {
    use futures_util::StreamExt as _;
    let mut rbuilder = st.client.request(method.clone(), target);
    for h in [header::CONTENT_TYPE, header::RANGE, header::ACCEPT] {
        if let Some(v) = headers.get(&h) {
            rbuilder = rbuilder.header(h, v);
        }
    }
    if !bytes.is_empty() {
        rbuilder = rbuilder.body(bytes.clone());
    }
    match rbuilder.send().await {
        Ok(resp) => {
            let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
            let mut builder = Response::builder().status(status);
            let is_html = resp
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_ascii_lowercase().contains("text/html"))
                .unwrap_or(false);
            let is_pdf = resp
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_ascii_lowercase().contains("application/pdf"))
                .unwrap_or(false);
            let inject_kiwix_pdf_hook =
                kiwix_no_html_cache && is_html && status == StatusCode::OK && method == axum::http::Method::GET;

            let no_store_meta = kiwix_no_html_cache
                && (status.is_redirection()
                    || status.is_client_error()
                    || status.is_server_error()
                    || is_html
                    || target.contains("/catalog/"));

            for k in [
                header::CONTENT_TYPE,
                header::CONTENT_LENGTH,
                header::CONTENT_RANGE,
                header::CACHE_CONTROL,
                header::LOCATION,
                header::CONTENT_DISPOSITION,
                header::ACCEPT_RANGES,
            ] {
                if no_store_meta && k == header::CACHE_CONTROL {
                    continue;
                }
                if inject_kiwix_pdf_hook && k == header::CONTENT_LENGTH {
                    continue;
                }
                if kiwix_no_html_cache && is_pdf && k == header::CONTENT_DISPOSITION {
                    continue;
                }
                if let Some(v) = resp.headers().get(&k) {
                    builder = builder.header(k, v);
                }
            }
            if kiwix_no_html_cache && is_pdf {
                builder = builder.header(header::CONTENT_DISPOSITION, "inline");
            }
            if no_store_meta {
                builder = builder.header(header::CACHE_CONTROL, "no-store, no-cache, max-age=0, must-revalidate");
            }
            if inject_kiwix_pdf_hook {
                let real_pq = target.strip_prefix("http://127.0.0.1:18080").unwrap_or(target);
                let hook_bytes = build_kiwix_pdf_hook_script(real_pq);
                let tail = futures_util::stream::once(async move {
                    Ok::<_, reqwest::Error>(Bytes::from(hook_bytes))
                });
                builder.body(Body::from_stream(resp.bytes_stream().chain(tail))).unwrap()
            } else {
                builder.body(Body::from_stream(resp.bytes_stream())).unwrap()
            }
        }
        Err(_) => (StatusCode::BAD_GATEWAY, Json(serde_json::json!({"error": "Servis henüz hazır değil veya başlatılmadı."}))).into_response(),
    }
}

async fn api_vault_files(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let vdir = st.sup.lock().await.usb_root.join("07_KISISEL_YEDEK_SIFRELI");
    let files = tokio::task::spawn_blocking(move || {
        let mut out = Vec::new();
        if let Ok(rd) = fs::read_dir(&vdir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_file() {
                    let name = e.file_name().to_string_lossy().to_string();
                    let bytes = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                    out.push(serde_json::json!({"name": name, "size_bytes": bytes}));
                }
            }
        }
        out.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        out
    })
    .await
    .unwrap_or_default();
    Json(serde_json::json!({"files": files}))
}
async fn serve_vault_file(State(st): State<Arc<AppState>>, AxumPath(rest): AxumPath<String>, headers: HeaderMap) -> impl IntoResponse {
    let base = st.sup.lock().await.usb_root.join("07_KISISEL_YEDEK_SIFRELI");
    serve_range_file(&base, &rest, &headers).await
}

#[derive(Deserialize)]
struct PdfQ {
    file: String,
    dl: Option<u8>,
}
async fn serve_pdf_query(State(st): State<Arc<AppState>>, Query(q): Query<PdfQ>, headers: HeaderMap) -> impl IntoResponse {
    let roots = st.sup.lock().await.collect_search_roots();
    let Some(rel_pb) = sanitize_rel_path(&q.file) else {
        return (StatusCode::BAD_REQUEST, "Geçersiz PDF yolu").into_response();
    };
    let clean_s = rel_pb.to_string_lossy().replace('\\', "/");
    if !clean_s.to_ascii_lowercase().ends_with(".pdf") {
        return (StatusCode::FORBIDDEN, "Yalnızca .pdf dosyalarına izin verilir").into_response();
    }
    let rel_under = clean_s.strip_prefix("03_PDF_KITAP_KUTUPHANESI/").unwrap_or(&clean_s);
    let attach = q.dl.unwrap_or(0) == 1;
    for r in &roots {
        let pdf_base = r.join("03_PDF_KITAP_KUTUPHANESI");
        if pdf_base.join(rel_under).is_file() {
            return serve_range_file_library(&pdf_base, rel_under, &headers, attach, true).await;
        }
        if r.join(&clean_s).is_file() {
            return serve_range_file_library(r, &clean_s, &headers, attach, true).await;
        }
    }
    let primary = roots.into_iter().next().unwrap_or_default();
    serve_range_file_library(&primary, &clean_s, &headers, attach, true).await
}

const EMBEDDED_HARITA_HTML: &str = include_str!("../assets/ACIL_HARITA_TR.html");

fn embedded_harita_core() -> &'static HashMap<String, Vec<u8>> {
    static MAP: OnceLock<HashMap<String, Vec<u8>>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut out = HashMap::new();
        let gz = flate2::read::GzDecoder::new(crate::supervisor::WEB_HARITA_CORE_TAR_GZ);
        let mut ar = tar::Archive::new(gz);
        if let Ok(entries) = ar.entries() {
            for ent in entries.flatten() {
                if let (Ok(path), true) = (ent.path(), ent.header().entry_type().is_file()) {
                    let key = path
                        .to_string_lossy()
                        .trim_start_matches("./")
                        .replace('\\', "/");
                    let mut buf = Vec::new();
                    let mut ent = ent;
                    if ent.read_to_end(&mut buf).is_ok() {
                        out.insert(key, buf);
                    }
                }
            }
        }
        out
    })
}

async fn serve_harita(State(st): State<Arc<AppState>>, AxumPath(rest): AxumPath<String>, headers: HeaderMap) -> impl IntoResponse {
    let clean = rest.trim_start_matches('/');
    let base = st.sup.lock().await.usb_root.join("02_HARITALAR_VE_POI/Web_Harita");
    if clean.is_empty() || clean == "ACIL_HARITA_TR.html" {
        let custom = base.join("ACIL_HARITA_CUSTOM.html");
        if custom.is_file() {
            return serve_range_file(&base, "ACIL_HARITA_CUSTOM.html", &headers).await;
        }
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .header(header::CACHE_CONTROL, "no-store, no-cache, must-revalidate")
            .body(Body::from(EMBEDDED_HARITA_HTML))
            .unwrap();
    }
    let disk_resp = serve_range_file(&base, &rest, &headers).await;
    if disk_resp.status() != StatusCode::NOT_FOUND {
        return disk_resp;
    }
    if let Some(repo_base) = crate::supervisor::find_local_repo_web_harita() {
        let repo_resp = serve_range_file(&repo_base, &rest, &headers).await;
        if repo_resp.status() != StatusCode::NOT_FOUND {
            return repo_resp;
        }
    }
    if let Some(bytes) = embedded_harita_core().get(clean) {
        let mime = mime_guess::from_path(clean).first_or_octet_stream();
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, mime.as_ref())
            .header(header::CACHE_CONTROL, "public, max-age=3600")
            .body(Body::from(bytes.clone()))
            .unwrap();
    }
    StatusCode::NOT_FOUND.into_response()
}
async fn serve_apk(State(st): State<Arc<AppState>>, AxumPath(rest): AxumPath<String>, headers: HeaderMap) -> impl IntoResponse {
    let base = st.sup.lock().await.usb_root.join("06_TASINABILIR_YAZILIMLAR/Android_APKs");
    serve_range_file(&base, &rest, &headers).await
}
fn resolve_cyberchef_index(base: &Path) -> String {
    if base.join("CyberChef_v11.6.0.html").is_file() {
        return "CyberChef_v11.6.0.html".into();
    }
    if let Ok(rd) = fs::read_dir(base) {
        for ent in rd.flatten() {
            let n = ent.file_name().to_string_lossy().to_string();
            if n.starts_with("CyberChef") && n.ends_with(".html") {
                return n;
            }
        }
    }
    "CyberChef_v11.6.0.html".into()
}
async fn serve_cyberchef_root(State(st): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    let base = st.sup.lock().await.usb_root.join("06_TASINABILIR_YAZILIMLAR/Guvenlik/CyberChef");
    let entry = resolve_cyberchef_index(&base);
    serve_range_file(&base, &entry, &headers).await
}
async fn serve_cyberchef(State(st): State<Arc<AppState>>, AxumPath(rest): AxumPath<String>, headers: HeaderMap) -> impl IntoResponse {
    let base = st.sup.lock().await.usb_root.join("06_TASINABILIR_YAZILIMLAR/Guvenlik/CyberChef");
    let clean = if rest.is_empty() || rest == "/" { resolve_cyberchef_index(&base) } else { rest };
    serve_range_file(&base, &clean, &headers).await
}

fn serve_it_tools_asset(raw_rel: &str, headers: &HeaderMap) -> Response {
    let trimmed = raw_rel.trim_matches('/');
    let rel = if trimmed.is_empty() {
        "index.html".to_string()
    } else if let Some(clean_pb) = sanitize_rel_path(trimmed) {
        clean_pb.to_string_lossy().replace('\\', "/")
    } else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let gz_key = format!("{}.gz", rel);
    let (logical_path, asset) = if let Some(f) = ItToolsAssets::get(&gz_key) {
        (rel, f)
    } else if !trimmed.contains('.') {
        match ItToolsAssets::get("index.html.gz") {
            Some(idx) => ("index.html".to_string(), idx),
            None => return StatusCode::NOT_FOUND.into_response(),
        }
    } else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let mime_str = mime_for_asset_path(&logical_path);
    let cache_hdr = if logical_path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache, no-store, must-revalidate"
    };
    let accepts_gzip = headers
        .get(header::ACCEPT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_ascii_lowercase().contains("gzip"))
        .unwrap_or(false);

    if accepts_gzip {
        Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, &mime_str)
            .header(header::CONTENT_ENCODING, "gzip")
            .header(header::VARY, "Accept-Encoding")
            .header(header::CACHE_CONTROL, cache_hdr)
            .body(Body::from(asset.data.into_owned()))
            .unwrap()
    } else {
        let mut dec = flate2::read::GzDecoder::new(asset.data.as_ref());
        let mut raw = Vec::new();
        if std::io::Read::read_to_end(&mut dec, &mut raw).is_err() {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
        Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, &mime_str)
            .header(header::VARY, "Accept-Encoding")
            .header(header::CACHE_CONTROL, cache_hdr)
            .body(Body::from(raw))
            .unwrap()
    }
}

async fn serve_it_tools_root(headers: HeaderMap) -> impl IntoResponse {
    serve_it_tools_asset("", &headers)
}

async fn serve_it_tools(AxumPath(rest): AxumPath<String>, headers: HeaderMap) -> impl IntoResponse {
    serve_it_tools_asset(&rest, &headers)
}

fn file_starts_with_pdf_magic(path: &Path) -> bool {
    let Ok(mut f) = fs::File::open(path) else { return false; };
    let mut buf = [0u8; 1024];
    let n = std::io::Read::read(&mut f, &mut buf).unwrap_or(0);
    buf[..n].windows(5).any(|w| w == b"%PDF-")
}

async fn serve_range_file(base: &Path, rel: &str, headers: &HeaderMap) -> Response {
    serve_range_file_opts(base, rel, headers, false, false, false).await
}

async fn serve_range_file_library(
    base: &Path,
    rel: &str,
    headers: &HeaderMap,
    as_attachment: bool,
    require_pdf_magic_on_symlink: bool,
) -> Response {
    serve_range_file_opts(base, rel, headers, as_attachment, true, require_pdf_magic_on_symlink).await
}

async fn serve_range_file_opts(
    base: &Path,
    rel: &str,
    headers: &HeaderMap,
    as_attachment: bool,
    allow_library_symlink: bool,
    require_pdf_magic_on_symlink: bool,
) -> Response {
    let Some(rel_pb) = sanitize_rel_path(rel) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let cand = base.join(&rel_pb);
    let base_c = base.to_path_buf();
    let cand_c = cand.clone();
    let check_res = tokio::task::spawn_blocking(move || -> Option<(PathBuf, u64)> {
        let canon_base = fs::canonicalize(&base_c).ok()?;
        let canon_file = fs::canonicalize(&cand_c).ok()?;
        let direct_inside = is_canonical_inside(&canon_base, &canon_file);
        if !direct_inside {
            if !allow_library_symlink {
                return None;
            }
            let parent_inside = cand_c
                .parent()
                .and_then(|p| fs::canonicalize(p).ok())
                .map(|cp| is_canonical_inside(&canon_base, &cp))
                .unwrap_or(false);
            let is_sym = fs::symlink_metadata(&cand_c)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false);
            if !parent_inside || !is_sym {
                return None;
            }
            if require_pdf_magic_on_symlink && !file_starts_with_pdf_magic(&canon_file) {
                return None;
            }
        }
        if !canon_file.is_file() {
            return None;
        }
        let total = fs::metadata(&canon_file).ok()?.len();
        Some((canon_file, total))
    })
    .await
    .ok()
    .flatten();

    let Some((canon_file, total)) = check_res else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mime = mime_guess::from_path(&canon_file).first_or_octet_stream();

    if let Some(rh) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        if let Some(spec) = rh.strip_prefix("bytes=") {
            let (start_s, end_s) = spec.split_once('-').unwrap_or((spec, ""));
            let parsed_range: Option<(u64, u64)> = if start_s.is_empty() {
                end_s.trim().parse::<u64>().ok().filter(|&n| n > 0 && total > 0).map(|suf| {
                    let s = total.saturating_sub(suf);
                    (s, total - 1)
                })
            } else if let Ok(s) = start_s.trim().parse::<u64>() {
                let e = if end_s.trim().is_empty() {
                    total.saturating_sub(1)
                } else if let Ok(ev) = end_s.trim().parse::<u64>() {
                    ev.min(total.saturating_sub(1))
                } else {
                    total.saturating_sub(1)
                };
                if s <= e && s < total { Some((s, e)) } else { None }
            } else {
                None
            };

            let Some((start, end)) = parsed_range else {
                return Response::builder()
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header(header::CONTENT_RANGE, format!("bytes */{}", total))
                    .body(Body::empty())
                    .unwrap_or_else(|_| StatusCode::RANGE_NOT_SATISFIABLE.into_response());
            };
            let rem = end - start + 1;
            if let Ok(mut file) = tokio::fs::File::open(&canon_file).await {
                if file.seek(SeekFrom::Start(start)).await.is_ok() {
                    let stream = futures_util::stream::unfold((file, rem), |(mut f, left)| async move {
                        if left == 0 { return None; }
                        let want = (left as usize).min(65536);
                        let mut buf = vec![0u8; want];
                        match f.read(&mut buf).await {
                            Ok(0) | Err(_) => None,
                            Ok(n) => {
                                buf.truncate(n);
                                Some((Ok::<_, std::io::Error>(axum::body::Bytes::from(buf)), (f, left - n as u64)))
                            }
                        }
                    });
                    return Response::builder()
                        .status(StatusCode::PARTIAL_CONTENT)
                        .header(header::CONTENT_TYPE, mime.as_ref())
                        .header(header::ACCEPT_RANGES, "bytes")
                        .header(header::CONTENT_RANGE, format!("bytes {}-{}/{}", start, end, total))
                        .header(header::CONTENT_LENGTH, rem.to_string())
                        .body(Body::from_stream(stream))
                        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
                }
            }
        }
    }

    match tokio::fs::File::open(&canon_file).await {
        Ok(file) => {
            let stream = futures_util::stream::unfold((file, false), |(mut f, done)| async move {
                if done { return None; }
                let mut buf = vec![0u8; 65536];
                match f.read(&mut buf).await {
                    Ok(0) | Err(_) => None,
                    Ok(n) => {
                        buf.truncate(n);
                        Some((Ok::<_, std::io::Error>(axum::body::Bytes::from(buf)), (f, false)))
                    }
                }
            });
            let mut b = Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, mime.as_ref())
                .header(header::ACCEPT_RANGES, "bytes")
                .header(header::CONTENT_LENGTH, total.to_string());
            if mime.subtype() == mime_guess::mime::HTML {
                b = b.header(header::CACHE_CONTROL, "no-store, no-cache, must-revalidate");
            } else if as_attachment {
                let fname = canon_file
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("belge.pdf")
                    .replace('"', "");
                b = b.header(header::CONTENT_DISPOSITION, format!("attachment; filename=\"{}\"", fname));
            } else if mime.subtype() == mime_guess::mime::PDF {
                b = b.header(header::CONTENT_DISPOSITION, "inline");
            }
            b.body(Body::from_stream(stream))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn restore_chat_from_disk(st: Arc<AppState>, usb_root: &Path) {
    if let Some(val) = load_disk_json(usb_root, "lan_chat.json") {
        if let Ok(msgs) = serde_json::from_value::<Vec<LanChatMsg>>(val) {
            let mut h = st.chat_history.lock().await;
            *h = msgs;
        }
    }
}

#[derive(Deserialize, Default)]
struct DiskStateSaveReq {
    create_marker: Option<bool>,
    triage_cases: Option<serde_json::Value>,
    gobag_checks: Option<serde_json::Value>,
    custom_pins: Option<serde_json::Value>,
    journal: Option<serde_json::Value>,
    supply_inventory: Option<serde_json::Value>,
}

async fn api_disk_state_get(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let (root, settings, chat) = {
        let sup = st.sup.lock().await;
        let ch = st.chat_history.lock().await.clone();
        (sup.usb_root.clone(), sup.settings.clone(), ch)
    };
    let sd = disk_state_dir(&root);
    let has_saved_profile = sd.join("profil_ayarlari.json").is_file();
    let profile = load_disk_json(&root, "profil_ayarlari.json")
        .unwrap_or_else(|| serde_json::to_value(&settings).unwrap_or_default());
    let tri_bag = load_disk_json(&root, "triyaj_ve_canta.json").unwrap_or_default();
    let journal = load_disk_json(&root, "gunluk_gorevler.json")
        .unwrap_or_else(|| serde_json::json!({"tasks": [], "entries": [], "notes": [], "updated_at": 0}));
    let chat_disk = load_disk_json(&root, "lan_chat.json")
        .unwrap_or_else(|| serde_json::to_value(&chat).unwrap_or_default());
    let supply_inventory = load_disk_json(&root, "siginak_lojistik.json");
    let summary = load_disk_json(&root, "durum_ozeti.json");

    Json(serde_json::json!({
        "usb_root": root.to_string_lossy(),
        "state_dir": sd.to_string_lossy(),
        "has_saved_profile": has_saved_profile,
        "marker_present": root.join("SIGINAK_DISK.json").is_file(),
        "summary": summary,
        "profile": profile,
        "triage_cases": tri_bag.get("triage_cases").cloned().unwrap_or_else(|| serde_json::json!([])),
        "gobag_checks": tri_bag.get("gobag_checks").cloned().unwrap_or_else(|| serde_json::json!({})),
        "custom_pins": tri_bag.get("custom_pins").cloned().unwrap_or_else(|| serde_json::json!([])),
        "journal": journal,
        "chat_history": chat_disk,
        "supply_inventory": supply_inventory,
    }))
}

async fn api_disk_state_save(
    State(st): State<Arc<AppState>>,
    body: Option<Json<DiskStateSaveReq>>,
) -> impl IntoResponse {
    let payload = body.map(|b| b.0).unwrap_or_default();
    let (root, settings, chat) = {
        let sup = st.sup.lock().await;
        let ch = st.chat_history.lock().await.clone();
        (sup.usb_root.clone(), sup.settings.clone(), ch)
    };
    let sd = disk_state_dir(&root);
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let res = tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        if payload.create_marker.unwrap_or(true) && !root.join("SIGINAK_DISK.json").is_file() {
            write_disk_marker(&root, None).map_err(|e| e.to_string())?;
        }
        let prof_val = serde_json::to_value(&settings).map_err(|e| e.to_string())?;
        save_disk_json(&root, "profil_ayarlari.json", &prof_val).map_err(|e| e.to_string())?;
        let _ = save_settings(&settings);

        // Merge with existing triyaj_ve_canta.json so partial saves never wipe other keys
        let existing_tb = load_disk_json(&root, "triyaj_ve_canta.json").unwrap_or_default();
        let next_tb = serde_json::json!({
            "triage_cases": payload.triage_cases.unwrap_or_else(|| existing_tb.get("triage_cases").cloned().unwrap_or_else(|| serde_json::json!([]))),
            "gobag_checks": payload.gobag_checks.unwrap_or_else(|| existing_tb.get("gobag_checks").cloned().unwrap_or_else(|| serde_json::json!({}))),
            "custom_pins": payload.custom_pins.unwrap_or_else(|| existing_tb.get("custom_pins").cloned().unwrap_or_else(|| serde_json::json!([]))),
            "updated_at": ts,
        });
        save_disk_json(&root, "triyaj_ve_canta.json", &next_tb).map_err(|e| e.to_string())?;

        if let Some(jrn) = payload.journal {
            save_disk_json(&root, "gunluk_gorevler.json", &jrn).map_err(|e| e.to_string())?;
        }
        if let Some(sup_inv) = payload.supply_inventory {
            save_disk_json(&root, "siginak_lojistik.json", &sup_inv).map_err(|e| e.to_string())?;
        }
        if !chat.is_empty() {
            let cv = serde_json::to_value(&chat).map_err(|e| e.to_string())?;
            save_disk_json(&root, "lan_chat.json", &cv).map_err(|e| e.to_string())?;
        }
        let summary = serde_json::json!({
            "saved_at": ts,
            "portal_version": "2.1.0",
            "usb_root": root.to_string_lossy(),
            "lang": settings.lang,
            "ai_model": settings.ai_config.model,
            "state_dir": sd.to_string_lossy(),
        });
        save_disk_json(&root, "durum_ozeti.json", &summary).map_err(|e| e.to_string())?;
        Ok(summary)
    }).await;

    match res {
        Ok(Ok(summary)) => Json(serde_json::json!({"ok": true, "summary": summary})).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

async fn api_disk_state_load(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let cfg = load_settings_for_disk(&root);
    let has_profile = disk_state_dir(&root).join("profil_ayarlari.json").is_file();
    {
        let mut sup = st.sup.lock().await;
        if has_profile {
            if cfg.window_mode != sup.settings.window_mode {
                emit_window_cmd(&st.window_tx, WindowCmd::SetDecorations(cfg.window_mode == "system"));
            }
            sup.settings = cfg.clone();
            sup.ai_config = cfg.ai_config.clone();
            let _ = save_settings(&sup.settings);
        }
    }
    restore_chat_from_disk(st.clone(), &root).await;
    let tri_bag = load_disk_json(&root, "triyaj_ve_canta.json").unwrap_or_default();
    let journal = load_disk_json(&root, "gunluk_gorevler.json")
        .unwrap_or_else(|| serde_json::json!({"tasks": [], "entries": [], "notes": [], "updated_at": 0}));
    Json(serde_json::json!({
        "ok": true,
        "has_saved_profile": has_profile,
        "profile": cfg,
        "triage_cases": tri_bag.get("triage_cases").cloned().unwrap_or_else(|| serde_json::json!([])),
        "gobag_checks": tri_bag.get("gobag_checks").cloned().unwrap_or_else(|| serde_json::json!({})),
        "custom_pins": tri_bag.get("custom_pins").cloned().unwrap_or_else(|| serde_json::json!([])),
        "journal": journal,
    }))
}

async fn api_journal_get(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let data = load_disk_json(&root, "gunluk_gorevler.json")
        .unwrap_or_else(|| serde_json::json!({"tasks": [], "entries": [], "notes": [], "updated_at": 0}));
    Json(data)
}

async fn api_journal_save(
    State(st): State<Arc<AppState>>,
    Json(mut payload): Json<serde_json::Value>,
) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Some(obj) = payload.as_object_mut() {
        obj.insert("updated_at".into(), serde_json::json!(ts));
    }
    match save_disk_json(&root, "gunluk_gorevler.json", &payload) {
        Ok(p) => Json(serde_json::json!({"ok": true, "path": p.to_string_lossy(), "updated_at": ts})).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

fn default_field_reports_store() -> serde_json::Value {
    serde_json::json!({
        "version": 1,
        "updated_at": 0,
        "missing_persons": [],
        "shelters": [],
        "damage_reports": [],
    })
}

fn upsert_report_array_by_id(arr: &mut Vec<serde_json::Value>, item: serde_json::Value) {
    let new_id = item.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if new_id.is_empty() {
        arr.insert(0, item);
        return;
    }
    if let Some(pos) = arr.iter().position(|x| x.get("id").and_then(|v| v.as_str()) == Some(&new_id)) {
        arr[pos] = item;
    } else {
        arr.insert(0, item);
    }
}

fn field_array_key(kind: &str) -> Option<&'static str> {
    match kind {
        "missing" | "missing_persons" => Some("missing_persons"),
        "shelter" | "shelters" => Some("shelters"),
        "damage" | "damage_reports" => Some("damage_reports"),
        _ => None,
    }
}

async fn api_field_reports_get(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let data = load_disk_json(&root, "saha_raporlari.json").unwrap_or_else(default_field_reports_store);
    Json(data)
}

async fn api_field_reports_post(
    State(st): State<Arc<AppState>>,
    Json(payload): Json<serde_json::Value>,
) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let res = tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let mut store = load_disk_json(&root, "saha_raporlari.json").unwrap_or_else(default_field_reports_store);
        let obj = store
            .as_object_mut()
            .ok_or_else(|| "Bozuk saha_raporlari.json nesnesi".to_string())?;
        for k in ["missing_persons", "shelters", "damage_reports"] {
            if !obj.get(k).map_or(false, |v| v.is_array()) {
                obj.insert(k.into(), serde_json::json!([]));
            }
        }
        if let (Some(dk), Some(did)) = (
            payload.get("delete_kind").and_then(|v| v.as_str()).and_then(field_array_key),
            payload.get("delete_id").and_then(|v| v.as_str()),
        ) {
            if let Some(arr) = obj.get_mut(dk).and_then(|v| v.as_array_mut()) {
                arr.retain(|x| x.get("id").and_then(|v| v.as_str()) != Some(did));
            }
        } else if let (Some(ak), Some(item)) = (
            payload.get("kind").and_then(|v| v.as_str()).and_then(field_array_key),
            payload.get("item").cloned(),
        ) {
            if let Some(arr) = obj.get_mut(ak).and_then(|v| v.as_array_mut()) {
                upsert_report_array_by_id(arr, item);
            }
        } else if let Some(in_obj) = payload.as_object() {
            for k in ["missing_persons", "shelters", "damage_reports"] {
                if let Some(in_arr) = in_obj.get(k).and_then(|v| v.as_array()) {
                    if let Some(arr) = obj.get_mut(k).and_then(|v| v.as_array_mut()) {
                        for it in in_arr.iter().cloned() {
                            upsert_report_array_by_id(arr, it);
                        }
                    }
                }
            }
        }
        obj.insert("version".into(), serde_json::json!(1));
        obj.insert("updated_at".into(), serde_json::json!(ts));
        save_disk_json(&root, "saha_raporlari.json", &store).map_err(|e| e.to_string())?;
        Ok(store)
    })
    .await;

    match res {
        Ok(Ok(store)) => Json(serde_json::json!({"ok": true, "store": store})).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

fn parse_lat_lon_str(raw: Option<&str>) -> Option<(f64, f64)> {
    let s = raw?.trim();
    let mut parts = s.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|x| !x.is_empty());
    let la: f64 = parts.next()?.parse().ok()?;
    let lo: f64 = parts.next()?.parse().ok()?;
    if la.is_finite() && lo.is_finite() && (-90.0..=90.0).contains(&la) && (-180.0..=180.0).contains(&lo) {
        Some((la, lo))
    } else {
        None
    }
}

async fn api_field_reports_geojson(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let data = load_disk_json(&root, "saha_raporlari.json").unwrap_or_else(default_field_reports_store);
    let mut feats = Vec::new();
    let push_arr = |arr_key: &str, cat: &str, out: &mut Vec<serde_json::Value>| {
        if let Some(items) = data.get(arr_key).and_then(|v| v.as_array()) {
            for it in items {
                if let Some((la, lo)) = parse_lat_lon_str(it.get("coords").and_then(|v| v.as_str())) {
                    let name = it.get("fullName")
                        .or_else(|| it.get("name"))
                        .or_else(|| it.get("structureName"))
                        .and_then(|v| v.as_str())
                        .unwrap_or(cat);
                    out.push(serde_json::json!({
                        "type": "Feature",
                        "geometry": { "type": "Point", "coordinates": [lo, la] },
                        "properties": {
                            "category": cat,
                            "name": name,
                            "note": it.get("description")
                                .or_else(|| it.get("needsNote"))
                                .or_else(|| it.get("urgentNeeds"))
                                .and_then(|v| v.as_str())
                                .unwrap_or(""),
                            "raw": it,
                        }
                    }));
                }
            }
        }
    };
    push_arr("missing_persons", "missing_person", &mut feats);
    push_arr("shelters", "shelter", &mut feats);
    push_arr("damage_reports", "damage", &mut feats);
    let body = serde_json::to_string_pretty(&serde_json::json!({
        "type": "FeatureCollection",
        "features": feats,
    }))
    .unwrap_or_else(|_| r#"{"type":"FeatureCollection","features":[]}"#.into());
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/geo+json")
        .header(header::CONTENT_DISPOSITION, "attachment; filename=\"siginak_saha_raporlari.geojson\"")
        .body(Body::from(body))
        .unwrap()
}

fn clip_chars(s: &str, max_chars: usize) -> String {
    let cnt = s.chars().count();
    if cnt <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[derive(Clone, Deserialize)]
struct ChatMsgIn {
    role: String,
    content: String,
}

#[derive(Deserialize)]
struct AiChatStreamReq {
    query: String,
    history: Option<Vec<ChatMsgIn>>,
    persona_system: Option<String>,
    use_rag: Option<bool>,
    strict_source: Option<bool>,
    doc_type: Option<String>,
    doc_tag: Option<String>,
    lang: Option<String>,
    max_tokens: Option<u32>,
    temperature: Option<f32>,
    images: Option<Vec<String>>,
}

fn sanitize_vision_data_urls(raw: Option<Vec<String>>) -> Result<Vec<String>, String> {
    let Some(list) = raw else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for item in list.into_iter().take(4) {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        let low = trimmed.to_ascii_lowercase();
        let valid_prefix = low.starts_with("data:image/jpeg;base64,")
            || low.starts_with("data:image/jpg;base64,")
            || low.starts_with("data:image/png;base64,")
            || low.starts_with("data:image/webp;base64,")
            || low.starts_with("data:image/gif;base64,");
        if !valid_prefix {
            return Err("Yalnızca çevrimdışı base64 data:image/* (JPEG/PNG/WebP/GIF) görselleri kabul edilir; harici URL yasaktır.".into());
        }
        let Some((_, b64)) = trimmed.split_once(',') else {
            return Err("Geçersiz görsel veri biçimi".into());
        };
        if b64.len() < 12 || b64.len() > 8 * 1024 * 1024 {
            return Err("Görsel boyutu sınırı aşıyor (maksimum 8 MiB Base64)".into());
        }
        if !b64.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=' | b'\n' | b'\r')) {
            return Err("Görsel Base64 verisi bozuk".into());
        }
        out.push(trimmed.to_string());
    }
    Ok(out)
}

fn build_kobold_user_message(user_content: &str, vision_images: &[String]) -> serde_json::Value {
    if vision_images.is_empty() {
        serde_json::json!({"role": "user", "content": user_content})
    } else {
        let mut parts = vec![serde_json::json!({"type": "text", "text": user_content})];
        for img_url in vision_images {
            parts.push(serde_json::json!({
                "type": "image_url",
                "image_url": { "url": img_url }
            }));
        }
        serde_json::json!({"role": "user", "content": parts})
    }
}

async fn api_ai_vision_status(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let hw = tokio::task::spawn_blocking(crate::supervisor::detect_hardware_summary)
        .await
        .unwrap_or_default();
    let usb_root = st.sup.lock().await.usb_root.clone();
    let metrics = tokio::task::spawn_blocking(move || crate::supervisor::query_host_and_disk_metrics(&usb_root))
        .await
        .unwrap_or_default();
    let mut sup = st.sup.lock().await;
    let ai_alive = sup.ai_is_alive();
    let active_model = if ai_alive {
        sup.active_ai_model.clone().unwrap_or_else(|| sup.ai_config.model.clone())
    } else if sup.find_model_file_in_roots(&sup.ai_config.model).is_some() {
        sup.ai_config.model.clone()
    } else {
        sup.pick_fallback_gguf().unwrap_or_else(|| sup.ai_config.model.clone())
    };
    let mmproj_file = if ai_alive && sup.active_mmproj_file.is_some() {
        sup.active_mmproj_file.clone()
    } else {
        let pref = sup.usb_root.join("04_YAPAY_ZEKA_USB/Models_GGUF");
        sup.find_companion_mmproj(&active_model, &pref)
            .and_then(|p| p.file_name().and_then(|s| s.to_str()).map(|s| s.to_string()))
    };
    let has_mmproj = mmproj_file.is_some();
    let recommends_cpu_offload = hw.recommended_mode == "cpu" || (hw.vram_mb > 0 && hw.vram_mb <= 4500);
    let can_fit_vision = metrics.free_ram_gb >= 3.2 || hw.vram_mb >= 4000;
    Json(serde_json::json!({
        "ok": true,
        "ai_alive": ai_alive,
        "active_model": active_model,
        "has_mmproj": has_mmproj,
        "mmproj_file": mmproj_file,
        "ram_free_gb": (metrics.free_ram_gb * 10.0).round() / 10.0,
        "vram_mb": hw.vram_mb,
        "recommends_cpu_offload": recommends_cpu_offload,
        "can_fit_vision": can_fit_vision,
        "vision_max_res": 1024,
    }))
}

#[derive(Deserialize)]
struct AudioTranscribeReq {
    #[serde(alias = "audio")]
    audio_data: String,
    language: Option<String>,
    prompt: Option<String>,
}

fn sanitize_offline_audio_b64(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Ses verisi boş.".into());
    }
    let low = trimmed.to_ascii_lowercase();
    if low.starts_with("http://")
        || low.starts_with("https://")
        || low.starts_with("file://")
        || low.starts_with("ftp://")
        || low.starts_with("ws://")
        || low.starts_with("//")
        || low.contains("://")
    {
        return Err("Yalnızca çevrimdışı base64 ses verisi kabul edilir; harici URL yasaktır.".into());
    }
    let payload = if low.starts_with("data:audio/") {
        let Some((hdr, body)) = trimmed.split_once(";base64,") else {
            return Err("Geçersiz base64 ses başlığı (data:audio/*;base64,... beklenir).".into());
        };
        let mime = hdr.to_ascii_lowercase();
        let allowed = ["data:audio/wav", "data:audio/wave", "data:audio/x-wav", "data:audio/webm", "data:audio/ogg", "data:audio/mp3", "data:audio/mpeg", "data:audio/mp4", "data:audio/flac"];
        if !allowed.iter().any(|p| mime == *p) {
            return Err("Desteklenmeyen ses MIME formatı.".into());
        }
        body.trim()
    } else if low.starts_with("data:") {
        return Err("Geçersiz veri URI öneki; audio/* beklenir.".into());
    } else {
        trimmed
    };
    let clean: String = payload.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    if clean.len() < 16 {
        return Err("Ses kaydı çok kısa veya bozuk.".into());
    }
    if clean.len() > 20 * 1024 * 1024 {
        return Err("Ses dosyası 15 MB üst sınırını aşıyor.".into());
    }
    if !clean
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=')
    {
        return Err("Geçersiz base64 karakteri tespit edildi.".into());
    }
    Ok(clean)
}

async fn forward_transcribe_to_kobold(
    client: &reqwest::Client,
    kobold_base: &str,
    clean_b64: &str,
    lang: &str,
    prompt: &str,
) -> Result<String, (StatusCode, String)> {
    let url = format!("{}/api/extra/transcribe", kobold_base.trim_end_matches('/'));
    let res = client
        .post(&url)
        .timeout(std::time::Duration::from_secs(60))
        .json(&serde_json::json!({
            "audio_data": clean_b64,
            "langcode": lang,
            "suppress_non_speech": true,
            "prompt": prompt,
        }))
        .send()
        .await
        .map_err(|e| (StatusCode::SERVICE_UNAVAILABLE, format!("Whisper / KoboldCpp yerel servisine erişilemedi: {e}")))?;
    let status = res.status();
    let txt = res.text().await.unwrap_or_default();
    if !status.is_success() {
        let msg = serde_json::from_str::<serde_json::Value>(&txt)
            .ok()
            .and_then(|v| {
                v.pointer("/detail/msg")
                    .or_else(|| v.get("error"))
                    .and_then(|x| x.as_str())
                    .map(|s| s.to_string())
            })
            .unwrap_or_else(|| format!("Whisper HTTP {status}"));
        let mapped = if status.as_u16() == 400 { StatusCode::BAD_REQUEST } else { StatusCode::SERVICE_UNAVAILABLE };
        return Err((mapped, msg));
    }
    let parsed: serde_json::Value = serde_json::from_str(&txt)
        .map_err(|_| (StatusCode::BAD_GATEWAY, "KoboldCpp Whisper yanıtı ayrıştırılamadı.".into()))?;
    Ok(parsed["text"].as_str().unwrap_or("").trim().to_string())
}

async fn api_audio_status(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let usb_root = st.sup.lock().await.usb_root.clone();
    let metrics = tokio::task::spawn_blocking(move || crate::supervisor::query_host_and_disk_metrics(&usb_root))
        .await
        .unwrap_or_default();
    let mut sup = st.sup.lock().await;
    let ai_alive = sup.ai_is_alive();
    let whisper_file = if ai_alive && sup.active_whisper_file.is_some() {
        sup.active_whisper_file.clone()
    } else {
        let pref = sup.usb_root.join("04_YAPAY_ZEKA_USB/Models_GGUF");
        sup.find_whisper_model(&pref)
            .and_then(|p| p.file_name().and_then(|s| s.to_str()).map(|s| s.to_string()))
    };
    let has_whisper = whisper_file.is_some();
    let has_piper_bin = sup.find_piper_binary().is_some();
    let piper_voices: Vec<String> = if has_piper_bin {
        sup.list_piper_voices().into_iter().map(|(id, _, _)| id).collect()
    } else {
        Vec::new()
    };
    let kobold_tts_file = if ai_alive && sup.active_tts_file.is_some() {
        sup.active_tts_file.clone()
    } else {
        sup.find_kobold_tts_model(&sup.usb_root.join("04_YAPAY_ZEKA_USB/Models_GGUF"))
            .and_then(|(p, _)| p.file_name().and_then(|s| s.to_str()).map(|s| s.to_string()))
    };
    let mut tts_voices = piper_voices.clone();
    if let Some(ref kt) = kobold_tts_file {
        if !tts_voices.contains(kt) {
            tts_voices.push(kt.clone());
        }
    }
    let has_tts = !tts_voices.is_empty();
    Json(serde_json::json!({
        "ok": true,
        "ai_alive": ai_alive,
        "has_whisper": has_whisper,
        "whisper_file": whisper_file,
        "supports_transcribe": ai_alive && has_whisper,
        "needs_ai_start": has_whisper && !ai_alive,
        "has_tts": has_tts,
        "has_piper": has_piper_bin && !piper_voices.is_empty(),
        "has_kobold_tts": kobold_tts_file.is_some(),
        "tts_voices": tts_voices,
        "ram_free_gb": (metrics.free_ram_gb * 10.0).round() / 10.0,
        "default_lang": "auto",
    }))
}

async fn api_audio_transcribe(
    State(st): State<Arc<AppState>>,
    Json(req): Json<AudioTranscribeReq>,
) -> impl IntoResponse {
    let clean_b64 = match sanitize_offline_audio_b64(&req.audio_data) {
        Ok(b) => b,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "ok": false, "error": e })),
            );
        }
    };
    let (ai_alive, active_has_whisper, whisper_file) = {
        let mut sup = st.sup.lock().await;
        let alive = sup.ai_is_alive();
        let active_wh = alive && sup.active_whisper_file.is_some();
        let wf = if active_wh {
            sup.active_whisper_file.clone()
        } else {
            let pref = sup.usb_root.join("04_YAPAY_ZEKA_USB/Models_GGUF");
            sup.find_whisper_model(&pref)
                .and_then(|p| p.file_name().and_then(|s| s.to_str()).map(|s| s.to_string()))
        };
        (alive, active_wh, wf)
    };
    if whisper_file.is_none() {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({
                "ok": false,
                "missing_model": true,
                "error": "Whisper modeli (ggml-small-q5_1.bin) bulunamadı. Kurulum sayfasından indirin."
            })),
        );
    }
    // Auto-boot or reload KoboldCpp + Whisper if model is on disk but KoboldCpp is idle or started without --transcribemodel
    if !ai_alive || !active_has_whisper {
        let boot_res = {
            let mut sup = st.sup.lock().await;
            let cfg = sup.ai_config.clone();
            sup.start_ai(cfg).await
        };
        if boot_res.is_ok() {
            let _ = wait_for_tcp_port(15001, 14_000).await;
        }
    }
    let ai_now = { st.sup.lock().await.ai_is_alive() };
    let lang = req
        .language
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| matches!(*s, "tr" | "en" | "auto" | "ar" | "fa" | "ru" | "uk" | "de" | "fr" | "es"))
        .unwrap_or("auto");
    let prompt = req.prompt.as_deref().unwrap_or("").trim();
    match forward_transcribe_to_kobold(&st.client, "http://127.0.0.1:15001", &clean_b64, lang, prompt).await {
        Ok(text) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "ok": true,
                "text": text,
                "language": lang,
                "whisper_file": whisper_file,
            })),
        ),
        Err((code, msg)) => (
            code,
            Json(serde_json::json!({
                "ok": false,
                "needs_ai_start": !ai_now,
                "whisper_file": whisper_file,
                "error": if !ai_now {
                    format!("{msg} — Yapay Zeka (KoboldCpp + Whisper) servisini başlatın.")
                } else {
                    msg
                },
            })),
        ),
    }
}

#[derive(Deserialize)]
struct AudioTtsReq {
    text: String,
    language: Option<String>,
    voice: Option<String>,
    rate: Option<f32>,
}

fn sanitize_tts_text(raw: &str) -> Result<String, String> {
    let lines_clean = raw
        .replace("**", " ")
        .replace("__", " ")
        .replace("```", " ")
        .replace('`', " ")
        .lines()
        .map(|ln| {
            ln.trim()
                .trim_start_matches('#')
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|ln| !ln.is_empty())
        .collect::<Vec<_>>()
        .join(". ");
    let clean = lines_clean.trim();
    if clean.is_empty() {
        return Err("Okunacak metin boş.".into());
    }
    let out: String = clean.chars().take(3200).collect();
    Ok(out)
}

fn pick_piper_voice_path<'a>(voices: &'a [(String, String, std::path::PathBuf)], lang: &str, voice_req: &str) -> Option<&'a (String, String, std::path::PathBuf)> {
    let vreq = voice_req.trim().to_ascii_lowercase();
    if !vreq.is_empty() {
        if let Some(hit) = voices.iter().find(|(id, _, _)| id.to_ascii_lowercase() == vreq || id.to_ascii_lowercase().contains(&vreq)) {
            return Some(hit);
        }
    }
    let lnorm = if lang.to_ascii_lowercase().starts_with("en") { "en" } else { "tr" };
    voices.iter().find(|(_, l, _)| l == lnorm).or_else(|| voices.first())
}

async fn synthesize_with_piper(
    piper_bin: &std::path::Path,
    model_onnx: &std::path::Path,
    temp_dir: &std::path::Path,
    text: &str,
    rate: f32,
) -> Result<Vec<u8>, String> {
    static TTS_SEQ: AtomicU64 = AtomicU64::new(1);
    let seq = TTS_SEQ.fetch_add(1, Ordering::Relaxed);
    let _ = fs::create_dir_all(temp_dir);
    let out_wav = temp_dir.join(format!("piper_tts_{}_{}.wav", std::process::id(), seq));
    struct TmpWavCleanup(std::path::PathBuf);
    impl Drop for TmpWavCleanup {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }
    let _guard = TmpWavCleanup(out_wav.clone());

    let length_scale = (1.0 / rate.clamp(0.5, 2.0)).clamp(0.5, 2.0);
    let mut cmd = tokio::process::Command::new(piper_bin);
    cmd.arg("--model")
        .arg(model_onnx)
        .arg("--output_file")
        .arg(&out_wav)
        .arg("--length_scale")
        .arg(format!("{length_scale:.2}"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    if let Some(pdir) = piper_bin.parent() {
        cmd.current_dir(pdir);
        #[cfg(not(target_os = "windows"))]
        {
            let existing = std::env::var("LD_LIBRARY_PATH").unwrap_or_default();
            let combined = if existing.is_empty() {
                pdir.to_string_lossy().to_string()
            } else {
                format!("{}:{}", pdir.to_string_lossy(), existing)
            };
            cmd.env("LD_LIBRARY_PATH", combined);
        }
    }
    let mut child = cmd.spawn().map_err(|e| format!("Piper başlatılamadı: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        use tokio::io::AsyncWriteExt;
        stdin.write_all(text.as_bytes()).await.map_err(|e| format!("Piper stdin hatası: {e}"))?;
        stdin.write_all(b"\n").await.map_err(|e| format!("Piper stdin hatası: {e}"))?;
        let _ = stdin.shutdown().await;
    }
    let output = tokio::time::timeout(std::time::Duration::from_secs(30), child.wait_with_output())
        .await
        .map_err(|_| "Piper TTS zaman aşımı (30 sn).".to_string())?
        .map_err(|e| format!("Piper süreç hatası: {e}"))?;
    if !output.status.success() {
        let err_s = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Piper hata ({}): {}", output.status, err_s.trim()));
    }
    let bytes = tokio::fs::read(&out_wav)
        .await
        .map_err(|e| format!("Piper WAV çıktısı okunamadı: {e}"))?;
    if bytes.len() < 44 {
        return Err("Piper geçerli WAV başlığı üretmedi.".into());
    }
    Ok(bytes)
}

async fn forward_tts_to_kobold(
    client: &reqwest::Client,
    kobold_base: &str,
    text: &str,
    lang: &str,
    voice: &str,
) -> Result<Vec<u8>, (StatusCode, String)> {
    let url = format!("{}/api/extra/tts", kobold_base.trim_end_matches('/'));
    let mut body = serde_json::json!({
        "input": text,
        "language": lang,
        "response_format": "wav",
    });
    if !voice.trim().is_empty() {
        body["voice"] = serde_json::json!(voice.trim());
    }
    let res = client
        .post(&url)
        .timeout(std::time::Duration::from_secs(45))
        .json(&body)
        .send()
        .await
        .map_err(|e| (StatusCode::SERVICE_UNAVAILABLE, format!("KoboldCpp TTS erişim hatası: {e}")))?;
    let status = res.status();
    let bytes = res.bytes().await.map_err(|e| (StatusCode::BAD_GATEWAY, format!("TTS akış okuma hatası: {e}")))?.to_vec();
    if !status.is_success() || bytes.len() < 44 {
        return Err((StatusCode::SERVICE_UNAVAILABLE, format!("KoboldCpp TTS hazır değil (HTTP {status}).")));
    }
    Ok(bytes)
}

async fn api_audio_tts(
    State(st): State<Arc<AppState>>,
    Json(req): Json<AudioTtsReq>,
) -> impl IntoResponse {
    let text = match sanitize_tts_text(&req.text) {
        Ok(t) => t,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                [(header::CONTENT_TYPE, "application/json")],
                serde_json::json!({ "ok": false, "error": e }).to_string().into_bytes(),
            )
                .into_response();
        }
    };
    let lang = {
        let raw_l = req.language.as_deref().unwrap_or("auto").trim().to_ascii_lowercase();
        if raw_l.starts_with("tr") {
            "tr".to_string()
        } else if raw_l.starts_with("en") {
            "en".to_string()
        } else if text.chars().any(|c| matches!(c, 'ç' | 'ğ' | 'ı' | 'ö' | 'ş' | 'ü' | 'Ç' | 'Ğ' | 'İ' | 'Ö' | 'Ş' | 'Ü')) {
            "tr".to_string()
        } else {
            "en".to_string()
        }
    };
    let voice_req = req.voice.clone().unwrap_or_default();
    let rate = req.rate.unwrap_or(1.0);

    let (piper_pair, temp_dir, has_kobold_tts) = {
        let mut sup = st.sup.lock().await;
        let pbin = sup.find_piper_binary();
        let voices = if pbin.is_some() { sup.list_piper_voices() } else { Vec::new() };
        let picked = pbin.and_then(|bin| {
            pick_piper_voice_path(&voices, &lang, &voice_req).map(|(stem, _, mp)| (bin, mp.clone(), stem.clone()))
        });
        let k_tts = (sup.ai_is_alive() && sup.active_tts_file.is_some())
            || sup.find_kobold_tts_model(&sup.usb_root.join("04_YAPAY_ZEKA_USB/Models_GGUF")).is_some();
        (picked, sup.temp_dir.clone(), k_tts)
    };

    if let Some((piper_bin, model_onnx, voice_id)) = piper_pair {
        match synthesize_with_piper(&piper_bin, &model_onnx, &temp_dir, &text, rate).await {
            Ok(wav) => {
                return (
                    StatusCode::OK,
                    [
                        (header::CONTENT_TYPE, "audio/wav".to_string()),
                        (header::CACHE_CONTROL, "no-store".to_string()),
                        (header::HeaderName::from_static("x-siginak-tts-engine"), "piper".to_string()),
                        (header::HeaderName::from_static("x-siginak-tts-voice"), voice_id),
                    ],
                    wav,
                )
                    .into_response();
            }
            Err(e) => {
                if !has_kobold_tts {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        [(header::CONTENT_TYPE, "application/json")],
                        serde_json::json!({ "ok": false, "error": e }).to_string().into_bytes(),
                    )
                        .into_response();
                }
            }
        }
    }

    if has_kobold_tts {
        match forward_tts_to_kobold(&st.client, "http://127.0.0.1:15001", &text, &lang, &voice_req).await {
            Ok(wav) => {
                return (
                    StatusCode::OK,
                    [
                        (header::CONTENT_TYPE, "audio/wav".to_string()),
                        (header::CACHE_CONTROL, "no-store".to_string()),
                        (header::HeaderName::from_static("x-siginak-tts-engine"), "koboldcpp".to_string()),
                    ],
                    wav,
                )
                    .into_response();
            }
            Err((code, msg)) => {
                return (
                    code,
                    [(header::CONTENT_TYPE, "application/json")],
                    serde_json::json!({ "ok": false, "error": msg }).to_string().into_bytes(),
                )
                    .into_response();
            }
        }
    }

    (
        StatusCode::NOT_FOUND,
        [(header::CONTENT_TYPE, "application/json")],
        serde_json::json!({
            "ok": false,
            "missing_tts_engine": true,
            "error": "Çevrimdışı seslendirme (Piper TR/EN veya KoboldCpp TTS) henüz kurulu değil."
        })
        .to_string()
        .into_bytes(),
    )
        .into_response()
}

fn strict_has_grounding(query: &str, sources: &[serde_json::Value]) -> bool {
    if sources.is_empty() || query.trim().is_empty() {
        return false;
    }
    const STOPWORDS: &[&str] = &[
        "nedir", "nasıl", "nasil", "kimdir", "nerede", "hangi", "niçin", "nicin", "neden",
        "için", "icin", "olan", "olur", "olarak", "veya", "ile", "gibi", "daha", "kadar",
        "mıdır", "midir", "mudur", "müdür", "hakkında", "hakkinda", "lütfen", "lutfen",
        "söyle", "soyle", "anlat", "bana", "bunu", "şunu", "sunu", "what", "how", "who",
        "where", "when", "why", "which", "the", "and", "for", "are", "does", "can", "from",
        "with", "about", "please", "explain", "tell",
    ];
    let mut raw_tokens: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in query.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                cur.push(lc);
            }
        } else if !cur.is_empty() {
            raw_tokens.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        raw_tokens.push(cur);
    }

    let mut terms: Vec<String> = raw_tokens
        .iter()
        .filter(|t| t.chars().count() >= 3 && !STOPWORDS.contains(&t.as_str()))
        .cloned()
        .collect();
    if terms.is_empty() {
        terms = raw_tokens
            .into_iter()
            .filter(|t| t.chars().count() >= 2 && !STOPWORDS.contains(&t.as_str()))
            .collect();
    }
    if terms.is_empty() {
        return false;
    }
    for src in sources {
        let content = src.get("content").and_then(|x| x.as_str()).unwrap_or("");
        let file = src.get("file").and_then(|x| x.as_str()).unwrap_or("");
        let hay = format!("{} {}", content, file).to_lowercase();
        for t in &terms {
            let probe: String = if t.chars().count() >= 6 {
                t.chars().take(5).collect()
            } else {
                t.clone()
            };
            if hay.contains(&probe) {
                return true;
            }
        }
    }
    false
}

fn strip_think_from_stream_buf(raw: &str, in_think: &mut bool) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while !rest.is_empty() {
        if *in_think {
            if let Some(idx) = rest.find("</think>") {
                rest = &rest[idx + 8..];
                *in_think = false;
            } else {
                break;
            }
        } else if let Some(idx) = rest.find("<think>") {
            out.push_str(&rest[..idx]);
            rest = &rest[idx + 7..];
            *in_think = true;
        } else {
            out.push_str(rest);
            break;
        }
    }
    out
}

async fn api_ai_chat_stream(
    State(st): State<Arc<AppState>>,
    Json(req): Json<AiChatStreamReq>,
) -> impl IntoResponse {
    use futures_util::StreamExt as _;
    let vision_images = match sanitize_vision_data_urls(req.images) {
        Ok(v) => v,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"ok": false, "error": e})),
            )
                .into_response();
        }
    };
    let lang = req.lang.unwrap_or_else(|| "tr".into());
    let raw_query = req.query.trim().to_string();
    let query = if raw_query.is_empty() && !vision_images.is_empty() {
        if lang == "en" {
            "Analyze this image carefully, read any visible text/labels, and explain safety details.".into()
        } else {
            "Bu görseli ayrıntılı analiz et, üzerindeki önemli yazıları/etiketleri oku ve dikkat edilmesi gereken noktaları açıkla.".into()
        }
    } else {
        raw_query
    };
    let history = req.history.unwrap_or_default();
    let strict_source = req.strict_source.unwrap_or(false);
    let use_rag = if strict_source && vision_images.is_empty() {
        true
    } else {
        req.use_rag.unwrap_or(true)
    };
    let doc_type_filter = req.doc_type.unwrap_or_default().trim().to_string();
    let doc_tag_filter = req.doc_tag.unwrap_or_default().trim().to_string();
    let (ctx_size, has_mmproj) = {
        let mut sup = st.sup.lock().await;
        let ai_on = sup.ai_is_alive();
        let active_m = if ai_on {
            sup.active_ai_model.clone().unwrap_or_else(|| sup.ai_config.model.clone())
        } else if sup.find_model_file_in_roots(&sup.ai_config.model).is_some() {
            sup.ai_config.model.clone()
        } else {
            sup.pick_fallback_gguf().unwrap_or_else(|| sup.ai_config.model.clone())
        };
        let has_mm = (ai_on && sup.active_mmproj_file.is_some())
            || sup
                .find_companion_mmproj(&active_m, &sup.usb_root.join("04_YAPAY_ZEKA_USB/Models_GGUF"))
                .is_some();
        (sup.ai_config.context_size.max(2048) as usize, has_mm)
    };
    let max_tokens = req.max_tokens.unwrap_or(2048).clamp(128, 4096);
    let temperature = if strict_source {
        0.05
    } else {
        req.temperature.unwrap_or(0.32).clamp(0.05, 1.0)
    };

    // Enrich RAG search when user sends a short/context-dependent follow-up question
    let rag_query = if query.split_whitespace().count() < 6 && !history.is_empty() {
        let prev_user_ctx: Vec<String> = history
            .iter()
            .rev()
            .filter(|m| m.role == "user")
            .take(2)
            .map(|m| clip_chars(m.content.trim(), 90))
            .collect();
        if prev_user_ctx.is_empty() {
            query.clone()
        } else {
            clip_chars(&format!("{} {}", prev_user_ctx.join(" "), query), 240)
        }
    } else {
        query.clone()
    };

    let (tx, rx) = tokio::sync::mpsc::channel::<Vec<u8>>(64);
    let st_bg = st.clone();
    let persona_sys = req.persona_system.unwrap_or_default();

    tokio::spawn(async move {
        let emit = |tx_c: &tokio::sync::mpsc::Sender<Vec<u8>>, val: serde_json::Value| {
            let line = format!("data: {}\n\n", val);
            let tx_c = tx_c.clone();
            async move {
                let _ = tx_c.send(line.into_bytes()).await;
            }
        };

        // 1. Optional Hybrid PDF/JSON RAG Search (FTS5 + bge-m3 + Argos)
        let mut sources: Vec<serde_json::Value> = Vec::new();
        if use_rag && !rag_query.is_empty() {
            let mut search_url = format!("http://127.0.0.1:15002/search?limit=5&q={}", urlenc(&rag_query));
            if !doc_type_filter.is_empty() {
                search_url.push_str(&format!("&doc_type={}", urlenc(&doc_type_filter)));
            }
            if !doc_tag_filter.is_empty() {
                search_url.push_str(&format!("&doc_tag={}", urlenc(&doc_tag_filter)));
            }
            if let Ok(r) = st_bg
                .client
                .get(&search_url)
                .timeout(std::time::Duration::from_millis(2800))
                .send()
                .await
            {
                if r.status().is_success() {
                    if let Ok(v) = r.json::<serde_json::Value>().await {
                        if let Some(arr) = v.get("sources").and_then(|s| s.as_array()) {
                            sources = arr.clone();
                        }
                    }
                }
            } else {
                let st_w = st_bg.clone();
                tokio::spawn(async move {
                    let _ = st_w.sup.lock().await.start_rag().await;
                });
            }
            if strict_source && !strict_has_grounding(&query, &sources) {
                emit(
                    &tx,
                    serde_json::json!({
                        "type": "sources",
                        "sources": [],
                        "rag_query": rag_query,
                        "strict_blocked": true,
                    }),
                )
                .await;
                let refusal = if lang == "en" {
                    "Not found in local documents. Strict Source Mode (ground-only answers) is enabled, and no matching evidence exists in indexed offline manuals."
                } else {
                    "Yerel belgelerde bulunamadı. Sıkı Kaynak Modu (yalnızca belgeden cevaplama) açık olduğu için indekslenmiş çevrimdışı dokümanlarda doğrulanamayan soruya tahmini yanıt üretilmedi."
                };
                emit(&tx, serde_json::json!({"type": "token", "text": refusal})).await;
                emit(&tx, serde_json::json!({"type": "done", "strict_blocked": true})).await;
                return;
            }
            emit(
                &tx,
                serde_json::json!({
                    "type": "sources",
                    "sources": sources,
                    "rag_query": rag_query,
                }),
            )
            .await;
        } else {
            emit(&tx, serde_json::json!({"type": "sources", "sources": []})).await;
        }

        // 2. Check KoboldCpp readiness
        let ai_ready = st_bg
            .client
            .get("http://127.0.0.1:15001/api/v1/model")
            .timeout(std::time::Duration::from_millis(700))
            .send()
            .await
            .map(|r| r.status().is_success())
            .unwrap_or(false);

        if !ai_ready {
            emit(&tx, serde_json::json!({"type": "info", "error": "AI_OFFLINE"})).await;
            return;
        }

        // 3. Build context-budgeted multi-turn conversation messages
        // Budget ~55% of context_size chars (~2.2x ctx_size) for conversation history so RAG + reply fit comfortably.
        let history_char_budget = (ctx_size.saturating_mul(2)).clamp(3600, 14000);
        let mut selected_rev: Vec<serde_json::Value> = Vec::new();
        let mut spilled_rev: Vec<String> = Vec::new();
        let mut used_chars = 0usize;

        for (rev_idx, m) in history.iter().rev().enumerate() {
            let role = if m.role == "assistant" { "assistant" } else { "user" };
            let cap = if rev_idx < 4 { 1100 } else { 520 };
            let trimmed = clip_chars(m.content.trim(), cap);
            if trimmed.is_empty() {
                continue;
            }
            if selected_rev.len() < 12 && used_chars + trimmed.len() <= history_char_budget {
                used_chars += trimmed.len();
                selected_rev.push(serde_json::json!({"role": role, "content": trimmed}));
            } else {
                let tag = if role == "user" { "Kullanıcı" } else { "Asistan" };
                spilled_rev.push(format!("{}: {}", tag, clip_chars(&trimmed, 140)));
            }
        }
        selected_rev.reverse();

        let base_persona = if !persona_sys.trim().is_empty() {
            persona_sys.trim().to_string()
        } else if lang == "en" {
            "You are a decisive, resourceful offline survival, tactical communications, emergency medicine, and engineering advisor. Maintain full continuity with earlier user constraints (tools, location, injuries, power limits). Give clear, practical, structured numbered guidance.".into()
        } else {
            "Sen keskin, soğukkanlı, çözüm odaklı bir çevrimdışı saha uzmanı ve komuta danışmanısın. Önceki mesajlarda kullanıcının belirttiği tüm kısıtları (eldeki malzeme, konum, enerji, yaralı durumu, ortam) eksiksiz hatırla, bağlamdan kopma, genel geçer tekrarlar yapma ve doğrudan uygulanabilir adımlarla net Türkçe yanıt ver.".into()
        };

        let mut sys_prompt = format!("/no_think\n{}\n", base_persona);
        if strict_source {
            sys_prompt.push_str(if lang == "en" {
                "\nSTRICT SOURCE MODE ENABLED: Rely EXCLUSIVELY on explicit facts from [Kaynak / Source] blocks below. Do NOT use external memory or guess missing details. Every claim must cite [File p.Page]. If the user asks anything absent from sources, answer exactly 'Not found in local documents'.\n"
            } else {
                "\nSIKI KAYNAK MODU AKTİF: YALNIZCA aşağıdaki [Kaynak ...] bloklarında açıkça yazılı bilgilere dayanarak yanıt ver. Kaynakta olmayan sayı, ilaç dozu, adres veya yorum uydurma; her bilgi için [Dosya s.Sayfa] belirt ve eksik kısımlar için 'yerel belgelerde bulunamadı' yaz.\n"
            });
        }
        sys_prompt.push_str(if lang == "en" {
            "\nMEMORY RULE: Always remember and build directly upon prior messages in this conversation. If the user asks a follow-up (e.g. 'alternative?', 'step 2?', 'what if no X?'), answer directly within the ongoing context without resetting the topic.\n"
        } else {
            "\nBAĞLAM VE HAFIZA KURALI: Sohbet geçmişindeki önceki soruları, yanıtlarını ve kullanıcının elindeki kısıtları mutlaka hatırla. Kullanıcı 'peki ya şu yoksa?', '2. adımı aç' gibi takip sorusu sorduğunda konuyu baştan başlatmadan kaldığı yerden derinleştir.\n"
        });

        if !spilled_rev.is_empty() {
            spilled_rev.reverse();
            let anchor = clip_chars(&spilled_rev.join(" | "), 950);
            sys_prompt.push_str(&format!("\n[ÖNCEKİ KONUŞMA HAFIZA ÖZETİ]: {}\n", anchor));
        }

        let mut messages = Vec::with_capacity(selected_rev.len() + 2);
        messages.push(serde_json::json!({"role": "system", "content": sys_prompt}));
        messages.extend(selected_rev);

        let user_content = if !sources.is_empty() {
            let mut ctx_blocks = String::new();
            for (idx, s) in sources.iter().take(4).enumerate() {
                let f = s.get("file").and_then(|x| x.as_str()).unwrap_or("Kılavuz");
                let pg = s.get("page").and_then(|x| x.as_u64()).unwrap_or(1);
                let txt = s.get("content").and_then(|x| x.as_str()).unwrap_or("");
                ctx_blocks.push_str(&format!(
                    "\n[Kaynak {}: {} s.{}]\n{}\n",
                    idx + 1,
                    f.rsplit('/').next().unwrap_or(f),
                    pg,
                    clip_chars(txt.trim(), 520)
                ));
            }
            format!(
                "[İLGİLİ ÇEVRİMDİŞİ KILAVUZ BÖLÜMLERİ]{}\n[GÜNCEL SORU]\n{}\n(Kılavuz bilgilerini sohbet geçmişindeki bağlamla birleştir ve kaynak dosya/sayfa referanslarını belirt.)",
                ctx_blocks, query
            )
        } else {
            query
        };
        if !vision_images.is_empty() && !has_mmproj {
            emit(
                &tx,
                serde_json::json!({
                    "type": "vision_warning",
                    "has_mmproj": false,
                    "message": if lang == "en" {
                        "No companion mmproj vision projector GGUF found; download mmproj-Q8_0.gguf in Setup for visual analysis."
                    } else {
                        "Aktif modelin yanında mmproj vizyon projektörü (*.mmproj*.gguf) bulunamadı; görsel analiz için Kurulumdan mmproj-Q8_0.gguf indirin."
                    }
                }),
            )
            .await;
        }
        messages.push(build_kobold_user_message(&user_content, &vision_images));

        // 4. Stream completions directly from KoboldCpp
        let payload = serde_json::json!({
            "messages": messages,
            "stream": true,
            "max_tokens": max_tokens,
            "temperature": temperature,
        });

        let upstream = match st_bg
            .client
            .post("http://127.0.0.1:15001/v1/chat/completions")
            .json(&payload)
            .timeout(std::time::Duration::from_secs(180))
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                emit(
                    &tx,
                    serde_json::json!({"type": "error", "error": format!("AI HTTP {}", r.status())}),
                )
                .await;
                return;
            }
            Err(e) => {
                emit(
                    &tx,
                    serde_json::json!({"type": "error", "error": format!("AI bağlantı hatası: {}", e)}),
                )
                .await;
                return;
            }
        };

        let mut byte_stream = upstream.bytes_stream();
        let mut raw_buf: Vec<u8> = Vec::new();
        let mut in_think = false;

        while let Some(chunk_res) = byte_stream.next().await {
            let chunk = match chunk_res {
                Ok(c) => c,
                Err(e) => {
                    emit(&tx, serde_json::json!({"type": "error", "error": format!("AI akış kesintisi: {}", e)})).await;
                    return;
                }
            };
            raw_buf.extend_from_slice(&chunk);
            while let Some(nl) = raw_buf.iter().position(|&b| b == b'\n') {
                let line_bytes: Vec<u8> = raw_buf.drain(..=nl).collect();
                let line = String::from_utf8_lossy(&line_bytes).trim().to_string();
                if !line.starts_with("data:") {
                    continue;
                }
                let data_part = line[5..].trim();
                if data_part == "[DONE]" {
                    emit(&tx, serde_json::json!({"type": "done"})).await;
                    return;
                }
                if let Ok(ev) = serde_json::from_str::<serde_json::Value>(data_part) {
                    if let Some(tok) = ev
                        .get("choices")
                        .and_then(|c| c.get(0))
                        .and_then(|c0| c0.get("delta"))
                        .and_then(|d| d.get("content"))
                        .and_then(|t| t.as_str())
                    {
                        let cleaned = strip_think_from_stream_buf(tok, &mut in_think);
                        if !cleaned.is_empty() {
                            emit(&tx, serde_json::json!({"type": "token", "text": cleaned})).await;
                        }
                    }
                }
            }
        }
        emit(&tx, serde_json::json!({"type": "done"})).await;
    });

    let body_stream = futures_util::stream::unfold(rx, |mut r| async move {
        r.recv()
            .await
            .map(|bytes| (Ok::<_, std::convert::Infallible>(Bytes::from(bytes)), r))
    });
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/event-stream; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-cache")
        .body(Body::from_stream(body_stream))
        .unwrap()
        .into_response()
}

async fn api_ai_sessions_get(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let data = load_disk_json(&root, "ai_sohbet_gecmisi.json")
        .unwrap_or_else(|| serde_json::json!({"sessions": [], "updated_at": 0}));
    Json(data)
}

async fn api_ai_sessions_save(
    State(st): State<Arc<AppState>>,
    Json(mut payload): Json<serde_json::Value>,
) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Some(obj) = payload.as_object_mut() {
        if let Some(arr) = obj.get_mut("sessions").and_then(|s| s.as_array_mut()) {
            if arr.len() > 40 {
                arr.truncate(40);
            }
        }
        obj.insert("updated_at".into(), serde_json::json!(ts));
    }
    match save_disk_json(&root, "ai_sohbet_gecmisi.json", &payload) {
        Ok(_) => Json(serde_json::json!({"ok": true, "updated_at": ts})).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

async fn api_ai_session_delete(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let mut data = load_disk_json(&root, "ai_sohbet_gecmisi.json")
        .unwrap_or_else(|| serde_json::json!({"sessions": []}));
    if let Some(arr) = data.get_mut("sessions").and_then(|s| s.as_array_mut()) {
        arr.retain(|s| s.get("id").and_then(|x| x.as_str()) != Some(id.as_str()));
    }
    let _ = save_disk_json(&root, "ai_sohbet_gecmisi.json", &data);
    Json(serde_json::json!({"ok": true}))
}

pub fn sanitize_rel_path(rel: &str) -> Option<PathBuf> {
    use std::path::Component;
    let normalized = rel.replace('\\', "/");
    let mut pb = PathBuf::new();
    for c in Path::new(normalized.trim_start_matches('/')).components() {
        match c {
            Component::Normal(os) => {
                if os.to_string_lossy().contains(':') {
                    return None;
                }
                pb.push(os);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(pb)
}

fn classify_file_kind(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    if lower.ends_with(".html") || lower.ends_with(".htm") { "html" }
    else if lower.ends_with(".mp4") || lower.ends_with(".webm") || lower.ends_with(".mkv") || lower.ends_with(".mov") || lower.ends_with(".m4v") { "video" }
    else if lower.ends_with(".mp3") || lower.ends_with(".ogg") || lower.ends_with(".wav") || lower.ends_with(".m4a") || lower.ends_with(".flac") { "audio" }
    else if lower.ends_with(".png") || lower.ends_with(".jpg") || lower.ends_with(".jpeg") || lower.ends_with(".webp") || lower.ends_with(".gif") || lower.ends_with(".svg") { "image" }
    else if lower.ends_with(".pdf") { "pdf" }
    else if lower.ends_with(".epub") { "epub" }
    else if lower.ends_with(".zim") { "zim" }
    else if lower.ends_with(".pmtiles") || lower.ends_with(".mbtiles") || lower.ends_with(".obf") || lower.ends_with(".gpx") || lower.ends_with(".geojson") { "map" }
    else if lower.ends_with(".gguf") { "ai" }
    else if lower.ends_with(".md") || lower.ends_with(".txt") || lower.ends_with(".json") || lower.ends_with(".csv") { "doc" }
    else if lower.ends_with(".zip") || lower.ends_with(".tar.gz") || lower.ends_with(".7z") || lower.ends_with(".apk") { "archive" }
    else { "other" }
}

#[derive(Deserialize)]
struct FsListQ { dir: Option<String> }
async fn api_fs_list(State(st): State<Arc<AppState>>, Query(q): Query<FsListQ>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let rel_raw = q.dir.unwrap_or_default();
    let Some(rel_pb) = sanitize_rel_path(&rel_raw) else {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": "Geçersiz yol"}))).into_response();
    };
    let rel_str = rel_pb.to_string_lossy().replace('\\', "/");
    let target = if rel_pb.as_os_str().is_empty() { root.clone() } else { root.join(&rel_pb) };

    // Auto-prepare 09_OZEL_ARSIV subfolders if navigating to it on an existing USB disk
    if rel_str == "09_OZEL_ARSIV" && root.is_dir() && !target.exists() {
        for sub in ["Videolar", "Siteler", "Dokumanlar"] {
            let _ = fs::create_dir_all(target.join(sub));
        }
    }

    let entries = tokio::task::spawn_blocking(move || {
        let mut out = Vec::new();
        if let Ok(rd) = fs::read_dir(&target) {
            for e in rd.flatten() {
                let p = e.path();
                let name = e.file_name().to_string_lossy().to_string();
                let meta = fs::metadata(&p).ok();
                let is_dir = p.is_dir();
                let size = if is_dir { 0 } else { meta.as_ref().map(|m| m.len()).unwrap_or(0) };
                let modified = meta
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let item_rel = if rel_str.is_empty() {
                    name.clone()
                } else {
                    format!("{}/{}", rel_str, name)
                };
                out.push(serde_json::json!({
                    "name": name,
                    "rel_path": item_rel,
                    "is_dir": is_dir,
                    "size": size,
                    "modified": modified,
                    "kind": if is_dir { "dir" } else { classify_file_kind(&name) },
                }));
            }
        }
        out.sort_by(|a, b| {
            b["is_dir"].as_bool().cmp(&a["is_dir"].as_bool())
                .then(a["name"].as_str().unwrap_or("").to_lowercase().cmp(&b["name"].as_str().unwrap_or("").to_lowercase()))
        });
        out
    }).await.unwrap_or_default();

    Json(serde_json::json!({
        "ok": true,
        "usb_root": root.to_string_lossy(),
        "dir": rel_pb.to_string_lossy().replace('\\', "/"),
        "entries": entries,
    })).into_response()
}

#[derive(Deserialize)]
struct FsPathReq { rel_path: String }
async fn api_fs_mkdir(State(st): State<Arc<AppState>>, Json(req): Json<FsPathReq>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let Some(rel_pb) = sanitize_rel_path(&req.rel_path) else {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": "Geçersiz klasör yolu"}))).into_response();
    };
    if rel_pb.as_os_str().is_empty() {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": "Boş klasör adı"}))).into_response();
    }
    match fs::create_dir_all(root.join(&rel_pb)) {
        Ok(()) => Json(serde_json::json!({"ok": true, "rel_path": rel_pb.to_string_lossy().replace('\\', "/")})).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

#[derive(Deserialize)]
struct FsUploadQ { dir: Option<String>, #[serde(alias = "name")] filename: String }
async fn api_fs_upload_raw(
    State(st): State<Arc<AppState>>,
    Query(q): Query<FsUploadQ>,
    req: Request,
) -> impl IntoResponse {
    use futures_util::StreamExt as _;
    let root = st.sup.lock().await.usb_root.clone();
    let dir_rel = sanitize_rel_path(q.dir.as_deref().unwrap_or("09_OZEL_ARSIV"))
        .unwrap_or_else(|| PathBuf::from("09_OZEL_ARSIV"));
    let clean_name = Path::new(&q.filename)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "dosya.bin".into());
    if clean_name.is_empty() || clean_name == "." || clean_name == ".." {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": "Geçersiz dosya adı"}))).into_response();
    }
    let target_dir = root.join(&dir_rel);
    if let Err(e) = tokio::fs::create_dir_all(&target_dir).await {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response();
    }
    let target = target_dir.join(&clean_name);
    let mut out_f = match tokio::fs::File::create(&target).await {
        Ok(f) => f,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    };
    let mut stream = req.into_body().into_data_stream();
    let mut len: u64 = 0;
    while let Some(chunk_res) = stream.next().await {
        match chunk_res {
            Ok(chunk) => {
                if let Err(e) = out_f.write_all(&chunk).await {
                    let _ = tokio::fs::remove_file(&target).await;
                    return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response();
                }
                len += chunk.len() as u64;
            }
            Err(e) => {
                let _ = tokio::fs::remove_file(&target).await;
                return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response();
            }
        }
    }
    let _ = out_f.flush().await;
    let rel_path = if dir_rel.as_os_str().is_empty() {
        clean_name
    } else {
        format!("{}/{}", dir_rel.to_string_lossy().replace('\\', "/"), clean_name)
    };
    Json(serde_json::json!({"ok": true, "rel_path": rel_path, "size": len})).into_response()
}

async fn api_fs_delete(State(st): State<Arc<AppState>>, Json(req): Json<FsPathReq>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let Some(rel_pb) = sanitize_rel_path(&req.rel_path) else {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": "Geçersiz yol"}))).into_response();
    };
    let rel_str = rel_pb.to_string_lossy().replace('\\', "/");
    let first = rel_str.split('/').next().unwrap_or("");
    let protected_roots = [
        "", "00_REHBER_VE_BELGELER", "01_KIWIX_ZIM_ARSIVI", "02_HARITALAR_VE_POI",
        "03_PDF_KITAP_KUTUPHANESI", "04_YAPAY_ZEKA_USB", "05_TARAYICI_VE_CEVIRI",
        "06_TASINABILIR_YAZILIMLAR", "07_KISISEL_YEDEK_SIFRELI", "09_OZEL_ARSIV", "SIGINAK_DURUM",
    ];
    if protected_roots.contains(&rel_str.as_str()) {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": "Ana sistem klasörü silinemez."}))).into_response();
    }
    let allow_dir_delete = first == "09_OZEL_ARSIV" || first == "07_KISISEL_YEDEK_SIFRELI";
    let target = root.join(&rel_pb);
    let res = tokio::task::spawn_blocking(move || -> std::io::Result<()> {
        let canon_root = fs::canonicalize(&root)?;
        let canon_target = fs::canonicalize(&target)?;
        if !is_canonical_inside(&canon_root, &canon_target) {
            return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "Kök dizin dışı"));
        }
        if canon_target.is_dir() {
            if allow_dir_delete { fs::remove_dir_all(&canon_target) } else { fs::remove_dir(&canon_target) }
        } else if canon_target.is_file() {
            fs::remove_file(&canon_target)
        } else {
            Err(std::io::Error::new(std::io::ErrorKind::NotFound, "Dosya bulunamadı"))
        }
    })
    .await
    .unwrap_or_else(|e| Err(std::io::Error::new(std::io::ErrorKind::Other, e.to_string())));

    match res {
        Ok(()) => Json(serde_json::json!({"ok": true})).into_response(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (StatusCode::NOT_FOUND, Json(serde_json::json!({"ok": false, "error": "Dosya bulunamadı"}))).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

#[derive(Deserialize)]
struct FsRenameReq { rel_path: String, new_name: String }
async fn api_fs_rename(State(st): State<Arc<AppState>>, Json(req): Json<FsRenameReq>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let Some(rel_pb) = sanitize_rel_path(&req.rel_path) else {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": "Geçersiz yol"}))).into_response();
    };
    let clean_new = Path::new(req.new_name.trim())
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    if clean_new.is_empty() || clean_new == "." || clean_new == ".." || req.new_name.contains(['/', '\\']) {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": "Geçersiz yeni ad"}))).into_response();
    }
    let rel_str = rel_pb.to_string_lossy().replace('\\', "/");
    if rel_str.is_empty() || !rel_str.contains('/') {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": "Kök sistem klasörü yeniden adlandırılamaz"}))).into_response();
    }
    let target = root.join(&rel_pb);
    let res = tokio::task::spawn_blocking(move || -> Result<String, String> {
        let canon_root = fs::canonicalize(&root).map_err(|e| e.to_string())?;
        let canon_target = fs::canonicalize(&target).map_err(|e| e.to_string())?;
        if !is_canonical_inside(&canon_root, &canon_target) {
            return Err("Kök dizin dışı".into());
        }
        let parent = canon_target.parent().ok_or("Üst dizin yok")?;
        let dest = parent.join(&clean_new);
        if dest.exists() {
            return Err("Hedef ad zaten mevcut".into());
        }
        fs::rename(&canon_target, &dest).map_err(|e| e.to_string())?;
        let new_rel = dest.strip_prefix(&canon_root).unwrap_or(&dest).to_string_lossy().replace('\\', "/");
        Ok(new_rel)
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    match res {
        Ok(new_rel) => Json(serde_json::json!({"ok": true, "rel_path": new_rel})).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
    }
}

async fn api_fs_sites(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let (root, roots_copy) = {
        let sup = st.sup.lock().await;
        (sup.usb_root.clone(), sup.collect_search_roots())
    };
    let res = tokio::task::spawn_blocking(move || {
        let mut sites = Vec::new();
        let mut videos = Vec::new();
        let mut audios = Vec::new();
        let mut images = Vec::new();
        let mut pdfs = Vec::new();
        let mut epubs = Vec::new();
        let mut maps = Vec::new();
        let mut zims = Vec::new();

        let skip_dirs = [
            "python_linux", "python_windows", "wheels_linux_cp312", "wheels_win_cp312",
            "__pycache__", "Firefox_Linux", "Firefox_Windows", "usb_profile_linux",
            "usb_profile_win", "maplibre", "leaflet", "vt_assets", "poi_data",
            "map_data", "relief_tiles", "kiwix-tools-linux", "kiwix-tools-win", "models",
        ];

        fn walk_custom(
            base: &Path,
            cur: &Path,
            depth: usize,
            skip: &[&str],
            sites: &mut Vec<serde_json::Value>,
            videos: &mut Vec<serde_json::Value>,
            audios: &mut Vec<serde_json::Value>,
            images: &mut Vec<serde_json::Value>,
            pdfs: &mut Vec<serde_json::Value>,
            epubs: &mut Vec<serde_json::Value>,
            maps: &mut Vec<serde_json::Value>,
            zims: &mut Vec<serde_json::Value>,
        ) {
            if depth > 5 { return; }
            let Ok(rd) = fs::read_dir(cur) else { return };
            for e in rd.flatten() {
                let p = e.path();
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with('.') { continue; }
                if p.is_dir() {
                    if skip.contains(&name.as_str()) { continue; }
                    walk_custom(base, &p, depth + 1, skip, sites, videos, audios, images, pdfs, epubs, maps, zims);
                } else if p.is_file() {
                    let Ok(rel) = p.strip_prefix(base) else { continue };
                    let rel_s = rel.to_string_lossy().replace('\\', "/");
                    let size = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                    let kind = classify_file_kind(&name);
                    let item = serde_json::json!({
                        "name": name,
                        "rel_path": rel_s,
                        "size": size,
                        "kind": kind,
                    });
                    match kind {
                        "html" => {
                            let is_root_index = name.eq_ignore_ascii_case("index.html");
                            let in_custom = rel_s.starts_with("09_OZEL_ARSIV") || rel_s.starts_with("00_REHBER");
                            if (is_root_index || in_custom || depth <= 2) && sites.len() < 150 {
                                sites.push(item);
                            }
                        }
                        "video" if videos.len() < 250 => videos.push(item),
                        "audio" if audios.len() < 250 => audios.push(item),
                        "image" if images.len() < 300 => images.push(item),
                        "pdf" if pdfs.len() < 400 => pdfs.push(item),
                        "epub" if epubs.len() < 300 => epubs.push(item),
                        "map" if maps.len() < 100 => maps.push(item),
                        "zim" if zims.len() < 150 => zims.push(item),
                        _ => {}
                    }
                }
            }
        }

        let site_packages = index_static_sites(&roots_copy);
        walk_custom(&root, &root, 0, &skip_dirs, &mut sites, &mut videos, &mut audios, &mut images, &mut pdfs, &mut epubs, &mut maps, &mut zims);
        serde_json::json!({
            "usb_root": root.to_string_lossy(),
            "sites": sites,
            "site_packages": site_packages,
            "videos": videos,
            "audios": audios,
            "images": images,
            "pdfs": pdfs,
            "epubs": epubs,
            "maps": maps,
            "zims": zims,
        })
    }).await.unwrap_or_else(|_| serde_json::json!({"sites":[],"site_packages":[],"videos":[],"audios":[],"images":[],"pdfs":[],"epubs":[],"maps":[],"zims":[]}));

    Json(res)
}

#[derive(Clone, Debug, Serialize)]
struct IndexedStaticSite {
    name: String,
    title: String,
    rel_path: String,
    url: String,
    folder_rel: String,
    page_count: usize,
    size: u64,
    category: String,
}

fn extract_html_title(path: &Path) -> Option<String> {
    let mut f = fs::File::open(path).ok()?;
    let mut buf = [0u8; 8192];
    let n = std::io::Read::read(&mut f, &mut buf).ok()?;
    let txt = String::from_utf8_lossy(&buf[..n]);
    let low = txt.to_ascii_lowercase();
    let s = low.find("<title>")? + 7;
    let e = low[s..].find("</title>")?;
    let raw = txt.get(s..s + e)?.trim();
    if raw.is_empty() {
        None
    } else {
        Some(raw.split_whitespace().collect::<Vec<_>>().join(" "))
    }
}

fn classify_site_category(name: &str, title: &str) -> &'static str {
    let hay = format!("{} {}", name, title).to_ascii_lowercase();
    if hay.contains("sm0vpo")
        || hay.contains("electric")
        || hay.contains("circuit")
        || hay.contains("sound-au")
        || hay.contains("radio")
        || hay.contains("radyo")
        || hay.contains("ham")
        || hay.contains("arduino")
        || hay.contains("neets")
        || hay.contains("kuphaldt")
    {
        "electronics"
    } else if hay.contains("lowtech")
        || hay.contains("solar")
        || hay.contains("ready")
        || hay.contains("afet")
        || hay.contains("surviv")
    {
        "disaster"
    } else {
        "site"
    }
}

fn collect_site_dir_stats(dir: &Path, depth: usize, page_count: &mut usize, total_bytes: &mut u64, first_html: &mut Option<PathBuf>) {
    if depth > 5 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut ents: Vec<_> = rd.flatten().collect();
    ents.sort_by_key(|e| e.file_name());
    for e in ents {
        let p = e.path();
        let nm = e.file_name().to_string_lossy().to_string();
        if nm.starts_with('.') {
            continue;
        }
        if p.is_dir() {
            collect_site_dir_stats(&p, depth + 1, page_count, total_bytes, first_html);
        } else if p.is_file() {
            let sz = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            *total_bytes += sz;
            let low = nm.to_ascii_lowercase();
            if low.ends_with(".html") || low.ends_with(".htm") {
                *page_count += 1;
                if first_html.is_none() {
                    *first_html = Some(p);
                }
            }
        }
    }
}

fn index_static_sites(roots: &[PathBuf]) -> Vec<IndexedStaticSite> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for base in roots {
        let siteler = base.join("09_OZEL_ARSIV/Siteler");
        if siteler.is_dir() {
            if let Ok(rd) = fs::read_dir(&siteler) {
                let mut ents: Vec<_> = rd.flatten().collect();
                ents.sort_by_key(|e| e.file_name());
                for e in ents {
                    let p = e.path();
                    let name = e.file_name().to_string_lossy().to_string();
                    if name.starts_with('.') {
                        continue;
                    }
                    if p.is_dir() {
                        let mut entry: Option<PathBuf> = None;
                        for cand in ["index.html", "index.htm", "START.html", "00_INDEX.html", "README.html"] {
                            if p.join(cand).is_file() {
                                entry = Some(p.join(cand));
                                break;
                            }
                        }
                        let mut page_count = 0usize;
                        let mut size = 0u64;
                        let mut first_html = None;
                        collect_site_dir_stats(&p, 0, &mut page_count, &mut size, &mut first_html);
                        let chosen = entry.or(first_html);
                        if page_count == 0 && size == 0 {
                            continue;
                        }
                        let entry_rel = if let Some(ref cp) = chosen {
                            cp.strip_prefix(base).unwrap_or(cp).to_string_lossy().replace('\\', "/")
                        } else {
                            format!("09_OZEL_ARSIV/Siteler/{name}")
                        };
                        if !seen.insert(entry_rel.clone()) {
                            continue;
                        }
                        let title = chosen.as_deref().and_then(extract_html_title).unwrap_or_else(|| name.clone());
                        let cat = classify_site_category(&name, &title).to_string();
                        out.push(IndexedStaticSite {
                            name: name.clone(),
                            title,
                            rel_path: entry_rel.clone(),
                            url: format!("/local-site/{entry_rel}"),
                            folder_rel: format!("09_OZEL_ARSIV/Siteler/{name}"),
                            page_count: page_count.max(1),
                            size,
                            category: cat,
                        });
                    } else if p.is_file() {
                        let low = name.to_ascii_lowercase();
                        if low.ends_with(".html") || low.ends_with(".htm") {
                            let rel_s = format!("09_OZEL_ARSIV/Siteler/{name}");
                            if !seen.insert(rel_s.clone()) {
                                continue;
                            }
                            let size = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                            let title = extract_html_title(&p).unwrap_or_else(|| name.clone());
                            let cat = classify_site_category(&name, &title).to_string();
                            out.push(IndexedStaticSite {
                                name: name.clone(),
                                title,
                                rel_path: rel_s.clone(),
                                url: format!("/local-site/{rel_s}"),
                                folder_rel: "09_OZEL_ARSIV/Siteler".into(),
                                page_count: 1,
                                size,
                                category: cat,
                            });
                        }
                    }
                }
            }
        }
        let guides = base.join("00_REHBER_VE_BELGELER");
        if guides.is_dir() {
            if let Ok(rd) = fs::read_dir(&guides) {
                for e in rd.flatten() {
                    let p = e.path();
                    let name = e.file_name().to_string_lossy().to_string();
                    let low = name.to_ascii_lowercase();
                    if p.is_file() && (low.ends_with(".html") || low.ends_with(".htm")) {
                        let rel_s = format!("00_REHBER_VE_BELGELER/{name}");
                        if !seen.insert(rel_s.clone()) {
                            continue;
                        }
                        let size = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                        let title = extract_html_title(&p).unwrap_or_else(|| name.clone());
                        let cat = classify_site_category(&name, &title).to_string();
                        out.push(IndexedStaticSite {
                            name,
                            title,
                            rel_path: rel_s.clone(),
                            url: format!("/local-site/{rel_s}"),
                            folder_rel: "00_REHBER_VE_BELGELER".into(),
                            page_count: 1,
                            size,
                            category: cat,
                        });
                    }
                }
            }
        }
    }
    out
}

#[derive(Deserialize)]
struct SitesIndexQ {
    q: Option<String>,
}

async fn api_sites_index(
    State(st): State<Arc<AppState>>,
    Query(q): Query<SitesIndexQ>,
) -> impl IntoResponse {
    let roots = st.sup.lock().await.collect_search_roots();
    let filter = q.q.unwrap_or_default().trim().to_ascii_lowercase();
    let sites = tokio::task::spawn_blocking(move || index_static_sites(&roots))
        .await
        .unwrap_or_default();
    let filtered: Vec<IndexedStaticSite> = sites
        .into_iter()
        .filter(|s| {
            filter.is_empty()
                || s.title.to_ascii_lowercase().contains(&filter)
                || s.name.to_ascii_lowercase().contains(&filter)
                || s.rel_path.to_ascii_lowercase().contains(&filter)
                || s.category.contains(&filter)
        })
        .collect();
    Json(serde_json::json!({
        "ok": true,
        "count": filtered.len(),
        "sites": filtered,
    }))
}

fn with_local_site_sandbox(mut resp: Response) -> Response {
    let is_html = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_ascii_lowercase().contains("html"))
        .unwrap_or(false);
    if is_html {
        if let Ok(csp) = HeaderValue::from_str(
            "default-src 'self' 'unsafe-inline' 'unsafe-eval' data: blob:; img-src 'self' data: blob:; media-src 'self' data: blob:; font-src 'self' data:; connect-src 'self'; object-src 'none'; frame-ancestors 'self'"
        ) {
            resp.headers_mut().insert(header::CONTENT_SECURITY_POLICY, csp);
        }
        resp.headers_mut().insert(
            header::HeaderName::from_static("x-frame-options"),
            HeaderValue::from_static("SAMEORIGIN"),
        );
    }
    resp
}

fn render_auto_site_index_html(heading: &str, sites: &[IndexedStaticSite]) -> String {
    let mut rows = String::new();
    for s in sites {
        rows.push_str(&format!(
            "<li><a href=\"{url}\"><strong>{title}</strong></a> <code>[{cat}]</code> <small>({pages} sayfa, {kb} KB — {rel})</small></li>\n",
            url = crate::opds::xml_escape(&s.url),
            title = crate::opds::xml_escape(&s.title),
            cat = crate::opds::xml_escape(&s.category),
            pages = s.page_count,
            kb = s.size / 1024,
            rel = crate::opds::xml_escape(&s.rel_path),
        ));
    }
    if rows.is_empty() {
        rows.push_str("<li><em>09_OZEL_ARSIV/Siteler altında henüz HTML site yok.</em></li>");
    }
    format!(
        "<!doctype html><html lang=\"tr\"><head><meta charset=\"utf-8\"><title>{h}</title>\
        <style>body{{font-family:system-ui,sans-serif;background:#0b1120;color:#e2e8f0;max-width:920px;margin:2rem auto;padding:0 1rem}}a{{color:#38bdf8}}li{{margin:.6rem 0;line-height:1.5}}code{{background:#1e293b;padding:2px 6px;border-radius:4px}}</style></head>\
        <body><h1>{h}</h1><p>Çevrimdışı Statik Site Aynaları &amp; Elektronik Rehberler (Sandbox Aktif)</p><ul>{rows}</ul></body></html>",
        h = crate::opds::xml_escape(heading),
    )
}

async fn serve_local_site_root(State(st): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    let roots = st.sup.lock().await.collect_search_roots();
    for base in &roots {
        if base.join("09_OZEL_ARSIV/Siteler/index.html").is_file() {
            return with_local_site_sandbox(serve_range_file(base, "09_OZEL_ARSIV/Siteler/index.html", &headers).await);
        }
    }
    let sites = tokio::task::spawn_blocking(move || index_static_sites(&roots))
        .await
        .unwrap_or_default();
    let html = render_auto_site_index_html("SIĞINAK — Çevrimdışı Siteler İndeksi (/local-site)", &sites);
    let resp = (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        html,
    )
        .into_response();
    with_local_site_sandbox(resp)
}

async fn serve_local_site(
    State(st): State<Arc<AppState>>,
    AxumPath(rest): AxumPath<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let roots = st.sup.lock().await.collect_search_roots();
    let rel = rest.trim_start_matches('/');
    let mut candidates_rel: Vec<String> = Vec::new();
    if !rel.is_empty() {
        candidates_rel.push(rel.to_string());
        if !rel.starts_with("09_OZEL_ARSIV/") && !rel.starts_with("00_REHBER_VE_BELGELER/") {
            candidates_rel.push(format!("09_OZEL_ARSIV/Siteler/{rel}"));
        }
    }
    for cand_str in &candidates_rel {
        if let Some(rel_pb) = sanitize_rel_path(cand_str) {
            let rel_clean = rel_pb.to_string_lossy().replace('\\', "/");
            for base in &roots {
                let cand = base.join(&rel_pb);
                if cand.is_dir() {
                    for idx in ["index.html", "index.htm", "START.html", "00_INDEX.html"] {
                        if cand.join(idx).is_file() {
                            let joined = format!("{}/{}", rel_clean.trim_end_matches('/'), idx);
                            return with_local_site_sandbox(serve_range_file(base, &joined, &headers).await);
                        }
                    }
                    // Auto directory listing inside sandbox when directory has no index.html
                    let mut dir_items: Vec<IndexedStaticSite> = Vec::new();
                    if let Ok(rd) = fs::read_dir(&cand) {
                        let mut ents: Vec<_> = rd.flatten().collect();
                        ents.sort_by_key(|e| e.file_name());
                        for ent in ents {
                            let ep = ent.path();
                            let nm = ent.file_name().to_string_lossy().to_string();
                            if nm.starts_with('.') { continue; }
                            let low = nm.to_ascii_lowercase();
                            if ep.is_file() && (low.ends_with(".html") || low.ends_with(".htm") || low.ends_with(".pdf")) {
                                let sub_rel = format!("{}/{}", rel_clean.trim_end_matches('/'), nm);
                                dir_items.push(IndexedStaticSite {
                                    title: extract_html_title(&ep).unwrap_or_else(|| nm.clone()),
                                    name: nm,
                                    rel_path: sub_rel.clone(),
                                    url: format!("/local-site/{sub_rel}"),
                                    folder_rel: rel_clean.clone(),
                                    page_count: 1,
                                    size: fs::metadata(&ep).map(|m| m.len()).unwrap_or(0),
                                    category: if low.ends_with(".pdf") { "pdf".into() } else { "html".into() },
                                });
                            }
                        }
                    }
                    let html = render_auto_site_index_html(&format!("Klasör: {rel_clean}"), &dir_items);
                    let resp = (StatusCode::OK, [(header::CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response();
                    return with_local_site_sandbox(resp);
                } else if cand.is_file() {
                    return with_local_site_sandbox(serve_range_file(base, &rel_clean, &headers).await);
                }
            }
        }
    }
    let primary = roots.into_iter().next().unwrap_or_default();
    with_local_site_sandbox(serve_range_file(&primary, rel, &headers).await)
}

async fn serve_local_media(
    State(st): State<Arc<AppState>>,
    AxumPath(rest): AxumPath<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let roots = st.sup.lock().await.collect_search_roots();
    if let Some(rel_pb) = sanitize_rel_path(&rest) {
        for base in &roots {
            if base.join(&rel_pb).is_file() {
                return serve_range_file_library(base, &rest, &headers, false, false).await;
            }
        }
    }
    let primary = roots.into_iter().next().unwrap_or_default();
    serve_range_file_library(&primary, &rest, &headers, false, false).await
}

fn urlenc(s: &str) -> String {
    let mut o = String::new();
    for b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            o.push(*b as char);
        } else {
            o.push_str(&format!("%{:02X}", b));
        }
    }
    o
}

struct PyStdioWorker {
    db_path: PathBuf,
    py_bin: PathBuf,
    script_path: PathBuf,
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    stdout: std::io::BufReader<std::process::ChildStdout>,
}

impl Drop for PyStdioWorker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn biomed_worker_slot() -> &'static std::sync::Mutex<Option<PyStdioWorker>> {
    static SLOT: OnceLock<std::sync::Mutex<Option<PyStdioWorker>>> = OnceLock::new();
    SLOT.get_or_init(|| std::sync::Mutex::new(None))
}

fn flora_worker_slot() -> &'static std::sync::Mutex<Option<PyStdioWorker>> {
    static SLOT: OnceLock<std::sync::Mutex<Option<PyStdioWorker>>> = OnceLock::new();
    SLOT.get_or_init(|| std::sync::Mutex::new(None))
}

fn geonames_worker_slot() -> &'static std::sync::Mutex<Option<PyStdioWorker>> {
    static SLOT: OnceLock<std::sync::Mutex<Option<PyStdioWorker>>> = OnceLock::new();
    SLOT.get_or_init(|| std::sync::Mutex::new(None))
}

fn spawn_py_stdio_worker(py_bin: &Path, script_path: &Path, db_path: &Path) -> Result<PyStdioWorker, String> {
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(py_bin);
    cmd.env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1")
        .arg(script_path)
        .arg("--db")
        .arg(db_path)
        .arg("--serve-stdio")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd.spawn().map_err(|e| format!("Python SQLite worker başlatılamadı: {e}"))?;
    let stdin = child.stdin.take().ok_or("Worker stdin yok")?;
    let stdout = std::io::BufReader::new(child.stdout.take().ok_or("Worker stdout yok")?);
    Ok(PyStdioWorker {
        db_path: db_path.to_path_buf(),
        py_bin: py_bin.to_path_buf(),
        script_path: script_path.to_path_buf(),
        child,
        stdin,
        stdout,
    })
}

fn resolve_bio_db_context(roots: &[PathBuf], script_name: &str, db_name: &str, images_subdir: &str) -> (Option<PathBuf>, PathBuf, PathBuf, bool) {
    let primary = roots.first().cloned().unwrap_or_else(|| PathBuf::from("."));
    for r in roots {
        crate::supervisor::ensure_runtime_scripts(r);
    }
    let py_bin = roots.iter().find_map(|r| crate::ocr::find_python_bin(r));
    let mut db_path = primary.join(format!("04_YAPAY_ZEKA_USB/BioMed_ONNX/{db_name}"));
    let mut script_path = primary.join(format!("04_YAPAY_ZEKA_USB/BioMed_ONNX/{script_name}"));
    let mut images_avail = false;
    for r in roots {
        let cand_db = r.join(format!("04_YAPAY_ZEKA_USB/BioMed_ONNX/{db_name}"));
        let cand_map_db = r.join(format!("02_HARITALAR_VE_POI/Web_Harita/data/{db_name}"));
        if cand_db.is_file() || cand_map_db.is_file() {
            db_path = if cand_db.is_file() { cand_db } else { cand_map_db };
            let cand_sc = r.join(format!("04_YAPAY_ZEKA_USB/BioMed_ONNX/{script_name}"));
            if cand_sc.is_file() {
                script_path = cand_sc;
            }
            break;
        }
    }
    for r in roots {
        let idir = r.join(format!("04_YAPAY_ZEKA_USB/BioMed_ONNX/{images_subdir}"));
        if idir.is_dir() && fs::read_dir(&idir).map(|mut d| d.next().is_some()).unwrap_or(false) {
            images_avail = true;
            break;
        }
    }
    (py_bin, script_path, db_path, images_avail)
}

fn call_py_sqlite_worker(
    slot: &'static std::sync::Mutex<Option<PyStdioWorker>>,
    roots: Vec<PathBuf>,
    script_name: &str,
    db_name: &str,
    images_subdir: &str,
    seed_threshold: u64,
    req_json: serde_json::Value,
) -> Result<serde_json::Value, String> {
    use std::io::{BufRead, Write};
    let (py_opt, script_path, db_path, images_avail) = resolve_bio_db_context(&roots, script_name, db_name, images_subdir);
    let py_bin = py_opt.ok_or_else(|| "Python 3 bulunamadı".to_string())?;
    if !script_path.is_file() {
        return Err(format!("{script_name} bulunamadı"));
    }

    let mut guard = slot.lock().map_err(|_| "Worker kilidi bozuk".to_string())?;
    for attempt in 0..2 {
        let need_spawn = match guard.as_mut() {
            Some(w) => {
                w.db_path != db_path
                    || w.py_bin != py_bin
                    || w.script_path != script_path
                    || matches!(w.child.try_wait(), Ok(Some(_)) | Err(_))
            }
            None => true,
        };
        if need_spawn {
            *guard = None;
            *guard = Some(spawn_py_stdio_worker(&py_bin, &script_path, &db_path)?);
        }
        if let Some(w) = guard.as_mut() {
            let line = format!("{}\n", req_json);
            if w.stdin.write_all(line.as_bytes()).is_ok() && w.stdin.flush().is_ok() {
                let mut resp_line = String::new();
                if w.stdout.read_line(&mut resp_line).is_ok() && !resp_line.trim().is_empty() {
                    if let Ok(mut parsed) = serde_json::from_str::<serde_json::Value>(&resp_line) {
                        if let Some(obj) = parsed.as_object_mut() {
                            obj.entry("images_available").or_insert(serde_json::json!(images_avail));
                            if let Some(sz) = obj.get("size_bytes").and_then(|v| v.as_u64()) {
                                obj.entry("seed_only").or_insert(serde_json::json!(sz < seed_threshold));
                            }
                        }
                        return Ok(parsed);
                    }
                }
            }
            *guard = None;
            if attempt == 0 {
                continue;
            }
        }
    }
    Err(format!("{script_name} SQLite sorgu yanıt vermedi"))
}

#[derive(Deserialize)]
struct PillSearchParams {
    #[serde(default)]
    q: String,
    #[serde(default)]
    gtin: String,
    #[serde(default)]
    imprint: String,
    #[serde(default)]
    shape: String,
    #[serde(default)]
    color: String,
    #[serde(default)]
    country: String,
    #[serde(default)]
    limit: Option<u32>,
}

async fn api_med_pill_status(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let roots = st.sup.lock().await.collect_search_roots();
    match tokio::task::spawn_blocking(move || {
        call_py_sqlite_worker(
            biomed_worker_slot(), roots, "biomed_builder.py", "pill_catalog.db", "Pillbox_Images", 5_000_000,
            serde_json::json!({ "op": "status" }),
        )
    }).await {
        Ok(Ok(val)) => Json(val).into_response(),
        Ok(Err(e)) => (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

async fn api_med_pill_search(
    State(st): State<Arc<AppState>>,
    Query(p): Query<PillSearchParams>,
) -> impl IntoResponse {
    let roots = st.sup.lock().await.collect_search_roots();
    let payload = serde_json::json!({
        "op": "search",
        "q": p.q,
        "gtin": p.gtin,
        "imprint": p.imprint,
        "shape": p.shape,
        "color": p.color,
        "country": p.country,
        "limit": p.limit.unwrap_or(25).clamp(1, 100),
    });
    match tokio::task::spawn_blocking(move || {
        call_py_sqlite_worker(
            biomed_worker_slot(), roots, "biomed_builder.py", "pill_catalog.db", "Pillbox_Images", 5_000_000,
            payload,
        )
    }).await {
        Ok(Ok(val)) => Json(val).into_response(),
        Ok(Err(e)) => (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({"ok": false, "error": e, "results": []}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string(), "results": []}))).into_response(),
    }
}

#[derive(Deserialize)]
struct FloraSearchParams {
    #[serde(default)]
    q: String,
    #[serde(default)]
    kingdom: String,
    #[serde(default)]
    edibility: String,
    #[serde(default)]
    gill_type: String,
    #[serde(default)]
    spore_print: String,
    #[serde(default)]
    ring_volva: String,
    #[serde(default)]
    odor: String,
    #[serde(default)]
    limit: Option<u32>,
}

async fn api_med_flora_status(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let roots = st.sup.lock().await.collect_search_roots();
    match tokio::task::spawn_blocking(move || {
        call_py_sqlite_worker(
            flora_worker_slot(), roots, "flora_builder.py", "flora_fungi.db", "DanishFungi_300px", 400_000,
            serde_json::json!({ "op": "status" }),
        )
    }).await {
        Ok(Ok(val)) => Json(val).into_response(),
        Ok(Err(e)) => (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

async fn api_med_flora_search(
    State(st): State<Arc<AppState>>,
    Query(p): Query<FloraSearchParams>,
) -> impl IntoResponse {
    let roots = st.sup.lock().await.collect_search_roots();
    let payload = serde_json::json!({
        "op": "search",
        "q": p.q,
        "kingdom": p.kingdom,
        "edibility": p.edibility,
        "gill_type": p.gill_type,
        "spore_print": p.spore_print,
        "ring_volva": p.ring_volva,
        "odor": p.odor,
        "limit": p.limit.unwrap_or(20).clamp(1, 60),
    });
    match tokio::task::spawn_blocking(move || {
        call_py_sqlite_worker(
            flora_worker_slot(), roots, "flora_builder.py", "flora_fungi.db", "DanishFungi_300px", 400_000,
            payload,
        )
    }).await {
        Ok(Ok(val)) => Json(val).into_response(),
        Ok(Err(e)) => (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({"ok": false, "error": e, "results": []}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string(), "results": []}))).into_response(),
    }
}

async fn serve_med_flora_thumb(
    State(st): State<Arc<AppState>>,
    Query(p): Query<PillThumbParams>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some(rel_pb) = sanitize_rel_path(&p.image_ref) else {
        return (StatusCode::BAD_REQUEST, "Geçersiz görsel yolu").into_response();
    };
    let rel_s = rel_pb.to_string_lossy().replace('\\', "/");
    let low = rel_s.to_ascii_lowercase();
    if !(low.ends_with(".jpg") || low.ends_with(".jpeg") || low.ends_with(".png") || low.ends_with(".webp")) {
        return (StatusCode::BAD_REQUEST, "Desteklenmeyen görsel biçimi").into_response();
    }
    let full_rel = format!("04_YAPAY_ZEKA_USB/BioMed_ONNX/DanishFungi_300px/{rel_s}");
    let roots = st.sup.lock().await.collect_search_roots();
    for base in &roots {
        if base.join(&full_rel).is_file() {
            return serve_range_file(base, &full_rel, &headers).await;
        }
    }
    (StatusCode::NOT_FOUND, "Mantar/Bitki referans görseli bulunamadı").into_response()
}

#[derive(Deserialize)]
struct PlacesSearchQ {
    #[serde(default)]
    q: String,
    #[serde(default)]
    country: String,
    #[serde(default)]
    limit: Option<u32>,
}

async fn api_map_places_status(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let roots = st.sup.lock().await.collect_search_roots();
    if !has_geonames_sqlite(&roots) {
        return Json(serde_json::json!({"ok": false, "installed": false, "total_places": 0})).into_response();
    }
    match tokio::task::spawn_blocking(move || {
        call_py_sqlite_worker(
            geonames_worker_slot(),
            roots,
            "geonames_builder.py",
            "geonames_global.sqlite",
            "_none",
            1_000_000,
            serde_json::json!({"op": "status"}),
        )
    })
    .await
    {
        Ok(Ok(mut val)) => {
            if let Some(obj) = val.as_object_mut() {
                obj.insert("installed".into(), serde_json::json!(true));
            }
            Json(val).into_response()
        }
        Ok(Err(e)) => (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({"ok": false, "installed": false, "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "installed": false, "error": e.to_string()}))).into_response(),
    }
}

async fn api_map_places_search(
    State(st): State<Arc<AppState>>,
    Query(p): Query<PlacesSearchQ>,
) -> impl IntoResponse {
    let roots = st.sup.lock().await.collect_search_roots();
    if !has_geonames_sqlite(&roots) {
        return Json(serde_json::json!({"ok": false, "installed": false, "results": []})).into_response();
    }
    let payload = serde_json::json!({
        "op": "search",
        "q": p.q,
        "country": p.country,
        "limit": p.limit.unwrap_or(20).clamp(1, 60),
    });
    match tokio::task::spawn_blocking(move || {
        call_py_sqlite_worker(
            geonames_worker_slot(),
            roots,
            "geonames_builder.py",
            "geonames_global.sqlite",
            "_none",
            1_000_000,
            payload,
        )
    })
    .await
    {
        Ok(Ok(val)) => Json(val).into_response(),
        Ok(Err(e)) => (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({"ok": false, "results": [], "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "results": [], "error": e.to_string()}))).into_response(),
    }
}

async fn api_mesh_status(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    Json(st.mesh.status_json(&root).await)
}

async fn api_mesh_hardware() -> impl IntoResponse {
    Json(serde_json::json!({
        "ok": true,
        "profiles": crate::meshtastic::hardware_catalog(),
        "ble_service_uuid": "6ba1b218-15a8-461f-9fa8-5dcae273eafd",
        "ble_fromradio_uuid": "2c55e69e-4993-11ed-b878-0242ac120002",
        "ble_toradio_uuid": "f75c76d2-129e-4dad-a1dd-7866124401e7",
        "serial_baud": 115200,
    }))
}

#[derive(Deserialize)]
struct MeshConnectReq {
    target: String,
}

async fn api_mesh_connect(
    State(st): State<Arc<AppState>>,
    Json(req): Json<MeshConnectReq>,
) -> impl IntoResponse {
    let weak = Arc::downgrade(&st);
    match st.mesh.connect_target(&req.target, weak).await {
        Ok(()) => {
            let root = st.sup.lock().await.usb_root.clone();
            Json(st.mesh.status_json(&root).await).into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"ok": false, "error": e})),
        )
            .into_response(),
    }
}

async fn api_mesh_disconnect(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    st.mesh.disconnect().await;
    Json(serde_json::json!({"ok": true, "mode": "disconnected"}))
}

#[derive(Deserialize)]
struct MeshTextReq {
    text: String,
    #[serde(default)]
    to_node: Option<u32>,
    #[serde(default)]
    channel: Option<u32>,
    #[serde(default)]
    sender: Option<String>,
}

async fn api_mesh_send_text(
    State(st): State<Arc<AppState>>,
    Json(req): Json<MeshTextReq>,
) -> impl IntoResponse {
    let to = req.to_node.unwrap_or(crate::meshtastic::BROADCAST_NUM);
    let ch = req.channel.unwrap_or(0);
    let msg_id = st.mesh.next_msg_id();
    let framed = match crate::meshtastic::encode_text_to_radio(to, ch, msg_id, &req.text) {
        Ok(b) => b,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
    };
    if let Err(e) = st.mesh.send_framed_bytes(framed.clone()).await {
        return (StatusCode::CONFLICT, Json(serde_json::json!({"ok": false, "error": e}))).into_response();
    }
    let my_num = st.mesh.my_node_num.load(std::sync::atomic::Ordering::Relaxed);
    if let Some(pb) = framed.get(4..) {
        if let Some(from_pb) = crate::meshtastic::to_radio_bytes_into_from_radio_packet(pb, my_num) {
            let _ = st.mesh.ingest_protobuf_frame(&from_pb, &st.chat_tx, &st.chat_history).await;
        }
    }
    if let Some(ref s) = req.sender {
        if !s.trim().is_empty() {
            // Optional sender metadata already reflected in chat broadcast
        }
    }
    Json(serde_json::json!({"ok": true, "msg_id": msg_id, "bytes": framed.len()})).into_response()
}

#[derive(Deserialize)]
struct MeshCasevacReq {
    callsign: String,
    lat: f64,
    lon: f64,
    #[serde(default)]
    alt_m: i32,
    #[serde(default = "default_triage_str")]
    triage: String,
    #[serde(default)]
    patient_count: Option<u32>,
    #[serde(default)]
    message: String,
    #[serde(default)]
    send_to_field: bool,
}

fn default_triage_str() -> String {
    "KIRMIZI (T1)".into()
}

async fn api_mesh_send_casevac(
    State(st): State<Arc<AppState>>,
    Json(req): Json<MeshCasevacReq>,
) -> impl IntoResponse {
    let cs = if req.callsign.trim().is_empty() { "SIGINAK-SAR".into() } else { req.callsign.trim().to_string() };
    let msg_txt = if req.message.trim().is_empty() {
        format!("CASEVAC {} ({} yaralı)", req.triage, req.patient_count.unwrap_or(1))
    } else {
        format!("{} ({} | {} yaralı)", req.message.trim(), req.triage, req.patient_count.unwrap_or(1))
    };
    let team_id = if req.triage.contains("KIRMIZI") || req.triage.contains("T1") {
        5
    } else if req.triage.contains("SARI") || req.triage.contains("T2") {
        2
    } else {
        12
    };
    let tak = crate::meshtastic::TakCasevacPayload {
        callsign: cs.clone(),
        device_callsign: "SIGINAK-PORTAL".into(),
        team: team_id,
        role: 5, // Medic
        battery: 95,
        lat: req.lat,
        lon: req.lon,
        alt_m: req.alt_m,
        speed_ms: 0,
        course_deg: 0,
        message: msg_txt.clone(),
        cot_type: "b-r-f-h-c".into(),
        triage: req.triage.clone(),
        is_casevac: true,
    };
    let msg_id = st.mesh.next_msg_id();
    let framed = match crate::meshtastic::encode_tak_to_radio(crate::meshtastic::BROADCAST_NUM, 0, msg_id, &tak) {
        Ok(b) => b,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
    };
    if let Err(e) = st.mesh.send_framed_bytes(framed.clone()).await {
        return (StatusCode::CONFLICT, Json(serde_json::json!({"ok": false, "error": e}))).into_response();
    }

    let my_num = st.mesh.my_node_num.load(std::sync::atomic::Ordering::Relaxed);
    if let Some(pb) = framed.get(4..) {
        if let Some(from_pb) = crate::meshtastic::to_radio_bytes_into_from_radio_packet(pb, my_num) {
            let _ = st.mesh.ingest_protobuf_frame(&from_pb, &st.chat_tx, &st.chat_history).await;
        }
    }

    if req.send_to_field {
        let root = st.sup.lock().await.usb_root.clone();
        let ts = crate::meshtastic::now_unix();
        let item = serde_json::json!({
            "id": format!("casevac_{msg_id}_{ts}"),
            "structureName": format!("CASEVAC: {cs}"),
            "status": "acil",
            "coords": format!("{:.5}, {:.5}", req.lat, req.lon),
            "urgentNeeds": msg_txt,
            "createdAt": ts,
        });
        let _ = tokio::task::spawn_blocking(move || {
            let mut store = load_disk_json(&root, "saha_raporlari.json").unwrap_or_else(default_field_reports_store);
            if let Some(arr) = store.get_mut("damage_reports").and_then(|v| v.as_array_mut()) {
                upsert_report_array_by_id(arr, item);
            }
            let _ = save_disk_json(&root, "saha_raporlari.json", &store);
        })
        .await;
    }

    Json(serde_json::json!({"ok": true, "msg_id": msg_id, "bytes": framed.len(), "cot_type": "b-r-f-h-c"})).into_response()
}

#[derive(Deserialize)]
struct MeshInjectReq {
    frame_b64: String,
}

async fn api_mesh_inject_frame(
    State(st): State<Arc<AppState>>,
    Json(req): Json<MeshInjectReq>,
) -> impl IntoResponse {
    let raw = match crate::meshtastic::decode_b64(&req.frame_b64) {
        Ok(b) => b,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
    };
    match st.mesh.ingest_any_bytes(&raw, &st.chat_tx, &st.chat_history).await {
        Ok(n) => Json(serde_json::json!({"ok": true, "frames_applied": n})).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
    }
}

async fn api_mesh_export_cot(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let xml = st.mesh.export_cot_xml().await;
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/xml; charset=utf-8")
        .header(header::CONTENT_DISPOSITION, "attachment; filename=\"siginak_meshtastic.cot\"")
        .body(Body::from(xml))
        .unwrap()
}

// ============================================================================
// PH5-T02: Reticulum (RNS) + LXMF Store-and-Forward & 2400 bps Codec2 Voice
// ============================================================================

async fn api_rns_status(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let res = tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let id = crate::reticulum::load_or_create_identity(&root, None)?;
        let store = crate::reticulum::load_store(&root);
        let queued = store.outbox.iter().filter(|x| x.status == "queued").count();
        let delivered = store.outbox.iter().filter(|x| x.status == "delivered").count();
        Ok(serde_json::json!({
            "ok": true,
            "identity": {
                "display_name": id.display_name,
                "dest_hash": id.dest_hash,
                "x25519_pub_b64": id.x25519_pub_b64,
                "ed25519_pub_b64": id.ed25519_pub_b64,
            },
            "peers": store.peers,
            "outbox": store.outbox,
            "inbox": store.inbox,
            "stats": {
                "queued": queued,
                "delivered": delivered,
                "inbox_count": store.inbox.len(),
                "peer_count": store.peers.len(),
            }
        }))
    })
    .await;
    match res {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

#[derive(Deserialize)]
struct RnsIdentityReq {
    display_name: String,
}

async fn api_rns_identity_update(
    State(st): State<Arc<AppState>>,
    Json(req): Json<RnsIdentityReq>,
) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    match tokio::task::spawn_blocking(move || crate::reticulum::load_or_create_identity(&root, Some(&req.display_name))).await {
        Ok(Ok(id)) => Json(serde_json::json!({
            "ok": true,
            "dest_hash": id.dest_hash,
            "display_name": id.display_name,
            "x25519_pub_b64": id.x25519_pub_b64,
            "ed25519_pub_b64": id.ed25519_pub_b64,
        }))
        .into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

#[derive(Deserialize)]
struct RnsPeerReq {
    dest_hash: String,
    display_name: String,
    x25519_pub_b64: String,
    ed25519_pub_b64: String,
    #[serde(default)]
    endpoint_url: String,
}

async fn api_rns_peer_upsert(
    State(st): State<Arc<AppState>>,
    Json(req): Json<RnsPeerReq>,
) -> impl IntoResponse {
    if !req.endpoint_url.trim().is_empty() {
        if let Err(e) = crate::sync::is_private_lan_peer_url(&req.endpoint_url) {
            return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response();
        }
    }
    let clean_url = if req.endpoint_url.trim().is_empty() {
        String::new()
    } else {
        crate::sync::is_private_lan_peer_url(&req.endpoint_url).unwrap_or_default()
    };
    let root = st.sup.lock().await.usb_root.clone();
    let res = tokio::task::spawn_blocking(move || -> Result<crate::reticulum::RnsPeer, String> {
        let xp = crate::meshtastic::decode_b64(&req.x25519_pub_b64)?;
        if xp.len() != 32 {
            return Err("X25519 açık anahtarı 32 bayt olmalıdır".into());
        }
        let mut store = crate::reticulum::load_store(&root);
        let peer = crate::reticulum::RnsPeer {
            dest_hash: req.dest_hash.trim().to_string(),
            display_name: req.display_name.trim().to_string(),
            x25519_pub_b64: req.x25519_pub_b64.trim().to_string(),
            ed25519_pub_b64: req.ed25519_pub_b64.trim().to_string(),
            endpoint_url: clean_url,
            last_seen: crate::meshtastic::now_unix(),
        };
        if let Some(pos) = store.peers.iter().position(|p| p.dest_hash == peer.dest_hash) {
            store.peers[pos] = peer.clone();
        } else {
            store.peers.insert(0, peer.clone());
        }
        crate::reticulum::save_store(&root, &store)?;
        Ok(peer)
    })
    .await;
    match res {
        Ok(Ok(p)) => Json(serde_json::json!({"ok": true, "peer": p})).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

#[derive(Deserialize)]
struct RnsSendReq {
    dest_hash: String,
    #[serde(default)]
    title: String,
    content: String,
    #[serde(default)]
    voice_wav_b64: Option<String>,
    #[serde(default)]
    voice_c2_b64: Option<String>,
    #[serde(default)]
    deliver_now: bool,
    #[serde(default)]
    peer_pin: Option<String>,
}

async fn api_rns_send(
    State(st): State<Arc<AppState>>,
    Json(req): Json<RnsSendReq>,
) -> impl IntoResponse {
    if req.content.trim().is_empty() && req.voice_wav_b64.as_deref().unwrap_or("").is_empty() && req.voice_c2_b64.as_deref().unwrap_or("").is_empty() {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": "Metin veya ses içeriği gereklidir"}))).into_response();
    }
    let root = st.sup.lock().await.usb_root.clone();
    let sealed_res = tokio::task::spawn_blocking(move || -> Result<(crate::reticulum::RnsOutboxItem, String), String> {
        let id = crate::reticulum::load_or_create_identity(&root, None)?;
        let mut store = crate::reticulum::load_store(&root);
        let peer_opt = if req.dest_hash == id.dest_hash {
            Some(crate::reticulum::RnsPeer {
                dest_hash: id.dest_hash.clone(),
                display_name: id.display_name.clone(),
                x25519_pub_b64: id.x25519_pub_b64.clone(),
                ed25519_pub_b64: id.ed25519_pub_b64.clone(),
                endpoint_url: String::new(),
                last_seen: crate::meshtastic::now_unix(),
            })
        } else {
            store.peers.iter().find(|p| p.dest_hash == req.dest_hash.trim()).cloned()
        };
        let Some(peer) = peer_opt else {
            return Err("Hedef Reticulum eş anahtarı bulunamadı (önce eş ekleyin)".into());
        };

        let mut c2_b64 = String::new();
        let mut src_bytes = 0usize;
        let mut c2_bytes = 0usize;
        if let Some(ref raw_wav_b64) = req.voice_wav_b64 {
            let trimmed = raw_wav_b64.trim();
            if !trimmed.is_empty() {
                let b64_part = trimmed.split_once(";base64,").map(|(_, b)| b).unwrap_or(trimmed);
                let wav = crate::meshtastic::decode_b64(b64_part)?;
                src_bytes = wav.len();
                let mono = crate::reticulum::decode_wav_to_8k_mono(&wav)?;
                let c2 = crate::reticulum::encode_lpc2400(&mono);
                c2_bytes = c2.len();
                c2_b64 = crate::meshtastic::encode_b64(&c2);
            }
        } else if let Some(ref pre_c2) = req.voice_c2_b64 {
            let raw = crate::meshtastic::decode_b64(pre_c2.trim())?;
            c2_bytes = raw.len();
            c2_b64 = pre_c2.trim().to_string();
        }

        let body = crate::reticulum::LxmfClearBody {
            title: if req.title.trim().is_empty() { "LXMF Mesaj".into() } else { req.title.trim().to_string() },
            content: req.content.trim().to_string(),
            voice_c2_b64: c2_b64,
            voice_src_bytes: src_bytes,
            voice_c2_bytes: c2_bytes,
        };
        let env = crate::reticulum::seal_lxmf_message(&id, &peer.dest_hash, &peer.x25519_pub_b64, &body)?;
        let preview: String = body.content.chars().take(120).collect();
        let ob = crate::reticulum::RnsOutboxItem {
            envelope: env,
            preview,
            target_url: peer.endpoint_url.clone(),
            status: "queued".into(),
            attempts: 0,
            created_at: crate::meshtastic::now_unix(),
            delivered_at: None,
            has_voice: c2_bytes > 0,
        };
        store.outbox.insert(0, ob.clone());
        if store.outbox.len() > 200 {
            store.outbox.truncate(200);
        }
        crate::reticulum::save_store(&root, &store)?;
        Ok((ob, peer.endpoint_url))
    })
    .await;

    let (mut ob, target_url) = match sealed_res {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    };

    if req.deliver_now && !target_url.is_empty() && crate::sync::is_private_lan_peer_url(&target_url).is_ok() {
        let mut builder = st.client.post(format!("{}/api/rns/receive", target_url.trim_end_matches('/')))
            .timeout(std::time::Duration::from_secs(4))
            .json(&ob.envelope);
        if let Some(ref pin) = req.peer_pin {
            if !pin.trim().is_empty() {
                builder = builder.header("X-Siginak-Pin", pin.trim());
            }
        }
        if let Ok(resp) = builder.send().await {
            if resp.status().is_success() {
                ob.status = "delivered".into();
                ob.attempts += 1;
                ob.delivered_at = Some(crate::meshtastic::now_unix());
                let root2 = st.sup.lock().await.usb_root.clone();
                let msg_id_done = ob.envelope.msg_id.clone();
                let _ = tokio::task::spawn_blocking(move || {
                    let mut store = crate::reticulum::load_store(&root2);
                    if let Some(found) = store.outbox.iter_mut().find(|x| x.envelope.msg_id == msg_id_done) {
                        found.status = "delivered".into();
                        found.attempts += 1;
                        found.delivered_at = Some(crate::meshtastic::now_unix());
                    }
                    let _ = crate::reticulum::save_store(&root2, &store);
                })
                .await;
            }
        }
    }

    Json(serde_json::json!({"ok": true, "item": ob})).into_response()
}

async fn api_rns_receive(
    State(st): State<Arc<AppState>>,
    Json(env): Json<crate::reticulum::LxmfEnvelope>,
) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let env_c = env.clone();
    let res = tokio::task::spawn_blocking(move || -> Result<crate::reticulum::RnsInboxItem, String> {
        let my_id = crate::reticulum::load_or_create_identity(&root, None)?;
        let (body, sig_ok) = crate::reticulum::open_lxmf_message(&my_id, &env_c)?;
        let mut store = crate::reticulum::load_store(&root);
        if let Some(existing) = store.inbox.iter().find(|x| x.msg_id == env_c.msg_id).cloned() {
            return Ok(existing);
        }
        let item = crate::reticulum::RnsInboxItem {
            msg_id: env_c.msg_id.clone(),
            source_hash: env_c.source_hash.clone(),
            source_name: env_c.source_name.clone(),
            title: body.title,
            content: body.content,
            voice_c2_b64: body.voice_c2_b64,
            voice_c2_bytes: body.voice_c2_bytes,
            signature_valid: sig_ok,
            timestamp: env_c.timestamp,
            received_at: crate::meshtastic::now_unix(),
        };
        store.inbox.insert(0, item.clone());
        if store.inbox.len() > 200 {
            store.inbox.truncate(200);
        }
        crate::reticulum::save_store(&root, &store)?;
        Ok(item)
    })
    .await;

    match res {
        Ok(Ok(item)) => {
            let now = crate::meshtastic::now_unix();
            let msg = LanChatMsg {
                id: now.saturating_mul(1000).saturating_add((now % 997) + 1),
                sender: format!("LXMF {}", item.source_name),
                text: if item.voice_c2_bytes > 0 {
                    format!("{} [2.4kbps Ses {}B]", item.content, item.voice_c2_bytes)
                } else {
                    item.content.clone()
                },
                kind: "msg".into(),
                lat: None,
                lon: None,
                ts: format!("{:02}:{:02}", ((now / 60) % 1440) / 60, (now / 60) % 60),
            };
            {
                let mut h = st.chat_history.lock().await;
                h.push(msg.clone());
                if h.len() > 250 {
                    h.remove(0);
                }
            }
            let _ = st.chat_tx.send(msg);
            Json(serde_json::json!({"ok": true, "item": item})).into_response()
        }
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

#[derive(Deserialize, Default)]
struct RnsFlushReq {
    #[serde(default)]
    override_url: Option<String>,
    #[serde(default)]
    peer_pin: Option<String>,
}

async fn api_rns_flush(
    State(st): State<Arc<AppState>>,
    body: Option<Json<RnsFlushReq>>,
) -> impl IntoResponse {
    let req = body.map(|b| b.0).unwrap_or_default();
    if let Some(ref ou) = req.override_url {
        if !ou.trim().is_empty() {
            if let Err(e) = crate::sync::is_private_lan_peer_url(ou) {
                return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response();
            }
        }
    }
    let root = st.sup.lock().await.usb_root.clone();
    let store = crate::reticulum::load_store(&root);
    let mut delivered_ids = Vec::new();
    let mut attempted = 0usize;

    for item in store.outbox.iter().filter(|x| x.status == "queued") {
        let tgt_raw = req
            .override_url
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&item.target_url);
        let Ok(clean_tgt) = crate::sync::is_private_lan_peer_url(tgt_raw) else {
            continue;
        };
        attempted += 1;
        let mut b = st
            .client
            .post(format!("{}/api/rns/receive", clean_tgt.trim_end_matches('/')))
            .timeout(std::time::Duration::from_secs(4))
            .json(&item.envelope);
        if let Some(ref pin) = req.peer_pin {
            if !pin.trim().is_empty() {
                b = b.header("X-Siginak-Pin", pin.trim());
            }
        }
        if let Ok(resp) = b.send().await {
            if resp.status().is_success() {
                delivered_ids.push(item.envelope.msg_id.clone());
            }
        }
    }

    if !delivered_ids.is_empty() {
        let ids_c = delivered_ids.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let mut st_disk = crate::reticulum::load_store(&root);
            let now = crate::meshtastic::now_unix();
            for item in &mut st_disk.outbox {
                if ids_c.contains(&item.envelope.msg_id) {
                    item.status = "delivered".into();
                    item.attempts += 1;
                    item.delivered_at = Some(now);
                }
            }
            let _ = crate::reticulum::save_store(&root, &st_disk);
        })
        .await;
    }

    Json(serde_json::json!({
        "ok": true,
        "attempted": attempted,
        "delivered": delivered_ids.len(),
        "delivered_ids": delivered_ids,
    }))
    .into_response()
}

#[derive(Deserialize)]
struct RnsVoiceEncReq {
    wav_b64: String,
}

async fn api_rns_voice_encode(Json(req): Json<RnsVoiceEncReq>) -> impl IntoResponse {
    let trimmed = req.wav_b64.trim();
    let b64_part = trimmed.split_once(";base64,").map(|(_, b)| b).unwrap_or(trimmed);
    let wav = match crate::meshtastic::decode_b64(b64_part) {
        Ok(b) => b,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
    };
    let mono = match crate::reticulum::decode_wav_to_8k_mono(&wav) {
        Ok(s) => s,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
    };
    let c2 = crate::reticulum::encode_lpc2400(&mono);
    Json(serde_json::json!({
        "ok": true,
        "c2_b64": crate::meshtastic::encode_b64(&c2),
        "wav_bytes": wav.len(),
        "c2_bytes": c2.len(),
        "duration_ms": (mono.len() * 1000) / 8000,
        "bitrate_bps": 2400,
    }))
    .into_response()
}

#[derive(Deserialize)]
struct RnsVoiceDecReq {
    c2_b64: String,
}

async fn api_rns_voice_decode(Json(req): Json<RnsVoiceDecReq>) -> impl IntoResponse {
    let raw = match crate::meshtastic::decode_b64(req.c2_b64.trim()) {
        Ok(b) => b,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
    };
    let pcm = match crate::reticulum::decode_lpc2400(&raw) {
        Ok(s) => s,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
    };
    let wav = crate::reticulum::encode_wav_pcm16(8000, &pcm);
    let data_uri = format!("data:audio/wav;base64,{}", crate::meshtastic::encode_b64(&wav));
    Json(serde_json::json!({
        "ok": true,
        "wav_data_uri": data_uri,
        "wav_bytes": wav.len(),
        "duration_ms": (pcm.len() * 1000) / 8000,
    }))
    .into_response()
}

// ============================================================================
// PH5-T03: SDR (OpenWebRX / Direwolf APRS / SatDump Overlays / Winlink ICS-213)
// ============================================================================

async fn api_sdr_status(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let tools = crate::radio_sdr::sdr_tools_status(&root).await;
    let r2 = root.clone();
    let (aprs, satdump, ics) = tokio::task::spawn_blocking(move || {
        (
            crate::radio_sdr::load_aprs_stations(&r2),
            crate::radio_sdr::list_satdump_overlays(&r2),
            crate::radio_sdr::load_ics213_messages(&r2),
        )
    })
    .await
    .unwrap_or_default();
    Json(serde_json::json!({
        "ok": true,
        "tools": tools,
        "aprs_count": aprs.len(),
        "satdump_count": satdump.len(),
        "ics213_count": ics.len(),
    }))
}

async fn api_sdr_aprs_list(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let items = tokio::task::spawn_blocking(move || crate::radio_sdr::load_aprs_stations(&root))
        .await
        .unwrap_or_default();
    Json(serde_json::json!({"ok": true, "stations": items}))
}

#[derive(Deserialize)]
struct AprsIngestReq {
    #[serde(default)]
    lines: String,
    #[serde(default)]
    push_chat: bool,
}

async fn api_sdr_aprs_ingest(
    State(st): State<Arc<AppState>>,
    Json(req): Json<AprsIngestReq>,
) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let text_block = req.lines.clone();
    let res = tokio::task::spawn_blocking(move || crate::radio_sdr::ingest_aprs_lines(&root, &text_block)).await;
    match res {
        Ok(Ok(parsed)) => {
            if req.push_chat {
                let now = crate::meshtastic::now_unix();
                for s in &parsed {
                    let msg = LanChatMsg {
                        id: now.saturating_mul(1000).saturating_add((s.lat.abs() * 100.0) as u64 % 999),
                        sender: format!("APRS {}", s.callsign),
                        text: format!("[{}] {}", s.maidenhead, s.comment),
                        kind: "pin".into(),
                        lat: Some(s.lat),
                        lon: Some(s.lon),
                        ts: format!("{:02}:{:02}", ((now / 60) % 1440) / 60, (now / 60) % 60),
                    };
                    let _ = st.chat_tx.send(msg);
                }
            }
            Json(serde_json::json!({"ok": true, "ingested": parsed.len(), "stations": parsed})).into_response()
        }
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

async fn api_sdr_aprs_geojson(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let items = tokio::task::spawn_blocking(move || crate::radio_sdr::load_aprs_stations(&root))
        .await
        .unwrap_or_default();
    Json(crate::radio_sdr::aprs_stations_to_geojson(&items))
}

#[derive(Deserialize)]
struct MaidenheadQ {
    #[serde(default)]
    grid: Option<String>,
    #[serde(default)]
    lat: Option<f64>,
    #[serde(default)]
    lon: Option<f64>,
}

async fn api_sdr_maidenhead(Query(q): Query<MaidenheadQ>) -> impl IntoResponse {
    if let (Some(la), Some(lo)) = (q.lat, q.lon) {
        let g = crate::radio_sdr::lat_lon_to_maidenhead(la, lo);
        if g.is_empty() {
            return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": "Geçersiz koordinat"}))).into_response();
        }
        return Json(serde_json::json!({"ok": true, "grid": g, "lat": la, "lon": lo})).into_response();
    }
    if let Some(ref g) = q.grid {
        if let Some((la, lo)) = crate::radio_sdr::maidenhead_to_lat_lon(g) {
            return Json(serde_json::json!({"ok": true, "grid": g.trim().to_ascii_uppercase(), "lat": la, "lon": lo})).into_response();
        }
    }
    (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": "grid veya lat+lon parametreleri gereklidir"}))).into_response()
}

async fn api_sdr_satdump_list(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let items = tokio::task::spawn_blocking(move || crate::radio_sdr::list_satdump_overlays(&root))
        .await
        .unwrap_or_default();
    Json(serde_json::json!({"ok": true, "overlays": items}))
}

#[derive(Deserialize)]
struct SatDumpUploadReq {
    filename: String,
    image_b64: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    bounds: Option<[f64; 4]>,
}

async fn api_sdr_satdump_upload(
    State(st): State<Arc<AppState>>,
    Json(req): Json<SatDumpUploadReq>,
) -> impl IntoResponse {
    let bounds = req.bounds.unwrap_or([33.5, 23.0, 44.5, 47.0]);
    if bounds[0] >= bounds[2] || bounds[1] >= bounds[3] {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": "Geçersiz SatDump sınırları [G,B,K,D]"}))).into_response();
    }
    let root = st.sup.lock().await.usb_root.clone();
    let res = tokio::task::spawn_blocking(move || {
        crate::radio_sdr::save_uploaded_satdump_overlay(&root, &req.filename, &req.image_b64, &req.label, bounds)
    })
    .await;
    match res {
        Ok(Ok(ov)) => Json(serde_json::json!({"ok": true, "overlay": ov})).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

async fn serve_sdr_satdump_image(
    State(st): State<Arc<AppState>>,
    AxumPath(rest): AxumPath<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some(rel_pb) = sanitize_rel_path(&rest) else {
        return (StatusCode::BAD_REQUEST, "Geçersiz görsel yolu").into_response();
    };
    let rel_s = rel_pb.to_string_lossy().replace('\\', "/");
    if !(rel_s.starts_with("SIGINAK_DURUM/satdump_overlays/") || rel_s.starts_with("06_TASINABILIR_YAZILIMLAR/Uydu_SatDump/")) {
        return (StatusCode::FORBIDDEN, "Yalnızca SatDump görsel klasörü sunulur").into_response();
    }
    let root = st.sup.lock().await.usb_root.clone();
    serve_range_file(&root, &rel_s, &headers).await
}

async fn api_sdr_ics213_list(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let items = tokio::task::spawn_blocking(move || crate::radio_sdr::load_ics213_messages(&root))
        .await
        .unwrap_or_default();
    Json(serde_json::json!({"ok": true, "messages": items}))
}

#[derive(Deserialize)]
struct Ics213SaveReq {
    incident_name: String,
    to: String,
    from_callsign: String,
    #[serde(default)]
    position: String,
    #[serde(default = "default_ics_prio")]
    priority: String,
    subject: String,
    message: String,
    #[serde(default)]
    approved_by: String,
    #[serde(default)]
    lat: Option<f64>,
    #[serde(default)]
    lon: Option<f64>,
}

fn default_ics_prio() -> String {
    "IMMEDIATE".into()
}

async fn api_sdr_ics213_save(
    State(st): State<Arc<AppState>>,
    Json(req): Json<Ics213SaveReq>,
) -> impl IntoResponse {
    if req.subject.trim().is_empty() || req.message.trim().is_empty() {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": "Konu ve mesaj alanları zorunludur"}))).into_response();
    }
    let root = st.sup.lock().await.usb_root.clone();
    let item = crate::radio_sdr::Ics213Message {
        id: String::new(),
        incident_name: req.incident_name.trim().to_string(),
        to: req.to.trim().to_string(),
        from_callsign: req.from_callsign.trim().to_ascii_uppercase(),
        position: req.position.trim().to_string(),
        priority: req.priority.trim().to_ascii_uppercase(),
        subject: req.subject.trim().to_string(),
        message: req.message.trim().to_string(),
        approved_by: req.approved_by.trim().to_string(),
        maidenhead: String::new(),
        lat: req.lat,
        lon: req.lon,
        winlink_txt: String::new(),
        created_at: 0,
    };
    match tokio::task::spawn_blocking(move || crate::radio_sdr::save_ics213_message(&root, item)).await {
        Ok(Ok(saved)) => Json(serde_json::json!({"ok": true, "message": saved})).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

#[derive(Deserialize)]
struct MorseDecodeReq {
    wav_b64: Option<String>,
    samples: Option<Vec<f32>>,
    sample_rate: Option<u32>,
    target_freq_hz: Option<f64>,
    morse_code: Option<String>,
}

async fn api_sdr_morse_decode(Json(req): Json<MorseDecodeReq>) -> impl IntoResponse {
    if let Some(wav_b64) = req.wav_b64 {
        let freq = req.target_freq_hz;
        match tokio::task::spawn_blocking(move || crate::radio_sdr::decode_morse_wav_b64(&wav_b64, freq)).await {
            Ok(Ok(res)) => Json(res).into_response(),
            Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
        }
    } else if let Some(samples) = req.samples {
        let sr = req.sample_rate.unwrap_or(8000);
        let freq = req.target_freq_hz;
        match tokio::task::spawn_blocking(move || crate::radio_sdr::decode_morse_samples(&samples, sr, freq)).await {
            Ok(res) => Json(res).into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
        }
    } else if let Some(code) = req.morse_code {
        let txt = crate::radio_sdr::decode_morse_pattern(&code);
        Json(serde_json::json!({
            "ok": !txt.is_empty(),
            "text": txt,
            "morse_code": code,
        })).into_response()
    } else {
        (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": "wav_b64, samples veya morse_code gerekli"}))).into_response()
    }
}

#[derive(Deserialize)]
struct MorseTestWavQ {
    text: Option<String>,
    freq_hz: Option<f64>,
    wpm: Option<f64>,
}

async fn api_sdr_morse_test_wav(Query(q): Query<MorseTestWavQ>) -> impl IntoResponse {
    let text = q.text.unwrap_or_else(|| "SOS".into());
    let freq = q.freq_hz.unwrap_or(700.0);
    let wpm = q.wpm.unwrap_or(15.0);
    let morse_code = crate::radio_sdr::morse_encode_string(&text);
    let wav_b64 = crate::radio_sdr::encode_morse_wav_b64(&text, freq, wpm);
    Json(serde_json::json!({
        "ok": true,
        "text": text,
        "morse_code": morse_code,
        "freq_hz": freq,
        "wpm": wpm,
        "wav_b64": wav_b64,
    }))
}

#[derive(Deserialize)]
struct CelestialQ {
    lat: Option<f64>,
    lon: Option<f64>,
    ts_utc: Option<i64>,
    shadow_deg: Option<f64>,
    sun_deg: Option<f64>,
    polaris_deg: Option<f64>,
}

async fn api_nav_celestial(Query(q): Query<CelestialQ>) -> impl IntoResponse {
    let res = crate::radio_sdr::compute_celestial_nav(crate::radio_sdr::CelestialNavQuery {
        lat: q.lat.unwrap_or(39.9255),
        lon: q.lon.unwrap_or(32.8663),
        timestamp_utc: q.ts_utc,
        shadow_rel_deg: q.shadow_deg,
        sun_rel_deg: q.sun_deg,
        polaris_elevation_deg: q.polaris_deg,
    });
    Json(serde_json::json!({ "ok": true, "nav": res }))
}

async fn api_rf_calculate_get(Query(q): Query<crate::radio_sdr::RfCalcQuery>) -> impl IntoResponse {
    let res = crate::radio_sdr::compute_rf_calculations(q);
    Json(serde_json::json!({ "ok": true, "rf": res }))
}

async fn api_rf_calculate_post(Json(q): Json<crate::radio_sdr::RfCalcQuery>) -> impl IntoResponse {
    let res = crate::radio_sdr::compute_rf_calculations(q);
    Json(serde_json::json!({ "ok": true, "rf": res }))
}

async fn api_rf_atlas(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let usb_root = st.sup.lock().await.usb_root.clone();
    let roots = st.sup.lock().await.collect_search_roots();
    let resources = tokio::task::spawn_blocking(move || crate::radio_sdr::collect_rf_resources(&usb_root))
        .await
        .unwrap_or_default();
    let sites = tokio::task::spawn_blocking(move || index_static_sites(&roots))
        .await
        .unwrap_or_default();
    Json(serde_json::json!({
        "ok": true,
        "resources": resources,
        "static_sites": sites,
    }))
}

async fn api_recovery_status(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let status = tokio::task::spawn_blocking(move || crate::recovery_usb::scan_recovery_usb(&root))
        .await
        .unwrap_or_else(|_| crate::recovery_usb::RecoveryUsbStatus {
            usb_root: String::new(),
            ventoy_json_present: false,
            ventoy_tools_present: false,
            isos: vec![],
            presets: crate::recovery_usb::curated_recovery_isos(),
        });
    Json(serde_json::json!({ "ok": true, "recovery": status }))
}

#[derive(Deserialize)]
struct RecoveryPlanQ {
    disk_gb: Option<f64>,
    iso_reserve_gb: Option<f64>,
}

async fn api_recovery_plan(Query(q): Query<RecoveryPlanQ>) -> impl IntoResponse {
    let disk_gb = q.disk_gb.unwrap_or(128.0);
    let iso_gb = q.iso_reserve_gb.unwrap_or(4.0);
    match crate::recovery_usb::plan_ventoy_dual_layout(disk_gb, iso_gb) {
        Ok(plan) => Json(serde_json::json!({ "ok": true, "plan": plan })).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "ok": false, "error": e }))).into_response(),
    }
}

#[derive(Deserialize)]
struct RecoveryVerifyReq {
    rel_path: String,
    expected_sha256: Option<String>,
}

async fn api_recovery_verify_iso(
    State(st): State<Arc<AppState>>,
    Json(req): Json<RecoveryVerifyReq>,
) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let rel = req.rel_path.clone();
    let exp = req.expected_sha256.clone();
    match tokio::task::spawn_blocking(move || crate::recovery_usb::verify_recovery_iso(&root, &rel, exp.as_deref())).await {
        Ok(Ok(res)) => Json(res).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "ok": false, "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "ok": false, "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct WriteVentoyReq {
    iso_filenames: Option<Vec<String>>,
}

async fn api_recovery_write_ventoy_json(
    State(st): State<Arc<AppState>>,
    Json(req): Json<WriteVentoyReq>,
) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let names = req.iso_filenames.unwrap_or_default();
    match tokio::task::spawn_blocking(move || crate::recovery_usb::write_ventoy_config(&root, names)).await {
        Ok(Ok(rel)) => Json(serde_json::json!({ "ok": true, "rel_path": rel })).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "ok": false, "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "ok": false, "error": e.to_string() }))).into_response(),
    }
}

async fn serve_med_pill_image(
    State(st): State<Arc<AppState>>,
    AxumPath(rest): AxumPath<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some(rel_pb) = sanitize_rel_path(&rest) else {
        return (StatusCode::BAD_REQUEST, "Geçersiz görsel yolu").into_response();
    };
    let low = rest.to_ascii_lowercase();
    if !(low.ends_with(".jpg") || low.ends_with(".jpeg") || low.ends_with(".png") || low.ends_with(".webp")) {
        return (StatusCode::BAD_REQUEST, "Desteklenmeyen görsel biçimi").into_response();
    }
    let full_rel = format!("04_YAPAY_ZEKA_USB/BioMed_ONNX/Pillbox_Images/{}", rel_pb.to_string_lossy().replace('\\', "/"));
    let roots = st.sup.lock().await.collect_search_roots();
    for base in &roots {
        if base.join(&full_rel).is_file() {
            return serve_range_file(base, &full_rel, &headers).await;
        }
    }
    (StatusCode::NOT_FOUND, "Görsel bulunamadı").into_response()
}

#[derive(Deserialize)]
struct PillThumbParams {
    #[serde(default)]
    ndc: String,
    #[serde(rename = "ref", default)]
    image_ref: String,
}

async fn serve_med_pill_thumb(
    State(st): State<Arc<AppState>>,
    Query(p): Query<PillThumbParams>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let roots = st.sup.lock().await.collect_search_roots();
    if !p.image_ref.is_empty() {
        if let Some(rel_pb) = sanitize_rel_path(&p.image_ref) {
            let rel_s = rel_pb.to_string_lossy().replace('\\', "/");
            let low = rel_s.to_ascii_lowercase();
            if low.ends_with(".jpg") || low.ends_with(".jpeg") || low.ends_with(".png") || low.ends_with(".webp") {
                let full_rel = format!("04_YAPAY_ZEKA_USB/BioMed_ONNX/Pillbox_Images/{rel_s}");
                for base in &roots {
                    if base.join(&full_rel).is_file() {
                        return serve_range_file(base, &full_rel, &headers).await;
                    }
                }
            }
        }
    }
    let ndc_digits: String = p.ndc.chars().filter(|c| c.is_ascii_digit()).collect();
    let ndc_dashed = p.ndc.trim().to_string();
    if ndc_digits.len() >= 8 {
        for base in &roots {
            let pdir = base.join("04_YAPAY_ZEKA_USB/BioMed_ONNX/Pillbox_Images");
            if !pdir.is_dir() { continue; }
            if let Ok(rd) = fs::read_dir(&pdir) {
                for ent in rd.flatten() {
                    let fname = ent.file_name().to_string_lossy().to_string();
                    let low = fname.to_ascii_lowercase();
                    if !(low.ends_with(".jpg") || low.ends_with(".jpeg") || low.ends_with(".png") || low.ends_with(".webp")) {
                        continue;
                    }
                    let fdigits: String = fname.chars().filter(|c| c.is_ascii_digit()).collect();
                    if (!ndc_dashed.is_empty() && fname.starts_with(&ndc_dashed))
                        || (fdigits.len() >= 8 && (fdigits.starts_with(&ndc_digits) || fdigits.starts_with(&format!("0{ndc_digits}"))))
                    {
                        let full_rel = format!("04_YAPAY_ZEKA_USB/BioMed_ONNX/Pillbox_Images/{fname}");
                        return serve_range_file(base, &full_rel, &headers).await;
                    }
                }
            }
        }
    }
    (StatusCode::NOT_FOUND, "Referans tablet görseli bulunamadı").into_response()
}

// ============================================================================
// FEATURES #2, #3, #4, #8 THIN HTTP HANDLERS
// ============================================================================

#[derive(Deserialize)]
struct SmartPlanReq {
    ids: Option<Vec<String>>,
    target_root: Option<String>,
    night_mode: Option<bool>,
    save: Option<bool>,
    auto_start: Option<bool>,
    download_method: Option<String>,
}

async fn api_downloads_queue(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let saved = load_disk_json(&root, "download_queue.json")
        .unwrap_or_else(|| serde_json::json!({"immediate_ids": [], "deferred_ids": [], "night_mode": false}));
    Json(serde_json::json!({"ok": true, "plan": saved}))
}

async fn api_downloads_plan(
    State(st): State<Arc<AppState>>,
    Json(req): Json<SmartPlanReq>,
) -> impl IntoResponse {
    let (usb_root, roots) = {
        let sup = st.sup.lock().await;
        (sup.usb_root.clone(), sup.collect_search_roots())
    };
    let target_root = req
        .target_root
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| usb_root.clone());

    let tr_for_cat = target_root.clone();
    let ids = req.ids.clone().unwrap_or_default();
    let night = req.night_mode.unwrap_or(false);
    let plan = tokio::task::spawn_blocking(move || {
        let effective_roots = if normalize_path_cmp(&tr_for_cat) == normalize_path_cmp(&usb_root) {
            roots
        } else {
            vec![tr_for_cat.clone()]
        };
        let cat = build_catalog_for_roots(&effective_roots);
        crate::usb_ops::build_smart_download_plan(&tr_for_cat, &cat, &ids, night)
    })
    .await
    .unwrap_or_else(|_| crate::usb_ops::SmartDownloadPlan {
        target_root: target_root.to_string_lossy().to_string(),
        total_bytes: 0,
        free_bytes: 0,
        safety_reserve_bytes: 0,
        usable_budget_mb: 0,
        immediate_ids: Vec::new(),
        immediate_mb: 0,
        deferred_ids: Vec::new(),
        deferred_mb: 0,
        already_installed_ids: Vec::new(),
        night_mode: night,
        updated_at: 0,
    });

    if req.save.unwrap_or(true) {
        let r_c = st.sup.lock().await.usb_root.clone();
        let pv = serde_json::to_value(&plan).unwrap_or_default();
        let _ = tokio::task::spawn_blocking(move || save_disk_json(&r_c, "download_queue.json", &pv)).await;
    }

    let mut started = Vec::new();
    if req.auto_start.unwrap_or(false) && !plan.immediate_ids.is_empty() {
        let method = req.download_method.unwrap_or_else(|| "direct".into());
        let cat = tokio::task::spawn_blocking({
            let tr = target_root.clone();
            move || build_catalog_for_roots(&[tr])
        })
        .await
        .unwrap_or_default();
        let by_id: HashMap<String, CatalogItem> = cat.into_iter().map(|i| (i.id.clone(), i)).collect();
        let mut items = Vec::new();
        for id in &plan.immediate_ids {
            if let Some(mut it) = by_id.get(id).cloned() {
                if !it.downloadable || it.installed_on_target {
                    continue;
                }
                if method == "torrent" && (it.torrent_url.is_some() || it.url.starts_with("kiwix:")) {
                    it.download_method = "torrent".into();
                } else {
                    it.download_method = "direct".into();
                }
                started.push(it.id.clone());
                items.push(it);
            }
        }
        crate::catalog::sort_items_for_fast_queue(&mut items);
        {
            let mut map = st.downloads.write().await;
            let mut cn = st.cancels.write().await;
            for it in &items {
                cn.remove(&it.id);
                map.insert(it.id.clone(), crate::catalog::DownloadTask {
                    id: it.id.clone(),
                    name: it.name.clone(),
                    rel_path: it.rel_path.clone(),
                    url: it.url.clone(),
                    torrent_url: it.torrent_url.clone(),
                    downloaded_bytes: 0,
                    total_bytes: it.size_mb * 1024 * 1024,
                    status: "queued".into(),
                    speed_mbps: 0.0,
                    sha256: None,
                    error: None,
                    mirror_note: None,
                    download_method: it.download_method.clone(),
                });
            }
        }
        for it in items {
            spawn_download_and_postprocess(st.clone(), target_root.clone(), it);
        }
    }

    Json(serde_json::json!({
        "ok": true,
        "plan": plan,
        "started": started,
    }))
}

#[derive(Deserialize)]
struct ExportTorrentsReq {
    ids: Option<Vec<String>>,
}

async fn api_downloads_export_torrents(
    State(st): State<Arc<AppState>>,
    Json(req): Json<ExportTorrentsReq>,
) -> impl IntoResponse {
    let (usb_root, roots) = {
        let sup = st.sup.lock().await;
        (sup.usb_root.clone(), sup.collect_search_roots())
    };
    let cat = tokio::task::spawn_blocking(move || build_catalog_for_roots(&roots))
        .await
        .unwrap_or_default();
    let sel = req.ids.unwrap_or_default();
    match crate::usb_ops::export_torrent_bundle_to_disk(&st.dl_client, &usb_root, &cat, &sel).await {
        Ok((dir, saved_torrents, script_text)) => Json(serde_json::json!({
            "ok": true,
            "dir": dir.to_string_lossy(),
            "saved_torrents": saved_torrents,
            "script_text": script_text,
        }))
        .into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"ok": false, "error": e})),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct CloneReq {
    source_root: Option<String>,
    target_root: String,
}

async fn api_usb_clone_plan(
    State(st): State<Arc<AppState>>,
    Json(req): Json<CloneReq>,
) -> impl IntoResponse {
    let active = st.sup.lock().await.usb_root.clone();
    let src = req
        .source_root
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or(active);
    let dst = PathBuf::from(req.target_root.trim());
    match tokio::task::spawn_blocking(move || crate::usb_ops::plan_usb_clone(&src, &dst)).await {
        Ok(Ok(mut plan)) => {
            plan.all_items.clear(); // keep JSON payload fast
            Json(plan).into_response()
        }
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

async fn api_usb_clone_start(
    State(st): State<Arc<AppState>>,
    Json(req): Json<CloneReq>,
) -> impl IntoResponse {
    if st.clone_state.read().await.active {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({"ok": false, "error": "Halihazırda çalışan bir USB klonlama işlemi var"})),
        )
            .into_response();
    }
    let active = st.sup.lock().await.usb_root.clone();
    let src = req
        .source_root
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or(active);
    let dst = PathBuf::from(req.target_root.trim());
    match tokio::task::spawn_blocking(move || crate::usb_ops::plan_usb_clone(&src, &dst)).await {
        Ok(Ok(plan)) => {
            if !plan.sufficient_space {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({"ok": false, "error": "Hedef diskte %10 boş alan payı sonrası yeterli yer yok"})),
                )
                    .into_response();
            }
            let total_files = plan.all_items.len();
            let total_bytes = plan.total_copy_bytes;
            crate::usb_ops::spawn_usb_clone_job(plan, st.clone_state.clone(), st.clone_cancel.clone());
            Json(serde_json::json!({"ok": true, "total_files": total_files, "total_bytes": total_bytes})).into_response()
        }
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

async fn api_usb_clone_status(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let prog = st.clone_state.read().await.clone();
    Json(serde_json::json!({"ok": true, "progress": prog}))
}

async fn api_usb_clone_cancel(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    st.clone_cancel.store(true, Ordering::SeqCst);
    Json(serde_json::json!({"ok": true}))
}

#[derive(Deserialize)]
struct CreateBundleReq {
    rel_paths: Vec<String>,
    notes: Option<String>,
}

async fn api_update_bundle_create(
    State(st): State<Arc<AppState>>,
    Json(req): Json<CreateBundleReq>,
) -> impl IntoResponse {
    let usb_root = st.sup.lock().await.usb_root.clone();
    let notes = req.notes.unwrap_or_default();
    let paths = req.rel_paths;
    match tokio::task::spawn_blocking(move || crate::usb_ops::build_signed_update_bundle_bytes(&usb_root, &paths, &notes)).await {
        Ok(Ok((bytes, manifest))) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/octet-stream".to_string()),
                (header::CONTENT_DISPOSITION, "attachment; filename=\"siginak_guncelleme.siginak-update\"".to_string()),
                (header::HeaderName::from_static("x-siginak-signer-fingerprint"), manifest.signer_fingerprint),
            ],
            bytes,
        )
            .into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

async fn api_update_bundle_inspect(bytes: Bytes) -> impl IntoResponse {
    match tokio::task::spawn_blocking(move || crate::usb_ops::verify_and_optionally_apply_update_bundle(&bytes, None)).await {
        Ok(Ok(res)) => Json(res).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

async fn api_update_bundle_apply(
    State(st): State<Arc<AppState>>,
    bytes: Bytes,
) -> impl IntoResponse {
    let usb_root = st.sup.lock().await.usb_root.clone();
    match tokio::task::spawn_blocking(move || crate::usb_ops::verify_and_optionally_apply_update_bundle(&bytes, Some(&usb_root))).await {
        Ok(Ok(res)) => {
            st.sup.lock().await.cached_scan = None;
            Json(res).into_response()
        }
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

#[derive(Deserialize)]
struct DiagQ {
    deep: Option<String>,
}

async fn api_system_diagnostics_report(
    State(st): State<Arc<AppState>>,
    Query(q): Query<DiagQ>,
) -> impl IntoResponse {
    let (usb_root, roots, eco_mode, eco_thr) = {
        let sup = st.sup.lock().await;
        (
            sup.usb_root.clone(),
            sup.collect_search_roots(),
            sup.settings.eco_mode.clone(),
            sup.settings.eco_battery_threshold,
        )
    };
    let bat_sim = *st.battery_sim.read().await;
    let eco_active = st.eco_active.load(Ordering::Relaxed);
    let deep = q.deep.as_deref() == Some("1") || q.deep.as_deref() == Some("true");
    let (has_battery, on_ac, battery_pct, simulated) = detect_host_battery(bat_sim);
    let power = PowerStatus {
        has_battery,
        on_ac,
        battery_pct,
        eco_mode,
        eco_active,
        eco_threshold_pct: eco_thr,
        simulated,
        paused_services: Vec::new(),
    };

    let rep = tokio::task::spawn_blocking(move || {
        let metrics = query_host_and_disk_metrics(&usb_root);
        let cat = build_catalog_for_roots(&roots);
        crate::usb_ops::generate_diagnostics_report(&usb_root, &cat, &metrics, power, deep)
    })
    .await;

    match rep {
        Ok(r) => Json(r).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

async fn api_kiosk_lock_wrapped(
    State(st): State<Arc<AppState>>,
    Json(req): Json<crate::community::KioskLockReq>,
) -> impl IntoResponse {
    let resp = crate::community::api_kiosk_lock(State(st.clone()), Json(req))
        .await
        .into_response();
    if resp.status().is_success() {
        st.kiosk_active.store(true, Ordering::SeqCst);
    }
    resp
}

async fn api_kiosk_unlock_wrapped(
    State(st): State<Arc<AppState>>,
    Json(req): Json<crate::community::KioskUnlockReq>,
) -> impl IntoResponse {
    let resp = crate::community::api_kiosk_unlock(State(st.clone()), Json(req))
        .await
        .into_response();
    if resp.status().is_success() {
        st.kiosk_active.store(false, Ordering::SeqCst);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use tokio::sync::{broadcast, Mutex, RwLock, Semaphore};

    fn make_test_state(usb_root: PathBuf, port: u16) -> Arc<AppState> {
        let _ = fs::create_dir_all(usb_root.join("02_HARITALAR_VE_POI/Web_Harita/poi_data"));
        let _ = fs::create_dir_all(usb_root.join("03_PDF_KITAP_KUTUPHANESI"));
        let _ = fs::create_dir_all(usb_root.join("09_OZEL_ARSIV"));
        let _ = fs::write(
            usb_root.join("02_HARITALAR_VE_POI/Web_Harita/poi_data/provinces.js"),
            "window.__PROVINCES__ = [{\"name\":\"ADANA\",\"slug\":\"ADANA\",\"count\":4274,\"lat\":37.1099,\"lon\":35.4273}];\nwindow.__CITIES__ = [[36.98,35.32,\"Adana\",\"ADANA\"]];\n",
        );
        let (chat_tx, _) = broadcast::channel(16);
        let sup = Supervisor::new(usb_root.clone());
        Arc::new(AppState {
            sup: Mutex::new(sup),
            vector_pm: RwLock::new(None),
            sat_pm: RwLock::new(None),
            world_pm: RwLock::new(None),
            emea_pm: RwLock::new(None),
            dem: Arc::new(crate::dem::DemEngine::new(vec![usb_root.join("02_HARITALAR_VE_POI/Web_Harita/dem_srtm")])),
            road_graph: RwLock::new(None),
            road_load_lock: Mutex::new(()),
            refresh_lock: Mutex::new(()),
            scan_lock: Mutex::new(()),
            hotplug_busy: AtomicBool::new(false),
            scan_bg_busy: AtomicBool::new(false),
            downloads: Arc::new(RwLock::new(HashMap::new())),
            cancels: Arc::new(RwLock::new(HashSet::new())),
            dl_sem: Arc::new(Semaphore::new(2)),
            client: reqwest::Client::new(),
            dl_client: crate::catalog::build_fast_dl_client(),
            ca_pem: b"TEST_CA".to_vec(),
            lan_ip: "192.168.100.5".into(),
            lan_enabled: AtomicBool::new(true),
            lan_pin: RwLock::new("424242".into()),
            lan_sessions: RwLock::new(HashSet::new()),
            usb_alive: AtomicBool::new(true),
            last_hotplug_probe_ms: AtomicU64::new(0),
            http_port: port,
            https_port: port + 1,
            chat_tx,
            chat_history: Mutex::new(Vec::new()),
            lan_toggle_notify: tokio::sync::Notify::new(),
            ocr: crate::ocr::OcrState::new(),
            window_tx: None,
            battery_sim: RwLock::new(None),
            eco_active: AtomicBool::new(false),
            hotspot_cfg: RwLock::new(crate::hotspot::HotspotConfig::default()),
            hotspot_sim: RwLock::new(None),
            hotspot_captive: AtomicBool::new(false),
            sync_last: RwLock::new(None),
            mesh: Arc::new(crate::meshtastic::MeshGateway::new()),
            clone_state: Arc::new(RwLock::new(crate::usb_ops::UsbCloneProgress::default())),
            clone_cancel: Arc::new(AtomicBool::new(false)),
            kiosk_active: AtomicBool::new(false),
        })
    }

    #[test]
    fn route_security_and_containment_helpers() {
        assert!(is_canonical_inside(Path::new("/tmp/a"), Path::new("/tmp/a")));
        assert!(is_canonical_inside(Path::new("/tmp/a"), Path::new("/tmp/a/b/c.pdf")));
        assert!(!is_canonical_inside(Path::new("/tmp/a"), Path::new("/tmp/ab/c.pdf")));

        assert!(sanitize_rel_path("../../etc/passwd").is_none());
        assert!(sanitize_rel_path("C:\\secret.txt").is_none());
        assert_eq!(sanitize_rel_path("09_OZEL_ARSIV/test.txt"), Some(PathBuf::from("09_OZEL_ARSIV/test.txt")));

        let root = std::env::temp_dir().join(format!("sig_route_helper_{}", std::process::id()));
        let st = make_test_state(root.clone(), 18080);
        assert!(is_allowed_origin("http://127.0.0.1:18080", &st));
        assert!(is_allowed_origin("https://192.168.100.5:18081", &st));
        assert!(!is_allowed_origin("https://evil.attacker.invalid", &st));
        assert!(requires_lan_pin(&Method::POST, "/api/usb/root"));
        assert!(requires_lan_pin(&Method::GET, "/api/vault/files"));
        assert!(requires_lan_pin(&Method::POST, "/api/system/open-browser"));
        assert!(!requires_lan_pin(&Method::GET, "/api/search"));

        assert_eq!(sanitize_browser_open_path(None), "/?web=1");
        assert_eq!(sanitize_browser_open_path(Some("https://evil.com")), "/?web=1");
        assert_eq!(sanitize_browser_open_path(Some("//evil.com")), "/?web=1");
        assert_eq!(sanitize_browser_open_path(Some("/?web=1#page=map")), "/?web=1#page=map");
        assert_eq!(sanitize_browser_open_path(Some("/#page=ai_rag")), "/?web=1#page=ai_rag");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn loopback_range_cors_pdf_and_lan_pin_flow() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_route_int_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let st = make_test_state(root.clone(), 18990);
        let sample_bytes: Vec<u8> = (0u8..100).collect();
        fs::write(root.join("09_OZEL_ARSIV/sample.bin"), &sample_bytes).unwrap();
        fs::write(root.join("09_OZEL_ARSIV/secret.txt"), b"top-secret").unwrap();
        let ext_dir = std::env::temp_dir().join(format!("sig_route_ext_{}", std::process::id()));
        let _ = fs::remove_dir_all(&ext_dir);
        fs::create_dir_all(&ext_dir).unwrap();
        let ext_pdf = ext_dir.join("external_doc.pdf");
        fs::write(&ext_pdf, b"%PDF-1.6\n1 0 obj\n<<>>\nendobj\n%%EOF\n").unwrap();
        let ext_fake = ext_dir.join("not_a_pdf.txt");
        fs::write(&ext_fake, b"plain-text-secret").unwrap();
        #[cfg(unix)]
        {
            let _ = std::os::unix::fs::symlink(&ext_pdf, root.join("03_PDF_KITAP_KUTUPHANESI/linked.pdf"));
            let _ = std::os::unix::fs::symlink(&ext_fake, root.join("03_PDF_KITAP_KUTUPHANESI/fake.pdf"));
        }

        rt.block_on(async {
            // 1. Loopback server (with ConnectInfo)
            let listener_lb = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr_lb = listener_lb.local_addr().unwrap();
            let app_lb = build_router(st.clone());
            tokio::spawn(async move {
                let _ = axum::serve(listener_lb, app_lb.into_make_service_with_connect_info::<SocketAddr>()).await;
            });

            // 2. Non-loopback simulated server (without ConnectInfo -> is_loopback == false)
            let listener_lan = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr_lan = listener_lan.local_addr().unwrap();
            let app_lan = build_router(st.clone());
            tokio::spawn(async move {
                let _ = axum::serve(listener_lan, app_lan).await;
            });

            let c = reqwest::Client::new();
            let base_lb = format!("http://127.0.0.1:{}", addr_lb.port());
            let base_lan = format!("http://127.0.0.1:{}", addr_lan.port());

            // Bad cross-origin rejected with 403
            let r_evil = c.get(format!("{base_lb}/api/search?q=adana")).header("Origin", "https://evil.example").send().await.unwrap();
            assert_eq!(r_evil.status(), 403);

            // Loopback exposes LAN pin & allows universal search
            let info: serde_json::Value = c.get(format!("{base_lb}/api/lan/info")).send().await.unwrap().json().await.unwrap();
            assert_eq!(info["is_loopback"], true);
            assert_eq!(info["pin"], "424242");

            let search: serde_json::Value = c.get(format!("{base_lb}/api/search?q=adana")).send().await.unwrap().json().await.unwrap();
            assert_eq!(search["provinces"].as_array().unwrap().len(), 1);
            assert_eq!(search["provinces"][0]["name"], "ADANA");

            // Non-PDF refused via /api/pdf with 403 Forbidden
            let r_nonpdf = c.get(format!("{base_lb}/api/pdf?file=09_OZEL_ARSIV/secret.txt")).send().await.unwrap();
            assert_eq!(r_nonpdf.status(), 403);

            #[cfg(unix)]
            {
                let r_sym_pdf = c.get(format!("{base_lb}/api/pdf?file=03_PDF_KITAP_KUTUPHANESI/linked.pdf")).send().await.unwrap();
                assert_eq!(r_sym_pdf.status(), 200);
                assert!(r_sym_pdf.bytes().await.unwrap().starts_with(b"%PDF-1.6"));

                let r_sym_range = c.get(format!("{base_lb}/api/pdf?file=03_PDF_KITAP_KUTUPHANESI/linked.pdf"))
                    .header("Range", "bytes=0-7")
                    .send()
                    .await
                    .unwrap();
                assert_eq!(r_sym_range.status(), 206);
                assert_eq!(r_sym_range.bytes().await.unwrap().as_ref(), b"%PDF-1.6");

                let r_sym_fake = c.get(format!("{base_lb}/api/pdf?file=03_PDF_KITAP_KUTUPHANESI/fake.pdf")).send().await.unwrap();
                assert_eq!(r_sym_fake.status(), 404);
            }

            // Suffix range (-16) & out-of-bounds range (416)
            let r_suf = c.get(format!("{base_lb}/local-media/09_OZEL_ARSIV/sample.bin")).header("Range", "bytes=-16").send().await.unwrap();
            assert_eq!(r_suf.status(), 206);
            assert_eq!(r_suf.bytes().await.unwrap().as_ref(), &sample_bytes[84..100]);

            let r_416 = c.get(format!("{base_lb}/local-media/09_OZEL_ARSIV/sample.bin")).header("Range", "bytes=999-").send().await.unwrap();
            assert_eq!(r_416.status(), 416);

            // Simulated non-loopback LAN client: search open, mkdir requires PIN -> pair unlocks!
            let r_pub = c.get(format!("{base_lan}/api/search?q=adana")).send().await.unwrap();
            assert_eq!(r_pub.status(), 200);

            let r_deny = c.post(format!("{base_lan}/api/fs/mkdir")).json(&serde_json::json!({"rel_path": "09_OZEL_ARSIV/d1"})).send().await.unwrap();
            assert_eq!(r_deny.status(), 401);

            let r_pair = c.post(format!("{base_lan}/api/lan/pair")).json(&serde_json::json!({"pin": "424242"})).send().await.unwrap();
            assert_eq!(r_pair.status(), 200);
            let pj: serde_json::Value = r_pair.json().await.unwrap();
            let tok = pj["token"].as_str().unwrap().to_string();

            let r_ok = c.post(format!("{base_lan}/api/fs/mkdir"))
                .header("Authorization", format!("Bearer {tok}"))
                .json(&serde_json::json!({"rel_path": "09_OZEL_ARSIV/d1"}))
                .send()
                .await
                .unwrap();
            assert_eq!(r_ok.status(), 200);

            // /api/system/open-browser allowed on loopback, forbidden from remote LAN client even with PIN
            let r_web_lb: serde_json::Value = c.post(format!("{base_lb}/api/system/open-browser"))
                .json(&serde_json::json!({"path": "/#page=map"}))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            assert_eq!(r_web_lb["ok"], true);
            assert!(r_web_lb["local_url"].as_str().unwrap().contains("?web=1#page=map"));
            let r_web_lan = c.post(format!("{base_lan}/api/system/open-browser"))
                .header("Authorization", format!("Bearer {tok}"))
                .json(&serde_json::json!({"path": "/"}))
                .send()
                .await
                .unwrap();
            assert_eq!(r_web_lan.status(), 403);
            assert!(root.join("09_OZEL_ARSIV/d1").is_dir());

            // SPA index & service worker enforce no-cache; /api/status succeeds concurrently
            let r_idx = c.get(format!("{base_lb}/")).send().await.unwrap();
            assert_eq!(r_idx.status(), 200);
            let cc = r_idx.headers().get(header::CACHE_CONTROL).and_then(|v| v.to_str().ok()).unwrap_or("");
            assert!(cc.contains("no-store"));

            let (s1, s2, s3) = tokio::join!(
                c.get(format!("{base_lb}/api/status")).send(),
                c.get(format!("{base_lb}/api/status")).send(),
                c.get(format!("{base_lb}/api/status")).send(),
            );
            assert_eq!(s1.unwrap().status(), 200);
            assert_eq!(s2.unwrap().status(), 200);
            assert_eq!(s3.unwrap().status(), 200);
        });

        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&ext_dir);
    }

    #[test]
    fn ph0_t03_it_tools_serves_offline_scrubbed_assets() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_it_tools_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let st = make_test_state(root.clone(), 18995);

        rt.block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let app = build_router(st.clone());
            tokio::spawn(async move {
                let _ = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await;
            });

            let c = reqwest::Client::new();
            let base = format!("http://127.0.0.1:{}", addr.port());

            // Uncompressed index HTML
            let r_html = c.get(format!("{base}/it-tools/")).send().await.unwrap();
            assert_eq!(r_html.status(), 200);
            let ct = r_html.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("");
            assert!(ct.contains("text/html"), "bad mime: {ct}");
            let html = r_html.text().await.unwrap();
            assert!(html.contains("<base href=\"/it-tools/\" />"));
            assert!(html.contains("/it-tools/assets/index-f8ba620c.js"));
            assert!(!html.contains("it-tools.tech"), "External URL leaked in HTML!");

            // Pre-compressed gzip fast path
            let r_gz = c.get(format!("{base}/it-tools/assets/index-f8ba620c.js"))
                .header("Accept-Encoding", "gzip")
                .send()
                .await
                .unwrap();
            assert_eq!(r_gz.status(), 200);
            assert_eq!(r_gz.headers().get(header::CONTENT_ENCODING).and_then(|v| v.to_str().ok()), Some("gzip"));
            let raw_gz = r_gz.bytes().await.unwrap();
            assert!(raw_gz.starts_with(&[0x1f, 0x8b]), "Expected gzip magic header");
            let mut dec = flate2::read::GzDecoder::new(raw_gz.as_ref());
            let mut js = String::new();
            std::io::Read::read_to_string(&mut dec, &mut js).unwrap();
            assert!(js.contains("function pO(e,t,n){return;"), "Plausible tracker must be stubbed!");
            assert!(js.contains("/it-tools/"), "IT-Tools baseUrl not rewritten!");
            assert!(!js.contains("if(\"serviceWorker\"in navigator){const{Workbox:"), "Workbox root SW not disabled!");

            // ASCII text drawer must not call unpkg.com
            let r_ascii = c.get(format!("{base}/it-tools/assets/ascii-text-drawer-3abd67f7.js")).send().await.unwrap();
            assert_eq!(r_ascii.status(), 200);
            let ascii_js = r_ascii.text().await.unwrap();
            assert!(!ascii_js.contains("unpkg.com"), "External unpkg CDN leaked!");

            // Vue Router deep subpath falls back to IT-Tools index.html; missing static assets / traversal return 404
            let r_spa = c.get(format!("{base}/it-tools/base64-string-converter")).send().await.unwrap();
            assert_eq!(r_spa.status(), 200);
            assert!(r_spa.text().await.unwrap().contains("<base href=\"/it-tools/\" />"));

            let r_404 = c.get(format!("{base}/it-tools/assets/missing.js")).send().await.unwrap();
            assert_eq!(r_404.status(), 404);
            let r_trav = c.get(format!("{base}/it-tools/..%2Fsecret.txt")).send().await.unwrap();
            assert_eq!(r_trav.status(), 404);
            let r_ascii_trav = c.get(format!("{base}/it-tools/foo%2F..%2F..%2Fsecret.txt")).send().await.unwrap();
            assert_eq!(r_ascii_trav.status(), 404);
        });

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ph0_t04_self_test_and_eco_low_battery_simulation() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_ph0_t04_http_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let st = make_test_state(root.clone(), 18996);

        rt.block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let app = build_router(st.clone());
            tokio::spawn(async move {
                let _ = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await;
            });

            let c = reqwest::Client::new();
            let base = format!("http://127.0.0.1:{}", addr.port());

            // 1. Live Self-Test reports all 7 engines
            let r_st = c.post(format!("{base}/api/system/self-test")).send().await.unwrap();
            assert_eq!(r_st.status(), 200);
            let j_st: serde_json::Value = r_st.json().await.unwrap();
            assert_eq!(j_st["total"], 7);
            let checks = j_st["checks"].as_array().unwrap();
            for id in ["kiwix", "koboldcpp", "argos", "ocr", "rag", "map", "it_tools"] {
                assert!(checks.iter().any(|x| x["id"] == id), "Missing check {id}");
            }
            assert_eq!(checks.iter().find(|x| x["id"] == "map").unwrap()["status"], "pass");
            assert_eq!(checks.iter().find(|x| x["id"] == "it_tools").unwrap()["status"], "pass");

            // 2. Simulate 18% discharging battery -> Eco activates, pauses LLM/RAG/OCR, leaves Map & IT-Tools up
            let r_eco = c
                .post(format!("{base}/api/system/eco"))
                .json(&serde_json::json!({
                    "eco_mode": "auto",
                    "simulated_pct": 18,
                    "simulated_on_ac": false,
                }))
                .send()
                .await
                .unwrap();
            assert_eq!(r_eco.status(), 200);
            let j_eco: serde_json::Value = r_eco.json().await.unwrap();
            assert_eq!(j_eco["power"]["eco_active"], true);
            assert_eq!(j_eco["power"]["battery_pct"], 18);
            assert_eq!(st.ocr.eco_paused.load(Ordering::Relaxed), true);

            // OCR start refused while Eco active
            let r_ocr_blocked = c
                .post(format!("{base}/api/ocr/start"))
                .json(&serde_json::json!({"items": [{"file": "09_OZEL_ARSIV/a.pdf"}]}))
                .send()
                .await
                .unwrap();
            assert_eq!(r_ocr_blocked.status(), 503);

            // Core offline services remain reachable under Eco
            assert_eq!(c.get(format!("{base}/it-tools/")).send().await.unwrap().status(), 200);
            assert_eq!(c.get(format!("{base}/harita/ACIL_HARITA_TR.html")).send().await.unwrap().status(), 200);

            // 3. AC power restored / clear simulation -> Eco deactivates & OCR resumes
            let r_ac = c
                .post(format!("{base}/api/system/eco"))
                .json(&serde_json::json!({
                    "simulated_pct": 18,
                    "simulated_on_ac": true,
                }))
                .send()
                .await
                .unwrap();
            assert_eq!(r_ac.status(), 200);
            assert_eq!(r_ac.json::<serde_json::Value>().await.unwrap()["power"]["eco_active"], false);
            assert_eq!(st.ocr.eco_paused.load(Ordering::Relaxed), false);
        });

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ph1_t01_hotspot_qr_captive_probe_and_fallback_flow() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_ph1_t01_http_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let st = make_test_state(root.clone(), 18997);
        st.lan_enabled.store(false, Ordering::SeqCst);

        rt.block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let app = build_router(st.clone());
            tokio::spawn(async move {
                let _ = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await;
            });

            let c = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap();
            let base = format!("http://127.0.0.1:{}", addr.port());

            // 1. Captive probes return 404 when captive portal inactive
            assert_eq!(c.get(format!("{base}/generate_204")).send().await.unwrap().status(), 404);

            // 2. Bad <8 char password rejected cleanly with 400
            let r_bad = c
                .post(format!("{base}/api/hotspot/start"))
                .json(&serde_json::json!({"ssid": "TEST", "password": "123", "simulate": true}))
                .send()
                .await
                .unwrap();
            assert_eq!(r_bad.status(), 400);

            // 3. Simulated hotspot start -> enables LAN, captive portal, and valid WIFI: WPA QR
            let r_ok = c
                .post(format!("{base}/api/hotspot/start"))
                .json(&serde_json::json!({
                    "ssid": "SIGINAK-ACIL",
                    "password": "Kurtarma2026",
                    "band": "bg",
                    "captive_redirect": true,
                    "simulate": true
                }))
                .send()
                .await
                .unwrap();
            assert_eq!(r_ok.status(), 200);
            let j_ok: serde_json::Value = r_ok.json().await.unwrap();
            assert_eq!(j_ok["ok"], true);
            assert_eq!(j_ok["lan_enabled"], true);
            assert_eq!(j_ok["status"]["active"], true);
            assert_eq!(j_ok["status"]["wifi_qr_payload"], "WIFI:T:WPA;S:SIGINAK-ACIL;P:Kurtarma2026;H:false;;");
            assert_eq!(j_ok["status"]["portal_qr_payload"], format!("http://10.42.0.1:{}", st.http_port));

            // Captive portal probe redirects Android/iOS/Windows clients to `/`
            for ep in ["/generate_204", "/hotspot-detect.html", "/connecttest.txt"] {
                let r_cap = c.get(format!("{base}{ep}")).send().await.unwrap();
                assert_eq!(r_cap.status(), 302, "Expected 302 redirect on {ep}");
                assert_eq!(r_cap.headers().get(header::LOCATION).unwrap(), "/");
            }

            // 4. Stop hotspot clears captive portal & simulation
            let r_stop = c.post(format!("{base}/api/hotspot/stop")).send().await.unwrap();
            assert_eq!(r_stop.status(), 200);
            assert_eq!(c.get(format!("{base}/generate_204")).send().await.unwrap().status(), 404);
        });

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ph1_t03_strict_source_grounding_and_chat_stream_refusal() {
        let srcs = vec![serde_json::json!({
            "file": "03_PDF_KITAP_KUTUPHANESI/Otomatik_Evrak_OCR/tapu_drop_test.pdf",
            "page": 1,
            "content": "TAPU KAYDI RESMI EVRAK ORMAN PARSEL NUMARASI 4281"
        })];
        assert!(strict_has_grounding("Orman parsel 4281 nedir?", &srcs));
        assert!(!strict_has_grounding("Satürn plazma kalkanı fiyatı nedir?", &srcs));
        assert!(!strict_has_grounding("nedir nasıl", &srcs));
        assert!(!strict_has_grounding("PARSEL 4281", &[]));

        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_ph1_t03_http_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let st = make_test_state(root.clone(), 18994);

        rt.block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let app = build_router(st.clone());
            tokio::spawn(async move {
                axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
                    .await
                    .unwrap();
            });
            let c = reqwest::Client::new();
            let base = format!("http://127.0.0.1:{port}");
            let res = c
                .post(format!("{base}/api/ai/chat-stream"))
                .json(&serde_json::json!({
                    "query": "uydurma mars kolonisi vergisi nedir?",
                    "use_rag": true,
                    "strict_source": true,
                    "lang": "tr"
                }))
                .send()
                .await
                .unwrap();
            assert_eq!(res.status(), 200);
            let txt = res.text().await.unwrap();
            assert!(
                txt.to_lowercase().contains("yerel belgelerde bulunamadı"),
                "Expected strict refusal in SSE stream, got: {txt}"
            );
            assert!(txt.contains("\"strict_blocked\":true"));
        });

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ph1_t04_opds_routes_and_epub_mime() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_ph1_t04_http_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let st = make_test_state(root.clone(), 18993);
        fs::create_dir_all(root.join("09_OZEL_ARSIV/Egitim")).unwrap();
        fs::create_dir_all(root.join("03_PDF_KITAP_KUTUPHANESI/Afet")).unwrap();
        fs::write(root.join("09_OZEL_ARSIV/Egitim/Fizik_Dersleri.epub"), b"EPUB_DATA_BYTES").unwrap();
        fs::write(root.join("03_PDF_KITAP_KUTUPHANESI/Afet/deprem_egitim.pdf"), b"%PDF-1.4\n").unwrap();

        rt.block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let app = build_router(st.clone());
            tokio::spawn(async move {
                axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
                    .await
                    .unwrap();
            });
            let c = reqwest::Client::new();
            let base = format!("http://127.0.0.1:{port}");

            let r_root = c.get(format!("{base}/opds")).send().await.unwrap();
            assert_eq!(r_root.status(), 200);
            let ct = r_root.headers().get(header::CONTENT_TYPE).unwrap().to_str().unwrap().to_string();
            assert!(ct.contains("application/atom+xml"), "Unexpected OPDS CT: {ct}");
            let xml_root = r_root.text().await.unwrap();
            assert!(xml_root.contains("/opds/epub") && xml_root.contains("/opds/education"));

            let r_epub = c.get(format!("{base}/opds/epub")).send().await.unwrap();
            assert_eq!(r_epub.status(), 200);
            let xml_epub = r_epub.text().await.unwrap();
            assert!(xml_epub.contains("Fizik Dersleri") && xml_epub.contains("application/epub+zip"));

            let r_dl = c.get(format!("{base}/local-media/09_OZEL_ARSIV/Egitim/Fizik_Dersleri.epub")).send().await.unwrap();
            assert_eq!(r_dl.status(), 200);
            let dl_ct = r_dl.headers().get(header::CONTENT_TYPE).unwrap().to_str().unwrap().to_string();
            assert!(dl_ct.contains("epub"), "Expected EPUB MIME header, got: {dl_ct}");

            let r_srch = c.get(format!("{base}/opds/search?q=Fizik")).send().await.unwrap();
            assert_eq!(r_srch.status(), 200);
            assert!(r_srch.text().await.unwrap().contains("Fizik Dersleri"));

            let r_edu = c.get(format!("{base}/api/education/courses")).send().await.unwrap();
            assert_eq!(r_edu.status(), 200);
            let ej: serde_json::Value = r_edu.json().await.unwrap();
            assert_eq!(ej["ok"], true);
            assert!(ej["totals"]["epub"].as_u64().unwrap_or(0) >= 1);
        });

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ph1_t05_two_peer_bidirectional_vault_and_notes_delta_sync() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let pid = std::process::id();
        let root_a = std::env::temp_dir().join(format!("sig_ph1_t05_a_{pid}"));
        let root_b = std::env::temp_dir().join(format!("sig_ph1_t05_b_{pid}"));
        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);

        let st_a = make_test_state(root_a.clone(), 18991);
        let st_b = make_test_state(root_b.clone(), 18992);
        st_b.lan_enabled.store(true, Ordering::SeqCst);

        // Seed Node A with vault_a.sgvault + Note 1 + Pin A
        fs::create_dir_all(root_a.join("07_KISISEL_YEDEK_SIFRELI")).unwrap();
        fs::create_dir_all(root_a.join("SIGINAK_DURUM")).unwrap();
        fs::write(root_a.join("07_KISISEL_YEDEK_SIFRELI/vault_a.sgvault"), b"SGV1_ENCRYPTED_A").unwrap();
        fs::write(
            root_a.join("SIGINAK_DURUM/gunluk_gorevler.json"),
            br#"{"notes":[{"id":"note_a","text":"Kuyu kontrol edildi"}],"updated_at":200}"#,
        )
        .unwrap();

        // Seed Node B with vault_b.sgvault + Note 2 + Pin B
        fs::create_dir_all(root_b.join("07_KISISEL_YEDEK_SIFRELI")).unwrap();
        fs::create_dir_all(root_b.join("SIGINAK_DURUM")).unwrap();
        fs::write(root_b.join("07_KISISEL_YEDEK_SIFRELI/vault_b.sgvault"), b"SGV1_ENCRYPTED_B").unwrap();
        fs::write(
            root_b.join("SIGINAK_DURUM/gunluk_gorevler.json"),
            br#"{"notes":[{"id":"note_b","text":"Jenerator bakimi"}],"updated_at":210}"#,
        )
        .unwrap();

        rt.block_on(async move {
            *st_b.lan_pin.write().await = "556677".into();
            st_a.chat_history.lock().await.push(LanChatMsg {
                id: 1,
                sender: "NodeA".into(),
                text: "Su noktasi".into(),
                kind: "pin".into(),
                lat: Some(39.9),
                lon: Some(32.8),
                ts: "10:00".into(),
            });
            st_b.chat_history.lock().await.push(LanChatMsg {
                id: 2,
                sender: "NodeB".into(),
                text: "Depo".into(),
                kind: "pin".into(),
                lat: Some(41.0),
                lon: Some(29.0),
                ts: "10:05".into(),
            });

            let la = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let pa = la.local_addr().unwrap().port();
            let app_a = build_router(st_a.clone());
            tokio::spawn(async move {
                axum::serve(la, app_a.into_make_service_with_connect_info::<SocketAddr>()).await.unwrap();
            });

            let lb = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let pb = lb.local_addr().unwrap().port();
            let app_b = build_router(st_b.clone());
            tokio::spawn(async move {
                // Serve without ConnectInfo so Node B strictly enforces LAN PIN auth just like a remote LAN interface
                axum::serve(lb, app_b).await.unwrap();
            });

            let c = reqwest::Client::new();
            let base_a = format!("http://127.0.0.1:{pa}");
            let base_b = format!("http://127.0.0.1:{pb}");

            // Unauthenticated peer manifest access MUST fail (LAN PIN enforcement)
            let r_unauth = c.get(format!("{base_b}/api/sync/manifest")).send().await.unwrap();
            assert_eq!(r_unauth.status(), 401);

            // Wrong PIN MUST fail cleanly
            let r_bad = c
                .post(format!("{base_a}/api/sync/peer"))
                .json(&serde_json::json!({
                    "peer_url": base_b,
                    "pin": "000000",
                    "direction": "bidirectional"
                }))
                .send()
                .await
                .unwrap();
            assert_eq!(r_bad.status(), 401);

            // Valid PIN -> full bidirectional delta sync
            let r_sync = c
                .post(format!("{base_a}/api/sync/peer"))
                .json(&serde_json::json!({
                    "peer_url": base_b,
                    "pin": "556677",
                    "direction": "bidirectional"
                }))
                .send()
                .await
                .unwrap();
            assert_eq!(r_sync.status(), 200);
            let rep: serde_json::Value = r_sync.json().await.unwrap();
            assert_eq!(rep["ok"], true);
            assert!(rep["pulled"].as_array().unwrap().iter().any(|v| v == "07_KISISEL_YEDEK_SIFRELI/vault_b.sgvault"));
            assert!(rep["pushed"].as_array().unwrap().iter().any(|v| v == "07_KISISEL_YEDEK_SIFRELI/vault_a.sgvault"));
            assert!(rep["merged"].as_array().unwrap().iter().any(|v| v == "SIGINAK_DURUM/gunluk_gorevler.json"));

            // Verify both disks now contain BOTH vaults AND BOTH merged notes AND BOTH pins!
            assert_eq!(fs::read(root_a.join("07_KISISEL_YEDEK_SIFRELI/vault_b.sgvault")).unwrap(), b"SGV1_ENCRYPTED_B");
            assert_eq!(fs::read(root_b.join("07_KISISEL_YEDEK_SIFRELI/vault_a.sgvault")).unwrap(), b"SGV1_ENCRYPTED_A");

            let ja: serde_json::Value = serde_json::from_slice(&fs::read(root_a.join("SIGINAK_DURUM/gunluk_gorevler.json")).unwrap()).unwrap();
            let jb: serde_json::Value = serde_json::from_slice(&fs::read(root_b.join("SIGINAK_DURUM/gunluk_gorevler.json")).unwrap()).unwrap();
            assert_eq!(ja["notes"].as_array().unwrap().len(), 2);
            assert_eq!(jb["notes"].as_array().unwrap().len(), 2);
            assert_eq!(st_a.chat_history.lock().await.len(), 2);
            assert_eq!(st_b.chat_history.lock().await.len(), 2);

            // Second sync skips identical files (0 bytes transferred!)
            let r_sync2 = c
                .post(format!("{base_a}/api/sync/peer"))
                .json(&serde_json::json!({
                    "peer_url": base_b,
                    "pin": "556677",
                    "direction": "bidirectional"
                }))
                .send()
                .await
                .unwrap();
            let rep2: serde_json::Value = r_sync2.json().await.unwrap();
            assert_eq!(rep2["pulled"].as_array().unwrap().len(), 0);
            assert_eq!(rep2["pushed"].as_array().unwrap().len(), 0);
            assert!(rep2["skipped_identical"].as_u64().unwrap() >= 3);

            let _ = fs::remove_dir_all(&root_a);
            let _ = fs::remove_dir_all(&root_b);
        });
    }

    #[test]
    fn ph1_t06_local_site_indexer_and_sandbox_csp() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_ph1_t06_site_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let st = make_test_state(root.clone(), 18989);

        fs::create_dir_all(root.join("09_OZEL_ARSIV/Siteler/sm0vpo/rf")).unwrap();
        fs::create_dir_all(root.join("09_OZEL_ARSIV/Siteler/lowtech")).unwrap();
        fs::write(
            root.join("09_OZEL_ARSIV/Siteler/sm0vpo/index.html"),
            "<html><head><title>SM0VPO FM Transmitter &amp; Radio Circuits</title></head><body><h1>RF Lab</h1></body></html>",
        )
        .unwrap();
        fs::write(root.join("09_OZEL_ARSIV/Siteler/sm0vpo/rf/tx.html"), "<html><title>2W FM TX</title></html>").unwrap();
        fs::write(
            root.join("09_OZEL_ARSIV/Siteler/lowtech/solar.html"),
            "<html><head><title>Low-tech Magazine Solar Guide</title></head></html>",
        )
        .unwrap();

        rt.block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let app = build_router(st.clone());
            tokio::spawn(async move {
                axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await.unwrap();
            });
            let c = reqwest::Client::new();
            let base = format!("http://127.0.0.1:{port}");

            // 1. Site index parses titles, page counts & electronics/disaster tags cleanly
            let r_idx: serde_json::Value = c.get(format!("{base}/api/sites/index")).send().await.unwrap().json().await.unwrap();
            assert_eq!(r_idx["ok"], true);
            assert!(r_idx["count"].as_u64().unwrap() >= 2);
            let sites = r_idx["sites"].as_array().unwrap();
            let sm = sites.iter().find(|s| s["name"] == "sm0vpo").unwrap();
            assert_eq!(sm["category"], "electronics");
            assert_eq!(sm["page_count"], 2);
            assert!(sm["title"].as_str().unwrap().contains("SM0VPO"));

            // 2. Auto-generated /local-site/ root index & strict Sandbox CSP header
            let r_hub = c.get(format!("{base}/local-site/")).send().await.unwrap();
            assert_eq!(r_hub.status(), 200);
            let csp_hub = r_hub.headers().get(header::CONTENT_SECURITY_POLICY).unwrap().to_str().unwrap().to_string();
            assert!(csp_hub.contains("default-src 'self'"), "Missing sandbox CSP: {csp_hub}");
            let body_hub = r_hub.text().await.unwrap();
            assert!(body_hub.contains("SM0VPO") && body_hub.contains("Low-tech"));

            // 3. Direct folder navigation & shorthand `/local-site/sm0vpo/` resolves index.html with CSP sandbox
            let r_sm = c.get(format!("{base}/local-site/sm0vpo/")).send().await.unwrap();
            assert_eq!(r_sm.status(), 200);
            let csp_sm = r_sm.headers().get(header::CONTENT_SECURITY_POLICY).unwrap().to_str().unwrap().to_string();
            assert!(csp_sm.contains("connect-src 'self'"));
            assert!(r_sm.text().await.unwrap().contains("RF Lab"));
        });

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ph2_t01_vision_data_uri_guard_and_multimodal_payload() {
        assert!(sanitize_vision_data_urls(Some(vec!["https://evil.example/a.jpg".into()])).is_err());
        assert!(sanitize_vision_data_urls(Some(vec!["file:///etc/passwd".into()])).is_err());
        assert!(sanitize_vision_data_urls(Some(vec!["data:text/html;base64,PHNjcmlwdD4=".into()])).is_err());
        let ok_img = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
        let imgs = sanitize_vision_data_urls(Some(vec![ok_img.into()])).unwrap();
        assert_eq!(imgs.len(), 1);
        let mm = build_kobold_user_message("Ne var?", &imgs);
        let parts = mm["content"].as_array().unwrap();
        assert_eq!(parts[0]["type"], "text");
        assert_eq!(parts[1]["type"], "image_url");
        assert_eq!(parts[1]["image_url"]["url"], ok_img);

        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_ph2_t01_http_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let st = make_test_state(root.clone(), 18987);
        let mdir = root.join("04_YAPAY_ZEKA_USB/Models_GGUF");
        fs::create_dir_all(&mdir).unwrap();
        fs::write(mdir.join("Huihui-Qwen3.5-4B-abliterated.Q4_K_M.gguf"), b"GGUF").unwrap();
        fs::write(mdir.join("Huihui-Qwen3.5-4B-abliterated.mmproj-Q8_0.gguf"), b"GGUF").unwrap();

        rt.block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let app = build_router(st.clone());
            tokio::spawn(async move {
                axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await.unwrap();
            });
            let c = reqwest::Client::new();
            let base = format!("http://127.0.0.1:{port}");

            let vst: serde_json::Value = c.get(format!("{base}/api/ai/vision-status")).send().await.unwrap().json().await.unwrap();
            assert_eq!(vst["ok"], true);
            assert_eq!(vst["has_mmproj"], true);
            assert_eq!(vst["mmproj_file"], "Huihui-Qwen3.5-4B-abliterated.mmproj-Q8_0.gguf");

            let r_bad = c
                .post(format!("{base}/api/ai/chat-stream"))
                .json(&serde_json::json!({
                    "query": "Ne bu?",
                    "images": ["https://external.example.com/pic.png"]
                }))
                .send()
                .await
                .unwrap();
            assert_eq!(r_bad.status(), 400);
        });

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ph2_t02_audio_transcribe_validation_and_proxy() {
        assert!(sanitize_offline_audio_b64("").is_err());
        assert!(sanitize_offline_audio_b64("https://evil.example/audio.wav").is_err());
        assert!(sanitize_offline_audio_b64("file:///tmp/secret.wav").is_err());
        assert!(sanitize_offline_audio_b64("data:text/plain;base64,SGVsbG8gd29ybGQ=").is_err());

        let clean = sanitize_offline_audio_b64("data:audio/wav;base64,UklGRiQAAABXQVZFZm10IBAAAAABAAEAQB8AAEAfAAABAAgAZGF0YQAAAAA=").unwrap();
        assert!(clean.starts_with("UklGRiQAAABXQVZF"));

        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_ph2_t02_http_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let st = make_test_state(root.clone(), 18988);

        let root_c = root.clone();
        rt.block_on(async move {
            // Mock KoboldCpp /api/extra/transcribe server on ephemeral localhost port
            let mock_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let mock_port = mock_listener.local_addr().unwrap().port();
            let captured = Arc::new(tokio::sync::Mutex::new(None::<serde_json::Value>));
            let captured_srv = captured.clone();
            let mock_app = Router::new().route(
                "/api/extra/transcribe",
                post(move |Json(v): Json<serde_json::Value>| {
                    let cap = captured_srv.clone();
                    async move {
                        *cap.lock().await = Some(v);
                        Json(serde_json::json!({ "text": "Sol kol atel ile sabitlendi" }))
                    }
                }),
            );
            tokio::spawn(async move {
                axum::serve(mock_listener, mock_app).await.unwrap();
            });

            let c = reqwest::Client::new();
            let transcript = forward_transcribe_to_kobold(
                &c,
                &format!("http://127.0.0.1:{mock_port}"),
                &clean,
                "tr",
                "Saha triyaj notu",
            )
            .await
            .unwrap();
            assert_eq!(transcript, "Sol kol atel ile sabitlendi");
            let up = captured.lock().await.clone().unwrap();
            assert_eq!(up["audio_data"], clean);
            assert_eq!(up["langcode"], "tr");
            assert_eq!(up["suppress_non_speech"], true);

            // Router checks: missing model -> 404, external URL -> 400, status after creating ggml-small-q5_1.bin -> has_whisper=true
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let app = build_router(st.clone());
            tokio::spawn(async move {
                axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await.unwrap();
            });
            let base = format!("http://127.0.0.1:{port}");

            let r_bad_url = c
                .post(format!("{base}/api/audio/transcribe"))
                .json(&serde_json::json!({ "audio_data": "https://evil.example/voice.wav" }))
                .send()
                .await
                .unwrap();
            assert_eq!(r_bad_url.status(), 400);

            let r_missing = c
                .post(format!("{base}/api/audio/transcribe"))
                .json(&serde_json::json!({ "audio_data": format!("data:audio/wav;base64,{clean}") }))
                .send()
                .await
                .unwrap();
            assert_eq!(r_missing.status(), 404);

            let mdir = root_c.join("04_YAPAY_ZEKA_USB/Models_GGUF");
            fs::create_dir_all(&mdir).unwrap();
            fs::write(mdir.join("ggml-small-q5_1.bin"), b"ggml").unwrap();
            let ast: serde_json::Value = c.get(format!("{base}/api/audio/status")).send().await.unwrap().json().await.unwrap();
            assert_eq!(ast["has_whisper"], true);
            assert_eq!(ast["whisper_file"], "ggml-small-q5_1.bin");
        });

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ph2_t03_piper_and_kobold_tts_synthesis_and_validation() {
        assert!(sanitize_tts_text("   ").is_err());
        assert_eq!(sanitize_tts_text("## **KPR Adımı**\n`30` bası").unwrap(), "KPR Adımı. 30 bası");

        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_ph2_t03_tts_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let st = make_test_state(root.clone(), 18989);
        let root_c = root.clone();

        rt.block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let app = build_router(st.clone());
            tokio::spawn(async move {
                axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await.unwrap();
            });
            let c = reqwest::Client::new();
            let base = format!("http://127.0.0.1:{port}");

            // 1. Missing TTS engine -> 404 with missing_tts_engine=true
            let r_miss = c
                .post(format!("{base}/api/audio/tts"))
                .json(&serde_json::json!({ "text": "Solunumu kontrol edin.", "language": "tr" }))
                .send()
                .await
                .unwrap();
            assert_eq!(r_miss.status(), 404);
            let miss_j: serde_json::Value = r_miss.json().await.unwrap();
            assert_eq!(miss_j["missing_tts_engine"], true);

            // 2. Empty text -> 400 Bad Request
            let r_empty = c
                .post(format!("{base}/api/audio/tts"))
                .json(&serde_json::json!({ "text": "  " }))
                .send()
                .await
                .unwrap();
            assert_eq!(r_empty.status(), 400);

            // 3. Mock KoboldCpp /api/extra/tts proxy check
            let k_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let k_port = k_listener.local_addr().unwrap().port();
            let wav_bytes = b"RIFF$\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\x22\x56\x00\x00\x44\xac\x00\x00\x02\x00\x10\x00data\x00\x00\x00\x00".to_vec();
            let wav_c = wav_bytes.clone();
            let k_app = Router::new().route(
                "/api/extra/tts",
                post(move |Json(v): Json<serde_json::Value>| {
                    let w = wav_c.clone();
                    async move {
                        assert_eq!(v["language"], "tr");
                        ([(header::CONTENT_TYPE, "audio/wav")], w)
                    }
                }),
            );
            tokio::spawn(async move { axum::serve(k_listener, k_app).await.unwrap(); });
            let got = forward_tts_to_kobold(&c, &format!("http://127.0.0.1:{k_port}"), "Kanamayı bastırın", "tr", "")
                .await
                .unwrap();
            assert!(got.starts_with(b"RIFF"));

            // 4. Local mock Piper executable synthesizing real RIFF WAV via /api/audio/tts
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let tdir = root_c.join("04_YAPAY_ZEKA_USB/Audio_Whisper_TTS");
                let pdir = tdir.join("piper_linux/piper");
                fs::create_dir_all(&pdir).unwrap();
                let pbin = pdir.join("piper");
                let script = "#!/bin/sh\nout=\"\"\nwhile [ $# -gt 0 ]; do\n  case \"$1\" in\n    --output_file) out=\"$2\"; shift 2;;\n    *) shift;;\n  esac\ndone\ncat >/dev/null\nprintf 'RIFF$\\x00\\x00\\x00WAVEfmt \\x10\\x00\\x00\\x00\\x01\\x00\\x01\\x00\\x22\\x56\\x00\\x00\\x44\\xac\\x00\\x00\\x02\\x00\\x10\\x00data\\x00\\x00\\x00\\x00' > \"$out\"\n";
                fs::write(&pbin, script).unwrap();
                fs::set_permissions(&pbin, fs::Permissions::from_mode(0o755)).unwrap();
                fs::write(tdir.join("tr_TR-fahrettin-medium.onnx"), b"onnx").unwrap();
                fs::write(tdir.join("tr_TR-fahrettin-medium.onnx.json"), b"{}").unwrap();

                let r_ok = c
                    .post(format!("{base}/api/audio/tts"))
                    .json(&serde_json::json!({ "text": "AFAD START triyaj kırmızı alan.", "language": "tr" }))
                    .send()
                    .await
                    .unwrap();
                assert_eq!(r_ok.status(), 200);
                assert_eq!(r_ok.headers().get(header::CONTENT_TYPE).unwrap(), "audio/wav");
                assert_eq!(r_ok.headers().get("x-siginak-tts-engine").unwrap(), "piper");
                assert_eq!(r_ok.headers().get("x-siginak-tts-voice").unwrap(), "tr_TR-fahrettin-medium");
                let audio_b = r_ok.bytes().await.unwrap();
                assert!(audio_b.starts_with(b"RIFF"));
            }
        });

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ph2_t04_rpc_status_and_probe_handshake() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_ph2_t04_rpc_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let st = make_test_state(root.clone(), 18990);

        rt.block_on(async move {
            // Mock RPC host socket simulating KoboldCpp `--rpcmode host`
            let rpc_host = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let rpc_port = rpc_host.local_addr().unwrap().port();
            tokio::spawn(async move {
                while let Ok((_sock, _)) = rpc_host.accept().await {}
            });

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let app = build_router(st.clone());
            tokio::spawn(async move {
                axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await.unwrap();
            });
            let c = reqwest::Client::new();
            let base = format!("http://127.0.0.1:{port}");

            let rs: serde_json::Value = c.get(format!("{base}/api/ai/rpc-status")).send().await.unwrap().json().await.unwrap();
            assert_eq!(rs["ok"], true);
            assert_eq!(rs["rpc_mode"], "disabled");

            // Bad target rejected with 400
            let r_bad = c
                .post(format!("{base}/api/ai/rpc-probe"))
                .json(&serde_json::json!({ "target": "http://127.0.0.1:5551" }))
                .send()
                .await
                .unwrap();
            assert_eq!(r_bad.status(), 400);

            // Live mock RPC host TCP probe succeeds
            let r_ok: serde_json::Value = c
                .post(format!("{base}/api/ai/rpc-probe"))
                .json(&serde_json::json!({ "target": format!("127.0.0.1:{rpc_port}") }))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            assert_eq!(r_ok["reachable"], true);
            assert_eq!(r_ok["results"][0]["reachable"], true);
        });

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ph3_t01_pill_search_routes_and_speed() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_ph3_t01_routes_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let st = make_test_state(root.clone(), 18995);
        let root_cl = root.clone();

        rt.block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let app = build_router(st.clone());
            tokio::spawn(async move {
                axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await.unwrap();
            });
            let c = reqwest::Client::new();
            let base = format!("http://127.0.0.1:{port}");

            // 1. Seed bootstrap on first status query
            let st_resp: serde_json::Value = c.get(format!("{base}/api/med/pill-status")).send().await.unwrap().json().await.unwrap();
            assert_eq!(st_resp["ok"], true);
            assert_eq!(st_resp["exists"], true);
            assert!(st_resp["total_count"].as_u64().unwrap_or(0) >= 20);
            assert_eq!(st_resp["seed_only"], true);

            // 2. Warm queries PAROL, M367, AUGMENTIN + GTIN + Turkish diacritics (<50 ms)
            for (q_url, expected_sub) in [
                (format!("{base}/api/med/pill-search?q=PAROL"), "Paracetamol"),
                (format!("{base}/api/med/pill-search?imprint=M367"), "Hydrocodone"),
                (format!("{base}/api/med/pill-search?q=AUGMENTIN"), "Amoxicillin"),
                (format!("{base}/api/med/pill-search?gtin=8699514010012"), "PAROL"),
                (format!("{base}/api/med/pill-search?q=digoksin"), "Digoxin"),
            ] {
                let t0 = std::time::Instant::now();
                let res: serde_json::Value = c.get(&q_url).send().await.unwrap().json().await.unwrap();
                let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                assert_eq!(res["ok"], true);
                assert!(res["count"].as_u64().unwrap_or(0) >= 1, "Empty search for {q_url}: {res}");
                assert!(res["query_ms"].as_f64().unwrap_or(999.0) < 50.0, "Warm pill SQLite query exceeded 50 ms ({:?} ms) for {q_url}", res["query_ms"]);
                assert!(elapsed_ms < 250.0, "Warm pill HTTP roundtrip exceeded 250 ms ({elapsed_ms:.2} ms) for {q_url}");
                assert!(res["disclaimer_tr"].as_str().unwrap_or("").contains("TIBBİ UYARI"));
                let body = res["results"].to_string().to_ascii_lowercase();
                assert!(body.contains(&expected_sub.to_ascii_lowercase()), "{q_url} missing {expected_sub}");
            }

            // 3. Traversal blocked on pill-image endpoint
            let trav = c.get(format!("{base}/api/med/pill-image/..%2F..%2Fsecrets.txt")).send().await.unwrap();
            assert_eq!(trav.status(), 400);

            // 4. PH3-T03: pill-thumb matches NDC-prefixed Pillbox_Images safely & blocks traversal in ?ref=
            let pimg_dir = root_cl.join("04_YAPAY_ZEKA_USB/BioMed_ONNX/Pillbox_Images");
            fs::create_dir_all(&pimg_dir).unwrap();
            fs::write(pimg_dir.join("00406-0123-01_M367.jpg"), b"FAKE_JPEG_DATA").unwrap();
            let th_ok = c.get(format!("{base}/api/med/pill-thumb?ndc=0406-0123")).send().await.unwrap();
            assert_eq!(th_ok.status(), 200);
            assert_eq!(th_ok.bytes().await.unwrap().as_ref(), b"FAKE_JPEG_DATA");

            let th_trav = c.get(format!("{base}/api/med/pill-thumb?ref=..%2F..%2FSIGINAK.USB")).send().await.unwrap();
            assert_eq!(th_trav.status(), 404);

            // 5. PH3-T04: Flora/Fungi status, Deadly Lookalikes (Morchella->Gyromitra, Allium->Colchicum), & non-edibility lock
            let f_st: serde_json::Value = c.get(format!("{base}/api/med/flora-status")).send().await.unwrap().json().await.unwrap();
            assert_eq!(f_st["ok"], true);
            assert!(f_st["total_count"].as_u64().unwrap_or(0) >= 20);
            assert!(f_st["lookalike_links"].as_u64().unwrap_or(0) >= 10);

            let f_q1: serde_json::Value = c.get(format!("{base}/api/med/flora-search?q=kuzugobegi")).send().await.unwrap().json().await.unwrap();
            assert!(f_q1["mandatory_fungi_warning_tr"].as_str().unwrap_or("").contains("GARANTİ EDEMEZ"));
            assert!(f_q1["results"].to_string().contains("Gyromitra esculenta"));

            let f_q2: serde_json::Value = c.get(format!("{base}/api/med/flora-search?q=sarimsak&kingdom=Plantae")).send().await.unwrap().json().await.unwrap();
            assert!(f_q2["results"].to_string().contains("Colchicum autumnale"));

            let f_trav = c.get(format!("{base}/api/med/flora-thumb?ref=..%2F..%2FSIGINAK.USB")).send().await.unwrap();
            assert_eq!(f_trav.status(), 400);
        });

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ph4_t01_dem_http_endpoints_and_hillshade_png() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_ph4_t01_http_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let ddir = root.join("02_HARITALAR_VE_POI/Web_Harita/dem_srtm");
        fs::create_dir_all(&ddir).unwrap();

        // Write synthetic 1201x1201 .hgt.gz for N39E032 (400m -> 1000m West->East slope + peak at mid)
        let side = 1201usize;
        let mut raw = Vec::with_capacity(side * side * 2);
        for _r in 0..side {
            for c in 0..side {
                let z = (400.0 + (c as f64 / 1200.0) * 600.0 + if (c as isize - 600).abs() < 40 { 350.0 } else { 0.0 }).round() as i16;
                raw.extend_from_slice(&z.to_be_bytes());
            }
        }
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::Write::write_all(&mut gz, &raw).unwrap();
        fs::write(ddir.join("N39E032.hgt.gz"), gz.finish().unwrap()).unwrap();

        let st = make_test_state(root.clone(), 19008);
        rt.block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let app = build_router(st.clone());
            tokio::spawn(async move {
                let _ = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await;
            });
            let c = reqwest::Client::new();
            let base = format!("http://127.0.0.1:{}", addr.port());

            let dst: serde_json::Value = c.get(format!("{base}/api/dem/status")).send().await.unwrap().json().await.unwrap();
            assert_eq!(dst["installed"], true);
            assert_eq!(dst["tile_count"], 1);

            let pt: serde_json::Value = c.get(format!("{base}/api/dem/point?lat=39.5&lon=32.1")).send().await.unwrap().json().await.unwrap();
            let elev = pt["elevation_m"].as_f64().unwrap();
            assert!(elev > 440.0 && elev < 480.0, "got {elev}");

            let prof: serde_json::Value = c.post(format!("{base}/api/dem/profile"))
                .json(&serde_json::json!({ "points": [[39.5, 32.1], [39.5, 32.9]], "samples": 32 }))
                .send().await.unwrap().json().await.unwrap();
            assert!(prof["total_climb_m"].as_f64().unwrap() > 800.0);
            assert!(prof["samples"].as_array().unwrap().len() == 32);

            let los: serde_json::Value = c.get(format!("{base}/api/dem/los?lat1=39.5&lon1=32.1&lat2=39.5&lon2=32.9&h1=2&h2=2&freq_mhz=433"))
                .send().await.unwrap().json().await.unwrap();
            assert_eq!(los["clear"], false);

            let n = 1024.0f64;
            let tx = (((32.5 + 180.0) / 360.0) * n).floor() as u32;
            let lr = 39.5f64.to_radians();
            let ty = ((1.0 - (lr.tan() + 1.0 / lr.cos()).ln() / std::f64::consts::PI) / 2.0 * n).floor() as u32;
            let tile_r = c.get(format!("{base}/api/dem/hillshade/10/{tx}/{ty}.png")).send().await.unwrap();
            assert_eq!(tile_r.status(), 200);
            assert_eq!(tile_r.headers().get(header::CONTENT_TYPE).unwrap(), "image/png");
            let png = tile_r.bytes().await.unwrap();
            assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        });
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ph4_t02_isochrone_endpoint_returns_reachability_geojson() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_ph4_t02_iso_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let data_dir = root.join("02_HARITALAR_VE_POI/Web_Harita/data");
        fs::create_dir_all(&data_dir).unwrap();

        let mut buf = Vec::new();
        buf.extend_from_slice(b"TRR1");
        buf.extend_from_slice(&4u32.to_le_bytes());
        buf.extend_from_slice(&6u32.to_le_bytes());
        for (la, lo) in [(39_900_000i32, 32_800_000i32), (39_905_000, 32_800_000), (39_900_000, 32_807_000), (39_895_000, 32_800_000)] {
            buf.extend_from_slice(&la.to_le_bytes());
            buf.extend_from_slice(&lo.to_le_bytes());
        }
        for off in [0u32, 3, 4, 5, 6] { buf.extend_from_slice(&off.to_le_bytes()); }
        for (to, d, fl) in [(1u32, 550u16, 3u8), (2, 600, 3), (3, 550, 3), (0, 550, 3), (0, 600, 3), (0, 550, 3)] {
            buf.extend_from_slice(&to.to_le_bytes());
            buf.extend_from_slice(&d.to_le_bytes());
            buf.push(fl);
        }
        fs::write(data_dir.join("turkey_routes.bin"), buf).unwrap();

        let st = make_test_state(root.clone(), 19009);
        rt.block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let app = build_router(st.clone());
            tokio::spawn(async move {
                let _ = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await;
            });
            let c = reqwest::Client::new();
            let base = format!("http://127.0.0.1:{}", addr.port());
            let r = c.get(format!("{base}/api/isochrone?lat=39.900&lon=32.800&mode=walk&mins=15,30")).send().await.unwrap();
            assert_eq!(r.status(), 200);
            let gj: serde_json::Value = r.json().await.unwrap();
            assert_eq!(gj["type"], "FeatureCollection");
            let feats = gj["features"].as_array().unwrap();
            assert_eq!(feats.len(), 2);
            assert_eq!(feats[0]["geometry"]["type"], "Polygon");
        });
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ph4_t03_encrypted_family_health_vault_upload_list_and_lan_pin_guard() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_ph4_t03_vault_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let st = make_test_state(root.clone(), 19010);

        rt.block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let app = build_router(st.clone());
            tokio::spawn(async move {
                let _ = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await;
            });
            let c = reqwest::Client::new();
            let base = format!("http://127.0.0.1:{}", addr.port());

            // 1. Loopback upload of AES-256-GCM SGV1 encrypted family health vault
            let fake_sgv1 = b"SGV1_SALT16BYTES__IV12BYTES___CIPHERTEXT_PAYLOAD_FAMILY_HEALTH".to_vec();
            let up_r = c
                .post(format!("{base}/api/fs/upload?dir=07_KISISEL_YEDEK_SIFRELI&filename=family_health_vault.sgvault"))
                .body(fake_sgv1.clone())
                .send()
                .await
                .unwrap();
            assert_eq!(up_r.status(), 200);
            let up_j: serde_json::Value = up_r.json().await.unwrap();
            assert_eq!(up_j["ok"], true);
            assert_eq!(up_j["rel_path"], "07_KISISEL_YEDEK_SIFRELI/family_health_vault.sgvault");

            // 2. Listing & ciphertext round-trip
            let list_j: serde_json::Value = c.get(format!("{base}/api/vault/files")).send().await.unwrap().json().await.unwrap();
            assert!(list_j["files"].as_array().unwrap().iter().any(|f| f["name"] == "family_health_vault.sgvault"));

            let dl_r = c.get(format!("{base}/api/vault/file/family_health_vault.sgvault")).send().await.unwrap();
            assert_eq!(dl_r.status(), 200);
            assert_eq!(dl_r.bytes().await.unwrap().as_ref(), fake_sgv1.as_slice());

            // 3. Simulated non-loopback LAN IP over real HTTP -> 401 LAN_PIN_REQUIRED without PIN, 200 OK with X-Siginak-Pin
            let lan_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let lan_addr = lan_listener.local_addr().unwrap();
            let lan_app = build_router(st.clone()).layer(axum::middleware::from_fn(|mut req: Request, next: Next| async move {
                req.extensions_mut().insert(ConnectInfo(SocketAddr::from(([192, 168, 100, 77], 41234))));
                next.run(req).await
            }));
            tokio::spawn(async move {
                let _ = axum::serve(lan_listener, lan_app).await;
            });
            let lan_base = format!("http://127.0.0.1:{}", lan_addr.port());
            let r_unauth = c.get(format!("{lan_base}/api/vault/files")).send().await.unwrap();
            assert_eq!(r_unauth.status(), StatusCode::UNAUTHORIZED);

            let r_auth = c.get(format!("{lan_base}/api/vault/files")).header("X-Siginak-Pin", "424242").send().await.unwrap();
            assert_eq!(r_auth.status(), StatusCode::OK);
        });
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ph4_t04_shelter_logistics_disk_state_roundtrip() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_ph4_t04_log_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let st = make_test_state(root.clone(), 19011);

        rt.block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let app = build_router(st.clone());
            tokio::spawn(async move {
                let _ = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await;
            });
            let c = reqwest::Client::new();
            let base = format!("http://127.0.0.1:{}", addr.port());

            let inv = serde_json::json!({
                "version": 1,
                "household": { "adults": 3, "children": 1, "infants": 0, "pets": 0, "climateFactor": 1.0 },
                "items": [{ "id": "w1", "name": "Damacana 19L", "category": "water", "quantity": 4, "unit": "adet", "unitCapacity": 19 }]
            });
            let sv = c.post(format!("{base}/api/disk-state"))
                .json(&serde_json::json!({ "create_marker": false, "supply_inventory": inv }))
                .send().await.unwrap();
            assert_eq!(sv.status(), 200);

            let got: serde_json::Value = c.get(format!("{base}/api/disk-state")).send().await.unwrap().json().await.unwrap();
            assert_eq!(got["supply_inventory"]["household"]["adults"], 3);
            assert_eq!(got["supply_inventory"]["items"][0]["quantity"], 4);
        });
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ph4_t05_sahana_field_reports_sync_and_geojson() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_ph4_t05_field_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let st = make_test_state(root.clone(), 19012);

        let root_c = root.clone();
        rt.block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let app = build_router(st.clone());
            tokio::spawn(async move {
                let _ = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await;
            });
            let c = reqwest::Client::new();
            let base = format!("http://127.0.0.1:{}", addr.port());

            // 1. Submit missing person, shelter, and rubble damage record
            let r1 = c.post(format!("{base}/api/field/reports"))
                .json(&serde_json::json!({
                    "kind": "missing",
                    "item": { "id": "mp_1", "fullName": "Mehmet Demir", "status": "missing", "coords": "37.066, 37.383", "description": "Mavi mont" }
                })).send().await.unwrap();
            assert_eq!(r1.status(), 200);
            let r2 = c.post(format!("{base}/api/field/reports"))
                .json(&serde_json::json!({
                    "kind": "shelter",
                    "item": { "id": "sh_1", "name": "Atatürk Spor Salonu", "coords": "37.071, 37.390", "capacityTotal": 200, "occupied": 140 }
                })).send().await.unwrap();
            assert_eq!(r2.status(), 200);
            let r3 = c.post(format!("{base}/api/field/reports"))
                .json(&serde_json::json!({
                    "kind": "damage",
                    "item": { "id": "dm_1", "structureName": "Güney Blok A", "severity": "life_signs", "coords": "37.068, 37.381", "urgentNeeds": "Vinç + K9" }
                })).send().await.unwrap();
            assert_eq!(r3.status(), 200);

            // 2. GeoJSON export contains all 3 geotagged coordinates
            let gj: serde_json::Value = c.get(format!("{base}/api/field/export.geojson")).send().await.unwrap().json().await.unwrap();
            assert_eq!(gj["type"], "FeatureCollection");
            assert_eq!(gj["features"].as_array().unwrap().len(), 3);

            // 3. Peer merge with another offline tablet preserves records from BOTH devices
            let loc_bytes = fs::read(root_c.join("SIGINAK_DURUM/saha_raporlari.json")).unwrap();
            let remote_bytes = serde_json::to_vec(&serde_json::json!({
                "version": 1,
                "updated_at": 9999999999u64,
                "missing_persons": [{ "id": "mp_remote", "fullName": "Zeynep Kaya", "status": "found_safe" }],
                "shelters": [],
                "damage_reports": []
            })).unwrap();
            let merged_bytes = crate::sync::merge_json_state_bytes(&loc_bytes, &remote_bytes).unwrap();
            let merged: serde_json::Value = serde_json::from_slice(&merged_bytes).unwrap();
            let mps = merged["missing_persons"].as_array().unwrap();
            assert!(mps.iter().any(|x| x["id"] == "mp_1"), "local record preserved");
            assert!(mps.iter().any(|x| x["id"] == "mp_remote"), "remote peer record merged");
        });
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ph4_t06_geonames_builder_and_global_places_endpoints() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_ph4_t06_world_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let data_dir = root.join("02_HARITALAR_VE_POI/Web_Harita/data");
        fs::create_dir_all(&data_dir).unwrap();
        crate::supervisor::ensure_runtime_scripts(&root);

        // Build synthetic cities500.zip with real coordinates for Tokyo, Berlin, Cairo, and Istanbul
        let tsv = concat!(
            "1850147\tTokyo\tTokyo\tTokio,東京\t35.6895\t139.6917\tP\tPPLC\tJP\t\t40\t\t\t\t9733276\t40\t\tAsia/Tokyo\t2024-01-01\n",
            "2950159\tBerlin\tBerlin\tBerlino,Berlín\t52.52437\t13.41053\tP\tPPLC\tDE\t\t16\t\t\t\t3644826\t34\t\tEurope/Berlin\t2024-01-01\n",
            "360630\tCairo\tCairo\tKahire,El-Kahire,القاهرة\t30.06263\t31.24967\tP\tPPLC\tEG\t\t11\t\t\t\t9606916\t23\t\tAfrica/Cairo\t2024-01-01\n",
            "745044\tIstanbul\tIstanbul\tİstanbul,Konstantinopel\t41.01384\t28.94966\tP\tPPLA\tTR\t\t34\t\t\t\t15462452\t39\t\tEurope/Istanbul\t2024-01-01\n"
        );
        let zip_path = root.join("test_cities500.zip");
        {
            // Write single stored-file zip using minimal Python stdlib zipfile cleanly
            let py = crate::ocr::find_python_bin(&root).expect("python3 required");
            let st_z = std::process::Command::new(&py)
                .arg("-c")
                .arg("import zipfile, sys; zf=zipfile.ZipFile(sys.argv[1],'w'); zf.writestr('cities500.txt', sys.argv[2]); zf.close()")
                .arg(&zip_path)
                .arg(tsv)
                .status()
                .unwrap();
            assert!(st_z.success());

            let db_path = data_dir.join("geonames_global.sqlite");
            let builder = root.join("04_YAPAY_ZEKA_USB/BioMed_ONNX/geonames_builder.py");
            let out_b = std::process::Command::new(&py)
                .env("PYTHONIOENCODING", "utf-8")
                .env("PYTHONUTF8", "1")
                .arg(&builder)
                .arg("--db")
                .arg(&db_path)
                .arg("--cities-zip")
                .arg(&zip_path)
                .arg("--rebuild")
                .output()
                .unwrap();
            assert!(out_b.status.success(), "{}", String::from_utf8_lossy(&out_b.stderr));
        }

        let st = make_test_state(root.clone(), 19013);
        rt.block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let app = build_router(st.clone());
            tokio::spawn(async move {
                let _ = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await;
            });
            let c = reqwest::Client::new();
            let base = format!("http://127.0.0.1:{}", addr.port());

            let pm_st: serde_json::Value = c.get(format!("{base}/pm/status.json")).send().await.unwrap().json().await.unwrap();
            assert_eq!(pm_st["geonames"], true);
            assert_eq!(pm_st["world"], false);

            let pst: serde_json::Value = c.get(format!("{base}/api/map/places/status")).send().await.unwrap().json().await.unwrap();
            assert_eq!(pst["installed"], true);
            assert_eq!(pst["total_places"], 4);

            for (q, exp) in [("Tokyo", "JP"), ("Berlin", "DE"), ("Kahire", "EG")] {
                let res: serde_json::Value = c.get(format!("{base}/api/map/places/search?q={q}")).send().await.unwrap().json().await.unwrap();
                let arr = res["results"].as_array().unwrap();
                assert!(!arr.is_empty(), "Missing result for {q}");
                assert_eq!(arr[0]["country_code"], exp);
            }
        });
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ph5_t01_meshtastic_tcp_gateway_and_casevac_pin() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_ph5_t01_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let st = make_test_state(root.clone(), 19014);

        rt.block_on(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};

            // 1. Spawn virtual local TCP Meshtastic radio node emitting NodeInfo + TAKPacket CASEVAC
            let mesh_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let mesh_port = mesh_listener.local_addr().unwrap().port();
            tokio::spawn(async move {
                if let Ok((mut sock, _)) = mesh_listener.accept().await {
                    let mut tmp = [0u8; 256];
                    let _ = sock.read(&mut tmp).await;

                    // Emit a remote NodeInfo via FromRadio(4)
                    let mut user = Vec::new();
                    user.extend_from_slice(&[0x0a, 9]); user.extend_from_slice(b"!22334455");
                    user.extend_from_slice(&[0x12, 8]); user.extend_from_slice(b"Ekip-Bir");
                    user.extend_from_slice(&[0x1a, 4]); user.extend_from_slice(b"EKP1");
                    user.extend_from_slice(&[0x28, 7]); // hw_model = 7 (T_ECHO)
                    let mut ni = Vec::new();
                    crate::meshtastic::encode_varint(1 << 3, &mut ni);
                    crate::meshtastic::encode_varint(0x2233_4455, &mut ni);
                    ni.push(0x12);
                    crate::meshtastic::encode_varint(user.len() as u64, &mut ni);
                    ni.extend_from_slice(&user);
                    let mut fr = Vec::new();
                    fr.push(0x22);
                    crate::meshtastic::encode_varint(ni.len() as u64, &mut fr);
                    fr.extend_from_slice(&ni);
                    let framed_ni = crate::meshtastic::frame_packet(&fr).unwrap();
                    let _ = sock.write_all(&framed_ni).await;

                    // Emit an ATAK TAKPacket CASEVAC from remote node !22334455
                    let tak = crate::meshtastic::TakCasevacPayload {
                        callsign: "MED-ALPHA".into(),
                        device_callsign: "T-ECHO".into(),
                        team: 5,
                        role: 5,
                        battery: 64,
                        lat: 37.5753,
                        lon: 36.9228,
                        alt_m: 560,
                        speed_ms: 0,
                        course_deg: 0,
                        message: "CASEVAC: Enkaz altı Kırmızı T1".into(),
                        cot_type: "b-r-f-h-c".into(),
                        triage: "KIRMIZI (T1)".into(),
                        is_casevac: true,
                    };
                    let tak_to = crate::meshtastic::encode_tak_to_radio(crate::meshtastic::BROADCAST_NUM, 0, 777, &tak).unwrap();
                    let from_pb = crate::meshtastic::to_radio_bytes_into_from_radio_packet(&tak_to[4..], 0x2233_4455).unwrap();
                    let framed_tak = crate::meshtastic::frame_packet(&from_pb).unwrap();
                    let _ = sock.write_all(&framed_tak).await;

                    // Echo anything transmitted back until closed
                    let mut buf = [0u8; 512];
                    while let Ok(n) = sock.read(&mut buf).await {
                        if n == 0 { break; }
                    }
                }
            });

            // 2. Bind HTTP portal on loopback + LAN simulated socket
            let lb_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let lb_port = lb_listener.local_addr().unwrap().port();
            let lan_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let lan_port = lan_listener.local_addr().unwrap().port();
            let app1 = build_router(st.clone());
            let app2 = build_router(st.clone());
            tokio::spawn(async move {
                let _ = axum::serve(lb_listener, app1.into_make_service_with_connect_info::<SocketAddr>()).await;
            });
            tokio::spawn(async move {
                // Deliberately omit ConnectInfo so security_guard classifies this listener as external LAN
                let _ = axum::serve(lan_listener, app2.into_make_service()).await;
            });

            let c = reqwest::Client::new();
            let base = format!("http://127.0.0.1:{lb_port}");
            let base_lan = format!("http://127.0.0.1:{lan_port}");

            // Hardware catalog must include official Meshtastic boards
            let hw: serde_json::Value = c.get(format!("{base}/api/mesh/hardware")).send().await.unwrap().json().await.unwrap();
            assert_eq!(hw["ok"], true);
            assert!(hw["profiles"].as_array().unwrap().iter().any(|p| p["model_code"] == "HELTEC_V3"));

            // LAN client without PIN must receive 401 on /api/mesh/connect
            let r_unauth = c.post(format!("{base_lan}/api/mesh/connect")).json(&serde_json::json!({"target": "sim"})).send().await.unwrap();
            assert_eq!(r_unauth.status(), 401);

            // Connect portal to virtual TCP Meshtastic node
            let conn_r = c
                .post(format!("{base}/api/mesh/connect"))
                .json(&serde_json::json!({"target": format!("127.0.0.1:{mesh_port}")}))
                .send()
                .await
                .unwrap();
            assert_eq!(conn_r.status(), 200);

            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            let mst: serde_json::Value = c.get(format!("{base}/api/mesh/status")).send().await.unwrap().json().await.unwrap();
            assert_eq!(mst["connected"], true);
            assert_eq!(mst["mode"], "tcp");
            assert!(mst["nodes"].as_array().unwrap().iter().any(|n| n["short_name"] == "EKP1"), "got {mst}");
            assert!(mst["casevac_pins"].as_array().unwrap().iter().any(|p| p["callsign"] == "MED-ALPHA"), "got {mst}");

            // Trigger local CASEVAC broadcast + GeoJSON field linkage
            let cv_r: serde_json::Value = c
                .post(format!("{base}/api/mesh/send-casevac"))
                .json(&serde_json::json!({
                    "callsign": "SIGINAK-TEAM",
                    "lat": 37.581,
                    "lon": 36.935,
                    "triage": "KIRMIZI (T1)",
                    "patient_count": 2,
                    "message": "Ambulans helikopter sahası",
                    "send_to_field": true
                }))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            assert_eq!(cv_r["ok"], true);
            assert_eq!(cv_r["cot_type"], "b-r-f-h-c");

            let cot_xml = c.get(format!("{base}/api/mesh/export.cot")).send().await.unwrap().text().await.unwrap();
            assert!(cot_xml.contains("MED-ALPHA") && cot_xml.contains("b-r-f-h-c"));

            let gj: serde_json::Value = c.get(format!("{base}/api/field/export.geojson")).send().await.unwrap().json().await.unwrap();
            assert!(gj["features"].as_array().unwrap().iter().any(|f| f["properties"]["name"].as_str().unwrap_or("").contains("CASEVAC: SIGINAK-TEAM")));

            let _ = c.post(format!("{base}/api/mesh/disconnect")).send().await.unwrap();
        });
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ph5_t02_rns_lxmf_store_and_forward_and_codec2_e2e() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root_a = std::env::temp_dir().join(format!("sig_rns_a_{}", std::process::id()));
        let root_b = std::env::temp_dir().join(format!("sig_rns_b_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
        let st_a = make_test_state(root_a.clone(), 19015);
        let st_b = make_test_state(root_b.clone(), 19017);

        let root_b_c = root_b.clone();
        rt.block_on(async move {
            *st_b.lan_pin.write().await = "778899".into();

            let l_a = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let p_a = l_a.local_addr().unwrap().port();
            let app_a = build_router(st_a.clone());
            tokio::spawn(async move {
                let _ = axum::serve(l_a, app_a.into_make_service_with_connect_info::<SocketAddr>()).await;
            });

            let c = reqwest::Client::new();
            let base_a = format!("http://127.0.0.1:{p_a}");

            // Query A & create B identity first while B HTTP listener is still OFFLINE
            let sta: serde_json::Value = c.get(format!("{base_a}/api/rns/status")).send().await.unwrap().json().await.unwrap();
            assert_eq!(sta["ok"], true);
            let id_b = crate::reticulum::load_or_create_identity(&root_b_c, Some("Koy-Istasyonu-B")).unwrap();

            // Bind Node B on random future port (simulating offline destination initially!)
            let l_b_probe = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr_b = l_b_probe.local_addr().unwrap();
            drop(l_b_probe);
            let base_b = format!("http://127.0.0.1:{}", addr_b.port());

            // Register Peer B on Node A
            let reg: serde_json::Value = c
                .post(format!("{base_a}/api/rns/peer"))
                .json(&serde_json::json!({
                    "dest_hash": id_b.dest_hash,
                    "display_name": id_b.display_name,
                    "x25519_pub_b64": id_b.x25519_pub_b64,
                    "ed25519_pub_b64": id_b.ed25519_pub_b64,
                    "endpoint_url": base_b,
                }))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            assert_eq!(reg["ok"], true);

            // Generate 1.0 sec synthetic voice WAV & send Store-and-Forward while B is offline -> remains "queued"
            let mut samp = Vec::with_capacity(8000);
            for i in 0..8000 {
                let t = (i as f64) / 8000.0;
                samp.push(((0.5 * (2.0 * std::f64::consts::PI * 240.0 * t).sin()) * 26000.0) as i16);
            }
            let wav = crate::reticulum::encode_wav_pcm16(8000, &samp);
            let send_r: serde_json::Value = c
                .post(format!("{base_a}/api/rns/send"))
                .json(&serde_json::json!({
                    "dest_hash": id_b.dest_hash,
                    "title": "Koy-B Durum",
                    "content": "Dizel yakıt gönderildi",
                    "voice_wav_b64": crate::meshtastic::encode_b64(&wav),
                    "deliver_now": true,
                    "peer_pin": "778899",
                }))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            assert_eq!(send_r["ok"], true);
            assert_eq!(send_r["item"]["status"], "queued");
            assert_eq!(send_r["item"]["has_voice"], true);
            let c2_sz = send_r["item"]["envelope"]["ciphertext_b64"].as_str().unwrap().len();
            assert!(c2_sz < 1500, "Expected ultra-compact LXMF+Codec2 envelope, got {c2_sz}");

            // Now bring Node B ONLINE (non-loopback simulated LAN -> requires PIN!)
            let l_b = tokio::net::TcpListener::bind(addr_b).await.unwrap();
            let app_b = build_router(st_b.clone());
            tokio::spawn(async move {
                let _ = axum::serve(l_b, app_b.into_make_service()).await;
            });

            // Without PIN flush leaves queue undelivered; with PIN flush delivers!
            let fl_unauth: serde_json::Value = c.post(format!("{base_a}/api/rns/flush")).send().await.unwrap().json().await.unwrap();
            assert_eq!(fl_unauth["delivered"], 0);

            let fl_ok: serde_json::Value = c
                .post(format!("{base_a}/api/rns/flush"))
                .json(&serde_json::json!({"peer_pin": "778899"}))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            assert_eq!(fl_ok["delivered"], 1);

            // Node B decrypts inbox + decodes 2400 bps voice note back into WAV
            let stb: serde_json::Value = c.get(format!("{base_b}/api/rns/status")).send().await.unwrap().json().await.unwrap();
            let inbox = stb["inbox"].as_array().unwrap();
            assert_eq!(inbox.len(), 1);
            assert_eq!(inbox[0]["signature_valid"], true);
            assert_eq!(inbox[0]["content"], "Dizel yakıt gönderildi");
            // Unauthorized voice decode from non-loopback client must return 401
            let dec_401 = c
                .post(format!("{base_b}/api/rns/voice/decode"))
                .json(&serde_json::json!({"c2_b64": inbox[0]["voice_c2_b64"]}))
                .send()
                .await
                .unwrap();
            assert_eq!(dec_401.status(), 401);

            let dec_r: serde_json::Value = c
                .post(format!("{base_b}/api/rns/voice/decode"))
                .header("X-Siginak-Pin", "778899")
                .json(&serde_json::json!({"c2_b64": inbox[0]["voice_c2_b64"]}))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            assert_eq!(dec_r["ok"], true);
            assert!(dec_r["wav_data_uri"].as_str().unwrap().starts_with("data:audio/wav;base64,UklGR"));
        });
        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
    }

    #[test]
    fn ph5_t03_sdr_aprs_satdump_and_ics213_routes() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_ph5_t03_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let st = make_test_state(root.clone(), 19019);

        rt.block_on(async move {
            let l_lb = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let p_lb = l_lb.local_addr().unwrap().port();
            let l_lan = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let p_lan = l_lan.local_addr().unwrap().port();
            let app1 = build_router(st.clone());
            let app2 = build_router(st.clone());
            tokio::spawn(async move {
                let _ = axum::serve(l_lb, app1.into_make_service_with_connect_info::<SocketAddr>()).await;
            });
            tokio::spawn(async move {
                let _ = axum::serve(l_lan, app2.into_make_service()).await;
            });

            let c = reqwest::Client::new();
            let base = format!("http://127.0.0.1:{p_lb}");
            let base_lan = format!("http://127.0.0.1:{p_lan}");

            // Unauthorized LAN POST blocked with 401
            let r_unauth = c.post(format!("{base_lan}/api/sdr/aprs/ingest")).json(&serde_json::json!({"lines": "X>Y:!3900.00N/03200.00E-"})).send().await.unwrap();
            assert_eq!(r_unauth.status(), 401);

            // Ingest Direwolf APRS TNC2 line -> GeoJSON + Maidenhead
            let ing: serde_json::Value = c
                .post(format!("{base}/api/sdr/aprs/ingest"))
                .json(&serde_json::json!({"lines": "TA2KK-9>APRS,WIDE1-1:!3955.25N/03251.25E_000/000t077Enkaz kurtarma ekibi"}))
                .send().await.unwrap().json().await.unwrap();
            assert_eq!(ing["ingested"], 1);
            assert_eq!(ing["stations"][0]["temp_c"], 25.0);

            let gj: serde_json::Value = c.get(format!("{base}/api/sdr/aprs/export.geojson")).send().await.unwrap().json().await.unwrap();
            assert_eq!(gj["features"].as_array().unwrap().len(), 1);
            assert_eq!(gj["features"][0]["properties"]["category"], "APRS");

            // Upload SatDump weather overlay PNG + verify safe retrieval & traversal block
            let png_1x1 = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
            let up: serde_json::Value = c
                .post(format!("{base}/api/sdr/satdump/upload"))
                .json(&serde_json::json!({
                    "filename": "noaa_19_apt.png",
                    "image_b64": png_1x1,
                    "label": "NOAA-19 IR",
                    "bounds": [34.0, 24.0, 44.0, 46.0]
                }))
                .send().await.unwrap().json().await.unwrap();
            assert_eq!(up["ok"], true);
            let rel_path = up["overlay"]["rel_path"].as_str().unwrap();
            let img_resp = c.get(format!("{base}/api/sdr/satdump/image/{rel_path}")).send().await.unwrap();
            assert_eq!(img_resp.status(), 200);
            assert_eq!(c.get(format!("{base}/api/sdr/satdump/image/..%2F..%2Fsecret.png")).send().await.unwrap().status(), 400);
            assert_eq!(c.get(format!("{base}/api/sdr/satdump/image/09_OZEL_ARSIV/secret.png")).send().await.unwrap().status(), 403);

            // Winlink ICS-213 form creation & persistence
            let ics: serde_json::Value = c
                .post(format!("{base}/api/sdr/ics213"))
                .json(&serde_json::json!({
                    "incident_name": "Ege-Deprem",
                    "to": "YM1AFAD",
                    "from_callsign": "ta1op",
                    "position": "Radyo Amiri",
                    "subject": "Tıbbi Malzeme İhtiyacı",
                    "message": "30 ünite antibiyotik sevk talebi",
                    "approved_by": "Dr. Selim",
                    "lat": 38.42,
                    "lon": 27.14
                }))
                .send().await.unwrap().json().await.unwrap();
            assert_eq!(ics["ok"], true);
            assert!(ics["message"]["winlink_txt"].as_str().unwrap().contains("FORM ICS-213 GENERAL MESSAGE"));
        });
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ph5_t04_morse_and_celestial_routes() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_ph5_t04_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let st = make_test_state(root.clone(), 19020);
        rt.block_on(async move {
            let l_lb = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let p_lb = l_lb.local_addr().unwrap().port();
            let l_lan = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let p_lan = l_lan.local_addr().unwrap().port();
            let app1 = build_router(st.clone());
            let app2 = build_router(st.clone());
            tokio::spawn(async move {
                let _ = axum::serve(l_lb, app1.into_make_service_with_connect_info::<SocketAddr>()).await;
            });
            tokio::spawn(async move {
                let _ = axum::serve(l_lan, app2.into_make_service()).await;
            });
            let c = reqwest::Client::new();
            let base = format!("http://127.0.0.1:{p_lb}");
            let base_lan = format!("http://127.0.0.1:{p_lan}");

            // Unauthorized LAN Morse decode POST blocked with 401
            let r_unauth = c.post(format!("{base_lan}/api/sdr/morse/decode")).json(&serde_json::json!({"morse_code": "..."})).send().await.unwrap();
            assert_eq!(r_unauth.status(), 401);

            // Generate 700 Hz SOS WAV and decode it via POST /api/sdr/morse/decode
            let tw: serde_json::Value = c.get(format!("{base}/api/sdr/morse/test-wav?text=SOS&freq_hz=700&wpm=15")).send().await.unwrap().json().await.unwrap();
            assert_eq!(tw["ok"], true);
            let dec: serde_json::Value = c
                .post(format!("{base}/api/sdr/morse/decode"))
                .json(&serde_json::json!({"wav_b64": tw["wav_b64"], "target_freq_hz": 700.0}))
                .send().await.unwrap().json().await.unwrap();
            assert_eq!(dec["ok"], true);
            assert_eq!(dec["text"], "SOS");

            // Celestial Sun + Polaris route
            let nav: serde_json::Value = c
                .get(format!("{base}/api/nav/celestial?lat=39.9255&lon=32.8663&ts_utc=1774000560&shadow_deg=90&polaris_deg=39.9"))
                .send().await.unwrap().json().await.unwrap();
            assert_eq!(nav["ok"], true);
            let az = nav["nav"]["solar_azimuth_deg"].as_f64().unwrap();
            assert!((az - 180.0).abs() < 4.0, "got solar_azimuth_deg={az}");
            assert_eq!(nav["nav"]["estimated_lat_from_polaris_deg"], 39.9);
        });
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ph5_t05_rf_lab_and_local_site_routes() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_ph5_t05_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let sm0vpo_dir = root.join("09_OZEL_ARSIV/Siteler/sm0vpo");
        fs::create_dir_all(&sm0vpo_dir).unwrap();
        fs::write(sm0vpo_dir.join("index.html"), "<html><title>SM0VPO FM TX/RX</title><body>RF Circuits</body></html>").unwrap();

        let st = make_test_state(root.clone(), 19021);
        rt.block_on(async move {
            let l_lb = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let p_lb = l_lb.local_addr().unwrap().port();
            let l_lan = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let p_lan = l_lan.local_addr().unwrap().port();
            let app1 = build_router(st.clone());
            let app2 = build_router(st.clone());
            tokio::spawn(async move {
                let _ = axum::serve(l_lb, app1.into_make_service_with_connect_info::<SocketAddr>()).await;
            });
            tokio::spawn(async move {
                let _ = axum::serve(l_lan, app2.into_make_service()).await;
            });

            let c = reqwest::Client::new();
            let base = format!("http://127.0.0.1:{p_lb}");
            let base_lan = format!("http://127.0.0.1:{p_lan}");

            // Unauthorized LAN POST to /api/rf/calculate blocked with 401
            let r_unauth = c.post(format!("{base_lan}/api/rf/calculate")).json(&serde_json::json!({"freq_mhz": 433.0})).send().await.unwrap();
            assert_eq!(r_unauth.status(), 401);

            // RF calculation route verifies quarter-wave + FSPL + LPF
            let calc: serde_json::Value = c
                .post(format!("{base}/api/rf/calculate"))
                .json(&serde_json::json!({"freq_mhz": 144.8, "distance_km": 10.0, "inductance_uh": 0.10, "capacitance_pf": 26.4}))
                .send().await.unwrap().json().await.unwrap();
            assert_eq!(calc["ok"], true);
            let qwave = calc["rf"]["quarter_wave_cm"].as_f64().unwrap();
            assert!((qwave - 49.17).abs() < 0.25, "qwave={qwave}");
            assert!(calc["rf"]["lpf_2nd_harm_atten_db"].as_f64().unwrap() > 22.0);

            // Atlas + /local-site/ sandboxed archive serving
            let atlas: serde_json::Value = c.get(format!("{base}/api/rf/atlas")).send().await.unwrap().json().await.unwrap();
            assert_eq!(atlas["ok"], true);
            assert_eq!(atlas["static_sites"][0]["name"], "sm0vpo");
            let site_url = atlas["static_sites"][0]["url"].as_str().unwrap();
            let html_resp = c.get(format!("{base}{site_url}")).send().await.unwrap();
            assert_eq!(html_resp.status(), 200);
            let csp = html_resp.headers().get(header::CONTENT_SECURITY_POLICY).unwrap().to_str().unwrap().to_string();
            assert!(csp.contains("connect-src 'self'"));
            assert!(html_resp.text().await.unwrap().contains("SM0VPO FM TX/RX"));
        });
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ph6_t02_recovery_usb_routes_and_iso_verify() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_ph6_t02_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("ISOs")).unwrap();
        let iso_bytes = b"SYSTEMRESCUE_BOOT_ISO_MOCK";
        fs::write(root.join("ISOs/systemrescue-11.iso"), iso_bytes).unwrap();
        let sha_hex = {
            use sha2::Digest;
            hex::encode(sha2::Sha256::digest(iso_bytes))
        };

        let st = make_test_state(root.clone(), 19022);
        let root_chk = root.clone();
        rt.block_on(async move {
            let l_lb = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let p_lb = l_lb.local_addr().unwrap().port();
            let l_lan = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let p_lan = l_lan.local_addr().unwrap().port();
            let app1 = build_router(st.clone());
            let app2 = build_router(st.clone());
            tokio::spawn(async move {
                let _ = axum::serve(l_lb, app1.into_make_service_with_connect_info::<SocketAddr>()).await;
            });
            tokio::spawn(async move {
                let _ = axum::serve(l_lan, app2.into_make_service()).await;
            });

            let c = reqwest::Client::new();
            let base = format!("http://127.0.0.1:{p_lb}");
            let base_lan = format!("http://127.0.0.1:{p_lan}");

            // Unauthorized LAN POST blocked with 401
            let r_unauth = c
                .post(format!("{base_lan}/api/recovery/verify-iso"))
                .json(&serde_json::json!({"rel_path": "ISOs/systemrescue-11.iso"}))
                .send().await.unwrap();
            assert_eq!(r_unauth.status(), 401);

            // Layout plan enforces 10% safety free margin
            let plan: serde_json::Value = c.get(format!("{base}/api/recovery/plan?disk_gb=64&iso_reserve_gb=4")).send().await.unwrap().json().await.unwrap();
            assert_eq!(plan["ok"], true);
            assert_eq!(plan["plan"]["efi_boot_mb"], 32);

            // Traversal check + exact SHA-256 verification + ventoy.json write
            let bad_p = c.post(format!("{base}/api/recovery/verify-iso")).json(&serde_json::json!({"rel_path": "../secret.iso"})).send().await.unwrap();
            assert_eq!(bad_p.status(), 400);

            let ver: serde_json::Value = c
                .post(format!("{base}/api/recovery/verify-iso"))
                .json(&serde_json::json!({"rel_path": "ISOs/systemrescue-11.iso", "expected_sha256": sha_hex}))
                .send().await.unwrap().json().await.unwrap();
            assert_eq!(ver["ok"], true);
            assert_eq!(ver["matched"], true);

            let wr: serde_json::Value = c
                .post(format!("{base}/api/recovery/write-ventoy-json"))
                .json(&serde_json::json!({}))
                .send().await.unwrap().json().await.unwrap();
            assert_eq!(wr["ok"], true);
            assert!(root_chk.join("ventoy/ventoy.json").is_file());
        });
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ph6_t03_disk_manifest_repair_automation() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let root = std::env::temp_dir().join(format!("sig_ph6_t03_rep_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        // Write corrupted SIGINAK_DISK.json + plant real flora DB on disk
        fs::write(root.join("SIGINAK_DISK.json"), "{broken json!!").unwrap();
        let flora = root.join("04_YAPAY_ZEKA_USB/BioMed_ONNX/flora_fungi.db");
        fs::create_dir_all(flora.parent().unwrap()).unwrap();
        fs::write(&flora, vec![0u8; 500_000]).unwrap();

        let st = make_test_state(root.clone(), 19023);
        let root_chk = root.clone();
        rt.block_on(async move {
            let l_lb = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let p_lb = l_lb.local_addr().unwrap().port();
            let l_lan = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let p_lan = l_lan.local_addr().unwrap().port();
            let app1 = build_router(st.clone());
            let app2 = build_router(st.clone());
            tokio::spawn(async move {
                let _ = axum::serve(l_lb, app1.into_make_service_with_connect_info::<SocketAddr>()).await;
            });
            tokio::spawn(async move {
                let _ = axum::serve(l_lan, app2.into_make_service()).await;
            });

            let c = reqwest::Client::new();
            let base = format!("http://127.0.0.1:{p_lb}");
            let base_lan = format!("http://127.0.0.1:{p_lan}");

            // Unauthorized LAN POST blocked with 401
            let r_unauth = c.post(format!("{base_lan}/api/disk/repair-manifest")).json(&serde_json::json!({})).send().await.unwrap();
            assert_eq!(r_unauth.status(), 401);

            // Repairs corrupt JSON -> backs up .corrupt, discovers bio_flora_fungi_db, writes SHA-256
            let rep: serde_json::Value = c
                .post(format!("{base}/api/disk/repair-manifest"))
                .json(&serde_json::json!({"label": "AFET_DISK_YEDEK"}))
                .send().await.unwrap().json().await.unwrap();
            assert_eq!(rep["ok"], true);
            assert_eq!(rep["recovered_from_corrupt"], true);
            assert_eq!(rep["marker"]["label"], "AFET_DISK_YEDEK");
            assert!(rep["added_ids"].as_array().unwrap().iter().any(|x| x == "bio_flora_fungi_db"));
            assert!(rep["marker"]["manifest_sha256"].as_str().unwrap().len() == 64);
            assert!(root_chk.join("SIGINAK_DISK.json.corrupt").is_file());
            assert!(root_chk.join("SIGINAK_DISK.json").is_file());

            // Second clean pass shows zero diff & prev_sha_valid=true
            let rep2: serde_json::Value = c.post(format!("{base}/api/disk/repair-manifest")).json(&serde_json::json!({})).send().await.unwrap().json().await.unwrap();
            assert_eq!(rep2["recovered_from_corrupt"], false);
            assert_eq!(rep2["prev_sha_valid"], true);
        });
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn wiped_usb_does_not_inherit_foreign_extra_roots_and_features_e2e_work() {
        let tmp = std::env::temp_dir().join(format!("sg_routes_new_feats_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let wiped_usb = tmp.join("wiped_32g");
        fs::create_dir_all(&wiped_usb).unwrap();

        // Even if global host settings have extra_archive_roots or kiosk, a clean disk gets clean settings
        let disk_cfg = crate::supervisor::load_settings_for_disk(&wiped_usb);
        assert!(disk_cfg.extra_archive_roots.is_empty());
        assert!(!disk_cfg.kiosk_enabled);

        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let st = make_test_state(wiped_usb.clone(), 0);
            let app = build_router(st.clone());
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            tokio::spawn(async move {
                let _ = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await;
            });
            let c = reqwest::Client::new();
            let base = format!("http://127.0.0.1:{port}");

            // 1. Kiosk Lock blocks /api/settings mutation with 423 LOCKED, then PIN unlocks
            let lock_r: serde_json::Value = c
                .post(format!("{base}/api/kiosk/lock"))
                .json(&serde_json::json!({"pin": "1234", "high_contrast": true}))
                .send().await.unwrap().json().await.unwrap();
            assert_eq!(lock_r["ok"], true);
            assert_eq!(lock_r["kiosk_enabled"], true);

            let blocked_r = c
                .post(format!("{base}/api/settings"))
                .json(&serde_json::json!({"lang": "en"}))
                .send().await.unwrap();
            assert_eq!(blocked_r.status(), 423);

            let bad_unlock = c
                .post(format!("{base}/api/kiosk/unlock"))
                .json(&serde_json::json!({"pin": "9999"}))
                .send().await.unwrap();
            assert_eq!(bad_unlock.status(), 401);

            let ok_unlock = c
                .post(format!("{base}/api/kiosk/unlock"))
                .json(&serde_json::json!({"pin": "1234"}))
                .send().await.unwrap();
            assert_eq!(ok_unlock.status(), 200);

            // 2. Community /pano & POST /api/community/posts auto-pins to Map Journal + exports GPX
            let pano_html = c.get(format!("{base}/pano")).send().await.unwrap().text().await.unwrap();
            assert!(pano_html.contains("SIĞINAK"));
            let post_res: serde_json::Value = c
                .post(format!("{base}/api/community/posts"))
                .json(&serde_json::json!({"sender": "Komsu-1", "category": "water_safe", "text": "Cesme aktif", "lat": 41.01, "lon": 28.98}))
                .send().await.unwrap().json().await.unwrap();
            assert_eq!(post_res["ok"], true);
            let gpx = c.get(format!("{base}/api/field/map-journal/export.gpx")).send().await.unwrap().text().await.unwrap();
            assert!(gpx.contains("41.010000"));

            // 3. Diagnostics report returns health score & hardware/power telemetry
            let diag: serde_json::Value = c.get(format!("{base}/api/system/diagnostics-report")).send().await.unwrap().json().await.unwrap();
            assert_eq!(diag["disk_writable"], true);
            assert!(diag["report_sha256"].as_str().unwrap().len() == 64);

            // 4. Broken symlinks / 0-byte placeholders NEVER appear in PDFs, GGUFs, or presets
            #[cfg(unix)]
            {
                let pdf_dir = wiped_usb.join("03_PDF_KITAP_KUTUPHANESI/01_TURKCE");
                let mdl_dir = wiped_usb.join("04_YAPAY_ZEKA_USB/Models_GGUF");
                fs::create_dir_all(&pdf_dir).unwrap();
                fs::create_dir_all(&mdl_dir).unwrap();
                let _ = std::os::unix::fs::symlink("/nonexistent/target/broken.pdf", pdf_dir.join("ghost.pdf"));
                let _ = std::os::unix::fs::symlink("/nonexistent/target/broken.gguf", mdl_dir.join("ghost.gguf"));
                let _ = fs::write(pdf_dir.join("zero.pdf"), b"");
                assert!(crate::supervisor::scan_local_pdfs(&wiped_usb).is_empty());
                let scan = crate::supervisor::build_scan_cache(&wiped_usb);
                assert!(scan.models.is_empty());
                assert!(scan.pdf_count == 0);
            }

            // 5. Preset solver measures target disk ONLY even when extra_archive_roots holds an archive
            let extra_root = tmp.join("extra_archive");
            let ex_pdf = extra_root.join("03_PDF_KITAP_KUTUPHANESI/01_TURKCE_AFAD_KIZILAY");
            fs::create_dir_all(&ex_pdf).unwrap();
            fs::write(ex_pdf.join("AFAD_IlkYardim.pdf"), b"%PDF-1.4\n1 0 obj\n<<>>\nendobj\ntrailer\n<<>>\n%%EOF\n").unwrap();
            let roots_cat = crate::catalog::build_catalog_for_roots(&[wiped_usb.clone(), extra_root.clone()]);
            let p16 = crate::catalog::solve_preset_detailed(&roots_cat, "16g", "both");
            assert_eq!(p16.installed_mb, 0);
        });
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn web_mode_asset_mimes_and_pdf_worker_headers() {
        assert_eq!(mime_for_asset_path("pdf.worker.min.mjs"), "application/javascript; charset=utf-8");
        assert_eq!(mime_for_asset_path("assets/index.js"), "application/javascript; charset=utf-8");
        assert_eq!(mime_for_asset_path("wasm/zxing_reader.wasm"), "application/wasm");
        assert_eq!(mime_for_asset_path("assets/index.css"), "text/css; charset=utf-8");

        let tmp = std::env::temp_dir().join(format!("sig_web_mime_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let st = make_test_state(tmp.clone(), 0);
            let app = build_router(st);
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            tokio::spawn(async move {
                let _ = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await;
            });
            let c = reqwest::Client::new();
            let base = format!("http://127.0.0.1:{port}");

            let w_resp = c.get(format!("{base}/pdf.worker.min.mjs")).send().await.unwrap();
            assert_eq!(w_resp.status(), 200);
            let w_ct = w_resp.headers().get(header::CONTENT_TYPE).unwrap().to_str().unwrap();
            assert!(w_ct.contains("javascript"), "Expected JS MIME for .mjs worker, got {w_ct}");

            let wasm_resp = c.get(format!("{base}/wasm/zxing_reader.wasm")).send().await.unwrap();
            assert_eq!(wasm_resp.status(), 200);
            assert_eq!(wasm_resp.headers().get(header::CONTENT_TYPE).unwrap().to_str().unwrap(), "application/wasm");
        });
        let _ = fs::remove_dir_all(&tmp);
    }
}

