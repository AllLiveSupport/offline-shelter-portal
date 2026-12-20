use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::net::IpAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use axum::{
    body::Bytes,
    extract::{Query, State},
    http::{header, StatusCode},
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::catalog::compute_sha256;
use crate::routes::{is_canonical_inside, AppState, LanChatMsg};

const MAX_SYNC_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_JSON_MERGE_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyncIndexEntry {
    pub rel_path: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub mtime_secs: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct SyncReport {
    pub ok: bool,
    pub peer_url: String,
    pub direction: String,
    pub pulled: Vec<String>,
    pub pushed: Vec<String>,
    pub merged: Vec<String>,
    pub skipped_identical: usize,
    pub pins_synced: usize,
    pub bytes_transferred: u64,
    pub finished_at: u64,
}

pub fn sanitize_sync_rel(raw: &str) -> Option<String> {
    let norm = raw.trim().replace('\\', "/");
    let clean = norm.trim_start_matches('/').to_string();
    if clean.is_empty() || clean.contains("..") || clean.contains(':') || clean.contains('\0') {
        return None;
    }
    let parts: Vec<&str> = clean.split('/').filter(|s| !s.is_empty()).collect();
    if parts.len() < 2 {
        return None;
    }
    let root_folder = parts[0];
    if root_folder != "SIGINAK_DURUM" && root_folder != "07_KISISEL_YEDEK_SIFRELI" {
        return None;
    }
    for seg in &parts {
        if *seg == "." || *seg == ".." || seg.starts_with(".sync_tmp") {
            return None;
        }
    }
    Some(parts.join("/"))
}

pub fn is_private_lan_peer_url(raw: &str) -> Result<String, String> {
    let parsed = reqwest::Url::parse(raw.trim()).map_err(|_| "Geçersiz eş URL biçimi".to_string())?;
    let scheme = parsed.scheme();
    if scheme != "http" && scheme != "https" {
        return Err("Yalnızca http:// veya https:// desteklenir".into());
    }
    let host = parsed.host_str().ok_or("URL içinde sunucu adresi eksik")?.to_ascii_lowercase();
    let allowed = if host == "localhost" || host.ends_with(".local") || host.ends_with(".lan") {
        true
    } else if let Ok(ip) = host.trim_matches(|c| c == '[' || c == ']').parse::<IpAddr>() {
        match ip {
            IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
            IpAddr::V6(v6) => {
                v6.is_loopback() || ((v6.segments()[0] & 0xfe00) == 0xfc00)
            }
        }
    } else {
        false
    };
    if !allowed {
        return Err("Güvenlik: P2P senkron yalnızca yerel LAN veya loopback IP adresleriyle çalışır".into());
    }
    let trimmed = parsed.as_str().trim_end_matches('/').to_string();
    Ok(trimmed)
}

pub fn build_sync_manifest(usb_root: &Path) -> Vec<SyncIndexEntry> {
    let mut entries = Vec::new();
    let Ok(canon_root) = fs::canonicalize(usb_root) else {
        return entries;
    };

    fn walk_sync_dir(
        usb_root: &Path,
        canon_root: &Path,
        dir: &Path,
        depth: usize,
        out: &mut Vec<SyncIndexEntry>,
    ) {
        if depth > 4 || out.len() >= 1000 {
            return;
        }
        let Ok(rd) = fs::read_dir(dir) else {
            return;
        };
        for ent in rd.flatten() {
            let p = ent.path();
            let fname = ent.file_name().to_string_lossy().to_string();
            if fname.starts_with(".sync_tmp") || fname.ends_with(".tmp") || fname.ends_with(".part") {
                continue;
            }
            if p.is_dir() {
                walk_sync_dir(usb_root, canon_root, &p, depth + 1, out);
                continue;
            }
            if !p.is_file() {
                continue;
            }
            let Ok(canon_p) = fs::canonicalize(&p) else {
                continue;
            };
            if !is_canonical_inside(canon_root, &canon_p) {
                continue;
            }
            let Ok(meta) = fs::metadata(&canon_p) else {
                continue;
            };
            if meta.len() > MAX_SYNC_FILE_BYTES {
                continue;
            }
            let Ok(rel) = p.strip_prefix(usb_root) else {
                continue;
            };
            let rel_s = rel.to_string_lossy().replace('\\', "/");
            let Some(clean_rel) = sanitize_sync_rel(&rel_s) else {
                continue;
            };
            let Ok(sha) = compute_sha256(&canon_p) else {
                continue;
            };
            let mtime_secs = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            out.push(SyncIndexEntry {
                rel_path: clean_rel,
                sha256: sha,
                size_bytes: meta.len(),
                mtime_secs,
            });
        }
    }

    for folder in ["SIGINAK_DURUM", "07_KISISEL_YEDEK_SIFRELI"] {
        let dir = usb_root.join(folder);
        if dir.is_dir() {
            walk_sync_dir(usb_root, &canon_root, &dir, 0, &mut entries);
        }
    }
    entries.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    entries
}

pub fn merge_json_state_bytes(local_bytes: &[u8], remote_bytes: &[u8]) -> Option<Vec<u8>> {
    if local_bytes.len() > MAX_JSON_MERGE_BYTES || remote_bytes.len() > MAX_JSON_MERGE_BYTES {
        return None;
    }
    let serde_json::Value::Object(mut loc_obj) = serde_json::from_slice::<serde_json::Value>(local_bytes).ok()? else {
        return None;
    };
    let serde_json::Value::Object(rem_obj) = serde_json::from_slice::<serde_json::Value>(remote_bytes).ok()? else {
        return None;
    };

    let loc_ts = loc_obj
        .get("updated_at")
        .or_else(|| loc_obj.get("saved_at"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let rem_ts = rem_obj
        .get("updated_at")
        .or_else(|| rem_obj.get("saved_at"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let remote_newer = rem_ts >= loc_ts;

    const ARRAY_KEYS: &[&str] = &[
        "tasks",
        "entries",
        "notes",
        "custom_pins",
        "triage_cases",
        "pins",
        "cases",
        "items",
        "sessions",
        "missing_persons",
        "shelters",
        "damage_reports",
        "reports",
    ];

    for (k, r_val) in rem_obj {
        if ARRAY_KEYS.contains(&k.as_str()) {
            if let Some(r_arr) = r_val.as_array() {
                let l_arr = loc_obj
                    .get(&k)
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();
                let mut seen: BTreeMap<String, serde_json::Value> = BTreeMap::new();
                for item in l_arr.into_iter().chain(r_arr.clone().into_iter()) {
                    let key = item
                        .get("id")
                        .and_then(|v| v.as_str().map(|s| format!("id:{s}")).or_else(|| v.as_u64().map(|n| format!("n:{n}"))))
                        .unwrap_or_else(|| format!("raw:{}", item));
                    seen.insert(key, item);
                }
                loc_obj.insert(k, serde_json::Value::Array(seen.into_values().collect()));
                continue;
            }
        }
        if k == "updated_at" || k == "saved_at" {
            let max_ts = loc_ts.max(rem_ts);
            loc_obj.insert(k, serde_json::json!(max_ts));
            continue;
        }
        if !loc_obj.contains_key(&k) || remote_newer {
            loc_obj.insert(k, r_val);
        }
    }
    serde_json::to_vec_pretty(&serde_json::Value::Object(loc_obj)).ok()
}

fn write_sync_file_atomic(
    usb_root: &Path,
    rel_path: &str,
    data: &[u8],
    allow_json_merge: bool,
) -> Result<(String, bool), String> {
    let clean_rel = sanitize_sync_rel(rel_path).ok_or_else(|| "Geçersiz senkron dosya yolu".to_string())?;
    if data.len() as u64 > MAX_SYNC_FILE_BYTES {
        return Err("Dosya boyutu 64 MiB sınırını aşıyor".into());
    }
    let target = usb_root.join(&clean_rel);
    if let Some(par) = target.parent() {
        fs::create_dir_all(par).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
    }
    let canon_root = fs::canonicalize(usb_root).map_err(|e| e.to_string())?;
    let canon_par = fs::canonicalize(target.parent().ok_or("Üst dizin yok")?).map_err(|e| e.to_string())?;
    if !is_canonical_inside(&canon_root, &canon_par) {
        return Err("Kök dizin dışı yazma engellendi".into());
    }

    let mut merged = false;
    let final_bytes: Vec<u8> = if allow_json_merge && clean_rel.ends_with(".json") && target.is_file() {
        if let Ok(local_raw) = fs::read(&target) {
            if let Some(merged_raw) = merge_json_state_bytes(&local_raw, data) {
                merged = merged_raw != local_raw;
                merged_raw
            } else {
                data.to_vec()
            }
        } else {
            data.to_vec()
        }
    } else {
        data.to_vec()
    };

    let tmp = target.with_file_name(format!(
        ".sync_tmp_{}_{}",
        std::process::id(),
        target.file_name().and_then(|s| s.to_str()).unwrap_or("part")
    ));
    fs::write(&tmp, &final_bytes).map_err(|e| format!("Geçici dosya yazılamadı: {e}"))?;
    if fs::rename(&tmp, &target).is_err() {
        fs::copy(&tmp, &target).map_err(|e| format!("Dosya kaydedilemedi: {e}"))?;
        let _ = fs::remove_file(&tmp);
    }
    let mut h = Sha256::new();
    h.update(&final_bytes);
    Ok((hex::encode(h.finalize()), merged))
}

#[derive(Deserialize)]
pub struct SyncFileQuery {
    pub path: String,
    pub merge: Option<bool>,
}

pub async fn api_sync_status(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let manifest = tokio::task::spawn_blocking(move || build_sync_manifest(&root))
        .await
        .unwrap_or_default();
    let total_bytes: u64 = manifest.iter().map(|e| e.size_bytes).sum();
    let last_report = st.sync_last.read().await.clone();
    let cur_pin = st.lan_pin.read().await.clone();
    Json(serde_json::json!({
        "ok": true,
        "file_count": manifest.len(),
        "total_bytes": total_bytes,
        "lan_sync_url": format!("http://{}:{}", st.lan_ip, st.http_port),
        "pairing_pin": cur_pin,
        "lan_enabled": st.lan_enabled.load(std::sync::atomic::Ordering::Relaxed),
        "last_report": last_report,
    }))
}

pub async fn api_sync_manifest(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let manifest = tokio::task::spawn_blocking(move || build_sync_manifest(&root))
        .await
        .unwrap_or_default();
    let pins: Vec<LanChatMsg> = {
        let hist = st.chat_history.lock().await;
        hist.iter().filter(|m| m.kind == "pin").cloned().collect()
    };
    Json(serde_json::json!({
        "ok": true,
        "files": manifest,
        "pins": pins,
    }))
}

pub async fn api_sync_file_get(
    State(st): State<Arc<AppState>>,
    Query(q): Query<SyncFileQuery>,
) -> impl IntoResponse {
    let Some(clean_rel) = sanitize_sync_rel(&q.path) else {
        return (StatusCode::BAD_REQUEST, "Geçersiz senkron dosya yolu").into_response();
    };
    let root = st.sup.lock().await.usb_root.clone();
    let res = tokio::task::spawn_blocking(move || -> Option<Vec<u8>> {
        let canon_root = fs::canonicalize(&root).ok()?;
        let canon_file = fs::canonicalize(root.join(&clean_rel)).ok()?;
        if !is_canonical_inside(&canon_root, &canon_file) || !canon_file.is_file() {
            return None;
        }
        let meta = fs::metadata(&canon_file).ok()?;
        if meta.len() > MAX_SYNC_FILE_BYTES {
            return None;
        }
        fs::read(&canon_file).ok()
    })
    .await
    .ok()
    .flatten();

    match res {
        Some(bytes) => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/octet-stream")],
            bytes,
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, "Senkron dosyası bulunamadı").into_response(),
    }
}

pub async fn api_sync_file_post(
    State(st): State<Arc<AppState>>,
    Query(q): Query<SyncFileQuery>,
    body: Bytes,
) -> impl IntoResponse {
    let root = st.sup.lock().await.usb_root.clone();
    let rel = q.path.clone();
    let allow_merge = q.merge.unwrap_or(false);
    let data = body.to_vec();
    let res = tokio::task::spawn_blocking(move || {
        write_sync_file_atomic(&root, &rel, &data, allow_merge)
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));

    match res {
        Ok((sha, merged)) => Json(serde_json::json!({
            "ok": true,
            "path": q.path,
            "sha256": sha,
            "merged": merged,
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
pub struct SyncPeerReq {
    pub peer_url: String,
    pub pin: String,
    pub direction: Option<String>,
}

#[derive(Deserialize)]
struct PeerManifestRes {
    ok: bool,
    #[serde(default)]
    files: Vec<SyncIndexEntry>,
    #[serde(default)]
    pins: Vec<LanChatMsg>,
}

fn encode_query_val(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(*b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

pub async fn api_sync_peer(
    State(st): State<Arc<AppState>>,
    Json(req): Json<SyncPeerReq>,
) -> impl IntoResponse {
    let peer_base = match is_private_lan_peer_url(&req.peer_url) {
        Ok(u) => u,
        Err(e) => {
            return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response();
        }
    };
    let dir_mode = req
        .direction
        .as_deref()
        .unwrap_or("bidirectional")
        .trim()
        .to_ascii_lowercase();
    let do_pull = dir_mode == "bidirectional" || dir_mode == "pull";
    let do_push = dir_mode == "bidirectional" || dir_mode == "push";

    let cli = match reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .timeout(Duration::from_secs(20))
        .no_proxy()
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response();
        }
    };

    // 1. Pair with peer using its 6-digit PIN
    let pair_res = match cli
        .post(format!("{peer_base}/api/lan/pair"))
        .json(&serde_json::json!({ "pin": req.pin.trim() }))
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            return (StatusCode::BAD_GATEWAY, Json(serde_json::json!({"ok": false, "error": format!("Eş cihaza bağlanılamadı: {e}")}))).into_response();
        }
    };
    if !pair_res.status().is_success() {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({"ok": false, "error": "Eşleştirme PIN kodu eş cihaz tarafından reddedildi"})),
        )
            .into_response();
    }
    let pair_json: serde_json::Value = pair_res.json().await.unwrap_or_default();
    let Some(token) = pair_json.get("token").and_then(|v| v.as_str()).map(|s| s.to_string()) else {
        return (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({"ok": false, "error": "Eş cihaz yetkilendirme belirteci vermedi"})),
        )
            .into_response();
    };

    // 2. Fetch peer delta manifest
    let man_res = match cli
        .get(format!("{peer_base}/api/sync/manifest"))
        .bearer_auth(&token)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => match r.json::<PeerManifestRes>().await {
            Ok(m) if m.ok => m,
            _ => return (StatusCode::BAD_GATEWAY, Json(serde_json::json!({"ok": false, "error": "Eş indeks okunamadı"}))).into_response(),
        },
        _ => {
            return (StatusCode::BAD_GATEWAY, Json(serde_json::json!({"ok": false, "error": "Eş indeks alınamadı"}))).into_response();
        }
    };

    let usb_root = st.sup.lock().await.usb_root.clone();
    let root_r = usb_root.clone();
    let mut local_manifest = tokio::task::spawn_blocking(move || build_sync_manifest(&root_r))
        .await
        .unwrap_or_default();

    let mut local_map: HashMap<String, SyncIndexEntry> = local_manifest
        .iter()
        .cloned()
        .map(|e| (e.rel_path.clone(), e))
        .collect();
    let remote_map: HashMap<String, SyncIndexEntry> = man_res
        .files
        .iter()
        .cloned()
        .map(|e| (e.rel_path.clone(), e))
        .collect();

    let mut pulled = Vec::new();
    let mut pushed = Vec::new();
    let mut merged = Vec::new();
    let mut skipped_identical = 0usize;
    let mut bytes_transferred = 0u64;

    // 3. PULL step (missing locally, or diverged JSON merge / newer binary from peer)
    if do_pull {
        for rem in &man_res.files {
            if let Some(loc) = local_map.get(&rem.rel_path) {
                if loc.sha256 == rem.sha256 {
                    skipped_identical += 1;
                    continue;
                }
                let is_json = rem.rel_path.ends_with(".json");
                if !is_json && loc.mtime_secs > rem.mtime_secs {
                    continue;
                }
            }
            let url = format!("{peer_base}/api/sync/file?path={}", encode_query_val(&rem.rel_path));
            if let Ok(resp) = cli.get(&url).bearer_auth(&token).send().await {
                if resp.status().is_success() {
                    if let Ok(raw) = resp.bytes().await {
                        bytes_transferred += raw.len() as u64;
                        let r_clone = usb_root.clone();
                        let rp = rem.rel_path.clone();
                        let allow_merge = rp.ends_with(".json") && local_map.contains_key(&rp);
                        let raw_vec = raw.to_vec();
                        if let Ok(Ok((new_sha, did_merge))) = tokio::task::spawn_blocking(move || {
                            write_sync_file_atomic(&r_clone, &rp, &raw_vec, allow_merge)
                        })
                        .await
                        {
                            if did_merge {
                                merged.push(rem.rel_path.clone());
                            } else {
                                pulled.push(rem.rel_path.clone());
                            }
                            local_map.insert(
                                rem.rel_path.clone(),
                                SyncIndexEntry {
                                    rel_path: rem.rel_path.clone(),
                                    sha256: new_sha,
                                    size_bytes: rem.size_bytes,
                                    mtime_secs: rem.mtime_secs,
                                },
                            );
                        }
                    }
                }
            }
        }
        // Rebuild local_manifest if anything changed locally so PUSH sees updated hashes
        if !pulled.is_empty() || !merged.is_empty() {
            let root_r2 = usb_root.clone();
            local_manifest = tokio::task::spawn_blocking(move || build_sync_manifest(&root_r2))
                .await
                .unwrap_or(local_manifest);
        }
    }

    // 4. PUSH step (local missing on peer, merged JSON, or newer binary on local)
    if do_push {
        for loc in &local_manifest {
            if let Some(rem) = remote_map.get(&loc.rel_path) {
                if loc.sha256 == rem.sha256 {
                    if !do_pull {
                        skipped_identical += 1;
                    }
                    continue;
                }
                let is_json = loc.rel_path.ends_with(".json");
                let just_merged = merged.contains(&loc.rel_path);
                if !is_json && !just_merged && rem.mtime_secs > loc.mtime_secs {
                    continue;
                }
            }
            let r_clone = usb_root.clone();
            let rp = loc.rel_path.clone();
            if let Ok(Some(bytes)) = tokio::task::spawn_blocking(move || {
                sanitize_sync_rel(&rp).and_then(|c| fs::read(r_clone.join(c)).ok())
            })
            .await
            {
                let url = format!("{peer_base}/api/sync/file?path={}", encode_query_val(&loc.rel_path));
                let sz = bytes.len() as u64;
                if let Ok(resp) = cli.post(&url).bearer_auth(&token).body(bytes).send().await {
                    if resp.status().is_success() {
                        bytes_transferred += sz;
                        pushed.push(loc.rel_path.clone());
                    }
                }
            }
        }
    }

    // 5. Merge map/chat pins cleanly by (sender, kind, text, ts)
    let mut pins_synced = 0usize;
    let mut local_pins_to_push: Vec<LanChatMsg> = Vec::new();
    {
        let mut hist = st.chat_history.lock().await;
        let mut existing_keys: HashSet<(String, String, String, String)> = hist
            .iter()
            .filter(|m| m.kind == "pin")
            .map(|m| (m.sender.clone(), m.kind.clone(), m.text.clone(), m.ts.clone()))
            .collect();
        let remote_keys: HashSet<(String, String, String, String)> = man_res
            .pins
            .iter()
            .map(|p| (p.sender.clone(), p.kind.clone(), p.text.clone(), p.ts.clone()))
            .collect();
        if do_push {
            for m in hist.iter().filter(|m| m.kind == "pin") {
                let k = (m.sender.clone(), m.kind.clone(), m.text.clone(), m.ts.clone());
                if !remote_keys.contains(&k) {
                    local_pins_to_push.push(m.clone());
                }
            }
        }
        if do_pull {
            for p in man_res.pins {
                let k = (p.sender.clone(), p.kind.clone(), p.text.clone(), p.ts.clone());
                if existing_keys.insert(k) {
                    hist.push(p.clone());
                    let _ = st.chat_tx.send(p);
                    pins_synced += 1;
                }
            }
        }
    }
    if do_push && !local_pins_to_push.is_empty() {
        let count_push = local_pins_to_push.len();
        if let Ok(r) = cli
            .post(format!("{peer_base}/api/sync/pins"))
            .bearer_auth(&token)
            .json(&serde_json::json!({ "pins": local_pins_to_push }))
            .send()
            .await
        {
            if r.status().is_success() {
                pins_synced += count_push;
            }
        }
    }

    let now_s = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let report = SyncReport {
        ok: true,
        peer_url: peer_base,
        direction: dir_mode,
        pulled,
        pushed,
        merged,
        skipped_identical,
        pins_synced,
        bytes_transferred,
        finished_at: now_s,
    };
    *st.sync_last.write().await = Some(report.clone());
    Json(report).into_response()
}

#[derive(Deserialize)]
pub struct SyncPinsReq {
    pub pins: Vec<LanChatMsg>,
}

pub async fn api_sync_pins(
    State(st): State<Arc<AppState>>,
    Json(req): Json<SyncPinsReq>,
) -> impl IntoResponse {
    let mut added = 0usize;
    let mut hist = st.chat_history.lock().await;
    let mut existing: HashSet<(String, String, String, String)> = hist
        .iter()
        .filter(|m| m.kind == "pin")
        .map(|m| (m.sender.clone(), m.kind.clone(), m.text.clone(), m.ts.clone()))
        .collect();
    for mut p in req.pins {
        p.kind = "pin".into();
        let k = (p.sender.clone(), p.kind.clone(), p.text.clone(), p.ts.clone());
        if existing.insert(k) {
            hist.push(p.clone());
            let _ = st.chat_tx.send(p);
            added += 1;
        }
    }
    Json(serde_json::json!({"ok": true, "added": added}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ph1_t05_sync_path_ssrf_and_json_merge() {
        assert_eq!(sanitize_sync_rel("SIGINAK_DURUM/gunluk_gorevler.json").as_deref(), Some("SIGINAK_DURUM/gunluk_gorevler.json"));
        assert_eq!(sanitize_sync_rel("07_KISISEL_YEDEK_SIFRELI/aile.sgvault").as_deref(), Some("07_KISISEL_YEDEK_SIFRELI/aile.sgvault"));
        assert!(sanitize_sync_rel("../etc/passwd").is_none());
        assert!(sanitize_sync_rel("SIGINAK_DURUM/C:bad.json").is_none());
        assert!(sanitize_sync_rel("01_KIWIX_ZIM_ARSIVI/big.zim").is_none());

        assert!(is_private_lan_peer_url("http://127.0.0.1:8080/").is_ok());
        assert!(is_private_lan_peer_url("https://192.168.1.25:8443").is_ok());
        assert!(is_private_lan_peer_url("http://10.42.0.1:8080").is_ok());
        assert!(is_private_lan_peer_url("https://8.8.8.8:8443").is_err());
        assert!(is_private_lan_peer_url("https://evil.example.com").is_err());

        let loc = br#"{"tasks":[{"id":"t1","title":"Su"},{"id":"t2","title":"Pil"}],"notes":[{"id":"n1","text":"Not A"}],"updated_at":100}"#;
        let rem = br#"{"tasks":[{"id":"t2","title":"Pil"},{"id":"t3","title":"Telsiz"}],"notes":[{"id":"n2","text":"Not B"}],"updated_at":120}"#;
        let merged = merge_json_state_bytes(loc, rem).unwrap();
        let val: serde_json::Value = serde_json::from_slice(&merged).unwrap();
        assert_eq!(val["tasks"].as_array().unwrap().len(), 3);
        assert_eq!(val["notes"].as_array().unwrap().len(), 2);
        assert_eq!(val["updated_at"], 120);
    }
}
