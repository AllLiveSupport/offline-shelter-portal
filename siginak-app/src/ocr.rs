use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    sync::{Mutex, RwLock, Semaphore},
};

use crate::routes::AppState;
use crate::supervisor::normalize_path_cmp;

const OCR_WORKER_PY: &str = include_str!("../scripts/ocr_worker.py");
static JOB_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Serialize, Deserialize)]
pub struct OcrJob {
    pub id: String,
    pub name: String,
    pub input_label: String,
    pub input_rel: Option<String>,
    pub kiwix_url: Option<String>,
    pub output_rel: Option<String>,
    pub lang: String,
    pub dpi: u32,
    pub engine_requested: String,
    pub engine_used: String,
    pub status: String, // "queued" | "running" | "done" | "cancelled" | "error"
    pub phase: String,
    pub done_pages: usize,
    pub total_pages: usize,
    pub ocr_pages: usize,
    pub skipped_pages: usize,
    pub chars_added: usize,
    pub progress_pct: f64,
    pub elapsed_ms: u64,
    pub error: Option<String>,
}

pub struct OcrState {
    pub jobs: RwLock<Vec<OcrJob>>,
    pub cancels: RwLock<HashSet<String>>,
    pub active_pids: Mutex<HashMap<String, u32>>,
    pub job_sem: Arc<Semaphore>,
    pub cached_candidates: RwLock<Option<Vec<serde_json::Value>>>,
    pub eco_paused: std::sync::atomic::AtomicBool,
    pub auto_enabled: std::sync::atomic::AtomicBool,
    pub auto_inflight: Mutex<HashSet<String>>,
    pub auto_recent: RwLock<Vec<serde_json::Value>>,
}

impl OcrState {
    pub fn new() -> Self {
        Self {
            jobs: RwLock::new(Vec::new()),
            cancels: RwLock::new(HashSet::new()),
            active_pids: Mutex::new(HashMap::new()),
            job_sem: Arc::new(Semaphore::new(1)),
            cached_candidates: RwLock::new(None),
            eco_paused: std::sync::atomic::AtomicBool::new(false),
            auto_enabled: std::sync::atomic::AtomicBool::new(true),
            auto_inflight: Mutex::new(HashSet::new()),
            auto_recent: RwLock::new(Vec::new()),
        }
    }

    pub async fn clear_cache(&self) {
        *self.cached_candidates.write().await = None;
    }
}

pub fn auto_ocr_watch_dir(usb_root: &Path) -> PathBuf {
    usb_root.join("03_PDF_KITAP_KUTUPHANESI/_OTOMATIK_OCR")
}

pub fn auto_ocr_done_dir(usb_root: &Path) -> PathBuf {
    usb_root.join("03_PDF_KITAP_KUTUPHANESI/Otomatik_Evrak_OCR")
}

pub fn is_auto_ocr_supported_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .map(|s| {
            matches!(
                s.to_ascii_lowercase().as_str(),
                "pdf" | "jpg" | "jpeg" | "png" | "bmp" | "webp" | "tif" | "tiff"
            )
        })
        .unwrap_or(false)
}

pub fn build_auto_ocr_output_path(usb_root: &Path, input_file: &Path) -> PathBuf {
    let out_dir = auto_ocr_done_dir(usb_root);
    let raw_stem = input_file
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("evrak");
    let safe_stem: String = raw_stem
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '_' | '-' | '.') { c } else { '_' })
        .collect();
    let stem = safe_stem.trim_matches(|c| c == '.' || c == '_');
    let stem = if stem.is_empty() { "evrak" } else { stem };
    let mut cand = out_dir.join(format!("{stem}.pdf"));
    if !cand.exists() {
        return cand;
    }
    for idx in 1..1000 {
        cand = out_dir.join(format!("{stem}_{idx}.pdf"));
        if !cand.exists() {
            return cand;
        }
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    out_dir.join(format!("{stem}_{ts}.pdf"))
}

pub async fn set_eco_paused(st: &Arc<AppState>, paused: bool) {
    st.ocr.eco_paused.store(paused, Ordering::SeqCst);
    if !paused {
        return;
    }
    let active_ids: Vec<String> = {
        let mut jobs = st.ocr.jobs.write().await;
        let mut ids = Vec::new();
        for j in jobs.iter_mut() {
            if j.status == "queued" || j.status == "running" {
                j.status = "cancelled".into();
                j.phase = "Eco Modu (düşük pil) nedeniyle uyutuldu".into();
                ids.push(j.id.clone());
            }
        }
        ids
    };
    if !active_ids.is_empty() {
        let mut c = st.ocr.cancels.write().await;
        for id in &active_ids {
            c.insert(id.clone());
        }
    }
    let pids: Vec<u32> = {
        let mut map = st.ocr.active_pids.lock().await;
        let all: Vec<u32> = map.values().copied().collect();
        map.clear();
        all
    };
    for pid in pids {
        crate::supervisor::unregister_child_pid(pid);
        kill_pid_tree(pid);
    }
}

fn configure_quiet_cmd(cmd: &mut std::process::Command, cwd: &Path) {
    cmd.current_dir(cwd)
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    unsafe {
        use std::os::unix::process::CommandExt;
        cmd.pre_exec(|| {
            libc::setpgid(0, 0);
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

fn kill_pid_tree(pid: u32) {
    if pid == 0 {
        return;
    }
    #[cfg(unix)]
    unsafe {
        libc::kill(-(pid as i32), libc::SIGKILL);
        libc::kill(pid as i32, libc::SIGKILL);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
        let _ = std::process::Command::new("taskkill")
            .args(["/F", "/T", "/PID", &pid.to_string()])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

fn which_bin(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let cand = dir.join(name);
        if cand.is_file() {
            return Some(cand);
        }
        #[cfg(windows)]
        {
            let exe = dir.join(format!("{name}.exe"));
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    #[cfg(unix)]
    for fixed in ["/usr/bin", "/usr/local/bin", "/bin"] {
        let cand = Path::new(fixed).join(name);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

pub fn find_python_bin(usb_root: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let cand = usb_root.join("05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/python_windows/python.exe");
        if cand.is_file() {
            return Some(cand);
        }
        which_bin("python").or_else(|| which_bin("python3"))
    }
    #[cfg(not(windows))]
    {
        for rel in [
            "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/python_linux/python/bin/python3",
            "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/python_linux/bin/python3",
        ] {
            let cand = usb_root.join(rel);
            if cand.is_file() {
                return Some(cand);
            }
        }
        which_bin("python3")
    }
}

pub fn find_ocrmypdf_bin() -> Option<PathBuf> {
    let ocr = which_bin("ocrmypdf")?;
    if which_bin("tesseract").is_some() {
        Some(ocr)
    } else {
        None
    }
}

pub fn collect_tessdata_dirs(usb_root: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut cands = vec![
        usb_root.join("05_TARAYICI_VE_CEVIRI/OCR_Tesseract/tessdata"),
        usb_root.join("05_TARAYICI_VE_CEVIRI/tessdata"),
        PathBuf::from("/usr/share/tessdata"),
        PathBuf::from("/usr/share/tesseract-ocr/5/tessdata"),
        PathBuf::from("/usr/share/tesseract-ocr/4.00/tessdata"),
        PathBuf::from("C:\\Program Files\\Tesseract-OCR\\tessdata"),
        PathBuf::from("C:\\Program Files (x86)\\Tesseract-OCR\\tessdata"),
    ];
    if let Some(tp) = std::env::var_os("TESSDATA_PREFIX") {
        let p = PathBuf::from(tp);
        cands.insert(2, p.join("tessdata"));
        cands.insert(2, p);
    }
    for p in cands {
        if p.is_dir() && !dirs.iter().any(|x: &PathBuf| x == &p) {
            dirs.push(p);
        }
    }
    dirs
}

pub fn find_primary_tessdata_dir(usb_root: &Path) -> Option<PathBuf> {
    for d in collect_tessdata_dirs(usb_root) {
        if let Ok(rd) = fs::read_dir(&d) {
            if rd.flatten().any(|e| {
                e.path()
                    .extension()
                    .and_then(|s| s.to_str())
                    .map_or(false, |ext| ext.eq_ignore_ascii_case("traineddata"))
            }) {
                return Some(d);
            }
        }
    }
    None
}

pub fn collect_installed_langs(usb_root: &Path) -> Vec<String> {
    let mut set = HashSet::new();
    for d in collect_tessdata_dirs(usb_root) {
        if let Ok(rd) = fs::read_dir(&d) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()).map_or(false, |s| s.eq_ignore_ascii_case("traineddata")) {
                    if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                        let clean = stem.trim().to_ascii_lowercase();
                        if !clean.is_empty() && clean != "osd" {
                            set.insert(clean);
                        }
                    }
                }
            }
        }
    }
    let mut list: Vec<String> = set.into_iter().collect();
    list.sort();
    list
}

fn dir_has_all_langs(dir: &Path, lang_spec: &str) -> bool {
    lang_spec
        .split('+')
        .filter(|s| !s.is_empty())
        .all(|l| dir.join(format!("{l}.traineddata")).is_file())
}

pub fn find_tessdata_dir_for_langs(usb_root: &Path, lang_spec: &str) -> Option<PathBuf> {
    for d in collect_tessdata_dirs(usb_root) {
        if dir_has_all_langs(&d, lang_spec) {
            return Some(d);
        }
    }
    find_primary_tessdata_dir(usb_root)
}

pub fn normalize_lang_spec(lang: &str, installed: &[String]) -> String {
    let map_alias = |s: &str| -> String {
        match s.trim().to_ascii_lowercase().as_str() {
            "tr" => "tur".into(),
            "en" => "eng".into(),
            "de" => "deu".into(),
            "fr" => "fra".into(),
            "ru" => "rus".into(),
            other => other.to_string(),
        }
    };
    let mut parts = Vec::new();
    for raw in lang.replace(',', "+").split('+') {
        let code = map_alias(raw);
        if code.is_empty() || code.len() > 16 || !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        if !parts.contains(&code) {
            parts.push(code);
        }
    }
    if !installed.is_empty() {
        let valid: Vec<String> = parts.into_iter().filter(|p| installed.contains(p)).collect();
        if !valid.is_empty() {
            return valid.join("+");
        }
        if installed.iter().any(|x| x == "tur") && installed.iter().any(|x| x == "eng") {
            return "tur+eng".into();
        }
        if installed.iter().any(|x| x == "eng") {
            return "eng".into();
        }
        return installed[0].clone();
    }
    if parts.is_empty() {
        "eng".into()
    } else {
        parts.join("+")
    }
}

fn ensure_worker_script(temp_dir: &Path) -> Result<PathBuf, String> {
    let _ = fs::create_dir_all(temp_dir);
    let p = temp_dir.join("siginak_ocr_worker.py");
    let need_write = match fs::read(&p) {
        Ok(existing) => existing != OCR_WORKER_PY.as_bytes(),
        Err(_) => true,
    };
    if need_write {
        let mut f = fs::File::create(&p).map_err(|e| format!("Worker yazılamadı: {e}"))?;
        f.write_all(OCR_WORKER_PY.as_bytes())
            .map_err(|e| format!("Worker write hatası: {e}"))?;
    }
    Ok(p)
}

fn resolve_local_pdf_safe(usb_root: &Path, raw: &str) -> Result<(PathBuf, String), String> {
    resolve_local_input_safe(usb_root, raw, false)
}

fn resolve_local_input_safe(usb_root: &Path, raw: &str, allow_images: bool) -> Result<(PathBuf, String), String> {
    let clean = raw.trim().trim_start_matches(['/', '\\']).replace('\\', "/");
    if clean.is_empty() || clean.contains("..") {
        return Err("Geçersiz PDF yolu".into());
    }
    let pdf_base = usb_root.join("03_PDF_KITAP_KUTUPHANESI");
    let rel_under_pdf = clean.strip_prefix("03_PDF_KITAP_KUTUPHANESI/").unwrap_or(&clean);
    let cand = if pdf_base.join(rel_under_pdf).is_file() {
        pdf_base.join(rel_under_pdf)
    } else {
        usb_root.join(&clean)
    };
    let canon_root = fs::canonicalize(usb_root).map_err(|_| "USB kökü erişilemedi".to_string())?;
    let canon_file = fs::canonicalize(&cand).map_err(|_| format!("PDF bulunamadı: {clean}"))?;
    let root_norm = normalize_path_cmp(&canon_root);
    let file_norm = normalize_path_cmp(&canon_file);
    let sep = if cfg!(windows) { '\\' } else { '/' };
    let inside = file_norm == root_norm
        || file_norm.starts_with(&format!("{}{}", root_norm.trim_end_matches(sep), sep));
    if !inside || !canon_file.is_file() {
        return Err("PDF USB klasörü dışında".into());
    }
    let is_pdf = canon_file
        .extension()
        .and_then(|s| s.to_str())
        .map_or(false, |ext| ext.eq_ignore_ascii_case("pdf"));
    if !is_pdf && !(allow_images && is_auto_ocr_supported_ext(&canon_file)) {
        return Err(if allow_images {
            "Desteklenmeyen dosya uzantısı".into()
        } else {
            "Dosya uzantısı .pdf değil".into()
        });
    }
    let rel = canon_file
        .strip_prefix(&canon_root)
        .unwrap_or(&canon_file)
        .to_string_lossy()
        .replace('\\', "/");
    Ok((canon_file, rel))
}

fn sanitize_filename_stem(raw: &str) -> String {
    let base = raw.split('?').next().unwrap_or(raw).rsplit('/').next().unwrap_or("belge");
    let stem = base.strip_suffix(".pdf").or_else(|| base.strip_suffix(".PDF")).unwrap_or(base);
    let cleaned: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(['_', '.', '-']);
    if trimmed.is_empty() {
        "kiwix_belge".into()
    } else {
        trimmed.chars().take(90).collect()
    }
}

pub fn compute_output_pdf(usb_root: &Path, input_pdf: &Path, is_kiwix: bool, kiwix_hint: Option<&str>, overwrite: bool) -> PathBuf {
    if is_kiwix {
        let stem = sanitize_filename_stem(kiwix_hint.unwrap_or("kiwix_belge"));
        let stem_clean = stem.strip_suffix("_OCR").unwrap_or(&stem);
        return usb_root
            .join("09_OZEL_ARSIV/OCR_PDFLER")
            .join(format!("{stem_clean}_OCR.pdf"));
    }
    if overwrite {
        return input_pdf.to_path_buf();
    }
    let stem = input_pdf
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("belge");
    let stem_clean = stem.strip_suffix("_OCR").or_else(|| stem.strip_suffix("_ocr")).unwrap_or(stem);
    let parent = input_pdf.parent().unwrap_or(usb_root);
    parent.join(format!("{stem_clean}_OCR.pdf"))
}

async fn resolve_kiwix_pdf_cached(st: &AppState, kiwix_url: &str, temp_dir: &Path) -> Result<PathBuf, String> {
    let trimmed = kiwix_url.trim();
    if !trimmed.starts_with("/kiwix/") || trimmed.contains("..") {
        return Err("Geçersiz Kiwix PDF adresi".into());
    }
    let cache_dir = temp_dir.join("kiwix_ocr_cache");
    let _ = fs::create_dir_all(&cache_dir);
    let mut h = Sha256::new();
    h.update(trimmed.as_bytes());
    let key = hex::encode(h.finalize());
    let cache_file = cache_dir.join(format!("{}.pdf", &key[..20]));
    if cache_file.is_file() && fs::metadata(&cache_file).map(|m| m.len() > 64).unwrap_or(false) {
        return Ok(cache_file);
    }
    let local_url = format!("http://127.0.0.1:{}{}", st.http_port, trimmed);
    let resp = st
        .client
        .get(&local_url)
        .send()
        .await
        .map_err(|e| format!("Kiwix PDF indirilemedi: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Kiwix PDF HTTP {}", resp.status().as_u16()));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Kiwix PDF akışı okunamadı: {e}"))?;
    if !bytes.starts_with(b"%PDF") {
        return Err("Seçilen Kiwix kaynağı geçerli bir PDF dosyası değil".into());
    }
    let tmp = cache_dir.join(format!(".{}.tmp", &key[..20]));
    fs::write(&tmp, &bytes).map_err(|e| format!("Önbellek yazma hatası: {e}"))?;
    fs::rename(&tmp, &cache_file).map_err(|e| format!("Önbellek kaydetme hatası: {e}"))?;
    Ok(cache_file)
}

pub async fn api_ocr_status(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let (usb_root, temp_dir, cpu_threads) = {
        let sup = st.sup.lock().await;
        (
            sup.usb_root.clone(),
            sup.temp_dir.clone(),
            std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4),
        )
    };
    let installed_langs = tokio::task::spawn_blocking({
        let r = usb_root.clone();
        move || collect_installed_langs(&r)
    })
    .await
    .unwrap_or_default();
    let py = find_python_bin(&usb_root);
    let ocrmypdf = find_ocrmypdf_bin();
    let tessdata_dir = find_primary_tessdata_dir(&usb_root);
    let default_engine = if ocrmypdf.is_some() { "ocrmypdf" } else { "pymupdf" };
    let worker_ready = ensure_worker_script(&temp_dir).is_ok() && py.is_some();
    let available = !installed_langs.is_empty() && (ocrmypdf.is_some() || worker_ready);
    let jobs = st.ocr.jobs.read().await.clone();

    Json(serde_json::json!({
        "available": available,
        "has_ocrmypdf": ocrmypdf.is_some(),
        "has_pymupdf": py.is_some(),
        "default_engine": default_engine,
        "languages": installed_langs,
        "tessdata_dir": tessdata_dir.map(|p| p.to_string_lossy().to_string()),
        "cpu_threads": cpu_threads,
        "jobs": jobs,
    }))
}

#[derive(Deserialize)]
pub struct CandidatesQ {
    pub refresh: Option<u8>,
}

pub async fn api_ocr_candidates(State(st): State<Arc<AppState>>, Query(q): Query<CandidatesQ>) -> impl IntoResponse {
    let force_refresh = q.refresh.unwrap_or(0) == 1;
    if !force_refresh {
        if let Some(cached) = st.ocr.cached_candidates.read().await.clone() {
            return Json(serde_json::json!({ "ok": true, "cached": true, "items": cached })).into_response();
        }
    }
    let (usb_root, temp_dir) = {
        let sup = st.sup.lock().await;
        (sup.usb_root.clone(), sup.temp_dir.clone())
    };
    let Some(py) = find_python_bin(&usb_root) else {
        return (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({"ok": false, "error": "Python OCR motoru bulunamadı"}))).into_response();
    };
    let worker = match ensure_worker_script(&temp_dir) {
        Ok(w) => w,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
    };
    let r1 = usb_root.join("03_PDF_KITAP_KUTUPHANESI");
    let r2 = usb_root.join("09_OZEL_ARSIV");
    let mut cmd = std::process::Command::new(&py);
    configure_quiet_cmd(&mut cmd, &temp_dir);
    cmd.arg(&worker)
        .args(["--cmd", "scan-candidates", "--usb-root"])
        .arg(&usb_root)
        .arg("--roots")
        .arg(&r1)
        .arg(&r2);

    let out = tokio::process::Command::from(cmd).output().await;
    match out {
        Ok(res) if res.status.success() => {
            let stdout_s = String::from_utf8_lossy(&res.stdout);
            for line in stdout_s.lines().rev() {
                let clean = line.trim();
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(clean) {
                    if let Some(items) = val.get("items").and_then(|v| v.as_array()).cloned() {
                        *st.ocr.cached_candidates.write().await = Some(items.clone());
                        return Json(serde_json::json!({ "ok": true, "cached": false, "items": items })).into_response();
                    }
                }
            }
            (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": "Tarama çıktısı ayrıştırılamadı"}))).into_response()
        }
        Ok(res) => {
            let err = String::from_utf8_lossy(&res.stderr).trim().to_string();
            (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": err}))).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

#[derive(Deserialize)]
pub struct OcrPageReq {
    pub file: Option<String>,
    pub kiwix_url: Option<String>,
    pub page: usize,
    pub lang: Option<String>,
    pub dpi: Option<u32>,
    pub force: Option<bool>,
}

pub async fn api_ocr_page(State(st): State<Arc<AppState>>, Json(req): Json<OcrPageReq>) -> impl IntoResponse {
    if st.ocr.eco_paused.load(Ordering::Relaxed) {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({"ok": false, "error": "ECO_MODE_ACTIVE: Pil tasarruf modu aktif olduğu için OCR işlemleri uyutuldu."})),
        )
            .into_response();
    }
    let (usb_root, temp_dir) = {
        let sup = st.sup.lock().await;
        (sup.usb_root.clone(), sup.temp_dir.clone())
    };
    let installed = collect_installed_langs(&usb_root);
    let lang = normalize_lang_spec(req.lang.as_deref().unwrap_or("tur+eng"), &installed);
    let tessdir = match find_tessdata_dir_for_langs(&usb_root, &lang) {
        Some(d) => d,
        None => {
            return (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({"ok": false, "error": "OCR dil verisi (.traineddata) bulunamadı"}))).into_response();
        }
    };
    let Some(py) = find_python_bin(&usb_root) else {
        return (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({"ok": false, "error": "Python OCR motoru bulunamadı"}))).into_response();
    };
    let worker = match ensure_worker_script(&temp_dir) {
        Ok(w) => w,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
    };

    let pdf_path = if let Some(ref ku) = req.kiwix_url {
        match resolve_kiwix_pdf_cached(&st, ku, &temp_dir).await {
            Ok(p) => p,
            Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        }
    } else if let Some(ref f) = req.file {
        match resolve_local_pdf_safe(&usb_root, f) {
            Ok((p, _)) => p,
            Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": e}))).into_response(),
        }
    } else {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": "file veya kiwix_url gerekli"}))).into_response();
    };

    let dpi = req.dpi.unwrap_or(200).clamp(100, 400);
    let page = req.page.max(1);
    let mut cmd = std::process::Command::new(&py);
    configure_quiet_cmd(&mut cmd, &temp_dir);
    cmd.arg(&worker)
        .args([
            "--cmd", "page",
            "--pdf",
        ])
        .arg(&pdf_path)
        .args([
            "--page", &page.to_string(),
            "--lang", &lang,
            "--dpi", &dpi.to_string(),
            "--tessdata",
        ])
        .arg(&tessdir);
    if req.force.unwrap_or(true) {
        cmd.arg("--force");
    }

    match tokio::process::Command::from(cmd).output().await {
        Ok(res) if res.status.success() => {
            let stdout_s = String::from_utf8_lossy(&res.stdout);
            for line in stdout_s.lines().rev() {
                if let Ok(mut val) = serde_json::from_str::<serde_json::Value>(line.trim()) {
                    val["engine"] = serde_json::json!("pymupdf");
                    return Json(val).into_response();
                }
            }
            (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": "Sayfa OCR çıktısı boş"}))).into_response()
        }
        Ok(res) => {
            let err = String::from_utf8_lossy(&res.stderr).trim().to_string();
            (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": err}))).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"ok": false, "error": e.to_string()}))).into_response(),
    }
}

#[derive(Deserialize)]
pub struct OcrItemSpec {
    pub file: Option<String>,
    pub kiwix_url: Option<String>,
    pub title: Option<String>,
}

#[derive(Deserialize)]
pub struct OcrStartReq {
    pub items: Vec<OcrItemSpec>,
    pub lang: Option<String>,
    pub dpi: Option<u32>,
    pub engine: Option<String>, // "auto" | "ocrmypdf" | "pymupdf"
    pub deskew: Option<bool>,
    pub force: Option<bool>,
    pub overwrite: Option<bool>,
    pub jobs: Option<u32>,
    pub reindex_rag: Option<bool>,
}

pub async fn api_ocr_start(State(st): State<Arc<AppState>>, Json(req): Json<OcrStartReq>) -> impl IntoResponse {
    if st.ocr.eco_paused.load(Ordering::Relaxed) {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({"ok": false, "error": "ECO_MODE_ACTIVE: Pil tasarruf modu aktif olduğu için toplu OCR uyutuldu."})),
        )
            .into_response();
    }
    if req.items.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"ok": false, "error": "En az 1 PDF seçilmeli"}))).into_response();
    }
    let (usb_root, temp_dir) = {
        let sup = st.sup.lock().await;
        (sup.usb_root.clone(), sup.temp_dir.clone())
    };
    let installed = collect_installed_langs(&usb_root);
    let lang = normalize_lang_spec(req.lang.as_deref().unwrap_or("tur+eng"), &installed);
    let Some(tessdir) = find_tessdata_dir_for_langs(&usb_root, &lang) else {
        return (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({"ok": false, "error": "OCR dil dosyaları (.traineddata) bulunamadı"}))).into_response();
    };

    let engine_req = req.engine.as_deref().unwrap_or("auto").to_string();
    let dpi = req.dpi.unwrap_or(200).clamp(100, 400);
    let deskew = req.deskew.unwrap_or(false);
    let force = req.force.unwrap_or(false);
    let overwrite = req.overwrite.unwrap_or(false);
    let reindex_rag = req.reindex_rag.unwrap_or(true);
    let cpu_max = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(12) as u32;
    let jobs = req.jobs.unwrap_or(cpu_max.min(8).max(1)).clamp(1, cpu_max.max(1));

    let mut created_ids = Vec::new();
    for item in req.items {
        let seq = JOB_SEQ.fetch_add(1, Ordering::Relaxed);
        let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let job_id = format!("ocr_{ts}_{seq}");
        let (label, rel_opt, kiwix_opt) = if let Some(ref ku) = item.kiwix_url {
            let nm = item.title.clone().unwrap_or_else(|| sanitize_filename_stem(ku));
            (nm, None, Some(ku.clone()))
        } else if let Some(ref f) = item.file {
            let nm = f.rsplit('/').next().unwrap_or(f).to_string();
            (nm, Some(f.clone()), None)
        } else {
            continue;
        };

        let job = OcrJob {
            id: job_id.clone(),
            name: label.clone(),
            input_label: label,
            input_rel: rel_opt,
            kiwix_url: kiwix_opt,
            output_rel: None,
            lang: lang.clone(),
            dpi,
            engine_requested: engine_req.clone(),
            engine_used: engine_req.clone(),
            status: "queued".into(),
            phase: "Kuyrukta".into(),
            done_pages: 0,
            total_pages: 0,
            ocr_pages: 0,
            skipped_pages: 0,
            chars_added: 0,
            progress_pct: 0.0,
            elapsed_ms: 0,
            error: None,
        };
        st.ocr.jobs.write().await.push(job);
        created_ids.push(job_id.clone());

        let st_bg = st.clone();
        let td = temp_dir.clone();
        let tr = tessdir.clone();
        tokio::spawn(async move {
            run_ocr_job(
                st_bg,
                job_id,
                td,
                tr,
                dpi,
                deskew,
                force,
                overwrite,
                jobs,
                reindex_rag,
                None,
                None,
                false,
            )
            .await;
        });
    }

    Json(serde_json::json!({ "ok": true, "job_ids": created_ids })).into_response()
}

#[derive(Deserialize)]
pub struct AutoUploadQ {
    pub filename: String,
}

pub async fn api_ocr_auto_status(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let usb_root = st.sup.lock().await.usb_root.clone();
    let watch_dir = auto_ocr_watch_dir(&usb_root);
    let out_dir = auto_ocr_done_dir(&usb_root);
    let pending: Vec<String> = tokio::task::spawn_blocking({
        let wd = watch_dir.clone();
        move || {
            let mut list = Vec::new();
            if let Ok(rd) = fs::read_dir(&wd) {
                for ent in rd.flatten() {
                    let p = ent.path();
                    if p.is_file() && is_auto_ocr_supported_ext(&p) {
                        if let Some(n) = p.file_name().and_then(|s| s.to_str()) {
                            if !n.starts_with('.') {
                                list.push(n.to_string());
                            }
                        }
                    }
                }
            }
            list.sort();
            list
        }
    })
    .await
    .unwrap_or_default();
    let recent = st.ocr.auto_recent.read().await.clone();
    Json(serde_json::json!({
        "ok": true,
        "enabled": st.ocr.auto_enabled.load(Ordering::Relaxed),
        "eco_paused": st.ocr.eco_paused.load(Ordering::Relaxed),
        "watch_dir": make_usb_rel(&usb_root, &watch_dir),
        "output_dir": make_usb_rel(&usb_root, &out_dir),
        "pending_count": pending.len(),
        "pending": pending,
        "recent": recent,
    }))
}

pub async fn api_ocr_auto_trigger(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    if st.ocr.eco_paused.load(Ordering::Relaxed) {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({"ok": false, "error": "ECO_MODE_ACTIVE"})),
        )
            .into_response();
    }
    let queued = scan_and_enqueue_auto_ocr(&st, true).await;
    Json(serde_json::json!({"ok": true, "queued": queued})).into_response()
}

pub async fn api_ocr_auto_upload(
    State(st): State<Arc<AppState>>,
    Query(q): Query<AutoUploadQ>,
    body: axum::body::Bytes,
) -> impl IntoResponse {
    if st.ocr.eco_paused.load(Ordering::Relaxed) {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({"ok": false, "error": "ECO_MODE_ACTIVE"})),
        )
            .into_response();
    }
    if body.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"ok": false, "error": "Boş dosya"})),
        )
            .into_response();
    }
    let raw_name = Path::new(q.filename.trim())
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("evrak.pdf");
    let clean_name: String = raw_name
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .collect();
    let cand_path = Path::new(&clean_name);
    if clean_name.starts_with('.') || !is_auto_ocr_supported_ext(cand_path) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"ok": false, "error": "Desteklenen uzantılar: PDF, JPG, PNG, WebP, TIF, BMP"})),
        )
            .into_response();
    }
    let usb_root = st.sup.lock().await.usb_root.clone();
    let watch_dir = auto_ocr_watch_dir(&usb_root);
    let _ = fs::create_dir_all(&watch_dir);
    let mut target = watch_dir.join(&clean_name);
    if target.exists() {
        let stem = cand_path.file_stem().and_then(|s| s.to_str()).unwrap_or("evrak");
        let ext = cand_path.extension().and_then(|s| s.to_str()).unwrap_or("pdf");
        let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        target = watch_dir.join(format!("{stem}_{ts}.{ext}"));
    }
    let tmp = watch_dir.join(format!(".{clean_name}.uploading"));
    if let Err(e) = fs::write(&tmp, &body) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"ok": false, "error": e.to_string()})),
        )
            .into_response();
    }
    if let Err(e) = fs::rename(&tmp, &target) {
        let _ = fs::remove_file(&tmp);
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"ok": false, "error": e.to_string()})),
        )
            .into_response();
    }
    let queued = scan_and_enqueue_auto_ocr(&st, true).await;
    Json(serde_json::json!({
        "ok": true,
        "saved_rel": make_usb_rel(&usb_root, &target),
        "queued": queued,
    }))
    .into_response()
}

pub fn spawn_auto_ocr_watcher(st: Arc<AppState>, rt: tokio::runtime::Handle) {
    rt.spawn(async move {
        let mut iv = tokio::time::interval(std::time::Duration::from_secs(2));
        iv.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        iv.tick().await;
        loop {
            iv.tick().await;
            let _ = scan_and_enqueue_auto_ocr(&st, false).await;
        }
    });
}

pub async fn scan_and_enqueue_auto_ocr(st: &Arc<AppState>, ignore_settle_delay: bool) -> Vec<String> {
    if !st.usb_alive.load(Ordering::Relaxed)
        || st.ocr.eco_paused.load(Ordering::Relaxed)
        || !st.ocr.auto_enabled.load(Ordering::Relaxed)
    {
        return Vec::new();
    }
    let (usb_root, temp_dir) = {
        let sup = st.sup.lock().await;
        (sup.usb_root.clone(), sup.temp_dir.clone())
    };
    let watch_dir = auto_ocr_watch_dir(&usb_root);
    let _ = fs::create_dir_all(&watch_dir);
    let _ = fs::create_dir_all(watch_dir.join("_ISLENENLER"));
    let _ = fs::create_dir_all(auto_ocr_done_dir(&usb_root));

    let installed = collect_installed_langs(&usb_root);
    let lang = normalize_lang_spec("tur+eng", &installed);
    let Some(tessdir) = find_tessdata_dir_for_langs(&usb_root, &lang) else {
        return Vec::new();
    };
    if find_python_bin(&usb_root).is_none() && find_ocrmypdf_bin().is_none() {
        return Vec::new();
    }

    let cands: Vec<PathBuf> = tokio::task::spawn_blocking({
        let wd = watch_dir.clone();
        move || {
            let mut found = Vec::new();
            if let Ok(rd) = fs::read_dir(&wd) {
                for ent in rd.flatten() {
                    let p = ent.path();
                    let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    if fname.starts_with('.') || fname.ends_with(".tmp") || fname.ends_with(".part") {
                        continue;
                    }
                    if !p.is_file() || !is_auto_ocr_supported_ext(&p) {
                        continue;
                    }
                    if let Ok(meta) = fs::metadata(&p) {
                        if meta.len() == 0 {
                            continue;
                        }
                        if !ignore_settle_delay {
                            if let Ok(mod_t) = meta.modified() {
                                if mod_t.elapsed().map(|d| d.as_millis() < 800).unwrap_or(false) {
                                    continue;
                                }
                            }
                        }
                        found.push(p);
                    }
                }
            }
            found.sort();
            found
        }
    })
    .await
    .unwrap_or_default();

    if cands.is_empty() {
        return Vec::new();
    }

    let cpu_max = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let low_jobs = (cpu_max / 2).clamp(1, 4) as u32;
    let mut queued_ids = Vec::new();

    for src_path in cands {
        let key = crate::supervisor::normalize_path_cmp(&src_path);
        {
            let mut inflight = st.ocr.auto_inflight.lock().await;
            if inflight.contains(&key) {
                continue;
            }
            inflight.insert(key.clone());
        }

        let rel = make_usb_rel(&usb_root, &src_path);
        let fname = src_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("evrak")
            .to_string();
        let out_pdf = build_auto_ocr_output_path(&usb_root, &src_path);
        let is_img = src_path
            .extension()
            .and_then(|s| s.to_str())
            .map(|e| !e.eq_ignore_ascii_case("pdf"))
            .unwrap_or(false);
        let seq = JOB_SEQ.fetch_add(1, Ordering::Relaxed);
        let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let job_id = format!("auto_ocr_{ts}_{seq}");
        let job = OcrJob {
            id: job_id.clone(),
            name: format!("Auto-OCR: {fname}"),
            input_label: fname.clone(),
            input_rel: Some(rel.clone()),
            kiwix_url: None,
            output_rel: Some(make_usb_rel(&usb_root, &out_pdf)),
            lang: lang.clone(),
            dpi: 200,
            engine_requested: if is_img { "pymupdf".into() } else { "auto".into() },
            engine_used: "pymupdf".into(),
            status: "queued".into(),
            phase: "Otomatik izleme sırasına alındı".into(),
            done_pages: 0,
            total_pages: 0,
            ocr_pages: 0,
            skipped_pages: 0,
            chars_added: 0,
            progress_pct: 0.0,
            elapsed_ms: 0,
            error: None,
        };
        st.ocr.jobs.write().await.push(job);
        queued_ids.push(job_id.clone());

        let st_bg = st.clone();
        let td = temp_dir.clone();
        let tr = tessdir.clone();
        let done_archive = watch_dir.join("_ISLENENLER").join(&fname);
        let src_c = src_path.clone();
        let out_c = out_pdf.clone();
        let out_rel_c = make_usb_rel(&usb_root, &out_pdf);
        let watch_c = watch_dir.clone();
        tokio::spawn(async move {
            run_ocr_job(
                st_bg.clone(),
                job_id.clone(),
                td,
                tr,
                200,
                true,
                false,
                false,
                low_jobs,
                true,
                Some(out_c),
                Some((src_c.clone(), done_archive.clone())),
                true,
            )
            .await;

            // Check final job state and record history / move errored source out of loop
            let job_final = {
                st_bg.ocr.jobs.read().await.iter().find(|x| x.id == job_id).cloned()
            };
            if let Some(jf) = job_final {
                if jf.status == "error" && src_c.is_file() {
                    let err_dir = watch_c.join("_HATALI");
                    let _ = fs::create_dir_all(&err_dir);
                    let _ = fs::rename(&src_c, err_dir.join(&fname));
                }
                let mut rec = st_bg.ocr.auto_recent.write().await;
                rec.insert(
                    0,
                    serde_json::json!({
                        "id": jf.id,
                        "input": fname,
                        "output_rel": out_rel_c,
                        "status": jf.status,
                        "elapsed_ms": jf.elapsed_ms,
                        "chars_added": jf.chars_added,
                        "error": jf.error,
                    }),
                );
                if rec.len() > 25 {
                    rec.truncate(25);
                }
            }
            st_bg.ocr.auto_inflight.lock().await.remove(&key);
        });
    }
    queued_ids
}

async fn update_job<F: FnOnce(&mut OcrJob)>(st: &AppState, job_id: &str, f: F) {
    let mut jobs = st.ocr.jobs.write().await;
    if let Some(j) = jobs.iter_mut().find(|x| x.id == job_id) {
        f(j);
    }
}

async fn run_ocr_job(
    st: Arc<AppState>,
    job_id: String,
    temp_dir: PathBuf,
    tessdir: PathBuf,
    dpi: u32,
    deskew: bool,
    force: bool,
    overwrite: bool,
    jobs_n: u32,
    reindex_rag: bool,
    custom_output_pdf: Option<PathBuf>,
    move_source_on_done: Option<(PathBuf, PathBuf)>,
    low_priority: bool,
) {
    let _permit = match st.ocr.job_sem.clone().acquire_owned().await {
        Ok(p) => p,
        Err(_) => return,
    };
    if st.ocr.cancels.read().await.contains(&job_id) {
        update_job(&st, &job_id, |j| {
            j.status = "cancelled".into();
            j.phase = "İptal edildi".into();
        })
        .await;
        return;
    }

    let snapshot = {
        let jobs = st.ocr.jobs.read().await;
        jobs.iter().find(|x| x.id == job_id).cloned()
    };
    let Some(job) = snapshot else { return };

    let t0 = Instant::now();
    let usb_root = st.sup.lock().await.usb_root.clone();

    update_job(&st, &job_id, |j| {
        j.status = "running".into();
        j.phase = if j.kiwix_url.is_some() {
            "Kiwix ZIM PDF önbelleğe alınıyor...".into()
        } else {
            "OCR hazırlanıyor...".into()
        };
    })
    .await;

    let (input_pdf, is_kiwix, kiwix_hint) = if let Some(ref ku) = job.kiwix_url {
        match resolve_kiwix_pdf_cached(&st, ku, &temp_dir).await {
            Ok(p) => (p, true, Some(ku.as_str())),
            Err(e) => {
                update_job(&st, &job_id, |j| {
                    j.status = "error".into();
                    j.error = Some(e);
                })
                .await;
                return;
            }
        }
    } else if let Some(ref rel) = job.input_rel {
        match resolve_local_input_safe(&usb_root, rel, custom_output_pdf.is_some()) {
            Ok((p, _)) => (p, false, None),
            Err(e) => {
                update_job(&st, &job_id, |j| {
                    j.status = "error".into();
                    j.error = Some(e);
                })
                .await;
                return;
            }
        }
    } else {
        return;
    };

    let out_pdf = custom_output_pdf
        .unwrap_or_else(|| compute_output_pdf(&usb_root, &input_pdf, is_kiwix, kiwix_hint, overwrite));
    if let Some(par) = out_pdf.parent() {
        let _ = fs::create_dir_all(par);
    }
    let out_rel = make_usb_rel(&usb_root, &out_pdf);

    let ocrmypdf_bin = find_ocrmypdf_bin();
    let py_bin = find_python_bin(&usb_root);
    let is_image_input = input_pdf
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| !s.eq_ignore_ascii_case("pdf"))
        .unwrap_or(false);
    let try_ocrmypdf = !is_image_input
        && ocrmypdf_bin.is_some()
        && (job.engine_requested == "ocrmypdf" || job.engine_requested == "auto");

    let mut completed = false;

    if try_ocrmypdf {
        let bin = ocrmypdf_bin.as_ref().unwrap();
        let stem = out_pdf.file_stem().and_then(|s| s.to_str()).unwrap_or("out");
        let tmp_out = out_pdf.with_file_name(format!(".{stem}.ocrmypdf_tmp.pdf"));
        update_job(&st, &job_id, |j| {
            j.engine_used = "ocrmypdf".into();
            j.phase = format!("ocrmypdf ({jobs_n} çekirdek, {}) çalışıyor...", j.lang);
        })
        .await;

        let res = run_ocrmypdf_process(
            &st,
            &job_id,
            bin,
            &input_pdf,
            &tmp_out,
            &temp_dir,
            &tessdir,
            &job.lang,
            dpi,
            deskew,
            force,
            jobs_n,
            t0,
        )
        .await;

        match res {
            Ok(()) => {
                if fs::metadata(&tmp_out).map(|m| m.len() > 64).unwrap_or(false) {
                    if let Err(e) = replace_file_safe(&tmp_out, &out_pdf) {
                        let _ = fs::remove_file(&tmp_out);
                        if job.engine_requested == "ocrmypdf" {
                            update_job(&st, &job_id, |j| {
                                j.status = "error".into();
                                j.error = Some(e);
                            })
                            .await;
                            return;
                        }
                    } else {
                        completed = true;
                    }
                }
            }
            Err(e) => {
                let _ = fs::remove_file(&tmp_out);
                if st.ocr.cancels.read().await.contains(&job_id) {
                    update_job(&st, &job_id, |j| {
                        j.status = "cancelled".into();
                        j.phase = "İptal edildi".into();
                    })
                    .await;
                    return;
                }
                if job.engine_requested == "ocrmypdf" {
                    update_job(&st, &job_id, |j| {
                        j.status = "error".into();
                        j.error = Some(e);
                        j.elapsed_ms = t0.elapsed().as_millis() as u64;
                    })
                    .await;
                    return;
                }
                // Automatic seamless fallback to multi-core PyMuPDF engine
                update_job(&st, &job_id, |j| {
                    j.phase = "PyMuPDF çok çekirdekli motora geçiliyor...".into();
                })
                .await;
            }
        }
    }

    if !completed {
        let Some(py) = py_bin else {
            update_job(&st, &job_id, |j| {
                j.status = "error".into();
                j.error = Some("Ne ocrmypdf ne de taşınabilir Python OCR motoru bulunamadı".into());
            })
            .await;
            return;
        };
        let worker = match ensure_worker_script(&temp_dir) {
            Ok(w) => w,
            Err(e) => {
                update_job(&st, &job_id, |j| {
                    j.status = "error".into();
                    j.error = Some(e);
                })
                .await;
                return;
            }
        };
        update_job(&st, &job_id, |j| {
            j.engine_used = "pymupdf".into();
            j.phase = format!("PyMuPDF+Tesseract ({jobs_n} çekirdek, {}) çalışıyor...", j.lang);
        })
        .await;

        if let Err(e) = run_pymupdf_worker_process(
            &st,
            &job_id,
            &py,
            &worker,
            &input_pdf,
            &out_pdf,
            &temp_dir,
            &tessdir,
            &job.lang,
            dpi,
            deskew,
            force,
            jobs_n,
            low_priority,
            t0,
        )
        .await
        {
            if st.ocr.cancels.read().await.contains(&job_id) {
                update_job(&st, &job_id, |j| {
                    j.status = "cancelled".into();
                    j.phase = "İptal edildi".into();
                })
                .await;
            } else {
                update_job(&st, &job_id, |j| {
                    j.status = "error".into();
                    j.error = Some(e);
                    j.elapsed_ms = t0.elapsed().as_millis() as u64;
                })
                .await;
            }
            return;
        }
    }

    if let Some((src_orig, dst_archive)) = move_source_on_done {
        if src_orig.is_file() {
            if let Some(p) = dst_archive.parent() {
                let _ = fs::create_dir_all(p);
            }
            let final_dst = if dst_archive.exists() {
                let st_m = dst_archive.file_stem().and_then(|s| s.to_str()).unwrap_or("doc");
                let ex = dst_archive.extension().and_then(|s| s.to_str()).unwrap_or("dat");
                let sec = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                dst_archive.with_file_name(format!("{st_m}_{sec}.{ex}"))
            } else {
                dst_archive
            };
            if fs::rename(&src_orig, &final_dst).is_err() {
                if fs::copy(&src_orig, &final_dst).is_ok() {
                    let _ = fs::remove_file(&src_orig);
                }
            }
        }
    }

    let elapsed_ms = t0.elapsed().as_millis() as u64;
    update_job(&st, &job_id, |j| {
        j.status = "done".into();
        j.output_rel = Some(out_rel.clone());
        j.progress_pct = 100.0;
        if j.total_pages > 0 {
            j.done_pages = j.total_pages;
        }
        j.phase = format!("Tamamlandı ({:.1}s)", elapsed_ms as f64 / 1000.0);
        j.elapsed_ms = elapsed_ms;
    })
    .await;

    st.ocr.clear_cache().await;
    {
        let mut sup = st.sup.lock().await;
        sup.cached_scan = None;
    }

    if reindex_rag {
        let cli = st.client.clone();
        let out_rel_rag = out_rel.clone();
        let fast_indexed = matches!(
            cli.post("http://127.0.0.1:15002/index-file")
                .json(&serde_json::json!({ "file": out_rel_rag }))
                .timeout(std::time::Duration::from_secs(6))
                .send()
                .await,
            Ok(resp) if resp.status().is_success()
        );
        if !fast_indexed {
            if let Some(py) = find_python_bin(&usb_root) {
                let rag_py = usb_root.join("04_YAPAY_ZEKA_USB/RAG_Dokumanlar/usb_rag.py");
                if rag_py.is_file() {
                    let td = temp_dir.clone();
                    let out_arg = out_rel;
                    let mut cmd = std::process::Command::new(&py);
                    configure_quiet_cmd(&mut cmd, &td);
                    cmd.arg(&rag_py).args(["--only-file", &out_arg]);
                    if let Ok(child) = tokio::process::Command::from(cmd).spawn() {
                        if let Some(pid) = child.id() {
                            crate::supervisor::register_child_pid(pid);
                            #[cfg(target_os = "windows")]
                            if let Some(rh) = child.raw_handle() {
                                crate::supervisor::assign_raw_handle_to_active_job(rh);
                            }
                            let _ = child.wait_with_output().await;
                            crate::supervisor::unregister_child_pid(pid);
                            let _ = cli.post("http://127.0.0.1:15002/reload").send().await;
                        }
                    }
                }
            }
        }
    }
}

fn make_usb_rel(usb_root: &Path, target: &Path) -> String {
    let candidates = [
        Some(usb_root.to_path_buf()),
        fs::canonicalize(usb_root).ok(),
    ];
    let tgt_raw = target.to_string_lossy();
    let tgt_clean = tgt_raw.trim_start_matches("\\\\?\\").replace('\\', "/");
    for root in candidates.into_iter().flatten() {
        if let Ok(r) = target.strip_prefix(&root) {
            return r.to_string_lossy().replace('\\', "/");
        }
        let r_raw = root.to_string_lossy();
        let r_clean = r_raw.trim_start_matches("\\\\?\\").trim_end_matches(['/', '\\']).replace('\\', "/");
        #[cfg(windows)]
        let matched = tgt_clean.to_ascii_lowercase().starts_with(&format!("{}/", r_clean.to_ascii_lowercase()));
        #[cfg(not(windows))]
        let matched = tgt_clean.starts_with(&format!("{r_clean}/"));
        if matched {
            return tgt_clean[r_clean.len() + 1..].to_string();
        }
    }
    tgt_clean
}

fn ensure_tess_configs(tessdir: &Path) {
    let cfg_dir = tessdir.join("configs");
    let _ = fs::create_dir_all(&cfg_dir);
    let hocr = cfg_dir.join("hocr");
    if !hocr.is_file() {
        let _ = fs::write(&hocr, "tessedit_create_hocr 1\nhocr_font_info 0\n");
    }
    let pdf = cfg_dir.join("pdf");
    if !pdf.is_file() {
        let _ = fs::write(&pdf, "tessedit_create_pdf 1\n");
    }
    let txt = cfg_dir.join("txt");
    if !txt.is_file() {
        let _ = fs::write(&txt, "tessedit_create_txt 1\n");
    }
}

fn replace_file_safe(tmp_src: &Path, dst: &Path) -> Result<(), String> {
    if let Some(par) = dst.parent() {
        fs::create_dir_all(par).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
    }
    if fs::rename(tmp_src, dst).is_ok() {
        return Ok(());
    }
    fs::copy(tmp_src, dst).map_err(|e| format!("Hedef PDF yazılamadı (dosya açık olabilir): {e}"))?;
    let _ = fs::remove_file(tmp_src);
    Ok(())
}

async fn run_ocrmypdf_process(
    st: &Arc<AppState>,
    job_id: &str,
    bin: &Path,
    input_pdf: &Path,
    tmp_out: &Path,
    temp_dir: &Path,
    tessdir: &Path,
    lang: &str,
    dpi: u32,
    deskew: bool,
    force: bool,
    jobs_n: u32,
    t0: Instant,
) -> Result<(), String> {
    let mut cmd = std::process::Command::new(bin);
    configure_quiet_cmd(&mut cmd, temp_dir);
    cmd.env("PYTHONUNBUFFERED", "1").env("COLUMNS", "140");
    if dir_has_all_langs(tessdir, lang) {
        ensure_tess_configs(tessdir);
        if tessdir.join("configs/hocr").is_file() && tessdir.join("configs/pdf").is_file() {
            cmd.env("TESSDATA_PREFIX", tessdir);
        }
    }
    cmd.args(["--jobs", &jobs_n.to_string(), "-l", lang, "--output-type", "pdf"]);
    if force {
        cmd.arg("--force-ocr");
    } else {
        cmd.arg("--skip-text");
    }
    if deskew {
        cmd.arg("--deskew");
    }
    if dpi >= 240 && force {
        cmd.args(["--oversample", &dpi.to_string()]);
    }
    cmd.arg(input_pdf).arg(tmp_out);

    let mut child = tokio::process::Command::from(cmd)
        .spawn()
        .map_err(|e| format!("ocrmypdf başlatılamadı: {e}"))?;
    let pid = child.id().unwrap_or(0);
    crate::supervisor::register_child_pid(pid);
    #[cfg(target_os = "windows")]
    if let Some(rh) = child.raw_handle() {
        crate::supervisor::assign_raw_handle_to_active_job(rh);
    }
    st.ocr.active_pids.lock().await.insert(job_id.to_string(), pid);

    let mut stderr_tail = String::new();
    if let Some(stderr) = child.stderr.take() {
        let mut rdr = BufReader::new(stderr);
        let mut buf = Vec::with_capacity(512);
        let mut chunk = [0u8; 256];
        loop {
            match rdr.read(&mut chunk).await {
                Ok(0) => break,
                Ok(n) => {
                    for &b in &chunk[..n] {
                        if b == b'\n' || b == b'\r' {
                            let line = String::from_utf8_lossy(&buf).trim().to_string();
                            buf.clear();
                            if !line.is_empty() {
                                if line.len() < 260 {
                                    stderr_tail = line.clone();
                                }
                                if let Some((pct, done_tot, phase)) = parse_ocrmypdf_progress(&line) {
                                    update_job(st, job_id, |j| {
                                        if let Some(p) = pct {
                                            j.progress_pct = p.max(j.progress_pct).min(99.0);
                                        }
                                        if let Some((dn, tt)) = done_tot {
                                            if tt > 0 {
                                                j.done_pages = dn.min(tt);
                                                j.total_pages = tt;
                                            }
                                        }
                                        j.phase = phase;
                                        j.elapsed_ms = t0.elapsed().as_millis() as u64;
                                    })
                                    .await;
                                }
                            }
                        } else if buf.len() < 1024 {
                            buf.push(b);
                        }
                    }
                }
                Err(_) => break,
            }
        }
    }

    let status = child.wait().await.map_err(|e| e.to_string())?;
    crate::supervisor::unregister_child_pid(pid);
    st.ocr.active_pids.lock().await.remove(job_id);
    if status.success() {
        Ok(())
    } else {
        Err(if stderr_tail.is_empty() {
            format!("ocrmypdf çıkış kodu: {:?}", status.code())
        } else {
            stderr_tail
        })
    }
}

fn parse_ocrmypdf_progress(line: &str) -> Option<(Option<f64>, Option<(usize, usize)>, String)> {
    let mut pct = None;
    let mut done_tot = None;
    for tok in line.split_whitespace() {
        let clean = tok.trim_matches(|c: char| !c.is_ascii_digit() && c != '.' && c != '%' && c != '/');
        if let Some(num_s) = clean.strip_suffix('%') {
            if let Ok(v) = num_s.parse::<f64>() {
                if (0.0..=100.0).contains(&v) {
                    pct = Some(v);
                }
            }
        } else if let Some((a, b)) = clean.split_once('/') {
            if let (Ok(dn), Ok(tt)) = (a.parse::<usize>(), b.parse::<usize>()) {
                if tt > 0 && dn <= tt {
                    done_tot = Some((dn, tt));
                }
            }
        }
    }
    if pct.is_some() || done_tot.is_some() || line.contains("Scanning") || line.contains("OCR") || line.contains("Postprocessing") {
        let label = if line.contains("Scanning") {
            "Sayfalar taranıyor..."
        } else if line.contains("Postprocessing") {
            "PDF birleştiriliyor ve optimize ediliyor..."
        } else {
            "ocrmypdf işliyor..."
        };
        Some((pct, done_tot, label.to_string()))
    } else {
        None
    }
}

async fn run_pymupdf_worker_process(
    st: &Arc<AppState>,
    job_id: &str,
    py: &Path,
    worker: &Path,
    input_pdf: &Path,
    out_pdf: &Path,
    temp_dir: &Path,
    tessdir: &Path,
    lang: &str,
    dpi: u32,
    deskew: bool,
    force: bool,
    jobs_n: u32,
    low_priority: bool,
    t0: Instant,
) -> Result<(), String> {
    let mut cmd = std::process::Command::new(py);
    configure_quiet_cmd(&mut cmd, temp_dir);
    cmd.env("PYTHONUNBUFFERED", "1")
        .arg(worker)
        .args(["--cmd", "ocr-pdf", "--input"])
        .arg(input_pdf)
        .arg("--output")
        .arg(out_pdf)
        .args([
            "--lang", lang,
            "--dpi", &dpi.to_string(),
            "--jobs", &jobs_n.to_string(),
            "--tessdata",
        ])
        .arg(tessdir);
    if force {
        cmd.arg("--force");
    }
    if deskew {
        cmd.arg("--deskew");
    }
    if low_priority {
        cmd.arg("--low-priority");
    }

    let mut child = tokio::process::Command::from(cmd)
        .spawn()
        .map_err(|e| format!("Python OCR başlatılamadı: {e}"))?;
    let pid = child.id().unwrap_or(0);
    crate::supervisor::register_child_pid(pid);
    #[cfg(target_os = "windows")]
    if let Some(rh) = child.raw_handle() {
        crate::supervisor::assign_raw_handle_to_active_job(rh);
    }
    st.ocr.active_pids.lock().await.insert(job_id.to_string(), pid);

    let mut worker_err = String::new();
    if let Some(stdout) = child.stdout.take() {
        let mut lines = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let clean = line.trim();
            if clean.is_empty() {
                continue;
            }
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(clean) {
                let kind = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if kind == "progress" || kind == "done" {
                    let done = val.get("done").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    let total = val.get("total").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    let ocr_p = val.get("ocr_pages").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    let skip_p = val.get("skipped_pages").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    let chars = val.get("chars").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    update_job(st, job_id, |j| {
                        j.total_pages = total.max(j.total_pages);
                        j.done_pages = if kind == "done" { j.total_pages } else { done };
                        j.ocr_pages = ocr_p;
                        j.skipped_pages = skip_p;
                        j.chars_added = chars;
                        if j.total_pages > 0 {
                            j.progress_pct = ((j.done_pages as f64 / j.total_pages as f64) * 100.0).min(100.0);
                        }
                        j.phase = if kind == "done" {
                            "Kaydediliyor...".into()
                        } else {
                            format!("Sayfa {} / {} OCR taranıyor...", j.done_pages, j.total_pages)
                        };
                        j.elapsed_ms = t0.elapsed().as_millis() as u64;
                    })
                    .await;
                } else if kind == "error" {
                    worker_err = val.get("error").and_then(|v| v.as_str()).unwrap_or("Worker hatası").to_string();
                }
            }
        }
    }

    let stderr_text = if let Some(mut se) = child.stderr.take() {
        let mut s = String::new();
        let _ = se.read_to_string(&mut s).await;
        s
    } else {
        String::new()
    };

    let status = child.wait().await.map_err(|e| e.to_string())?;
    crate::supervisor::unregister_child_pid(pid);
    st.ocr.active_pids.lock().await.remove(job_id);

    if status.success() && worker_err.is_empty() {
        Ok(())
    } else if !worker_err.is_empty() {
        Err(worker_err)
    } else {
        let tail = stderr_text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
        Err(if tail.is_empty() {
            format!("Python OCR çıkış kodu: {:?}", status.code())
        } else {
            tail.to_string()
        })
    }
}

#[derive(Deserialize)]
pub struct CancelOcrReq {
    pub id: String,
}

pub async fn api_ocr_cancel(State(st): State<Arc<AppState>>, Json(req): Json<CancelOcrReq>) -> impl IntoResponse {
    st.ocr.cancels.write().await.insert(req.id.clone());
    update_job(&st, &req.id, |j| {
        if j.status == "queued" || j.status == "running" {
            j.status = "cancelled".into();
            j.phase = "İptal edildi".into();
        }
    })
    .await;
    if let Some(pid) = st.ocr.active_pids.lock().await.remove(&req.id) {
        crate::supervisor::unregister_child_pid(pid);
        kill_pid_tree(pid);
    }
    let job_out = {
        let jobs = st.ocr.jobs.read().await;
        jobs.iter().find(|j| j.id == req.id).and_then(|j| j.output_rel.clone())
    };
    if let Some(rel) = job_out {
        let usb_root = st.sup.lock().await.usb_root.clone();
        let out_p = usb_root.join(rel.trim_start_matches('/'));
        if let Some(stem) = out_p.file_stem().and_then(|s| s.to_str()) {
            let _ = fs::remove_file(out_p.with_file_name(format!(".{stem}.ocr_tmp.pdf")));
            let _ = fs::remove_file(out_p.with_file_name(format!(".{stem}.ocrmypdf_tmp.pdf")));
        }
    }
    Json(serde_json::json!({"ok": true}))
}

pub async fn api_ocr_clear(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let mut jobs = st.ocr.jobs.write().await;
    jobs.retain(|j| j.status == "queued" || j.status == "running");
    Json(serde_json::json!({"ok": true}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_lang_handles_aliases_and_missing() {
        let inst = vec!["deu".into(), "eng".into(), "tur".into()];
        assert_eq!(normalize_lang_spec("tr+en", &inst), "tur+eng");
        assert_eq!(normalize_lang_spec("tur,eng", &inst), "tur+eng");
        assert_eq!(normalize_lang_spec("xyz", &inst), "tur+eng");
        assert_eq!(normalize_lang_spec("de", &inst), "deu");
    }

    #[test]
    fn compute_output_pdf_avoids_double_ocr_suffix_and_routes_kiwix() {
        let root = Path::new("/tmp/usb_test");
        let p1 = Path::new("/tmp/usb_test/03_PDF_KITAP_KUTUPHANESI/book.pdf");
        assert_eq!(
            compute_output_pdf(root, p1, false, None, false),
            PathBuf::from("/tmp/usb_test/03_PDF_KITAP_KUTUPHANESI/book_OCR.pdf")
        );
        let p2 = Path::new("/tmp/usb_test/03_PDF_KITAP_KUTUPHANESI/book_OCR.pdf");
        assert_eq!(
            compute_output_pdf(root, p2, false, None, false),
            PathBuf::from("/tmp/usb_test/03_PDF_KITAP_KUTUPHANESI/book_OCR.pdf")
        );
        assert_eq!(
            compute_output_pdf(root, p1, false, None, true),
            p1.to_path_buf()
        );
        let pk = compute_output_pdf(root, p1, true, Some("/kiwix/content/survivor_en_2026/Machine/Appleby_1877.pdf?__raw=1"), false);
        assert_eq!(
            pk,
            PathBuf::from("/tmp/usb_test/09_OZEL_ARSIV/OCR_PDFLER/Appleby_1877_OCR.pdf")
        );
    }

    #[test]
    fn resolve_local_pdf_safe_blocks_traversal() {
        let base = std::env::temp_dir().join(format!("sig_ocr_path_test_{}", std::process::id()));
        let pdf_dir = base.join("03_PDF_KITAP_KUTUPHANESI/01_TEST");
        let _ = fs::create_dir_all(&pdf_dir);
        let sample = pdf_dir.join("test.pdf");
        fs::write(&sample, b"%PDF-1.4\n").unwrap();

        assert!(resolve_local_pdf_safe(&base, "../etc/passwd").is_err());
        assert!(resolve_local_pdf_safe(&base, "01_TEST/test.pdf").is_ok());
        assert!(resolve_local_pdf_safe(&base, "03_PDF_KITAP_KUTUPHANESI/01_TEST/test.pdf").is_ok());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn make_usb_rel_strips_verbatim_prefix() {
        let root = Path::new("/tmp/usb_rel_root");
        let target = Path::new("\\\\?\\/tmp/usb_rel_root/09_OZEL_ARSIV/book_OCR.pdf");
        assert_eq!(make_usb_rel(root, target), "09_OZEL_ARSIV/book_OCR.pdf");
    }

    #[test]
    fn ph1_t02_auto_ocr_paths_extensions_and_collisions() {
        let tmp = std::env::temp_dir().join(format!("sig_auto_ocr_p_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(auto_ocr_done_dir(&tmp)).unwrap();

        assert!(is_auto_ocr_supported_ext(Path::new("tapu_tarama.jpg")));
        assert!(is_auto_ocr_supported_ext(Path::new("recete.PNG")));
        assert!(is_auto_ocr_supported_ext(Path::new("rapor.pdf")));
        assert!(!is_auto_ocr_supported_ext(Path::new("script.sh")));

        let out1 = build_auto_ocr_output_path(&tmp, Path::new("/x/Tapu Kaydı (1).png"));
        assert_eq!(out1, auto_ocr_done_dir(&tmp).join("Tapu_Kaydı__1.pdf"));
        fs::write(&out1, b"%PDF-1.4").unwrap();
        let out2 = build_auto_ocr_output_path(&tmp, Path::new("/x/Tapu Kaydı (1).png"));
        assert_eq!(out2, auto_ocr_done_dir(&tmp).join("Tapu_Kaydı__1_1.pdf"));
        let out_win = build_auto_ocr_output_path(&tmp, Path::new("/x/..:tapu:2026.png"));
        assert_eq!(out_win, auto_ocr_done_dir(&tmp).join("tapu_2026.pdf"));

        let _ = fs::remove_dir_all(&tmp);
    }
}
