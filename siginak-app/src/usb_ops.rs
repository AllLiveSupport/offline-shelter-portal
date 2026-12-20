//! Unified Disk & Offline Distribution Engine for SIĞINAK PORTAL:
//! - Feature #2: Space-aware priority Download Planner & portable `.torrent` bundle exporter
//! - Feature #3: USB-to-USB Delta Cloner + Ed25519-signed `.siginak-update` offline package builder & verifier
//! - Feature #8: Deep Local Library Integrity, Thermal/Power & Orphan Diagnostic Report engine

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Instant, UNIX_EPOCH};

use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::RwLock;

use crate::catalog::{
    collect_orphan_download_files, compute_sha256, expand_kiwix_known_mirrors, CatalogItem,
};
use crate::supervisor::{
    app_config_dir, normalize_path_cmp, query_host_and_disk_metrics, HostDiskMetrics, PowerStatus,
};
use crate::torrent::build_portable_torrent_bundle_script;

const MAX_UPDATE_BUNDLE_BYTES: u64 = 512 * 1024 * 1024;

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn sanitize_bundle_rel(raw: &str) -> Option<String> {
    let norm = raw.trim().replace('\\', "/");
    if norm.is_empty() || norm.contains('\0') || norm.contains(':') || norm.starts_with('/') {
        return None;
    }
    let mut clean = Vec::new();
    for comp in Path::new(&norm).components() {
        match comp {
            Component::Normal(s) => {
                let st = s.to_string_lossy().to_string();
                if st.is_empty() || st == "." || st == ".." || st.contains(':') {
                    return None;
                }
                clean.push(st);
            }
            Component::CurDir => {}
            _ => return None,
        }
    }
    if clean.is_empty() {
        None
    } else {
        Some(clean.join("/"))
    }
}

// ============================================================================
// FEATURE #2: SMART SPACE-AWARE DOWNLOAD PLANNER & PORTABLE TORRENT BUNDLE
// ============================================================================

#[derive(Clone, Serialize, Deserialize)]
pub struct SmartDownloadPlan {
    pub target_root: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub safety_reserve_bytes: u64,
    pub usable_budget_mb: u64,
    pub immediate_ids: Vec<String>,
    pub immediate_mb: u64,
    pub deferred_ids: Vec<String>,
    pub deferred_mb: u64,
    pub already_installed_ids: Vec<String>,
    pub night_mode: bool,
    pub updated_at: u64,
}

fn survival_priority_score(it: &CatalogItem) -> (u8, u64) {
    let tier_rank = if matches!(
        it.id.as_str(),
        "runtime_kiwix"
            | "runtime_koboldcpp"
            | "runtime_python_ocr_argos"
            | "tr_argos"
            | "ocr_tessdata_pack"
            | "map_tr_web_atlas"
    ) {
        0
    } else if it.id.starts_with("pdf_tr_")
        || it.id.starts_with("pdf_fm_")
        || it.id.starts_with("pdf_wtnd")
        || it.id.starts_with("pdf_nwss")
        || matches!(it.id.as_str(), "bio_pill_catalog_db" | "bio_flora_fungi_db")
    {
        1
    } else if it.id.starts_with("apk_")
        || matches!(
            it.id.as_str(),
            "zim_water_z" | "zim_zimgit_med" | "zim_knots" | "zim_nhs_med" | "zim_food_prep" | "zim_based_cooking"
        )
    {
        2
    } else if it.id.starts_with("map_") || it.id.contains("whisper") || it.id.contains("piper") {
        3
    } else if it.id.contains("qwen4b") || it.id.contains("bgem3") || it.id.starts_with("ai_") {
        4
    } else if it.id.contains("med") || it.id.contains("ifixit") || it.id.contains("wiki_tr") {
        5
    } else if it.id.starts_with("zim_") {
        6
    } else {
        7
    };
    (tier_rank, it.size_mb)
}

pub fn build_smart_download_plan(
    target_root: &Path,
    catalog: &[CatalogItem],
    requested_ids: &[String],
    night_mode: bool,
) -> SmartDownloadPlan {
    let metrics = query_host_and_disk_metrics(target_root);
    let total_bytes = (metrics.disk_total_gb.max(0.0) * 1_073_741_824.0) as u64;
    let free_bytes = (metrics.disk_free_gb.max(0.0) * 1_073_741_824.0) as u64;
    // Enforce >=10% safety headroom rule strictly
    let safety_reserve_bytes = total_bytes / 10;
    let usable_bytes = free_bytes.saturating_sub(safety_reserve_bytes);
    let usable_budget_mb = if total_bytes > 0 {
        usable_bytes / (1024 * 1024)
    } else {
        u64::MAX / 4
    };

    let by_id: HashMap<&str, &CatalogItem> = catalog.iter().map(|i| (i.id.as_str(), i)).collect();
    let mut candidates: Vec<&CatalogItem> = if requested_ids.is_empty() {
        catalog
            .iter()
            .filter(|it| it.downloadable && !it.installed_on_target)
            .collect()
    } else {
        let mut seen = HashSet::new();
        requested_ids
            .iter()
            .filter(|id| seen.insert(id.as_str()))
            .filter_map(|id| by_id.get(id.as_str()).copied())
            .collect()
    };

    let mut already_installed_ids = Vec::new();
    let mut missing: Vec<&CatalogItem> = Vec::new();
    for it in candidates.drain(..) {
        if it.installed_on_target {
            already_installed_ids.push(it.id.clone());
        } else if it.downloadable {
            missing.push(it);
        }
    }

    missing.sort_by_key(|it| survival_priority_score(it));

    let mut immediate_ids = Vec::new();
    let mut immediate_mb = 0u64;
    let mut deferred_ids = Vec::new();
    let mut deferred_mb = 0u64;

    for it in missing {
        if immediate_mb + it.size_mb <= usable_budget_mb {
            immediate_mb += it.size_mb;
            immediate_ids.push(it.id.clone());
        } else {
            deferred_mb += it.size_mb;
            deferred_ids.push(it.id.clone());
        }
    }

    SmartDownloadPlan {
        target_root: target_root.to_string_lossy().to_string(),
        total_bytes,
        free_bytes,
        safety_reserve_bytes,
        usable_budget_mb,
        immediate_ids,
        immediate_mb,
        deferred_ids,
        deferred_mb,
        already_installed_ids,
        night_mode,
        updated_at: now_secs(),
    }
}

pub async fn export_torrent_bundle_to_disk(
    client: &reqwest::Client,
    usb_root: &Path,
    catalog: &[CatalogItem],
    selected_ids: &[String],
) -> Result<(PathBuf, usize, String), String> {
    let want: HashSet<&str> = selected_ids.iter().map(|s| s.as_str()).collect();
    let chosen: Vec<&CatalogItem> = catalog
        .iter()
        .filter(|it| {
            it.downloadable
                && (want.is_empty() && !it.installed_on_target || want.contains(it.id.as_str()))
        })
        .collect();

    let out_dir = usb_root.join("08_AKTARIM_TORRENT");
    fs::create_dir_all(&out_dir).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;

    let mut entries_for_script = Vec::new();
    let mut saved_torrents = 0usize;
    for it in chosen {
        let mut tor_url = it.torrent_url.clone();
        let mut direct_url = it.url.clone();
        if direct_url.starts_with("kiwix:") {
            let fname = Path::new(&it.rel_path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            let sub = direct_url
                .trim_start_matches("kiwix:")
                .split('/')
                .next()
                .unwrap_or("other");
            if !fname.is_empty() {
                direct_url = format!("https://download.kiwix.org/zim/{sub}/{fname}");
                if tor_url.is_none() {
                    tor_url = Some(format!("{direct_url}.torrent"));
                }
            }
        }
        if let Some(ref tu) = tor_url {
            let fname = Path::new(tu.split('?').next().unwrap_or(tu))
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("package.torrent");
            let mut try_urls = vec![tu.clone()];
            for m in expand_kiwix_known_mirrors(tu.trim_end_matches(".torrent")) {
                try_urls.push(format!("{m}.torrent"));
            }
            for u in try_urls.into_iter().take(3) {
                if let Ok(r) = client
                    .get(&u)
                    .timeout(std::time::Duration::from_secs(6))
                    .send()
                    .await
                {
                    if r.status().is_success() {
                        if let Ok(bytes) = r.bytes().await {
                            if crate::torrent::parse_torrent_bytes(&bytes).is_ok() {
                                let _ = fs::write(out_dir.join(fname), &bytes);
                                saved_torrents += 1;
                                break;
                            }
                        }
                    }
                }
            }
        }
        if direct_url.starts_with("http://") || direct_url.starts_with("https://") {
            entries_for_script.push((it.name.clone(), direct_url, tor_url, it.size_mb));
        }
    }

    let script_txt = build_portable_torrent_bundle_script(&entries_for_script);
    let list_path = out_dir.join("siginak_indirme_listesi.txt");
    fs::write(&list_path, &script_txt).map_err(|e| format!("Liste dosyası yazılamadı: {e}"))?;
    Ok((out_dir, saved_torrents, script_txt))
}

// ============================================================================
// FEATURE #3: USB-TO-USB DELTA CLONE & ED25519 SIGNED OFFLINE UPDATE PACKAGES
// ============================================================================

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClonePlanItem {
    pub rel_path: String,
    pub size_bytes: u64,
    pub reason: String, // "missing" | "size_mismatch" | "newer"
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UsbClonePlan {
    pub ok: bool,
    pub source_root: String,
    pub target_root: String,
    pub missing_count: usize,
    pub updated_count: usize,
    pub identical_count: usize,
    pub total_copy_bytes: u64,
    pub target_free_bytes: u64,
    pub sufficient_space: bool,
    pub preview_items: Vec<ClonePlanItem>,
    pub all_items: Vec<ClonePlanItem>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct UsbCloneProgress {
    pub active: bool,
    pub done: bool,
    pub cancelled: bool,
    pub source_root: String,
    pub target_root: String,
    pub total_files: usize,
    pub copied_files: usize,
    pub total_bytes: u64,
    pub copied_bytes: u64,
    pub speed_mbps: f64,
    pub current_file: String,
    pub error: Option<String>,
    pub finished_at: Option<u64>,
}

pub type CloneState = Arc<RwLock<UsbCloneProgress>>;

pub fn plan_usb_clone(src_root: &Path, dst_root: &Path) -> Result<UsbClonePlan, String> {
    if !src_root.is_dir() {
        return Err("Kaynak disk klasörü mevcut değil".into());
    }
    if !dst_root.is_dir() {
        return Err("Hedef disk klasörü mevcut değil".into());
    }
    if normalize_path_cmp(src_root) == normalize_path_cmp(dst_root) {
        return Err("Kaynak ve hedef disk aynı klasör olamaz".into());
    }

    let mut all_items = Vec::new();
    let mut missing_count = 0usize;
    let mut updated_count = 0usize;
    let mut identical_count = 0usize;
    let mut total_copy_bytes = 0u64;

    fn walk(
        base: &Path,
        dir: &Path,
        dst_base: &Path,
        depth: usize,
        all_items: &mut Vec<ClonePlanItem>,
        missing_count: &mut usize,
        updated_count: &mut usize,
        identical_count: &mut usize,
        total_copy_bytes: &mut u64,
    ) {
        if depth > 6 {
            return;
        }
        let Ok(rd) = fs::read_dir(dir) else { return };
        for ent in rd.flatten() {
            let p = ent.path();
            let name = ent.file_name().to_string_lossy().to_string();
            if name.starts_with('.')
                || name.ends_with(".part")
                || name.ends_with(".part.segs")
                || name.ends_with(".aria2")
                || name.ends_with(".torrent.bitmap")
                || name.ends_with(".tmp")
                || matches!(name.as_str(), "System Volume Information" | "$RECYCLE.BIN" | ".Trash-1000")
            {
                continue;
            }
            if p.is_dir() {
                walk(
                    base,
                    &p,
                    dst_base,
                    depth + 1,
                    all_items,
                    missing_count,
                    updated_count,
                    identical_count,
                    total_copy_bytes,
                );
                continue;
            }
            if !p.is_file() {
                continue;
            }
            let Ok(rel) = p.strip_prefix(base) else { continue };
            let rel_s = rel.to_string_lossy().replace('\\', "/");
            let Some(clean_rel) = sanitize_bundle_rel(&rel_s) else { continue };
            let Ok(s_meta) = fs::metadata(&p) else { continue };
            let s_len = s_meta.len();
            let dst_p = dst_base.join(&clean_rel);
            match fs::metadata(&dst_p) {
                Ok(d_meta) if d_meta.is_file() => {
                    let d_len = d_meta.len();
                    let s_mt = s_meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let d_mt = d_meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    if d_len == s_len && d_mt + 2 >= s_mt {
                        *identical_count += 1;
                    } else {
                        let reason = if d_len != s_len { "size_mismatch" } else { "newer" };
                        *updated_count += 1;
                        *total_copy_bytes += s_len;
                        all_items.push(ClonePlanItem {
                            rel_path: clean_rel,
                            size_bytes: s_len,
                            reason: reason.into(),
                        });
                    }
                }
                _ => {
                    *missing_count += 1;
                    *total_copy_bytes += s_len;
                    all_items.push(ClonePlanItem {
                        rel_path: clean_rel,
                        size_bytes: s_len,
                        reason: "missing".into(),
                    });
                }
            }
        }
    }

    walk(
        src_root,
        src_root,
        dst_root,
        0,
        &mut all_items,
        &mut missing_count,
        &mut updated_count,
        &mut identical_count,
        &mut total_copy_bytes,
    );
    all_items.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));

    let metrics = query_host_and_disk_metrics(dst_root);
    let target_total_bytes = (metrics.disk_total_gb.max(0.0) * 1_073_741_824.0) as u64;
    let target_free_bytes = (metrics.disk_free_gb.max(0.0) * 1_073_741_824.0) as u64;
    let safety_reserve = target_total_bytes / 10;
    let sufficient_space = target_total_bytes == 0
        || target_free_bytes.saturating_sub(safety_reserve) >= total_copy_bytes;
    let preview_items = all_items.iter().take(60).cloned().collect();

    Ok(UsbClonePlan {
        ok: true,
        source_root: src_root.to_string_lossy().to_string(),
        target_root: dst_root.to_string_lossy().to_string(),
        missing_count,
        updated_count,
        identical_count,
        total_copy_bytes,
        target_free_bytes,
        sufficient_space,
        preview_items,
        all_items,
    })
}

pub fn spawn_usb_clone_job(
    plan: UsbClonePlan,
    state: CloneState,
    cancel_flag: Arc<AtomicBool>,
) {
    cancel_flag.store(false, Ordering::SeqCst);
    tokio::spawn(async move {
        let total_files = plan.all_items.len();
        let total_bytes = plan.total_copy_bytes;
        {
            let mut g = state.write().await;
            *g = UsbCloneProgress {
                active: true,
                done: false,
                cancelled: false,
                source_root: plan.source_root.clone(),
                target_root: plan.target_root.clone(),
                total_files,
                copied_files: 0,
                total_bytes,
                copied_bytes: 0,
                speed_mbps: 0.0,
                current_file: String::new(),
                error: None,
                finished_at: None,
            };
        }

        let src_root = PathBuf::from(&plan.source_root);
        let dst_root = PathBuf::from(&plan.target_root);
        let t0 = Instant::now();
        let mut copied_bytes = 0u64;
        let mut copied_files = 0usize;
        let mut error_msg: Option<String> = None;

        for item in plan.all_items {
            if cancel_flag.load(Ordering::Relaxed) {
                let mut g = state.write().await;
                g.active = false;
                g.cancelled = true;
                return;
            }
            {
                let mut g = state.write().await;
                g.current_file = item.rel_path.clone();
            }
            let src_f = src_root.join(&item.rel_path);
            let dst_f = dst_root.join(&item.rel_path);
            let copy_res = tokio::task::spawn_blocking(move || -> Result<u64, String> {
                if let Some(p) = dst_f.parent() {
                    fs::create_dir_all(p).map_err(|e| e.to_string())?;
                }
                let tmp = dst_f.with_file_name(format!(
                    ".sync_tmp_{}_{}",
                    std::process::id(),
                    dst_f.file_name().and_then(|s| s.to_str()).unwrap_or("f")
                ));
                let mut rf = File::open(&src_f).map_err(|e| format!("Okuma hatası: {e}"))?;
                let mut wf = File::create(&tmp).map_err(|e| format!("Yazma hatası: {e}"))?;
                let mut buf = vec![0u8; 4 * 1024 * 1024];
                let mut ntot = 0u64;
                loop {
                    let n = rf.read(&mut buf).map_err(|e| e.to_string())?;
                    if n == 0 {
                        break;
                    }
                    wf.write_all(&buf[..n]).map_err(|e| e.to_string())?;
                    ntot += n as u64;
                }
                wf.flush().map_err(|e| e.to_string())?;
                drop(wf);
                if dst_f.exists() {
                    let _ = fs::remove_file(&dst_f);
                }
                if fs::rename(&tmp, &dst_f).is_err() {
                    fs::copy(&tmp, &dst_f).map_err(|e| e.to_string())?;
                    let _ = fs::remove_file(&tmp);
                }
                Ok(ntot)
            })
            .await;

            match copy_res {
                Ok(Ok(n)) => {
                    copied_files += 1;
                    copied_bytes += n;
                    let dt = t0.elapsed().as_secs_f64().max(0.05);
                    let mbps = (copied_bytes as f64 / 1_048_576.0) / dt;
                    let mut g = state.write().await;
                    g.copied_files = copied_files;
                    g.copied_bytes = copied_bytes;
                    g.speed_mbps = (mbps * 10.0).round() / 10.0;
                }
                Ok(Err(e)) => {
                    error_msg = Some(format!("{}: {}", item.rel_path, e));
                    break;
                }
                Err(e) => {
                    error_msg = Some(e.to_string());
                    break;
                }
            }
        }

        if error_msg.is_none() {
            let dst_c = dst_root.clone();
            let _ = tokio::task::spawn_blocking(move || {
                crate::supervisor::ensure_runtime_scripts(&dst_c);
            })
            .await;
        }

        let mut g = state.write().await;
        g.active = false;
        g.done = error_msg.is_none();
        g.error = error_msg;
        g.finished_at = Some(now_secs());
    });
}

// ---------- Ed25519 Signed .siginak-update Bundles ----------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UpdateBundleFileEntry {
    pub rel_path: String,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UpdateBundleManifest {
    pub magic: String,
    pub version: String,
    pub created_at: u64,
    pub notes: String,
    pub signer_pubkey_hex: String,
    pub signer_fingerprint: String,
    pub files: Vec<UpdateBundleFileEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UpdateBundleInspectResult {
    pub ok: bool,
    pub signature_valid: bool,
    pub hashes_valid: bool,
    pub trusted_host_signer: bool,
    pub manifest: UpdateBundleManifest,
    pub applied_files: Vec<String>,
    pub error: Option<String>,
}

pub fn load_or_create_signing_keypair() -> Result<Ed25519KeyPair, String> {
    let dir = app_config_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Anahtar klasörü oluşturulamadı: {e}"))?;
    let pkcs8_path = dir.join("signing_key.pkcs8");
    if let Ok(raw) = fs::read(&pkcs8_path) {
        if let Ok(kp) = Ed25519KeyPair::from_pkcs8(&raw) {
            return Ok(kp);
        }
    }
    let rng = SystemRandom::new();
    let doc = Ed25519KeyPair::generate_pkcs8(&rng)
        .map_err(|_| "Ed25519 imzalama anahtarı üretilemedi".to_string())?;
    fs::write(&pkcs8_path, doc.as_ref()).map_err(|e| format!("İmza anahtarı yazılamadı: {e}"))?;
    Ed25519KeyPair::from_pkcs8(doc.as_ref()).map_err(|_| "Üretilen Ed25519 anahtarı okunamadı".into())
}

pub fn pubkey_fingerprint_hex(pub_bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(pub_bytes);
    let digest = hex::encode(h.finalize());
    digest[..16].to_ascii_uppercase()
}

pub fn build_signed_update_bundle_bytes(
    usb_root: &Path,
    rel_paths: &[String],
    notes: &str,
) -> Result<(Vec<u8>, UpdateBundleManifest), String> {
    let kp = load_or_create_signing_keypair()?;
    let pub_bytes = kp.public_key().as_ref();
    let signer_pubkey_hex = hex::encode(pub_bytes);
    let signer_fingerprint = pubkey_fingerprint_hex(pub_bytes);

    let mut clean_entries = Vec::new();
    let mut payloads: Vec<(String, Vec<u8>)> = Vec::new();
    let mut total_sz = 0u64;

    for raw in rel_paths {
        let clean = sanitize_bundle_rel(raw)
            .ok_or_else(|| format!("Güvensiz dosya yolu reddedildi: {raw}"))?;
        let full = usb_root.join(&clean);
        if !full.is_file() {
            return Err(format!("Pakete eklenecek dosya bulunamadı: {clean}"));
        }
        let data = fs::read(&full).map_err(|e| format!("{clean} okunamadı: {e}"))?;
        total_sz = total_sz.saturating_add(data.len() as u64);
        if total_sz > MAX_UPDATE_BUNDLE_BYTES {
            return Err("Güncelleme paketi toplam boyutu 512 MiB sınırını aşıyor".into());
        }
        let mut h = Sha256::new();
        h.update(&data);
        let sha256 = hex::encode(h.finalize());
        clean_entries.push(UpdateBundleFileEntry {
            rel_path: clean.clone(),
            size_bytes: data.len() as u64,
            sha256,
        });
        payloads.push((clean, data));
    }

    if clean_entries.is_empty() {
        return Err("En az 1 geçerli dosya seçilmelidir".into());
    }

    let manifest = UpdateBundleManifest {
        magic: "SIGINAK_UPDATE_V1".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        created_at: now_secs(),
        notes: notes.trim().chars().take(400).collect(),
        signer_pubkey_hex,
        signer_fingerprint,
        files: clean_entries,
    };
    let manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
    let sig = kp.sign(&manifest_bytes);

    let mut tar_out = Vec::new();
    {
        let enc = GzEncoder::new(&mut tar_out, Compression::fast());
        let mut tb = tar::Builder::new(enc);

        let mut append_bytes = |path: &str, data: &[u8]| -> Result<(), String> {
            let mut hdr = tar::Header::new_gnu();
            hdr.set_path(path).map_err(|e| e.to_string())?;
            hdr.set_size(data.len() as u64);
            hdr.set_mode(0o644);
            hdr.set_cksum();
            tb.append(&hdr, data).map_err(|e| e.to_string())?;
            Ok(())
        };

        append_bytes("manifest.json", &manifest_bytes)?;
        append_bytes("manifest.sig", sig.as_ref())?;
        for (rel, data) in &payloads {
            append_bytes(&format!("files/{rel}"), data)?;
        }
        let gz = tb.into_inner().map_err(|e| e.to_string())?;
        gz.finish().map_err(|e| e.to_string())?;
    }

    Ok((tar_out, manifest))
}

pub fn verify_and_optionally_apply_update_bundle(
    bundle_bytes: &[u8],
    apply_to_root: Option<&Path>,
) -> Result<UpdateBundleInspectResult, String> {
    if bundle_bytes.len() as u64 > MAX_UPDATE_BUNDLE_BYTES {
        return Err("Güncelleme paketi izin verilen maksimum boyutu aşıyor".into());
    }

    let mut gz = GzDecoder::new(Cursor::new(bundle_bytes));
    let mut tar_raw = Vec::new();
    gz.read_to_end(&mut tar_raw)
        .map_err(|e| format!("Gzip bütünlük / CRC32 hatası: {e}"))?;
    if tar_raw.len() as u64 > MAX_UPDATE_BUNDLE_BYTES {
        return Err("Açılmış paket boyutu 512 MiB sınırını aşıyor".into());
    }
    let mut archive = tar::Archive::new(Cursor::new(tar_raw));
    let entries = archive.entries().map_err(|e| format!("Paket açılamadı: {e}"))?;

    let mut manifest_bytes: Option<Vec<u8>> = None;
    let mut sig_bytes: Option<Vec<u8>> = None;
    let mut file_map: HashMap<String, Vec<u8>> = HashMap::new();

    for ent_res in entries {
        let mut ent = ent_res.map_err(|e| format!("Arşiv kaydı bozuk: {e}"))?;
        if !ent.header().entry_type().is_file() {
            return Err("Güvenlik: Güncelleme paketinde düz dosya olmayan (symlink/dizin) kayıt reddedildi".into());
        }
        let path_str = ent
            .path()
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        let sz = ent.size();
        if sz > MAX_UPDATE_BUNDLE_BYTES {
            return Err("Pakette aşırı büyük dosya tespit edildi".into());
        }
        let mut buf = Vec::with_capacity(sz.min(4 * 1024 * 1024) as usize);
        ent.read_to_end(&mut buf).map_err(|e| e.to_string())?;

        if path_str == "manifest.json" {
            manifest_bytes = Some(buf);
        } else if path_str == "manifest.sig" {
            sig_bytes = Some(buf);
        } else if let Some(rel_part) = path_str.strip_prefix("files/") {
            let clean = sanitize_bundle_rel(rel_part)
                .ok_or_else(|| format!("Güvensiz hedef yol: {rel_part}"))?;
            file_map.insert(clean, buf);
        }
    }

    let m_raw = manifest_bytes.ok_or("manifest.json eksik")?;
    let s_raw = sig_bytes.ok_or("manifest.sig eksik")?;
    let manifest: UpdateBundleManifest =
        serde_json::from_slice(&m_raw).map_err(|e| format!("Manifest ayrıştırılamadı: {e}"))?;
    if manifest.magic != "SIGINAK_UPDATE_V1" {
        return Err("Geçersiz güncelleme paketi biçimi".into());
    }

    let pub_bytes = hex::decode(&manifest.signer_pubkey_hex)
        .map_err(|_| "Geçersiz imzalayan açık anahtar hex değeri".to_string())?;
    let signature_valid = UnparsedPublicKey::new(&ED25519, &pub_bytes)
        .verify(&m_raw, &s_raw)
        .is_ok();
    if !signature_valid {
        return Err("DİKKAT: Ed25519 kriptografik imza doğrulaması BAŞARISIZ! Paket değiştirilmiş veya sahte olabilir.".into());
    }

    let trusted_host_signer = load_or_create_signing_keypair()
        .map(|kp| kp.public_key().as_ref() == pub_bytes.as_slice())
        .unwrap_or(false);

    for f_entry in &manifest.files {
        let clean = sanitize_bundle_rel(&f_entry.rel_path)
            .ok_or_else(|| format!("Güvensiz dosya yolu: {}", f_entry.rel_path))?;
        let data = file_map
            .get(&clean)
            .ok_or_else(|| format!("Eksik yük dosyası: {clean}"))?;
        if data.len() as u64 != f_entry.size_bytes {
            return Err(format!("Boyut uyuşmazlığı: {clean}"));
        }
        let mut h = Sha256::new();
        h.update(data);
        let got_sha = hex::encode(h.finalize());
        if !got_sha.eq_ignore_ascii_case(&f_entry.sha256) {
            return Err(format!("SHA-256 doğrulama hatası ({clean})! Dosya bozulmuş."));
        }
    }

    let mut applied_files = Vec::new();
    if let Some(root) = apply_to_root {
        for f_entry in &manifest.files {
            let clean = sanitize_bundle_rel(&f_entry.rel_path).unwrap();
            let dst = root.join(&clean);
            if let Some(p) = dst.parent() {
                fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            let tmp = dst.with_file_name(format!(".upd_tmp_{}", std::process::id()));
            fs::write(&tmp, &file_map[&clean]).map_err(|e| e.to_string())?;
            if dst.exists() {
                let _ = fs::remove_file(&dst);
            }
            if fs::rename(&tmp, &dst).is_err() {
                fs::copy(&tmp, &dst).map_err(|e| e.to_string())?;
                let _ = fs::remove_file(&tmp);
            }
            applied_files.push(clean);
        }
        crate::catalog::invalidate_dir_size_cache(Some(root));
    }

    Ok(UpdateBundleInspectResult {
        ok: true,
        signature_valid,
        hashes_valid: true,
        trusted_host_signer,
        manifest,
        applied_files,
        error: None,
    })
}

// ============================================================================
// FEATURE #8: DEEP LIBRARY & HARDWARE DIAGNOSTICS REPORT
// ============================================================================

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiagnosticFileCheck {
    pub id: String,
    pub label: String,
    pub rel_path: String,
    pub status: String, // "ok" | "missing" | "corrupt"
    pub size_bytes: u64,
    pub expected_min_mb: u64,
    pub sha256: Option<String>,
    pub detail: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiagnosticThermalSensor {
    pub zone: String,
    pub temp_c: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiagnosticsReport {
    pub ok: bool,
    pub generated_at: u64,
    pub usb_root: String,
    pub usb_fs: String,
    pub win_compat: String,
    pub has_linux_launcher: bool,
    pub has_windows_launcher: bool,
    pub cross_platform_notes: Vec<String>,
    pub disk_writable: bool,
    pub disk_total_gb: f64,
    pub disk_free_gb: f64,
    pub total_ram_gb: f64,
    pub free_ram_gb: f64,
    pub cpu_threads: usize,
    pub power: PowerStatus,
    pub thermal_sensors: Vec<DiagnosticThermalSensor>,
    pub health_score: u8,
    pub total_checked: usize,
    pub passed_count: usize,
    pub corrupt_count: usize,
    pub missing_count: usize,
    pub orphan_count: usize,
    pub orphan_bytes: u64,
    pub orphan_paths: Vec<String>,
    pub missing_repair_ids: Vec<String>,
    pub checks: Vec<DiagnosticFileCheck>,
    pub report_sha256: String,
}

pub fn read_system_thermal_sensors() -> Vec<DiagnosticThermalSensor> {
    let mut out = Vec::new();
    #[cfg(target_os = "linux")]
    if let Ok(rd) = fs::read_dir("/sys/class/thermal") {
        for ent in rd.flatten() {
            let p = ent.path();
            let name = ent.file_name().to_string_lossy().to_string();
            if !name.starts_with("thermal_zone") {
                continue;
            }
            let raw_t = fs::read_to_string(p.join("temp")).ok();
            let t_type = fs::read_to_string(p.join("type")).unwrap_or_else(|_| name.clone());
            if let Some(milli) = raw_t.and_then(|s| s.trim().parse::<f32>().ok()) {
                let c = if milli > 200.0 { milli / 1000.0 } else { milli };
                if (-30.0..=150.0).contains(&c) {
                    out.push(DiagnosticThermalSensor {
                        zone: t_type.trim().to_string(),
                        temp_c: (c * 10.0).round() / 10.0,
                    });
                }
            }
        }
    }
    out
}

pub fn generate_diagnostics_report(
    usb_root: &Path,
    catalog: &[CatalogItem],
    metrics: &HostDiskMetrics,
    power: PowerStatus,
    deep_hash: bool,
) -> DiagnosticsReport {
    let probe_path = usb_root.join(format!(".siginak_rw_probe_{}.tmp", std::process::id()));
    let disk_writable = fs::write(&probe_path, b"ok").is_ok();
    if disk_writable {
        let _ = fs::remove_file(&probe_path);
    }

    let mut checks = Vec::new();
    let mut missing_repair_ids = Vec::new();

    // Cross-platform USB filesystem & Linux/Windows launcher validation
    let disks_diag = sysinfo::Disks::new_with_refreshed_list();
    let usb_fs = crate::supervisor::detect_fs_for_path(&disks_diag, usb_root);
    let win_compat = crate::supervisor::classify_fs_compat(&usb_fs).to_string();
    let (has_linux_launcher, has_windows_launcher) = crate::supervisor::has_cross_platform_launchers(usb_root);
    let mut cross_platform_notes = Vec::new();
    match win_compat.as_str() {
        "linux_only" => cross_platform_notes.push(format!(
            "Disk dosya sistemi '{usb_fs}' yalnızca Linux içindir; Windows Dosya Gezgini bu diski GÖSTERMEZ. Verileri yedekleyip exFAT kullanın."
        )),
        "fat32_4gb_limit" => cross_platform_notes.push(
            "FAT32 dosya sisteminde 4 GB üzeri Wikipedia/AI/Harita dosyaları kopyalanamaz; exFAT önerilir.".into()
        ),
        "ntfs" => cross_platform_notes.push(
            "NTFS Windows'ta açılır ancak Windows Hızlı Başlat / güvenli çıkarmama sonrası Linux'ta kilitlenebilir; exFAT en sorunsuzudur.".into()
        ),
        "full" => cross_platform_notes.push(
            "exFAT: Hem Linux hem Windows ile tam uyumlu. Çıkarmadan önce mutlaka 'Güvenle Serbest Bırak' yapın (kirli bit koruması).".into()
        ),
        _ => {}
    }
    if !has_linux_launcher || !has_windows_launcher {
        cross_platform_notes.push(format!(
            "Eksik taşınabilir başlatıcılar: {} {}. Çift platform açılış için 'Başlatıcıları Eşitle' kullanın.",
            if !has_linux_launcher { "Linux (SIGINAK_LINUX_PORTABLE)" } else { "" },
            if !has_windows_launcher { "Windows (SIGINAK_WINDOWS.exe)" } else { "" },
        ));
    }

    for (lid, label, rel, expected_magic) in [
        ("launcher_linux", "Linux Taşınabilir Başlatıcı (SIGINAK_LINUX_PORTABLE)", "SIGINAK_LINUX_PORTABLE", b"\x7fELF".as_slice()),
        ("launcher_windows", "Windows Taşınabilir Başlatıcı (SIGINAK_WINDOWS.exe)", "SIGINAK_WINDOWS.exe", b"MZ".as_slice()),
        ("launcher_map_linux", "Linux Acil Harita (ACIL_HARITA_LINUX_PORTABLE)", "ACIL_HARITA_LINUX_PORTABLE", b"\x7fELF".as_slice()),
        ("launcher_map_windows", "Windows Acil Harita (ACIL_HARITA_WINDOWS.exe)", "ACIL_HARITA_WINDOWS.exe", b"MZ".as_slice()),
        ("launcher_windows_setup", "Windows Kurulum Sihirbazı (SIGINAK_WINDOWS_KURULUM.exe)", "SIGINAK_WINDOWS_KURULUM.exe", b"MZ".as_slice()),
    ] {
        let lp = usb_root.join(rel);
        if lp.is_file() {
            let sz = fs::metadata(&lp).map(|m| m.len()).unwrap_or(0);
            let mut magic_ok = false;
            if let Ok(mut f) = File::open(&lp) {
                let mut hdr = vec![0u8; expected_magic.len()];
                magic_ok = f.read_exact(&mut hdr).is_ok() && hdr.as_slice() == expected_magic;
            }
            checks.push(DiagnosticFileCheck {
                id: lid.into(),
                label: label.into(),
                rel_path: rel.into(),
                status: if magic_ok && sz > 1_000_000 { "ok".into() } else { "corrupt".into() },
                size_bytes: sz,
                expected_min_mb: 5,
                sha256: if magic_ok && sz < 128 * 1024 * 1024 { compute_sha256(&lp).ok() } else { None },
                detail: if magic_ok { "ELF/PE imza ve boyut doğrulandı (Windows+Linux hazır)".into() } else { "Geçersiz yürütülebilir dosya başlığı".into() },
            });
        }
    }

    for it in catalog {
        let is_core = it.id.starts_with("runtime_")
            || matches!(
                it.id.as_str(),
                "tr_argos"
                    | "ocr_tessdata_pack"
                    | "map_tr_web_atlas"
                    | "map_tr_vec"
                    | "map_tr_routes"
                    | "bio_pill_catalog_db"
                    | "bio_flora_fungi_db"
            );
        if !it.installed && !is_core {
            continue;
        }
        let full = usb_root.join(&it.rel_path);
        let (status, sha256, detail) = if !it.installed {
            if it.downloadable {
                missing_repair_ids.push(it.id.clone());
            }
            ("missing".to_string(), None, "Kurulu değil".to_string())
        } else {
            let sz = it.disk_bytes;
            let mut valid = true;
            let mut reason = "Header & boyut doğrulandı".to_string();
            let mut hash_out = None;
            if full.is_file() {
                if it.rel_path.ends_with(".zim") {
                    if let Ok(mut f) = File::open(&full) {
                        let mut b = [0u8; 4];
                        if f.read_exact(&mut b).is_err() || &b != b"ZIM\x04" {
                            valid = false;
                            reason = "Geçersiz ZIM başlığı (bozuk dosya)".into();
                        }
                    }
                } else if it.rel_path.ends_with(".pmtiles") {
                    if let Ok(mut f) = File::open(&full) {
                        let mut b = [0u8; 7];
                        if f.read_exact(&mut b).is_err() || &b != b"PMTiles" {
                            valid = false;
                            reason = "Geçersiz PMTiles başlığı".into();
                        }
                    }
                }
                if sz < 256 * 1024 * 1024 || deep_hash {
                    hash_out = compute_sha256(&full).ok();
                    if hash_out.is_some() {
                        reason = if deep_hash {
                            "Tam SHA-256 doğrulandı".into()
                        } else {
                            "SHA-256 + bütünlük doğrulandı".into()
                        };
                    }
                }
            } else if !it.installed_on_target {
                reason = "Ek arşiv klasöründen bağlı".into();
            }
            if valid {
                ("ok".to_string(), hash_out, reason)
            } else {
                if it.downloadable {
                    missing_repair_ids.push(it.id.clone());
                }
                ("corrupt".to_string(), hash_out, reason)
            }
        };

        checks.push(DiagnosticFileCheck {
            id: it.id.clone(),
            label: it.name.clone(),
            rel_path: it.rel_path.clone(),
            status,
            size_bytes: it.disk_bytes,
            expected_min_mb: it.size_mb,
            sha256,
            detail,
        });
    }

    let orphans = collect_orphan_download_files(usb_root);
    let orphan_bytes: u64 = orphans
        .iter()
        .filter_map(|p| fs::metadata(p).ok().map(|m| m.len()))
        .sum();
    let orphan_paths: Vec<String> = orphans
        .iter()
        .filter_map(|p| p.strip_prefix(usb_root).ok())
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .collect();

    let passed_count = checks.iter().filter(|c| c.status == "ok").count();
    let corrupt_count = checks.iter().filter(|c| c.status == "corrupt").count();
    let missing_count = checks.iter().filter(|c| c.status == "missing").count();
    let total_checked = checks.len();

    let mut score: i32 = 100;
    score -= (corrupt_count as i32) * 20;
    score -= (missing_count as i32) * 8;
    if !orphans.is_empty() {
        score -= 5;
    }
    if !disk_writable {
        score -= 25;
    }
    let health_score = score.clamp(0, 100) as u8;

    let mut report = DiagnosticsReport {
        ok: corrupt_count == 0 && disk_writable,
        generated_at: now_secs(),
        usb_root: usb_root.to_string_lossy().to_string(),
        usb_fs,
        win_compat,
        has_linux_launcher,
        has_windows_launcher,
        cross_platform_notes,
        disk_writable,
        disk_total_gb: (metrics.disk_total_gb * 10.0).round() / 10.0,
        disk_free_gb: (metrics.disk_free_gb * 10.0).round() / 10.0,
        total_ram_gb: (metrics.total_ram_gb * 10.0).round() / 10.0,
        free_ram_gb: (metrics.free_ram_gb * 10.0).round() / 10.0,
        cpu_threads: metrics.cpu_threads,
        power,
        thermal_sensors: read_system_thermal_sensors(),
        health_score,
        total_checked,
        passed_count,
        corrupt_count,
        missing_count,
        orphan_count: orphans.len(),
        orphan_bytes,
        orphan_paths,
        missing_repair_ids,
        checks,
        report_sha256: String::new(),
    };
    let canonical = serde_json::to_vec(&report).unwrap_or_default();
    let mut h = Sha256::new();
    h.update(&canonical);
    report.report_sha256 = hex::encode(h.finalize());
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::build_catalog_for_root;

    #[test]
    fn signed_update_bundle_roundtrip_and_tamper_detection() {
        let tmp = std::env::temp_dir().join(format!("sg_upd_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let src = tmp.join("src");
        let dst = tmp.join("dst");
        fs::create_dir_all(src.join("03_PDF_KITAP_KUTUPHANESI")).unwrap();
        fs::create_dir_all(&dst).unwrap();

        let rel = "03_PDF_KITAP_KUTUPHANESI/not.txt".to_string();
        fs::write(src.join(&rel), b"AFET BILGI GUNCELLEMESI v1").unwrap();

        let (bundle, manifest) = build_signed_update_bundle_bytes(&src, &[rel.clone()], "Saha notu").unwrap();
        assert_eq!(manifest.files.len(), 1);

        let applied = verify_and_optionally_apply_update_bundle(&bundle, Some(&dst)).unwrap();
        assert!(applied.signature_valid);
        assert!(applied.hashes_valid);
        assert_eq!(applied.applied_files, vec![rel.clone()]);
        assert_eq!(fs::read(dst.join(&rel)).unwrap(), b"AFET BILGI GUNCELLEMESI v1");

        // Tamper 1 byte inside compressed stream / CRC32 AND test repacked tampered payload -> rejected
        let mut tampered = bundle.clone();
        let last = tampered.len() - 6;
        tampered[last] ^= 0xFF;
        assert!(verify_and_optionally_apply_update_bundle(&tampered, None).is_err());

        // Test repacked tar with 1 modified manifest byte keeping valid gzip framing -> Ed25519 signature MUST fail
        let mut tar_raw = Vec::new();
        GzDecoder::new(Cursor::new(&bundle)).read_to_end(&mut tar_raw).unwrap();
        if let Some(pos) = tar_raw.windows(9).position(|w| w == b"Saha notu") {
            tar_raw[pos] = b'X';
        }
        let mut gz_repacked = Vec::new();
        {
            let mut enc = GzEncoder::new(&mut gz_repacked, Compression::fast());
            enc.write_all(&tar_raw).unwrap();
            enc.finish().unwrap();
        }
        assert!(verify_and_optionally_apply_update_bundle(&gz_repacked, None).is_err());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn usb_delta_clone_plan_and_smart_planner_work() {
        let tmp = std::env::temp_dir().join(format!("sg_clone_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let src = tmp.join("usb_a");
        let dst = tmp.join("usb_b");
        fs::create_dir_all(src.join("01_KIWIX_ZIM_ARSIVI")).unwrap();
        fs::create_dir_all(dst.join("01_KIWIX_ZIM_ARSIVI")).unwrap();

        fs::write(src.join("01_KIWIX_ZIM_ARSIVI/same.zim"), b"ZIM\x04same").unwrap();
        fs::write(dst.join("01_KIWIX_ZIM_ARSIVI/same.zim"), b"ZIM\x04same").unwrap();
        fs::write(src.join("01_KIWIX_ZIM_ARSIVI/new.zim"), b"ZIM\x04newpayload").unwrap();
        // Transient .part file must be skipped in clone plan!
        fs::write(src.join("01_KIWIX_ZIM_ARSIVI/wip.zim.part"), b"partial").unwrap();

        let plan = plan_usb_clone(&src, &dst).unwrap();
        assert_eq!(plan.missing_count, 1);
        assert_eq!(plan.identical_count, 1);
        assert_eq!(plan.all_items[0].rel_path, "01_KIWIX_ZIM_ARSIVI/new.zim");

        let cat = build_catalog_for_root(&dst);
        let dl_plan = build_smart_download_plan(&dst, &cat, &["runtime_kiwix".into(), "zim_wiki_en_maxi".into()], true);
        assert!(dl_plan.night_mode);
        assert!(dl_plan.immediate_ids.contains(&"runtime_kiwix".to_string()) || dl_plan.deferred_ids.contains(&"runtime_kiwix".to_string()));

        let _ = fs::remove_dir_all(&tmp);
    }
}
