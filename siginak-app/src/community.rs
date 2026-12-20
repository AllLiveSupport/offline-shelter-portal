//! Community LAN Board, Kiosk Mode Enforcement, Map Field Journal (GPX/KML/ATAK CoT),
//! and Offline Document Studio persistence handlers for SIĞINAK PORTAL.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    extract::{Query, State},
    http::{header, StatusCode},
    response::{Html, IntoResponse},
    Json,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::routes::{AppState, LanChatMsg};
use crate::supervisor::{hash_kiosk_pin, load_disk_json, save_disk_json, save_settings_with_disk};

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn xml_esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn is_safe_media_data_url(raw: Option<&str>, kind: &str, max_bytes: usize) -> Result<Option<String>, String> {
    let Some(val) = raw.map(|s| s.trim()).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if val.len() > max_bytes {
        return Err(format!("{kind} eki izin verilen boyutu aşıyor"));
    }
    let valid_prefix = match kind {
        "image" => {
            val.starts_with("data:image/jpeg;base64,")
                || val.starts_with("data:image/png;base64,")
                || val.starts_with("data:image/webp;base64,")
        }
        "audio" => {
            val.starts_with("data:audio/wav;base64,")
                || val.starts_with("data:audio/webm;base64,")
                || val.starts_with("data:audio/ogg;base64,")
                || val.starts_with("data:audio/mp4;base64,")
        }
        _ => false,
    };
    if !valid_prefix {
        return Err(format!("Desteklenmeyen {kind} veri biçimi"));
    }
    Ok(Some(val.to_string()))
}

// ============================================================================
// FEATURE #4: KIOSK MODE (TEACHER / SHELTER ADMIN PIN)
// ============================================================================

#[derive(Deserialize)]
pub struct KioskLockReq {
    pub pin: String,
    pub font_scale: Option<String>,
    pub high_contrast: Option<bool>,
    pub tts_assist: Option<bool>,
}

pub async fn api_kiosk_lock(
    State(st): State<Arc<AppState>>,
    Json(req): Json<KioskLockReq>,
) -> impl IntoResponse {
    let pin = req.pin.trim();
    if pin.len() < 4 || pin.len() > 16 {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"ok": false, "error": "Kiosk çıkış PIN kodu 4-16 karakter olmalıdır"})),
        )
            .into_response();
    }
    let pin_hash = hash_kiosk_pin(pin);
    let mut sup = st.sup.lock().await;
    sup.settings.kiosk_enabled = true;
    sup.settings.kiosk_pin_hash = Some(pin_hash);
    if let Some(fs) = req.font_scale {
        if matches!(fs.as_str(), "normal" | "large" | "xlarge") {
            sup.settings.a11y_font_scale = fs;
        }
    }
    if let Some(hc) = req.high_contrast {
        sup.settings.a11y_high_contrast = hc;
    }
    if let Some(tts) = req.tts_assist {
        sup.settings.a11y_tts_assist = tts;
    }
    let root = sup.usb_root.clone();
    let _ = save_settings_with_disk(&sup.settings, Some(&root));
    Json(serde_json::json!({"ok": true, "kiosk_enabled": true})).into_response()
}

#[derive(Deserialize)]
pub struct KioskUnlockReq {
    pub pin: String,
}

pub async fn api_kiosk_unlock(
    State(st): State<Arc<AppState>>,
    Json(req): Json<KioskUnlockReq>,
) -> impl IntoResponse {
    let mut sup = st.sup.lock().await;
    if !sup.settings.kiosk_enabled {
        return Json(serde_json::json!({"ok": true, "kiosk_enabled": false})).into_response();
    }
    let expected = sup.settings.kiosk_pin_hash.clone().unwrap_or_default();
    let got = hash_kiosk_pin(req.pin.trim());
    if expected.is_empty() || got == expected {
        sup.settings.kiosk_enabled = false;
        let root = sup.usb_root.clone();
        let _ = save_settings_with_disk(&sup.settings, Some(&root));
        Json(serde_json::json!({"ok": true, "kiosk_enabled": false})).into_response()
    } else {
        (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({"ok": false, "error": "Kiosk çıkış PIN kodu hatalı"})),
        )
            .into_response()
    }
}

// ============================================================================
// FEATURE #5: MAP FIELD JOURNAL (VOICE, PHOTO, SKETCH, COMPASS + GPX/KML/COT)
// ============================================================================

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MapJournalEntry {
    pub id: String,
    pub title: String,
    pub note: String,
    pub category: String,
    pub lat: f64,
    pub lon: f64,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub source: String, // "local" | "lan_community" | "sun_compass"
    #[serde(default)]
    pub bearing_deg: Option<f64>,
    #[serde(default)]
    pub compass_method: Option<String>,
    #[serde(default)]
    pub photo_data_url: Option<String>,
    #[serde(default)]
    pub sketch_data_url: Option<String>,
    #[serde(default)]
    pub audio_wav_b64: Option<String>,
    pub created_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct MapJournalStore {
    version: u32,
    updated_at: u64,
    entries: Vec<MapJournalEntry>,
}

impl Default for MapJournalStore {
    fn default() -> Self {
        Self {
            version: 1,
            updated_at: 0,
            entries: Vec::new(),
        }
    }
}

fn load_map_journal(root: &std::path::Path) -> MapJournalStore {
    load_disk_json(root, "harita_saha_gunlugu.json")
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

fn save_map_journal(root: &std::path::Path, store: &MapJournalStore) -> Result<(), String> {
    let val = serde_json::to_value(store).map_err(|e| e.to_string())?;
    save_disk_json(root, "harita_saha_gunlugu.json", &val)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

pub async fn api_map_journal_get(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let store = tokio::task::spawn_blocking(move || load_map_journal(&root))
        .await
        .unwrap_or_default();
    Json(serde_json::json!({
        "ok": true,
        "updated_at": store.updated_at,
        "entries": store.entries,
    }))
}

#[derive(Deserialize)]
pub struct MapJournalSaveReq {
    pub id: Option<String>,
    pub delete_id: Option<String>,
    pub title: Option<String>,
    pub note: Option<String>,
    pub category: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub author: Option<String>,
    pub source: Option<String>,
    pub bearing_deg: Option<f64>,
    pub compass_method: Option<String>,
    pub photo_data_url: Option<String>,
    pub sketch_data_url: Option<String>,
    pub audio_wav_b64: Option<String>,
}

pub async fn api_map_journal_post(
    State(st): State<Arc<AppState>>,
    Json(req): Json<MapJournalSaveReq>,
) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    if let Some(did) = req.delete_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let did_s = did.to_string();
        let res = tokio::task::spawn_blocking(move || -> Result<MapJournalStore, String> {
            let mut store = load_map_journal(&root);
            store.entries.retain(|e| e.id != did_s);
            store.updated_at = now_secs();
            save_map_journal(&root, &store)?;
            Ok(store)
        })
        .await;
        return match res {
            Ok(Ok(store)) => Json(serde_json::json!({"ok": true, "entries": store.entries})).into_response(),
            Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
        };
    }

    let lat = req.lat.unwrap_or(0.0);
    let lon = req.lon.unwrap_or(0.0);
    if !lat.is_finite() || !lon.is_finite() || !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"ok": false, "error": "Geçersiz enlem / boylam değeri"})),
        )
            .into_response();
    }
    let photo = match is_safe_media_data_url(req.photo_data_url.as_deref(), "image", 2 * 1024 * 1024) {
        Ok(p) => p,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
    };
    let sketch = match is_safe_media_data_url(req.sketch_data_url.as_deref(), "image", 1_500_000) {
        Ok(s) => s,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
    };
    let audio = match is_safe_media_data_url(req.audio_wav_b64.as_deref(), "audio", 2 * 1024 * 1024) {
        Ok(a) => a,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
    };

    let ts = now_secs();
    let entry = MapJournalEntry {
        id: req
            .id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("mj_{ts}_{}", ts % 997)),
        title: req
            .title
            .as_deref()
            .unwrap_or("Saha Günlüğü Noktası")
            .trim()
            .chars()
            .take(120)
            .collect(),
        note: req
            .note
            .as_deref()
            .unwrap_or("")
            .trim()
            .chars()
            .take(2000)
            .collect(),
        category: req
            .category
            .as_deref()
            .unwrap_or("observation")
            .trim()
            .chars()
            .take(40)
            .collect(),
        lat,
        lon,
        author: req.author.as_deref().unwrap_or("Operatör").trim().chars().take(60).collect(),
        source: req.source.as_deref().unwrap_or("local").trim().chars().take(32).collect(),
        bearing_deg: req.bearing_deg,
        compass_method: req.compass_method.map(|s| s.chars().take(48).collect()),
        photo_data_url: photo,
        sketch_data_url: sketch,
        audio_wav_b64: audio,
        created_at: ts,
    };

    let res = tokio::task::spawn_blocking(move || -> Result<MapJournalStore, String> {
        let mut store = load_map_journal(&root);
        store.entries.retain(|e| e.id != entry.id);
        store.entries.insert(0, entry);
        if store.entries.len() > 500 {
            store.entries.truncate(500);
        }
        store.updated_at = ts;
        save_map_journal(&root, &store)?;
        Ok(store)
    })
    .await;

    match res {
        Ok(Ok(store)) => Json(serde_json::json!({"ok": true, "entries": store.entries})).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

#[derive(Deserialize)]
pub struct ExportFormatQ {
    pub id: Option<String>,
}

pub fn build_gpx_from_entries(entries: &[MapJournalEntry]) -> String {
    let mut wpts = String::new();
    for e in entries {
        wpts.push_str(&format!(
            "  <wpt lat=\"{:.6}\" lon=\"{:.6}\">\n    <name>{}</name>\n    <desc>{}</desc>\n    <type>{}</type>\n  </wpt>\n",
            e.lat,
            e.lon,
            xml_esc(&e.title),
            xml_esc(&e.note),
            xml_esc(&e.category),
        ));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<gpx version=\"1.1\" creator=\"SIGINAK_PORTAL\" xmlns=\"http://www.topografix.com/GPX/1/1\">\n{wpts}</gpx>\n"
    )
}

pub fn build_kml_from_entries(entries: &[MapJournalEntry]) -> String {
    let mut marks = String::new();
    for e in entries {
        marks.push_str(&format!(
            "    <Placemark>\n      <name>{}</name>\n      <description>{}</description>\n      <Point><coordinates>{:.6},{:.6},0</coordinates></Point>\n    </Placemark>\n",
            xml_esc(&e.title),
            xml_esc(&format!("[{}] {}", e.category, e.note)),
            e.lon,
            e.lat,
        ));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<kml xmlns=\"http://www.opengis.net/kml/2.2\">\n  <Document>\n    <name>SIĞINAK Saha Günlüğü</name>\n{marks}  </Document>\n</kml>\n"
    )
}

pub fn build_cot_xml_from_entries(entries: &[MapJournalEntry]) -> String {
    let mut events = String::new();
    for e in entries {
        let cot_type = match e.category.as_str() {
            "hazard" | "damage" => "a-h-G",
            "medical" | "sos" => "a-u-G",
            "shelter" | "water" | "safe" => "a-f-G-U-C",
            _ => "b-m-p-s-p-i",
        };
        let remarks = format!("{} | {}", e.title, e.note);
        events.push_str(&format!(
            "  <event version=\"2.0\" uid=\"{}\" type=\"{cot_type}\" how=\"h-g-i-g-o\">\n    <point lat=\"{:.6}\" lon=\"{:.6}\" hae=\"0\" ce=\"15.0\" le=\"15.0\"/>\n    <detail><contact callsign=\"{}\"/><remarks>{}</remarks></detail>\n  </event>\n",
            xml_esc(&e.id),
            e.lat,
            e.lon,
            xml_esc(&e.title),
            xml_esc(&remarks),
        ));
    }
    format!("<events>\n{events}</events>\n")
}

pub async fn api_map_journal_export(
    State(st): State<Arc<AppState>>,
    axum::extract::Path(fmt): axum::extract::Path<String>,
    Query(q): Query<ExportFormatQ>,
) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let store = tokio::task::spawn_blocking(move || load_map_journal(&root))
        .await
        .unwrap_or_default();
    let filtered: Vec<MapJournalEntry> = if let Some(ref fid) = q.id {
        store.entries.into_iter().filter(|e| &e.id == fid).collect()
    } else {
        store.entries
    };
    let clean_fmt = fmt.trim().trim_start_matches('.').to_ascii_lowercase();
    match clean_fmt.as_str() {
        "gpx" | "export.gpx" => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/gpx+xml; charset=utf-8"),
                (header::CONTENT_DISPOSITION, "attachment; filename=\"siginak_saha_gunlugu.gpx\""),
            ],
            build_gpx_from_entries(&filtered),
        )
            .into_response(),
        "kml" | "export.kml" => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/vnd.google-earth.kml+xml; charset=utf-8"),
                (header::CONTENT_DISPOSITION, "attachment; filename=\"siginak_saha_gunlugu.kml\""),
            ],
            build_kml_from_entries(&filtered),
        )
            .into_response(),
        "cot" | "export.cot" => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/xml; charset=utf-8"),
                (header::CONTENT_DISPOSITION, "attachment; filename=\"siginak_saha_gunlugu.cot\""),
            ],
            build_cot_xml_from_entries(&filtered),
        )
            .into_response(),
        _ => (
            StatusCode::BAD_REQUEST,
            "Desteklenmeyen biçim (gpx | kml | cot)",
        )
            .into_response(),
    }
}

// ============================================================================
// FEATURE #6: OFFLINE DOCUMENT & RECORD STUDIO PERSISTENCE
// ============================================================================

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OfficialDocRecord {
    pub id: String,
    pub template: String, // "damage" | "contacts" | "ration" | "petition"
    pub title: String,
    pub payload: serde_json::Value,
    pub verification_sha256: String,
    pub created_at: u64,
}

pub async fn api_docs_records_get(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let data = load_disk_json(&root, "belgeler_tutanaklar.json")
        .unwrap_or_else(|| serde_json::json!({"version": 1, "records": []}));
    Json(data)
}

#[derive(Deserialize)]
pub struct DocSaveReq {
    pub delete_id: Option<String>,
    pub template: Option<String>,
    pub title: Option<String>,
    pub payload: Option<serde_json::Value>,
}

pub async fn api_docs_records_post(
    State(st): State<Arc<AppState>>,
    Json(req): Json<DocSaveReq>,
) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let ts = now_secs();
    let res = tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let mut store = load_disk_json(&root, "belgeler_tutanaklar.json")
            .unwrap_or_else(|| serde_json::json!({"version": 1, "records": []}));
        let arr = store
            .get_mut("records")
            .and_then(|v| v.as_array_mut())
            .ok_or_else(|| "Bozuk tutanak deposu".to_string())?;
        if let Some(did) = req.delete_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            arr.retain(|x| x.get("id").and_then(|v| v.as_str()) != Some(did));
        } else {
            let tmpl = req.template.unwrap_or_else(|| "damage".into());
            let title = req.title.unwrap_or_else(|| "Resmi Tutanak".into());
            let payload = req.payload.unwrap_or_else(|| serde_json::json!({}));
            let raw = serde_json::to_vec(&payload).unwrap_or_default();
            let mut h = Sha256::new();
            h.update(&raw);
            let sha = hex::encode(h.finalize())[..16].to_ascii_uppercase();
            let rec = OfficialDocRecord {
                id: format!("doc_{ts}_{}", ts % 997),
                template: tmpl,
                title,
                payload,
                verification_sha256: sha,
                created_at: ts,
            };
            arr.insert(0, serde_json::to_value(rec).unwrap_or_default());
            if arr.len() > 250 {
                arr.truncate(250);
            }
        }
        store["updated_at"] = serde_json::json!(ts);
        save_disk_json(&root, "belgeler_tutanaklar.json", &store).map_err(|e| e.to_string())?;
        Ok(store)
    })
    .await;

    match res {
        Ok(Ok(store)) => Json(serde_json::json!({"ok": true, "store": store})).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

// ============================================================================
// FEATURE #9: COMMUNITY LAN SHARING BOARD (/pano + /api/community/posts)
// ============================================================================

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CommunityPost {
    pub id: String,
    pub sender: String,
    pub category: String, // "sos" | "water_safe" | "hazard" | "missing" | "shelter" | "note"
    pub text: String,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    #[serde(default)]
    pub photo_data_url: Option<String>,
    #[serde(default)]
    pub audio_wav_b64: Option<String>,
    #[serde(default)]
    pub promoted_to_field: bool,
    pub created_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
struct CommunityStore {
    version: u32,
    updated_at: u64,
    posts: Vec<CommunityPost>,
}

fn load_community_store(root: &std::path::Path) -> CommunityStore {
    load_disk_json(root, "topluluk_panosu.json")
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

fn save_community_store(root: &std::path::Path, st: &CommunityStore) -> Result<(), String> {
    let val = serde_json::to_value(st).map_err(|e| e.to_string())?;
    save_disk_json(root, "topluluk_panosu.json", &val)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

pub async fn api_community_posts_get(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let store = tokio::task::spawn_blocking(move || load_community_store(&root))
        .await
        .unwrap_or_default();
    Json(serde_json::json!({
        "ok": true,
        "updated_at": store.updated_at,
        "posts": store.posts,
    }))
}

#[derive(Deserialize)]
pub struct CommunityPostReq {
    pub sender: Option<String>,
    pub category: Option<String>,
    pub text: String,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub photo_data_url: Option<String>,
    pub audio_wav_b64: Option<String>,
}

pub async fn api_community_posts_create(
    State(st): State<Arc<AppState>>,
    Json(req): Json<CommunityPostReq>,
) -> impl IntoResponse {
    let clean_text: String = req.text.trim().chars().take(1500).collect();
    if clean_text.is_empty() && req.photo_data_url.is_none() && req.audio_wav_b64.is_none() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"ok": false, "error": "Metin, fotoğraf veya ses kaydı boş olamaz"})),
        )
            .into_response();
    }
    let photo = match is_safe_media_data_url(req.photo_data_url.as_deref(), "image", 2 * 1024 * 1024) {
        Ok(p) => p,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
    };
    let audio = match is_safe_media_data_url(req.audio_wav_b64.as_deref(), "audio", 1_500_000) {
        Ok(a) => a,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
    };
    let lat = req.lat.filter(|v| v.is_finite() && (-90.0..=90.0).contains(v));
    let lon = req.lon.filter(|v| v.is_finite() && (-180.0..=180.0).contains(v));
    let ts = now_secs();
    let sender: String = req
        .sender
        .as_deref()
        .unwrap_or("Komşu/Cihaz")
        .trim()
        .chars()
        .take(48)
        .collect();
    let cat: String = req
        .category
        .as_deref()
        .unwrap_or("note")
        .trim()
        .chars()
        .take(32)
        .collect();
    let post = CommunityPost {
        id: format!("comm_{ts}_{}", ts % 997),
        sender: if sender.is_empty() { "Komşu".into() } else { sender },
        category: cat,
        text: clean_text,
        lat,
        lon,
        photo_data_url: photo,
        audio_wav_b64: audio,
        promoted_to_field: false,
        created_at: ts,
    };

    let root = st.sup.lock().await.usb_root.clone();
    let post_c = post.clone();
    let save_res = tokio::task::spawn_blocking(move || -> Result<CommunityStore, String> {
        let mut store = load_community_store(&root);
        store.posts.insert(0, post_c);
        if store.posts.len() > 300 {
            store.posts.truncate(300);
        }
        store.updated_at = ts;
        save_community_store(&root, &store)?;
        Ok(store)
    })
    .await;

    // Also notify connected operator WebSocket clients immediately
    let chat_msg = LanChatMsg {
        id: ts,
        sender: format!("📢 {}", post.sender),
        text: format!("[{}] {}", post.category, post.text),
        kind: if post.lat.is_some() { "pin".into() } else { "alert".into() },
        lat: post.lat,
        lon: post.lon,
        ts: format!("Pano #{ts}"),
    };
    let _ = st.chat_tx.send(chat_msg.clone());
    st.chat_history.lock().await.push(chat_msg);

    // Auto-pin geotagged posts directly onto Harita Saha Günlüğü so they appear on the offline map immediately
    if let (Some(la), Some(lo)) = (post.lat, post.lon) {
        let root_m = st.sup.lock().await.usb_root.clone();
        let p_clone = post.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let mut mj = load_map_journal(&root_m);
            mj.entries.insert(
                0,
                MapJournalEntry {
                    id: format!("comm_pin_{}", p_clone.id),
                    title: format!("[LAN] {}", p_clone.sender),
                    note: p_clone.text,
                    category: p_clone.category,
                    lat: la,
                    lon: lo,
                    author: p_clone.sender,
                    source: "lan_community".into(),
                    bearing_deg: None,
                    compass_method: None,
                    photo_data_url: p_clone.photo_data_url,
                    sketch_data_url: None,
                    audio_wav_b64: p_clone.audio_wav_b64,
                    created_at: ts,
                },
            );
            mj.updated_at = ts;
            let _ = save_map_journal(&root_m, &mj);
        })
        .await;
    }

    match save_res {
        Ok(Ok(store)) => Json(serde_json::json!({"ok": true, "post": post, "total": store.posts.len()})).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

#[derive(Deserialize)]
pub struct CommunityManageReq {
    pub id: String,
    pub action: String, // "promote" | "delete"
}

pub async fn api_community_posts_manage(
    State(st): State<Arc<AppState>>,
    Json(req): Json<CommunityManageReq>,
) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let ts = now_secs();
    let res = tokio::task::spawn_blocking(move || -> Result<CommunityStore, String> {
        let mut store = load_community_store(&root);
        if req.action == "delete" {
            store.posts.retain(|p| p.id != req.id);
        } else if req.action == "promote" {
            if let Some(post) = store.posts.iter_mut().find(|p| p.id == req.id) {
                post.promoted_to_field = true;
                let mut fstore = load_disk_json(&root, "saha_raporlari.json").unwrap_or_else(|| {
                    serde_json::json!({
                        "version": 1,
                        "missing_persons": [],
                        "shelters": [],
                        "damage_reports": []
                    })
                });
                let coords = match (post.lat, post.lon) {
                    (Some(la), Some(lo)) => format!("{la:.5}, {lo:.5}"),
                    _ => String::new(),
                };
                if let Some(arr) = fstore.get_mut("damage_reports").and_then(|v| v.as_array_mut()) {
                    arr.insert(
                        0,
                        serde_json::json!({
                            "id": format!("fld_{}", post.id),
                            "structureName": format!("[LAN Pano] {} — {}", post.category, post.sender),
                            "coords": coords,
                            "severity": if post.category == "sos" { "critical" } else { "moderate" },
                            "description": post.text,
                            "photo": post.photo_data_url,
                            "reporter": post.sender,
                            "createdAt": ts * 1000,
                        }),
                    );
                }
                let _ = save_disk_json(&root, "saha_raporlari.json", &fstore);
            }
        }
        store.updated_at = ts;
        save_community_store(&root, &store)?;
        Ok(store)
    })
    .await;

    match res {
        Ok(Ok(store)) => Json(serde_json::json!({"ok": true, "posts": store.posts})).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

/// Self-contained zero-dependency mobile-friendly Neighborhood/Shelter LAN Community Sharing Page (`/pano`).
pub async fn serve_community_mobile_page() -> impl IntoResponse {
    const HTML: &str = r#"<!doctype html>
<html lang="tr">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1">
<title>SIĞINAK — Mahalle Paylaşım Panosu</title>
<style>
*{box-sizing:border-box}
body{margin:0;padding:12px;background:#070b16;color:#e2e8f0;font-family:system-ui,-apple-system,sans-serif;max-width:680px;margin-inline:auto}
.hdr{display:flex;justify-content:space-between;align-items:center;border:1px solid #334155;border-radius:12px;padding:12px 14px;background:#0f172a;margin-bottom:12px}
.hdr h1{font-size:16px;margin:0;color:#ffc174}.hdr small{color:#56e5a9;font-size:11px;display:block}
.card{background:#0f172a;border:1px solid #1e293b;border-radius:12px;padding:14px;margin-bottom:12px}
label{display:block;font-size:12px;color:#94a3b8;margin-bottom:4px;font-weight:600}
input,select,textarea{width:100%;padding:10px;border-radius:8px;border:1px solid #334155;background:#080e1d;color:#f8fafc;font-size:14px;margin-bottom:10px}
.row{display:flex;gap:8px;flex-wrap:wrap;margin-bottom:10px}
button{cursor:pointer;border:none;border-radius:8px;padding:11px 14px;font-weight:700;font-size:13px}
.btn-pri{background:#f59e0b;color:#080e1d;flex:1}
.btn-sec{background:#1e293b;color:#cbd5e1;border:1px solid #334155}
.btn-rec{background:#7f1d1d;color:#fecaca;border:1px solid #ef4444}
.post{border-top:1px solid #1e293b;padding:10px 0}
.post:first-child{border-top:none}
.badge{display:inline-block;padding:2px 7px;border-radius:6px;font-size:11px;font-weight:700;background:#1e293b;color:#7dd3fc}
.badge.sos{background:#7f1d1d;color:#fecaca}
img.prev{max-width:100%;border-radius:8px;margin-top:6px;max-height:220px;object-fit:contain}
a.link{color:#7bd0ff;font-size:12px;text-decoration:none}
</style>
</head>
<body>
<div class="hdr">
  <div><h1>📢 SIĞINAK Topluluk Panosu</h1><small>İnternetsiz Wi-Fi Hotspot Üzerinden Yerel İletişim</small></div>
  <a class="link" href="/">Ana Portal →</a>
</div>
<div class="card">
  <label>Adınız / Daire / Ekip</label>
  <input id="sender" placeholder="Örn: Blok B Daire 4 / Ahmet">
  <label>Bildirim Türü</label>
  <select id="cat">
    <option value="sos">🚨 Yardım / Acil İhbar</option>
    <option value="water_safe">💧 Temiz Su / Güvenli Nokta</option>
    <option value="hazard">⚠️ Yol Kapalı / Tehlike</option>
    <option value="shelter">🏕️ Sığınak / Erzak Durumu</option>
    <option value="missing">🔍 Kayıp / Bulundu Bilgisi</option>
    <option value="note">📝 Genel Not</option>
  </select>
  <label>Mesaj / Durum Açıklaması</label>
  <textarea id="txt" rows="3" placeholder="İhtiyaç, kişi sayısı, adres veya gözlem yazın..."></textarea>
  <div class="row">
    <button class="btn-sec" type="button" onclick="getGps()">📍 Konum Al</button>
    <label class="btn-sec" style="display:inline-flex;align-items:center;gap:6px;margin:0;cursor:pointer;padding:10px 12px;border-radius:8px">
      📷 Fotoğraf <input id="photoInp" type="file" accept="image/*" capture="environment" style="display:none" onchange="pickPhoto(event)">
    </label>
    <button id="recBtn" class="btn-sec" type="button" onclick="toggleRec()">🎤 Ses İhbarı</button>
  </div>
  <div id="attachInfo" style="font-size:12px;color:#56e5a9;margin-bottom:8px"></div>
  <button class="btn-pri" style="width:100%" onclick="submitPost()">📤 Panoya ve Komuta Haritasına Gönder</button>
</div>
<div class="card">
  <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:8px">
    <strong style="font-size:14px">Son Topluluk Paylaşımları</strong>
    <button class="btn-sec" style="padding:5px 10px;font-size:11px" onclick="loadPosts()">Yenile</button>
  </div>
  <div id="list">Yükleniyor...</div>
</div>
<script>
let coords=null, photoUrl=null, audioUrl=null, recorder=null, chunks=[];
function updateInfo(){
  const parts=[];
  if(coords) parts.push(`Konum: ${coords.lat.toFixed(5)}, ${coords.lon.toFixed(5)}`);
  if(photoUrl) parts.push('Fotoğraf eklendi');
  if(audioUrl) parts.push('Ses kaydı eklendi');
  document.getElementById('attachInfo').textContent=parts.join(' • ');
}
function getGps(){
  if(!navigator.geolocation){alert('Tarayıcı konum vermiyor');return;}
  navigator.geolocation.getCurrentPosition(p=>{coords={lat:p.coords.latitude,lon:p.coords.longitude};updateInfo();},e=>alert('Konum alınamadı: '+e.message));
}
function pickPhoto(ev){
  const f=ev.target.files[0]; if(!f)return;
  const img=new Image(), r=new FileReader();
  r.onload=()=>{
    img.onload=()=>{
      const c=document.createElement('canvas'), maxW=960, sc=Math.min(1,maxW/img.width);
      c.width=img.width*sc; c.height=img.height*sc;
      c.getContext('2d').drawImage(img,0,0,c.width,c.height);
      photoUrl=c.toDataURL('image/jpeg',0.72);
      updateInfo();
    }; img.src=r.result;
  }; r.readAsDataURL(f);
}
async function toggleRec(){
  const btn=document.getElementById('recBtn');
  if(recorder && recorder.state==='recording'){recorder.stop();return;}
  try{
    const st=await navigator.mediaDevices.getUserMedia({audio:true});
    chunks=[]; recorder=new MediaRecorder(st);
    recorder.ondataavailable=e=>{if(e.data.size)chunks.push(e.data);};
    recorder.onstop=()=>{
      st.getTracks().forEach(t=>t.stop());
      const blob=new Blob(chunks,{type:recorder.mimeType||'audio/webm'});
      const fr=new FileReader();
      fr.onload=()=>{audioUrl=fr.result; btn.textContent='🎤 Ses İhbarı'; btn.className='btn-sec'; updateInfo();};
      fr.readAsDataURL(blob);
    };
    recorder.start(); btn.textContent='⏹ Kaydı Bitir'; btn.className='btn-rec';
  }catch(e){alert('Mikrofon başlatılamadı (HTTPS gerekebilir)');}
}
async function submitPost(){
  const body={
    sender:document.getElementById('sender').value.trim()||'Komşu',
    category:document.getElementById('cat').value,
    text:document.getElementById('txt').value.trim(),
    lat:coords?coords.lat:null, lon:coords?coords.lon:null,
    photo_data_url:photoUrl, audio_wav_b64:audioUrl
  };
  const r=await fetch('/api/community/posts',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)});
  const j=await r.json();
  if(!r.ok||!j.ok){alert(j.error||'Gönderilemedi');return;}
  document.getElementById('txt').value=''; photoUrl=null; audioUrl=null; updateInfo();
  loadPosts();
}
async function loadPosts(){
  const r=await fetch('/api/community/posts'); const j=await r.json();
  const el=document.getElementById('list');
  const posts=j.posts||[];
  if(!posts.length){el.innerHTML='<p style="color:#64748b;font-size:13px">Henüz bildirim yok.</p>';return;}
  el.innerHTML=posts.map(p=>`<div class="post">
    <div><span class="badge ${p.category==='sos'?'sos':''}">${esc(p.category)}</span> <strong>${esc(p.sender)}</strong> <small style="color:#64748b">${new Date(p.created_at*1000).toLocaleTimeString()}</small></div>
    <p style="margin:6px 0;font-size:14px">${esc(p.text)}</p>
    ${p.lat!=null?`<div style="font-size:11px;color:#7bd0ff">📍 ${p.lat.toFixed(5)}, ${p.lon.toFixed(5)}</div>`:''}
    ${p.photo_data_url?`<img class="prev" src="${p.photo_data_url}">`:''}
    ${p.audio_wav_b64?`<audio controls src="${p.audio_wav_b64}" style="width:100%;margin-top:6px"></audio>`:''}
  </div>`).join('');
}
function esc(s){return String(s||'').replace(/[&<>"]/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}[c]));}
loadPosts(); setInterval(loadPosts, 12000);
</script>
</body>
</html>"#;
    Html(HTML)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpx_kml_cot_export_generates_valid_xml() {
        let entries = vec![MapJournalEntry {
            id: "mj1".into(),
            title: "Su Kaynağı & Rapor".into(),
            note: "Çeşme akıyor <temiz>".into(),
            category: "water".into(),
            lat: 41.015,
            lon: 28.979,
            author: "Ekip-1".into(),
            source: "sun_compass".into(),
            bearing_deg: Some(135.0),
            compass_method: Some("solar_shadow".into()),
            photo_data_url: None,
            sketch_data_url: None,
            audio_wav_b64: None,
            created_at: 1_700_000_000,
        }];
        let gpx = build_gpx_from_entries(&entries);
        assert!(gpx.contains("<wpt lat=\"41.015000\" lon=\"28.979000\">"));
        assert!(gpx.contains("&lt;temiz&gt;"));

        let kml = build_kml_from_entries(&entries);
        assert!(kml.contains("<coordinates>28.979000,41.015000,0</coordinates>"));

        let cot = build_cot_xml_from_entries(&entries);
        assert!(cot.contains("type=\"a-f-G-U-C\""));
        assert!(cot.contains("<point lat=\"41.015000\" lon=\"28.979000\""));
    }
}
