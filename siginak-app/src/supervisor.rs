use std::{
    collections::{HashMap, HashSet},
    env, fs,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{atomic::AtomicIsize, Mutex as StdMutex, OnceLock},
    time::Instant,
};
use serde::{Deserialize, Serialize};
use sysinfo::{Disks, System};
use tokio::process::{Child, Command};

const CEVIRI_SUNUCU_PY: &str = include_str!("../scripts/ceviri_sunucu.py");
const USB_RAG_PY: &str = include_str!("../scripts/usb_rag.py");
const OCR_WORKER_PY: &str = include_str!("../scripts/ocr_worker.py");
const BIOMED_BUILDER_PY: &str = include_str!("../scripts/biomed_builder.py");
const FLORA_BUILDER_PY: &str = include_str!("../scripts/flora_builder.py");
const GEONAMES_BUILDER_PY: &str = include_str!("../scripts/geonames_builder.py");
pub static WEB_HARITA_CORE_TAR_GZ: &[u8] = include_bytes!("../assets/web_harita_core.tar.gz");

pub fn ensure_web_harita_assets(usb_root: &Path) -> bool {
    if !usb_root.is_dir() {
        return false;
    }
    let web_dir = usb_root.join("02_HARITALAR_VE_POI/Web_Harita");
    let leaflet_ok = web_dir.join("leaflet/leaflet.js").is_file();
    let poi_ok = web_dir.join("poi_data/provinces.js").is_file();
    let html_ok = fs::read_to_string(web_dir.join("ACIL_HARITA_TR.html"))
        .map(|s| s.contains("\"use strict\";") && s.contains("autoConnectBackends()") && s.contains("id=\"btnResetWorld\""))
        .unwrap_or(false);
    if leaflet_ok && poi_ok && html_ok {
        return true;
    }
    if fs::create_dir_all(&web_dir).is_err() {
        return false;
    }
    let gz = flate2::read::GzDecoder::new(WEB_HARITA_CORE_TAR_GZ);
    let mut ar = tar::Archive::new(gz);
    if let Ok(entries) = ar.entries() {
        for ent in entries.flatten() {
            let Ok(rel) = ent.path().map(|p| p.to_path_buf()) else {
                continue;
            };
            let mut clean_rel = PathBuf::new();
            for comp in rel.components() {
                if let std::path::Component::Normal(s) = comp {
                    clean_rel.push(s);
                }
            }
            if clean_rel.as_os_str().is_empty() {
                continue;
            }
            let out = web_dir.join(&clean_rel);
            if ent.header().entry_type().is_dir() {
                let _ = fs::create_dir_all(&out);
            } else if ent.header().entry_type().is_file() {
                if let Some(par) = out.parent() {
                    let _ = fs::create_dir_all(par);
                }
                let mut ent = ent;
                let _ = ent.unpack(&out);
            }
        }
    }
    web_dir.join("leaflet/leaflet.js").is_file() && web_dir.join("poi_data/provinces.js").is_file()
}

pub fn collect_local_map_source_roots(exclude_root: Option<&Path>) -> Vec<PathBuf> {
    let excl_norm = exclude_root.map(normalize_path_cmp);
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut push_root = |p: PathBuf| {
        if !p.is_dir() {
            return;
        }
        let norm = normalize_path_cmp(&p);
        if excl_norm.as_deref() == Some(norm.as_str()) {
            return;
        }
        if seen.insert(norm) {
            out.push(p);
        }
    };

    if let Some(ov) = env::var_os("SIGINAK_MAP_SOURCE") {
        let p = PathBuf::from(ov);
        if !p.as_os_str().is_empty() {
            for anc in p.ancestors().take(3) {
                push_root(anc.to_path_buf());
            }
        }
    }
    if let Some(appimg) = env::var_os("APPIMAGE") {
        let p = PathBuf::from(appimg);
        if !p.as_os_str().is_empty() {
            for anc in p.ancestors().take(5) {
                push_root(anc.to_path_buf());
            }
        }
    }
    if let Ok(exe) = env::current_exe() {
        for anc in exe.ancestors().take(5) {
            push_root(anc.to_path_buf());
        }
    }
    if let Ok(cwd) = env::current_dir() {
        for anc in cwd.ancestors().take(4) {
            push_root(anc.to_path_buf());
        }
    }
    if let Some(m) = option_env!("CARGO_MANIFEST_DIR") {
        let mp = PathBuf::from(m);
        push_root(mp.clone());
        if let Some(p) = mp.parent() {
            push_root(p.to_path_buf());
        }
    }
    let saved = load_settings();
    if let Some(ref lp) = saved.last_usb_root {
        push_root(PathBuf::from(lp));
    }
    for hc in collect_home_archive_candidates() {
        push_root(hc);
    }
    let disks = Disks::new_with_refreshed_list();
    for d in disks.list() {
        let mp = d.mount_point();
        #[cfg(unix)]
        if mp == Path::new("/") {
            continue;
        }
        push_root(mp.to_path_buf());
    }
    out
}

pub fn find_local_map_data_file(filename: &str, exclude_root: Option<&Path>) -> Option<PathBuf> {
    if filename.is_empty() || filename.contains('/') || filename.contains('\\') || filename.contains("..") {
        return None;
    }
    for r in collect_local_map_source_roots(exclude_root) {
        let cands = [
            r.join("02_HARITALAR_VE_POI/Web_Harita/data").join(filename),
            r.join("02_HARITALAR_VE_POI/Web_Harita").join(filename),
        ];
        for c in cands {
            if let Ok(m) = fs::metadata(&c) {
                if m.is_file() && m.len() > 100_000 {
                    return Some(c);
                }
            }
        }
    }
    None
}

pub fn find_local_repo_web_harita() -> Option<PathBuf> {
    let roots = collect_local_map_source_roots(None);
    for r in &roots {
        let cand = r.join("02_HARITALAR_VE_POI/Web_Harita");
        if ["data/turkey_vector.pmtiles", "data/turkey_satellite.pmtiles", "data/turkey_routes.bin"]
            .iter()
            .any(|rel| fs::metadata(cand.join(rel)).map_or(false, |m| m.is_file() && m.len() > 100_000))
        {
            return Some(cand);
        }
    }
    for r in roots {
        let cand = r.join("02_HARITALAR_VE_POI/Web_Harita");
        if cand.join("leaflet/leaflet.js").is_file() {
            return Some(cand);
        }
    }
    None
}

pub fn find_file_named_recursive(dir: &Path, target_name: &str) -> Option<PathBuf> {
    if !dir.is_dir() {
        return None;
    }
    if let Ok(rd) = fs::read_dir(dir) {
        let mut subdirs = Vec::new();
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() {
                if let Some(n) = p.file_name().and_then(|s| s.to_str()) {
                    #[cfg(windows)]
                    let ok = n.eq_ignore_ascii_case(target_name);
                    #[cfg(not(windows))]
                    let ok = n == target_name;
                    if ok {
                        return Some(p);
                    }
                }
            } else if p.is_dir() {
                subdirs.push(p);
            }
        }
        for sd in subdirs {
            if let Some(found) = find_file_named_recursive(&sd, target_name) {
                return Some(found);
            }
        }
    }
    None
}

const BASLAT_LINUX_SH: &str = r#"#!/usr/bin/env bash
set -e
HERE="$(cd "$(dirname "$0")" && pwd)"
export SIGINAK_USB_ROOT="$HERE"
BIN="$HERE/SIGINAK_LINUX_PORTABLE"
if [ ! -f "$BIN" ]; then
  BIN="$(ls "$HERE"/SIGINAK_PORTAL*.AppImage 2>/dev/null | head -n1 || true)"
fi
if [ -z "$BIN" ] || [ ! -f "$BIN" ]; then
  echo "SIGINAK_LINUX_PORTABLE bulunamadi: $HERE"
  exit 1
fi
if [ -x "$BIN" ]; then
  exec "$BIN" "$@"
fi
# USB bellek noexec bagliysa gecici calisma klasorune kopyala
TMP_BIN="/tmp/SIGINAK_PORTAL_USB_RUN_$(id -u)"
cp -f "$BIN" "$TMP_BIN" && chmod +x "$TMP_BIN"
exec "$TMP_BIN" "$@"
"#;

const BASLAT_WINDOWS_BAT: &str = "\
@echo off\r\n\
chcp 65001 >nul\r\n\
cd /d \"%~dp0\"\r\n\
set \"SIGINAK_USB_ROOT=%~dp0\"\r\n\
echo ============================================================\r\n\
echo  SIGINAK PORTAL - Cevrimdisi Bilgi, Harita ve Yapay Zeka\r\n\
echo  USB Koku: %~dp0\r\n\
echo ============================================================\r\n\
if exist \"SIGINAK_WINDOWS.exe\" (\r\n\
  echo [*] SIGINAK_WINDOWS.exe baslatiliyor...\r\n\
  \"%~dp0SIGINAK_WINDOWS.exe\"\r\n\
  if errorlevel 1 (\r\n\
    echo.\r\n\
    echo [!] SIGINAK_WINDOWS.exe hata kodu ile kapandi: %ERRORLEVEL%\r\n\
    if exist \"%LOCALAPPDATA%\\SIGINAK_PORTAL\\boot.log\" (\r\n\
      echo --- Son Gunluk ---\r\n\
      type \"%LOCALAPPDATA%\\SIGINAK_PORTAL\\boot.log\"\r\n\
      echo ------------------\r\n\
    )\r\n\
    echo [*] Tarayici yedeği --headless ile deneniyor: http://127.0.0.1:8080/\r\n\
    start \"\" \"http://127.0.0.1:8080/\"\r\n\
    \"%~dp0SIGINAK_WINDOWS.exe\" --headless\r\n\
    pause\r\n\
  )\r\n\
) else if exist \"SIGINAK_WINDOWS_KURULUM.exe\" (\r\n\
  echo [!] Tasinabilir SIGINAK_WINDOWS.exe bulunamadi; kurulum sihirbazi baslatiliyor...\r\n\
  \"%~dp0SIGINAK_WINDOWS_KURULUM.exe\"\r\n\
) else (\r\n\
  echo [!] SIGINAK_WINDOWS.exe bulunamadi! Lutfen Windows ikilisini bu USB kokune kopyalayin.\r\n\
  pause\r\n\
)\r\n";

const BASLAT_WEB_TARAYICIDA_AC_SH: &str = r#"#!/usr/bin/env bash
set -e
HERE="$(cd "$(dirname "$0")" && pwd)"
export SIGINAK_USB_ROOT="$HERE"
BIN="$HERE/SIGINAK_LINUX_PORTABLE"
if [ ! -f "$BIN" ]; then
  BIN="$(ls "$HERE"/SIGINAK_PORTAL*.AppImage 2>/dev/null | head -n1 || true)"
fi
if [ -z "$BIN" ] || [ ! -f "$BIN" ]; then
  echo "SIGINAK_LINUX_PORTABLE bulunamadi: $HERE"
  exit 1
fi
if [ -x "$BIN" ]; then
  exec "$BIN" --web "$@"
fi
TMP_BIN="/tmp/SIGINAK_PORTAL_USB_RUN_$(id -u)"
cp -f "$BIN" "$TMP_BIN" && chmod +x "$TMP_BIN"
exec "$TMP_BIN" --web "$@"
"#;

const BASLAT_WEB_TARAYICIDA_AC_BAT: &str = "\
@echo off\r\n\
chcp 65001 >nul\r\n\
cd /d \"%~dp0\"\r\n\
set \"SIGINAK_USB_ROOT=%~dp0\"\r\n\
echo ============================================================\r\n\
echo  SIGINAK PORTAL - WEB TARAYICI MODU (Eski Sistemler / Hafif)\r\n\
echo  USB Koku: %~dp0\r\n\
echo ============================================================\r\n\
if exist \"SIGINAK_WINDOWS.exe\" (\r\n\
  echo [*] Web tarayicinizda http://127.0.0.1:8080/ aciliyor...\r\n\
  \"%~dp0SIGINAK_WINDOWS.exe\" --web\r\n\
  if errorlevel 1 (\r\n\
    echo [!] Cikis kodu: %ERRORLEVEL%. Headless tarayici modu deneniyor...\r\n\
    start \"\" \"http://127.0.0.1:8080/?web=1\"\r\n\
    \"%~dp0SIGINAK_WINDOWS.exe\" --headless\r\n\
    pause\r\n\
  )\r\n\
) else (\r\n\
  echo [!] SIGINAK_WINDOWS.exe bulunamadi! Lutfen Windows ikilisini USB kokune kopyalayin.\r\n\
  pause\r\n\
)\r\n";

const USB_LAUNCHER_README_TXT: &str = "\
SIĞINAK PORTAL — ACİL DURUM USB BAŞLATMA REHBERİ
=================================================
Bu USB bellek internet kesintisinde yeni ve eski bilgisayarlarda doğrudan çalışacak şekilde hazırlanmıştır:
- Windows PC (Uygulama Penceresi): SIGINAK_WINDOWS.exe veya BASLAT_WINDOWS.bat (Yalnız harita: ACIL_HARITA_WINDOWS.exe).
- Windows PC (Web Tarayıcı Modu / Eski PC): BASLAT_WEB_TARAYICIDA_AC.bat veya '--web' ile açıp Chrome/Edge/Firefox'tan tüm özellikleri kullanın.
- Windows PC (Kalıcı Kurulum + Güvenlik Duvarı Kuralı): SIGINAK_WINDOWS_KURULUM.exe dosyasına çift tıklayın.
- Linux PC  : SIGINAK_LINUX_PORTABLE veya 'bash BASLAT_LINUX.sh' (Web Tarayıcı Modu: 'bash BASLAT_WEB_TARAYICIDA_AC.sh').
- Tanılama Günlüğü (Windows): %LOCALAPPDATA%\\SIGINAK_PORTAL\\boot.log
";

#[derive(Clone, Serialize)]
pub struct LauncherSyncReport {
    pub ok: bool,
    pub updated: Vec<String>,
    pub skipped: Vec<String>,
    pub missing_sources: Vec<String>,
    pub has_linux_launcher: bool,
    pub has_windows_launcher: bool,
}

pub fn classify_fs_compat(fs_name: &str) -> &'static str {
    match fs_name.trim().to_ascii_lowercase().as_str() {
        "exfat" => "full",
        "ntfs" | "ntfs3" | "fuseblk" => "ntfs",
        "vfat" | "fat32" | "fat16" | "fat12" | "msdos" | "fat" => "fat32_4gb_limit",
        "ext4" | "ext3" | "ext2" | "btrfs" | "xfs" | "f2fs" | "zfs" => "linux_only",
        _ => "unknown",
    }
}

pub fn has_cross_platform_launchers(root: &Path) -> (bool, bool) {
    let has_lin = root.join("SIGINAK_LINUX_PORTABLE").is_file()
        || fs::read_dir(root)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .any(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                n.starts_with("SIGINAK_PORTAL") && n.ends_with(".AppImage") && e.path().is_file()
            });
    let has_win = root.join("SIGINAK_WINDOWS.exe").is_file();
    (has_lin, has_win)
}

pub fn provision_usb_launchers(usb_root: &Path) {
    let _ = provision_usb_launchers_inner(usb_root, false);
}

pub fn sync_cross_platform_launchers(usb_root: &Path) -> LauncherSyncReport {
    provision_usb_launchers_inner(usb_root, true)
}

fn provision_usb_launchers_inner(usb_root: &Path, force_overwrite: bool) -> LauncherSyncReport {
    let mut updated = Vec::new();
    let mut skipped = Vec::new();
    let mut missing_sources = Vec::new();
    if !usb_root.is_dir() {
        return LauncherSyncReport {
            ok: false,
            updated,
            skipped,
            missing_sources,
            has_linux_launcher: false,
            has_windows_launcher: false,
        };
    }
    let write_if_diff = |rel: &str, content: &[u8], exec_bit: bool, upd: &mut Vec<String>| {
        let dst = usb_root.join(rel);
        if fs::read(&dst).ok().as_deref() != Some(content) {
            if fs::write(&dst, content).is_ok() {
                if exec_bit {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let _ = fs::set_permissions(&dst, fs::Permissions::from_mode(0o755));
                    }
                }
                upd.push(rel.to_string());
            }
        }
    };
    write_if_diff("BASLAT_LINUX.sh", BASLAT_LINUX_SH.as_bytes(), true, &mut updated);
    write_if_diff("BASLAT_WINDOWS.bat", BASLAT_WINDOWS_BAT.as_bytes(), false, &mut updated);
    write_if_diff("BASLAT_WEB_TARAYICIDA_AC.sh", BASLAT_WEB_TARAYICIDA_AC_SH.as_bytes(), true, &mut updated);
    write_if_diff("BASLAT_WEB_TARAYICIDA_AC.bat", BASLAT_WEB_TARAYICIDA_AC_BAT.as_bytes(), false, &mut updated);
    write_if_diff("BENI_OKU_BASLAT.txt", USB_LAUNCHER_README_TXT.as_bytes(), false, &mut updated);

    // Copy real companion Linux & Windows portable launchers onto USB root when available locally.
    // Skipped during unit tests / root filesystem targets to avoid large copies into /tmp or /.
    if cfg!(test) {
        let (has_lin, has_win) = has_cross_platform_launchers(usb_root);
        return LauncherSyncReport {
            ok: true,
            updated,
            skipped,
            missing_sources,
            has_linux_launcher: has_lin,
            has_windows_launcher: has_win,
        };
    }
    if usb_root.join("siginak-app/Cargo.toml").is_file() || usb_root.join(".git").exists() {
        let (has_lin, has_win) = has_cross_platform_launchers(usb_root);
        return LauncherSyncReport {
            ok: true,
            updated,
            skipped,
            missing_sources,
            has_linux_launcher: has_lin,
            has_windows_launcher: has_win,
        };
    }
    let canon_dst_root = fs::canonicalize(usb_root).unwrap_or_else(|_| usb_root.to_path_buf());
    let dst_s = canon_dst_root.to_string_lossy();
    if dst_s == "/" || dst_s == "/home" || dst_s == "/tmp" || dst_s.starts_with("/tmp/") {
        let (has_lin, has_win) = has_cross_platform_launchers(usb_root);
        return LauncherSyncReport {
            ok: true,
            updated,
            skipped,
            missing_sources,
            has_linux_launcher: has_lin,
            has_windows_launcher: has_win,
        };
    }

    let mut search_dirs: Vec<PathBuf> = Vec::new();
    if let Ok(appimg) = env::var("APPIMAGE") {
        let pb = PathBuf::from(appimg);
        if let Some(par) = pb.parent() {
            search_dirs.push(par.to_path_buf());
        }
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(par) = exe.parent() {
            search_dirs.push(par.to_path_buf());
            if let Some(gp) = par.parent().and_then(|p| p.parent()) {
                search_dirs.push(gp.join("dist"));
            }
        }
    }
    if let Ok(cwd) = env::current_dir() {
        search_dirs.push(cwd.clone());
        search_dirs.push(cwd.join("dist"));
    }

    let disks = Disks::new_with_refreshed_list();
    let (_, mut free_gb) = find_disk_space_for_path(&disks, usb_root);
    let targets: [(&str, &[&str], bool); 5] = [
        ("SIGINAK_LINUX_PORTABLE", &["SIGINAK_LINUX_PORTABLE"], true),
        ("SIGINAK_WINDOWS.exe", &["SIGINAK_WINDOWS.exe"], false),
        ("ACIL_HARITA_LINUX_PORTABLE", &["ACIL_HARITA_LINUX_PORTABLE"], true),
        ("ACIL_HARITA_WINDOWS.exe", &["ACIL_HARITA_WINDOWS.exe"], false),
        ("SIGINAK_WINDOWS_KURULUM.exe", &["SIGINAK_PORTAL-2.0.0-win64-setup.exe", "SIGINAK_WINDOWS_KURULUM.exe"], false),
    ];

    for (dst_name, cand_names, exec_bit) in targets {
        let dst = usb_root.join(dst_name);
        let mut src_found: Option<PathBuf> = None;
        'outer: for dir in &search_dirs {
            for cname in cand_names {
                let c = dir.join(cname);
                if c.is_file() && fs::metadata(&c).map(|m| m.len()).unwrap_or(0) > 1_000_000 {
                    src_found = Some(c);
                    break 'outer;
                }
            }
        }
        if src_found.is_none() && dst_name == "SIGINAK_LINUX_PORTABLE" {
            if let Ok(appimg) = env::var("APPIMAGE") {
                let pb = PathBuf::from(appimg);
                if pb.is_file() && fs::metadata(&pb).map(|m| m.len()).unwrap_or(0) > 1_000_000 {
                    src_found = Some(pb);
                }
            }
        }
        let Some(src) = src_found else {
            missing_sources.push(dst_name.to_string());
            continue;
        };
        let canon_src = fs::canonicalize(&src).unwrap_or_else(|_| src.clone());
        let canon_dst = fs::canonicalize(&dst).unwrap_or_else(|_| dst.clone());
        if canon_src == canon_dst {
            skipped.push(dst_name.to_string());
            continue;
        }
        let src_meta = fs::metadata(&src).ok();
        let dst_meta = fs::metadata(&dst).ok();
        let src_len = src_meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let dst_len = dst_meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let src_mtime = src_meta.and_then(|m| m.modified().ok());
        let dst_mtime = dst_meta.and_then(|m| m.modified().ok());
        let src_newer = match (src_mtime, dst_mtime) {
            (Some(sm), Some(dm)) => sm > dm,
            _ => false,
        };
        if src_len == 0 || (dst.is_file() && dst_len == src_len && !force_overwrite && !src_newer) {
            skipped.push(dst_name.to_string());
            continue;
        }
        if free_gb > 0.0 && !dst.is_file() && (src_len as f64 / 1_073_741_824.0) + 0.15 > free_gb {
            skipped.push(dst_name.to_string());
            continue;
        }
        let tmp_dst = usb_root.join(format!(".{dst_name}.tmp"));
        if fs::copy(&src, &tmp_dst).is_ok() {
            let _ = fs::rename(&tmp_dst, &dst);
            if !dst.is_file() {
                free_gb = (free_gb - (src_len as f64 / 1_073_741_824.0)).max(0.0);
            }
            if exec_bit {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = fs::set_permissions(&dst, fs::Permissions::from_mode(0o755));
                }
            }
            updated.push(dst_name.to_string());
        } else {
            let _ = fs::remove_file(&tmp_dst);
        }
    }
    let (has_lin, has_win) = has_cross_platform_launchers(usb_root);
    LauncherSyncReport {
        ok: true,
        updated,
        skipped,
        missing_sources,
        has_linux_launcher: has_lin,
        has_windows_launcher: has_win,
    }
}

pub fn ensure_runtime_scripts(usb_root: &Path) {
    if !usb_root.is_dir() {
        return;
    }
    let pairs: [(&str, &str); 6] = [
        ("05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/ceviri_sunucu.py", CEVIRI_SUNUCU_PY),
        ("04_YAPAY_ZEKA_USB/RAG_Dokumanlar/usb_rag.py", USB_RAG_PY),
        ("05_TARAYICI_VE_CEVIRI/OCR_Tesseract/ocr_worker.py", OCR_WORKER_PY),
        ("04_YAPAY_ZEKA_USB/BioMed_ONNX/biomed_builder.py", BIOMED_BUILDER_PY),
        ("04_YAPAY_ZEKA_USB/BioMed_ONNX/flora_builder.py", FLORA_BUILDER_PY),
        ("04_YAPAY_ZEKA_USB/BioMed_ONNX/geonames_builder.py", GEONAMES_BUILDER_PY),
    ];
    for (rel, body) in pairs {
        let dst = usb_root.join(rel);
        let needs = fs::read(&dst).ok().as_deref() != Some(body.as_bytes());
        if needs {
            if let Some(par) = dst.parent() {
                let _ = fs::create_dir_all(par);
            }
            let _ = fs::write(&dst, body.as_bytes());
        }
    }
    provision_usb_launchers(usb_root);
}

#[derive(Clone, Serialize, Deserialize)]
pub struct LocalModelInfo {
    pub filename: String,
    pub size_gb: f64,
    pub is_embedding: bool,
    pub recommended_layers: u32,
    pub recommended_ctx: u32,
}

fn default_rpc_mode() -> String {
    "disabled".into()
}

fn default_rpc_port() -> u16 {
    5551
}

#[derive(Clone, Serialize, Deserialize)]
pub struct AiConfig {
    pub model: String,
    pub gpu_layers: u32,
    pub context_size: u32,
    pub threads: u32,
    pub mode: String, // "vulkan" | "cuda" | "cpu"
    pub use_bge_m3: bool,
    #[serde(default = "default_rpc_mode")]
    pub rpc_mode: String, // "disabled" | "connect" | "host"
    #[serde(default = "default_rpc_port")]
    pub rpc_port: u16,
    #[serde(default)]
    pub rpc_targets: String, // comma-separated "ip:port" peers
}

pub fn normalize_rpc_mode(raw: &str) -> Result<String, String> {
    let m = raw.trim().to_ascii_lowercase();
    match m.as_str() {
        "" | "disabled" => Ok("disabled".into()),
        "connect" | "host" => Ok(m),
        _ => Err(format!("Geçersiz RPC modu: {raw} (disabled|connect|host beklenir).")),
    }
}

pub fn sanitize_rpc_targets(raw: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for item in raw.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if item.starts_with('-') || item.contains("://") || item.contains('/') || item.contains('\\') || item.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(format!("Geçersiz RPC hedefi: {item}"));
        }
        let Some((host_raw, port_raw)) = item.rsplit_once(':') else {
            return Err(format!("RPC hedefinde port eksik (ip:port beklenir): {item}"));
        };
        let port: u16 = port_raw.parse().map_err(|_| format!("Geçersiz RPC portu: {port_raw}"))?;
        if port == 0 {
            return Err(format!("RPC portu 1–65535 arası olmalıdır: {item}"));
        }
        let host_clean = host_raw.trim_start_matches('[').trim_end_matches(']');
        let valid_ip = host_clean.parse::<std::net::IpAddr>().is_ok();
        let valid_host = !host_clean.is_empty()
            && host_clean.len() <= 128
            && !host_clean.starts_with('-')
            && !host_clean.starts_with('.')
            && host_clean.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_');
        if !valid_ip && !valid_host {
            return Err(format!("Geçersiz RPC sunucu adresi: {host_raw}"));
        }
        let canon = item.to_string();
        if !out.contains(&canon) {
            out.push(canon);
        }
        if out.len() > 8 {
            return Err("En fazla 8 adet uzak RPC düğümü bağlanabilir.".into());
        }
    }
    Ok(out)
}

#[derive(Clone, Serialize)]
pub struct ServiceStates {
    pub kiwix: bool,
    pub argos: bool,
    pub rag: bool,
    pub ai: bool,
    pub ai_ready: bool,
    pub ai_log_tail: String,
    pub active_ai_model: Option<String>,
    pub has_mmproj: bool,
    pub active_mmproj_file: Option<String>,
    pub has_whisper: bool,
    pub active_whisper_file: Option<String>,
    pub has_tts: bool,
    pub active_tts_voices: Vec<String>,
    pub rpc_mode: String,
    pub rpc_port: u16,
    pub rpc_targets: Vec<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub lang: String,            // "tr" | "en"
    pub window_mode: String,     // "frameless" | "system"
    pub last_usb_root: Option<String>,
    #[serde(default = "default_true")]
    pub auto_start_workers: bool,
    #[serde(default = "default_true")]
    pub auto_start_ai: bool,
    #[serde(default = "default_true")]
    pub auto_repair_runtimes: bool,
    #[serde(default)]
    pub extra_archive_roots: Vec<String>,
    #[serde(default = "default_eco_mode")]
    pub eco_mode: String,
    #[serde(default = "default_eco_threshold")]
    pub eco_battery_threshold: u8,
    #[serde(default = "default_hotspot_ssid")]
    pub hotspot_ssid: String,
    #[serde(default = "default_hotspot_password")]
    pub hotspot_password: String,
    #[serde(default = "default_a11y_font_scale")]
    pub a11y_font_scale: String, // "normal" | "large" | "xlarge"
    #[serde(default)]
    pub a11y_high_contrast: bool,
    #[serde(default)]
    pub a11y_tts_assist: bool,
    #[serde(default)]
    pub kiosk_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kiosk_pin_hash: Option<String>,
    pub ai_config: AiConfig,
}

fn default_a11y_font_scale() -> String {
    "normal".into()
}

pub fn hash_kiosk_pin(pin: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(b"siginak_kiosk_pin_v1:");
    h.update(pin.trim().as_bytes());
    hex::encode(h.finalize())
}

fn default_eco_mode() -> String {
    "auto".into()
}

fn default_eco_threshold() -> u8 {
    25
}

fn default_hotspot_ssid() -> String {
    "SIGINAK-PORTAL".into()
}

fn default_hotspot_password() -> String {
    crate::hotspot::default_hotspot_password()
}

impl Default for AppSettings {
    fn default() -> Self {
        let cores = std::thread::available_parallelism()
            .map(|n| n.get().clamp(2, 16) as u32)
            .unwrap_or(8);
        let hw = detect_hardware_summary();
        Self {
            lang: "tr".into(),
            window_mode: "frameless".into(),
            last_usb_root: None,
            auto_start_workers: true,
            auto_start_ai: true,
            auto_repair_runtimes: true,
            extra_archive_roots: Vec::new(),
            eco_mode: default_eco_mode(),
            eco_battery_threshold: default_eco_threshold(),
            hotspot_ssid: default_hotspot_ssid(),
            hotspot_password: default_hotspot_password(),
            a11y_font_scale: default_a11y_font_scale(),
            a11y_high_contrast: false,
            a11y_tts_assist: false,
            kiosk_enabled: false,
            kiosk_pin_hash: None,
            ai_config: AiConfig {
                model: "Huihui-Qwen3.5-4B-abliterated.Q4_K_M.gguf".into(),
                gpu_layers: hw.recommended_layers,
                context_size: 4096,
                threads: cores,
                mode: hw.recommended_mode.clone(),
                use_bge_m3: true,
                rpc_mode: default_rpc_mode(),
                rpc_port: default_rpc_port(),
                rpc_targets: String::new(),
            },
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct DiskMarker {
    pub magic: String,
    pub version: String,
    pub label: String,
    pub created_at: u64,
    #[serde(default)]
    pub active_kit_tier: Option<String>,
    #[serde(default)]
    pub active_kit_lang: Option<String>,
    #[serde(default)]
    pub kit_completed: bool,
    #[serde(default)]
    pub kit_completed_at: Option<u64>,
    #[serde(default)]
    pub runtimes_ready: bool,
    #[serde(default)]
    pub installed_count: usize,
    #[serde(default)]
    pub installed_ids: Vec<String>,
    #[serde(default)]
    pub manifest_sha256: Option<String>,
    #[serde(default)]
    pub repaired_at: Option<u64>,
}

pub fn compute_disk_manifest_sha256(m: &DiskMarker) -> String {
    use sha2::{Digest, Sha256};
    let mut ids = m.installed_ids.clone();
    ids.sort();
    ids.dedup();
    let payload = format!(
        "{}|{}|{}|{}|{}",
        m.magic,
        m.version,
        m.active_kit_tier.as_deref().unwrap_or(""),
        m.active_kit_lang.as_deref().unwrap_or(""),
        ids.join(",")
    );
    hex::encode(Sha256::digest(payload.as_bytes()))
}

#[derive(Clone, Serialize)]
pub struct DriveInfo {
    pub path: String,
    pub label: String,
    pub fs: String,
    pub win_compat: String,
    pub has_linux_launcher: bool,
    pub has_windows_launcher: bool,
    pub total_gb: f64,
    pub free_gb: f64,
    pub removable: bool,
    pub has_marker: bool,
    pub has_data: bool,
    pub is_active: bool,
}

#[derive(Clone, Serialize)]
pub struct SystemSnapshot {
    pub usb_root: String,
    pub usb_found: bool,
    pub marker_present: bool,
    pub temp_dir: String,
    pub lan_ip: String,
    pub lan_enabled: bool,
    pub http_port: u16,
    pub https_port: u16,
    pub lang: String,
    pub window_mode: String,
    pub auto_start_workers: bool,
    pub auto_start_ai: bool,
    pub auto_repair_runtimes: bool,
    #[serde(default)]
    pub extra_archive_roots: Vec<String>,
    #[serde(default = "default_a11y_font_scale")]
    pub a11y_font_scale: String,
    #[serde(default)]
    pub a11y_high_contrast: bool,
    #[serde(default)]
    pub a11y_tts_assist: bool,
    #[serde(default)]
    pub kiosk_enabled: bool,
    #[serde(default)]
    pub kiosk_has_pin: bool,
    pub total_ram_gb: f64,
    pub free_ram_gb: f64,
    pub cpu_threads: usize,
    pub disk_total_gb: f64,
    pub disk_free_gb: f64,
    pub zim_count: usize,
    pub pdf_count: usize,
    pub has_vector_pmtiles: bool,
    pub has_sat_pmtiles: bool,
    pub has_route_graph: bool,
    pub has_argos: bool,
    pub runtime: crate::catalog::RuntimeHealth,
    pub models: Vec<LocalModelInfo>,
    pub apks: Vec<String>,
    pub personal_vault_files: usize,
    pub services: ServiceStates,
    pub ai_config: AiConfig,
    pub hardware: HardwareSummary,
    pub power: PowerStatus,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct PowerStatus {
    pub has_battery: bool,
    pub on_ac: bool,
    pub battery_pct: Option<u8>,
    pub eco_mode: String,
    pub eco_active: bool,
    pub eco_threshold_pct: u8,
    pub simulated: bool,
    pub paused_services: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct HardwareSummary {
    pub gpu_name: String,
    pub vram_mb: u64,
    pub has_vulkan: bool,
    pub has_cuda: bool,
    pub recommended_mode: String,
    pub recommended_layers: u32,
    #[serde(default)]
    pub arch: String,
    #[serde(default)]
    pub low_power_sbc: bool,
}

pub fn host_arch_slug() -> &'static str {
    std::env::consts::ARCH
}

pub fn is_low_power_sbc(arch: &str, total_ram_gb: f64) -> bool {
    let al = arch.to_ascii_lowercase();
    al.contains("aarch64") || al.contains("arm") || total_ram_gb <= 4.5
}

#[derive(Clone, Debug)]
pub struct KiwixManageJob {
    pub usb_root: PathBuf,
    pub temp_dir: PathBuf,
    pub manage_bin: PathBuf,
    pub zims: Vec<PathBuf>,
}

pub struct Supervisor {
    pub usb_root: PathBuf,
    pub temp_dir: PathBuf,
    kiwix: Option<Child>,
    argos: Option<Child>,
    rag: Option<Child>,
    ai: Option<Child>,
    pub active_ai_model: Option<String>,
    pub active_mmproj_file: Option<String>,
    pub active_whisper_file: Option<String>,
    pub active_tts_file: Option<String>,
    pub ai_config: AiConfig,
    pub settings: AppSettings,
    pub disabled_zims: HashSet<String>,
    pub cached_scan: Option<CachedScan>,
    pub pending_kiwix_manage: Option<KiwixManageJob>,
    pub runtime_eco_active: bool,
    #[cfg(windows)]
    _win_job: WinJobHandle,
}

#[derive(Clone)]
pub struct CachedScan {
    pub at: Instant,
    pub zim_count: usize,
    pub pdf_count: usize,
    pub models: Vec<LocalModelInfo>,
    pub apks: Vec<String>,
    pub personal_vault_files: usize,
    pub runtime: crate::catalog::RuntimeHealth,
}

#[derive(Clone, Default)]
pub struct HostDiskMetrics {
    pub total_ram_gb: f64,
    pub free_ram_gb: f64,
    pub cpu_threads: usize,
    pub disk_total_gb: f64,
    pub disk_free_gb: f64,
}

#[cfg(target_os = "windows")]
static ACTIVE_JOB_RAW: AtomicIsize = AtomicIsize::new(0);
#[cfg(not(target_os = "windows"))]
static _KEEP_ATOMIC_IMPORT: AtomicIsize = AtomicIsize::new(0);

fn child_pid_registry() -> &'static StdMutex<HashSet<u32>> {
    static REG: OnceLock<StdMutex<HashSet<u32>>> = OnceLock::new();
    REG.get_or_init(|| StdMutex::new(HashSet::new()))
}

pub(crate) fn register_child_pid(pid: u32) {
    if pid > 0 {
        if let Ok(mut g) = child_pid_registry().lock() {
            g.insert(pid);
        }
    }
}

pub(crate) fn unregister_child_pid(pid: u32) {
    if pid > 0 {
        if let Ok(mut g) = child_pid_registry().lock() {
            g.remove(&pid);
        }
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn assign_raw_handle_to_active_job(raw_h: *mut std::ffi::c_void) {
    unsafe {
        let raw_job = ACTIVE_JOB_RAW.load(std::sync::atomic::Ordering::Acquire);
        if raw_job != 0 && !raw_h.is_null() {
            windows_sys::Win32::System::JobObjects::AssignProcessToJobObject(
                raw_job as windows_sys::Win32::Foundation::HANDLE,
                raw_h as windows_sys::Win32::Foundation::HANDLE,
            );
        }
    }
}

pub fn detect_hardware_summary() -> HardwareSummary {
    static HW: OnceLock<HardwareSummary> = OnceLock::new();
    HW.get_or_init(|| {
        let mut gpu_name = String::new();
        let mut vram_mb = 0u64;
        let mut has_cuda = false;
        let mut has_vulkan = false;

        if let Ok(out) = std::process::Command::new("nvidia-smi")
            .args(["--query-gpu=name,memory.total", "--format=csv,noheader,nounits"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
        {
            if out.status.success() {
                let txt = String::from_utf8_lossy(&out.stdout);
                if let Some(first) = txt.lines().next() {
                    if let Some((nm, mem)) = first.split_once(',') {
                        gpu_name = nm.trim().to_string();
                        vram_mb = mem.trim().parse::<u64>().unwrap_or(0);
                        has_cuda = true;
                        has_vulkan = true;
                    }
                }
            }
        }

        #[cfg(not(windows))]
        if gpu_name.is_empty() {
            if let Ok(rd) = fs::read_dir("/sys/class/drm") {
                for ent in rd.flatten() {
                    let vpath = ent.path().join("device/vendor");
                    if let Ok(v) = fs::read_to_string(&vpath) {
                        let vt = v.trim();
                        if vt == "0x1002" {
                            gpu_name = "AMD Radeon GPU".into();
                            has_vulkan = true;
                            break;
                        } else if vt == "0x8086" {
                            gpu_name = "Intel Graphics".into();
                            has_vulkan = true;
                        } else if vt == "0x10de" {
                            gpu_name = "NVIDIA GPU".into();
                            has_cuda = true;
                            has_vulkan = true;
                            break;
                        }
                    }
                }
            }
            if !has_vulkan {
                has_vulkan = Path::new("/usr/lib/libvulkan.so.1").is_file()
                    || Path::new("/usr/lib/x86_64-linux-gnu/libvulkan.so.1").is_file()
                    || Path::new("/usr/lib/aarch64-linux-gnu/libvulkan.so.1").is_file()
                    || Path::new("/usr/lib64/libvulkan.so.1").is_file();
            }
            if gpu_name.is_empty() {
                if let Ok(model) = fs::read_to_string("/proc/device-tree/model") {
                    let clean = model.trim_end_matches('\0').trim();
                    if !clean.is_empty() {
                        gpu_name = clean.to_string();
                    }
                }
            }
        }

        #[cfg(windows)]
        {
            if !has_vulkan {
                has_vulkan = Path::new("C:\\Windows\\System32\\vulkan-1.dll").is_file();
                if has_vulkan && gpu_name.is_empty() {
                    gpu_name = "Vulkan GPU".into();
                }
            }
        }

        let arch = host_arch_slug().to_string();
        let mut sys_ram = sysinfo::System::new();
        sys_ram.refresh_memory();
        let total_ram_gb = sys_ram.total_memory() as f64 / 1_073_741_824.0;
        let low_power_sbc = is_low_power_sbc(&arch, total_ram_gb);

        let (recommended_mode, recommended_layers) = if has_cuda && vram_mb >= 3500 {
            ("vulkan".into(), 28)
        } else if has_vulkan && !low_power_sbc && (!gpu_name.contains("Intel") || vram_mb >= 3000) {
            ("vulkan".into(), 28)
        } else {
            ("cpu".into(), 0)
        };

        HardwareSummary {
            gpu_name: if gpu_name.is_empty() { "CPU Only / Entegre".into() } else { gpu_name },
            vram_mb,
            has_vulkan,
            has_cuda,
            recommended_mode,
            recommended_layers,
            arch,
            low_power_sbc,
        }
    })
    .clone()
}

/// Immediately terminates all child processes without acquiring tokio locks so GUI close never stalls.
pub fn emergency_kill_all_sync() {
    #[cfg(target_os = "windows")]
    unsafe {
        let raw = ACTIVE_JOB_RAW.load(std::sync::atomic::Ordering::Acquire);
        if raw != 0 {
            let _ = windows_sys::Win32::System::JobObjects::TerminateJobObject(
                raw as windows_sys::Win32::Foundation::HANDLE,
                1,
            );
        }
    }
    #[cfg(not(target_os = "windows"))]
    if let Ok(mut g) = child_pid_registry().lock() {
        for pid in g.drain() {
            unsafe {
                // Tüm süreç grubuna SIGKILL (teke tek ihtiyaç yok, grup kill yeterlidir)
                libc::kill(-(pid as i32), libc::SIGKILL);
            }
        }
    }
    #[cfg(target_os = "windows")]
    if let Ok(mut g) = child_pid_registry().lock() {
        g.clear();
    }
}

pub fn normalize_path_cmp(p: &Path) -> String {
    let raw = p.to_string_lossy();
    let stripped = raw.trim_start_matches("\\\\?\\").trim_end_matches(['\\', '/']);
    #[cfg(windows)]
    {
        let normalized = stripped.replace('/', "\\").to_ascii_lowercase();
        if normalized.is_empty() && (raw.starts_with('/') || raw.starts_with('\\')) {
            "\\".into()
        } else if normalized.len() == 2 && normalized.ends_with(':') {
            format!("{normalized}\\")
        } else {
            normalized
        }
    }
    #[cfg(not(windows))]
    {
        if stripped.is_empty() && raw.starts_with('/') { "/".into() } else { stripped.to_string() }
    }
}

#[cfg(windows)]
fn win_get_disk_space(target: &Path) -> Option<(u64, u64)> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let mut probe = target.to_path_buf();
    while !probe.exists() {
        if let Some(p) = probe.parent() {
            probe = p.to_path_buf();
        } else {
            break;
        }
    }
    let clean = probe.to_string_lossy();
    let trimmed = clean.trim_start_matches("\\\\?\\");
    let wide: Vec<u16> = std::ffi::OsStr::new(trimmed)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut avail_caller: u64 = 0;
    let mut total_bytes: u64 = 0;
    let mut total_free: u64 = 0;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut avail_caller,
            &mut total_bytes,
            &mut total_free,
        )
    };
    if ok != 0 && total_bytes > 0 {
        Some((total_bytes, avail_caller))
    } else {
        None
    }
}

fn find_disk_space_for_path(disks: &Disks, target: &Path) -> (f64, f64) {
    #[cfg(windows)]
    if let Some((tot, avail)) = win_get_disk_space(target) {
        return ((tot as f64) / 1_073_741_824.0, (avail as f64) / 1_073_741_824.0);
    }
    let mut probe = target.to_path_buf();
    while !probe.exists() {
        if let Some(par) = probe.parent() {
            probe = par.to_path_buf();
        } else {
            break;
        }
    }
    let probe_canon = fs::canonicalize(&probe).unwrap_or(probe);
    let probe_norm = normalize_path_cmp(&probe_canon);
    let (mut total_gb, mut free_gb) = (0.0, 0.0);
    let mut best_len = 0usize;

    for d in disks.list() {
        let mp_canon = fs::canonicalize(d.mount_point()).unwrap_or_else(|_| d.mount_point().to_path_buf());
        let mp_norm = normalize_path_cmp(&mp_canon);
        let matches = probe_norm == mp_norm
            || (mp_norm.ends_with(['/', '\\']) && probe_norm.starts_with(&mp_norm))
            || probe_norm.starts_with(&format!("{}/", mp_norm))
            || probe_norm.starts_with(&format!("{}\\", mp_norm));
        if matches && mp_norm.len() >= best_len {
            best_len = mp_norm.len();
            total_gb = (d.total_space() as f64) / 1_073_741_824.0;
            free_gb = (d.available_space() as f64) / 1_073_741_824.0;
        }
    }

    // Fallback on Windows: match drive letter prefix "e:" even if mount point formatting differs
    #[cfg(windows)]
    if best_len == 0 && probe_norm.len() >= 2 && probe_norm.as_bytes()[1] == b':' {
        let drv = &probe_norm[..2];
        for d in disks.list() {
            let mp_norm = normalize_path_cmp(d.mount_point());
            if mp_norm.starts_with(drv) {
                total_gb = (d.total_space() as f64) / 1_073_741_824.0;
                free_gb = (d.available_space() as f64) / 1_073_741_824.0;
                break;
            }
        }
    }
    (total_gb, free_gb)
}

#[cfg(windows)]
fn win_volume_info(root: &Path) -> (String, String, bool) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetVolumeInformationW};
    let clean = root.to_string_lossy();
    let trimmed = clean.trim_start_matches("\\\\?\\");
    let root_str = if trimmed.len() >= 2 && trimmed.as_bytes()[1] == b':' {
        format!("{}\\", &trimmed[..2])
    } else if trimmed.ends_with('\\') {
        trimmed.to_string()
    } else {
        format!("{trimmed}\\")
    };
    let wide: Vec<u16> = std::ffi::OsStr::new(&root_str)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let dtype = unsafe { GetDriveTypeW(wide.as_ptr()) };
    let removable = dtype == 2; // DRIVE_REMOVABLE
    let mut vol_buf = [0u16; 260];
    let mut fs_buf = [0u16; 64];
    let mut serial = 0u32;
    let mut max_comp = 0u32;
    let mut flags = 0u32;
    let ok = unsafe {
        GetVolumeInformationW(
            wide.as_ptr(),
            vol_buf.as_mut_ptr(),
            vol_buf.len() as u32,
            &mut serial,
            &mut max_comp,
            &mut flags,
            fs_buf.as_mut_ptr(),
            fs_buf.len() as u32,
        )
    };
    if ok != 0 {
        let v_len = vol_buf.iter().position(|&c| c == 0).unwrap_or(0);
        let f_len = fs_buf.iter().position(|&c| c == 0).unwrap_or(0);
        let vol_name = String::from_utf16_lossy(&vol_buf[..v_len]).trim().to_string();
        let fs_name = String::from_utf16_lossy(&fs_buf[..f_len]).trim().to_string();
        (vol_name, fs_name, removable)
    } else {
        (String::new(), String::new(), removable)
    }
}

pub fn detect_fs_for_path(disks: &Disks, target: &Path) -> String {
    let mut probe = target.to_path_buf();
    while !probe.exists() {
        if let Some(par) = probe.parent() {
            probe = par.to_path_buf();
        } else {
            break;
        }
    }
    let probe_canon = fs::canonicalize(&probe).unwrap_or(probe);
    let probe_norm = normalize_path_cmp(&probe_canon);
    let mut best_len = 0usize;
    let mut best_fs = String::new();
    for d in disks.list() {
        let mp_canon = fs::canonicalize(d.mount_point()).unwrap_or_else(|_| d.mount_point().to_path_buf());
        let mp_norm = normalize_path_cmp(&mp_canon);
        let matches = probe_norm == mp_norm
            || (mp_norm.ends_with(['/', '\\']) && probe_norm.starts_with(&mp_norm))
            || probe_norm.starts_with(&format!("{}/", mp_norm))
            || probe_norm.starts_with(&format!("{}\\", mp_norm));
        if matches && mp_norm.len() >= best_len {
            best_len = mp_norm.len();
            best_fs = d.file_system().to_string_lossy().to_string();
        }
    }
    #[cfg(windows)]
    if best_fs.is_empty() {
        let (_, fs_win, _) = win_volume_info(&probe_canon);
        if !fs_win.is_empty() {
            best_fs = fs_win;
        }
    }
    best_fs
}

pub fn query_host_and_disk_metrics(usb_root: &Path) -> HostDiskMetrics {
    let mut sys = System::new();
    sys.refresh_memory();
    let total_ram_gb = (sys.total_memory() as f64) / 1_073_741_824.0;
    let free_ram_gb = (sys.available_memory() as f64) / 1_073_741_824.0;
    let cpu_threads = std::thread::available_parallelism().map(|p| p.get()).unwrap_or(4);
    let disks = Disks::new_with_refreshed_list();
    let (disk_total_gb, disk_free_gb) = find_disk_space_for_path(&disks, usb_root);
    HostDiskMetrics { total_ram_gb, free_ram_gb, cpu_threads, disk_total_gb, disk_free_gb }
}

pub fn resolve_search_roots(primary: &Path, extras: &[String]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let p_norm = normalize_path_cmp(primary);
    seen.insert(p_norm);
    out.push(primary.to_path_buf());
    for raw in extras {
        let trimmed = raw.trim();
        if trimmed.is_empty() { continue; }
        let pb = PathBuf::from(trimmed);
        if pb.is_dir() && seen.insert(normalize_path_cmp(&pb)) {
            out.push(pb);
        }
    }
    out
}

pub fn sanitize_extra_archive_roots(roots: Vec<String>, create_missing: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for raw in roots {
        let t = raw.trim();
        if t.is_empty() { continue; }
        let pb = PathBuf::from(t);
        if create_missing && !pb.exists() {
            let _ = fs::create_dir_all(&pb);
        }
        if !pb.is_dir() { continue; }
        let canon = fs::canonicalize(&pb).unwrap_or(pb.clone());
        let key = normalize_path_cmp(&canon);
        if seen.insert(key) {
            for sub in [
                "01_KIWIX_ZIM_ARSIVI",
                "02_HARITALAR_VE_POI/Web_Harita/data",
                "03_PDF_KITAP_KUTUPHANESI",
                "04_YAPAY_ZEKA_USB/Models_GGUF",
                "09_OZEL_ARSIV/Siteler",
            ] {
                let _ = fs::create_dir_all(pb.join(sub));
            }
            out.push(pb.to_string_lossy().to_string());
        }
    }
    out
}

pub fn build_scan_cache(usb_root: &Path) -> CachedScan {
    build_scan_cache_multi(usb_root, &[])
}

pub fn build_scan_cache_multi(usb_root: &Path, extra_roots: &[String]) -> CachedScan {
    let roots = resolve_search_roots(usb_root, extra_roots);
    let mut zims = Vec::new();
    let mut seen_zims = HashSet::new();
    let mut pdfs = Vec::new();
    let mut models = Vec::new();
    let mut seen_models = HashSet::new();
    let mut apks = Vec::new();
    let mut seen_apks = HashSet::new();

    for r in &roots {
        let mut r_zims = Vec::new();
        collect_files_ext(&r.join("01_KIWIX_ZIM_ARSIVI"), "zim", &mut r_zims);
        collect_files_ext(&r.join("02_HARITALAR_VE_POI/Kiwix_Maps"), "zim", &mut r_zims);
        for z in r_zims {
            let key = z.file_name().and_then(|s| s.to_str()).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
            if !key.is_empty() && seen_zims.insert(key) {
                zims.push(z);
            }
        }
        collect_files_ext(&r.join("03_PDF_KITAP_KUTUPHANESI"), "pdf", &mut pdfs);

        if let Ok(rd) = fs::read_dir(r.join("04_YAPAY_ZEKA_USB/Models_GGUF")) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()).map_or(false, |x| x.eq_ignore_ascii_case("gguf")) {
                    let Ok(meta) = fs::metadata(&p) else { continue };
                    if !meta.is_file() || meta.len() == 0 { continue; }
                    let fname = e.file_name().to_string_lossy().to_string();
                    let low = fname.to_ascii_lowercase();
                    if low.contains("mmproj") || low.contains("whisper") || low.contains("qwen3tts") || low.contains("tts-0") || low.contains("wavtokenizer") || low.contains("piper") { continue; }
                    if !seen_models.insert(low.clone()) { continue; }
                    let sz = meta.len() as f64 / 1_073_741_824.0;
                    let is_emb = low.contains("bge-m3");
                    let (rec_l, rec_c) = if low.contains("26b-a4b") || low.contains("26b") {
                        (24, 8192)
                    } else if low.contains("14b") {
                        (12, 4096)
                    } else if low.contains("txgemma-9b") || low.contains("gemma-2-9b") || low.contains("9b") || low.contains("12b") || low.contains("coder") {
                        (24, 8192)
                    } else if low.contains("4b") || low.contains("e4b") || low.contains("phi-4-mini") {
                        (28, 4096)
                    } else {
                        (20, 4096)
                    };
                    models.push(LocalModelInfo {
                        filename: fname,
                        size_gb: (sz * 100.0).round() / 100.0,
                        is_embedding: is_emb,
                        recommended_layers: rec_l,
                        recommended_ctx: rec_c,
                    });
                }
            }
        }
        if let Ok(rd) = fs::read_dir(r.join("06_TASINABILIR_YAZILIMLAR/Android_APKs")) {
            for e in rd.flatten() {
                let ap = e.path();
                if ap.extension().and_then(|s| s.to_str()).map_or(false, |x| x.eq_ignore_ascii_case("apk")) {
                    let Ok(meta) = fs::metadata(&ap) else { continue };
                    if !meta.is_file() || meta.len() == 0 { continue; }
                    let fname = e.file_name().to_string_lossy().to_string();
                    if seen_apks.insert(fname.to_ascii_lowercase()) {
                        apks.push(fname);
                    }
                }
            }
        }
    }
    models.sort_by(|a, b| a.filename.cmp(&b.filename));
    apks.sort();

    let vault_cnt = fs::read_dir(usb_root.join("07_KISISEL_YEDEK_SIFRELI")).map(|r| r.count()).unwrap_or(0);
    let runtime = crate::catalog::compute_runtime_health(usb_root, None);
    CachedScan {
        at: Instant::now(),
        zim_count: zims.len(),
        pdf_count: pdfs.len(),
        models,
        apks,
        personal_vault_files: vault_cnt,
        runtime,
    }
}

/// Enumerates offline PDF manuals directly in Rust so the PDF library stays responsive even while Python RAG starts or restarts.
pub fn scan_local_pdfs(usb_root: &Path) -> Vec<serde_json::Value> {
    scan_local_pdfs_roots(&[usb_root.to_path_buf()])
}

pub fn scan_local_pdfs_roots(roots: &[PathBuf]) -> Vec<serde_json::Value> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for root in roots {
        let pdf_dir = root.join("03_PDF_KITAP_KUTUPHANESI");
        let mut found = Vec::new();
        collect_files_ext(&pdf_dir, "pdf", &mut found);
        for p in found {
            let Ok(meta) = fs::metadata(&p) else { continue };
            let size = meta.len();
            if !meta.is_file() || size < 16 { continue; }
            let Ok(rel) = p.strip_prefix(&pdf_dir) else { continue };
            let rel_s = rel.to_string_lossy().replace('\\', "/");
            let full_rel = format!("03_PDF_KITAP_KUTUPHANESI/{}", rel_s);
            if !seen.insert(full_rel.to_ascii_lowercase()) { continue; }
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
            let cat = rel_s.split('/').next().filter(|_c| rel_s.contains('/')).unwrap_or("Genel").to_string();
            out.push(serde_json::json!({
                "path": full_rel,
                "name": name,
                "category": cat,
                "size": size,
            }));
        }
        let custom_dir = root.join("09_OZEL_ARSIV");
        let mut custom_pdfs = Vec::new();
        collect_files_ext(&custom_dir, "pdf", &mut custom_pdfs);
        for p in custom_pdfs {
            let Ok(meta) = fs::metadata(&p) else { continue };
            let size = meta.len();
            if !meta.is_file() || size < 16 { continue; }
            let Ok(rel) = p.strip_prefix(root) else { continue };
            let rel_s = rel.to_string_lossy().replace('\\', "/");
            if !seen.insert(rel_s.to_ascii_lowercase()) { continue; }
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
            out.push(serde_json::json!({
                "path": rel_s,
                "name": name,
                "category": "Özel Arşiv",
                "size": size,
            }));
        }
    }
    out.sort_by(|a, b| {
        a["category"].as_str().unwrap_or("")
            .cmp(b["category"].as_str().unwrap_or(""))
            .then(a["name"].as_str().unwrap_or("").cmp(b["name"].as_str().unwrap_or("")))
    });
    out.truncate(1200);
    out
}

/// Checks if a previously missing or placeholder root should switch/reconnect to a newly inserted USB drive.
pub fn detect_hotplug_usb_root(current: &Path, _force_rescan: bool) -> Option<PathBuf> {
    let cur_valid = current.is_dir() && is_usb_root_candidate(current);
    if cur_valid {
        // Never yank user away from a valid manually-selected or already-active disk on Refresh
        return None;
    }
    let detected = find_default_usb_root();
    if detected.is_dir() && is_usb_root_candidate(&detected) {
        if normalize_path_cmp(&detected) != normalize_path_cmp(current) {
            return Some(detected);
        }
    }
    None
}

#[cfg(windows)]
struct WinJobHandle(windows_sys::Win32::Foundation::HANDLE);
#[cfg(windows)]
unsafe impl Send for WinJobHandle {}
#[cfg(windows)]
unsafe impl Sync for WinJobHandle {}
#[cfg(windows)]
impl Drop for WinJobHandle {
    fn drop(&mut self) {
        ACTIVE_JOB_RAW
            .compare_exchange(
                self.0 as isize,
                0,
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Relaxed,
            )
            .ok();
        unsafe {
            if !self.0.is_null() && self.0 != windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
                windows_sys::Win32::Foundation::CloseHandle(self.0);
            }
        }
    }
}

#[cfg(windows)]
fn create_kill_on_close_job() -> WinJobHandle {
    use windows_sys::Win32::System::JobObjects::*;
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if !job.is_null() {
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            ACTIVE_JOB_RAW.store(job as isize, std::sync::atomic::Ordering::Release);
        }
        WinJobHandle(job)
    }
}

pub fn app_config_dir() -> PathBuf {
    #[cfg(test)]
    {
        return env::temp_dir().join(format!("siginak_test_cfg_{}", std::process::id()));
    }
    #[cfg(not(test))]
    {
        dirs::config_local_dir()
            .or_else(dirs::data_local_dir)
            .or_else(dirs::home_dir)
            .unwrap_or_else(env::temp_dir)
            .join("SIGINAK_PORTAL")
    }
}

pub fn disk_state_dir(usb_root: &Path) -> PathBuf {
    usb_root.join("SIGINAK_DURUM")
}

pub fn prune_extra_archive_roots_for_usb(usb_root: Option<&Path>, roots: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    if let Some(ur) = usb_root {
        let canon = fs::canonicalize(ur).unwrap_or_else(|_| ur.to_path_buf());
        seen.insert(normalize_path_cmp(&canon));
        seen.insert(normalize_path_cmp(ur));
    }
    for raw in roots {
        let t = raw.trim();
        if t.is_empty() { continue; }
        let pb = PathBuf::from(t);
        if !pb.is_dir() { continue; }
        let canon = fs::canonicalize(&pb).unwrap_or_else(|_| pb.clone());
        let key = normalize_path_cmp(&canon);
        if seen.insert(key) {
            out.push(pb.to_string_lossy().to_string());
        }
    }
    out
}

pub fn load_settings() -> AppSettings {
    let p = app_config_dir().join("settings.json");
    if let Ok(raw) = fs::read_to_string(&p) {
        if let Ok(mut cfg) = serde_json::from_str::<AppSettings>(&raw) {
            let usb_opt = cfg.last_usb_root.as_deref().map(Path::new);
            cfg.extra_archive_roots = prune_extra_archive_roots_for_usb(usb_opt, cfg.extra_archive_roots);
            return cfg;
        }
    }
    AppSettings::default()
}

pub fn load_settings_for_disk(usb_root: &Path) -> AppSettings {
    let dp = disk_state_dir(usb_root).join("profil_ayarlari.json");
    if let Ok(raw) = fs::read_to_string(&dp) {
        if let Ok(mut cfg) = serde_json::from_str::<AppSettings>(&raw) {
            cfg.last_usb_root = Some(usb_root.to_string_lossy().to_string());
            cfg.extra_archive_roots = prune_extra_archive_roots_for_usb(Some(usb_root), cfg.extra_archive_roots);
            return cfg;
        }
    }
    // Wiped / brand-new disk: inherit operator UI/accessibility preferences ONLY,
    // NEVER leak another disk's extra_archive_roots or kiosk lock onto this disk!
    let mut clean = load_settings();
    clean.last_usb_root = Some(usb_root.to_string_lossy().to_string());
    clean.extra_archive_roots.clear();
    clean.kiosk_enabled = false;
    clean.kiosk_pin_hash = None;
    clean
}

pub fn save_settings(cfg: &AppSettings) -> std::io::Result<()> {
    let dir = app_config_dir();
    fs::create_dir_all(&dir)?;
    let body = serde_json::to_string_pretty(cfg).unwrap_or_else(|_| "{}".into());
    fs::write(dir.join("settings.json"), body)
}

pub fn save_settings_with_disk(cfg: &AppSettings, usb_root: Option<&Path>) -> std::io::Result<()> {
    save_settings(cfg)?;
    if let Some(root) = usb_root {
        if root.is_dir() && is_usb_root_candidate(root) {
            let sd = disk_state_dir(root);
            if fs::create_dir_all(&sd).is_ok() {
                let body = serde_json::to_string_pretty(cfg).unwrap_or_else(|_| "{}".into());
                let _ = fs::write(sd.join("profil_ayarlari.json"), body);
            }
        }
    }
    Ok(())
}

pub fn load_disk_json(usb_root: &Path, filename: &str) -> Option<serde_json::Value> {
    let p = disk_state_dir(usb_root).join(filename);
    let raw = fs::read_to_string(&p).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn save_disk_json(usb_root: &Path, filename: &str, value: &serde_json::Value) -> std::io::Result<PathBuf> {
    let sd = disk_state_dir(usb_root);
    fs::create_dir_all(&sd)?;
    let target = sd.join(filename);
    let body = serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".into());
    fs::write(&target, body)?;
    Ok(target)
}

pub fn read_disk_marker(p: &Path) -> Option<DiskMarker> {
    for name in ["SIGINAK_DISK.json", ".siginak_disk.json"] {
        let fp = p.join(name);
        if fp.is_file() {
            if let Ok(raw) = fs::read_to_string(&fp) {
                if let Ok(m) = serde_json::from_str::<DiskMarker>(&raw) {
                    return Some(m);
                }
            }
        }
    }
    None
}

pub fn has_disk_marker(p: &Path) -> bool {
    p.join("SIGINAK_DISK.json").is_file() || p.join(".siginak_disk.json").is_file()
}

pub fn is_usb_data_dir(p: &Path) -> bool {
    p.join("01_KIWIX_ZIM_ARSIVI").is_dir()
        || p.join("02_HARITALAR_VE_POI/Web_Harita").is_dir()
        || p.join("03_PDF_KITAP_KUTUPHANESI").is_dir()
        || p.join("04_YAPAY_ZEKA_USB").is_dir()
        || p.join("05_TARAYICI_VE_CEVIRI").is_dir()
}

fn collect_home_archive_candidates() -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Some(home) = env::var_os("HOME").or_else(|| env::var_os("USERPROFILE")) else {
        return found;
    };
    let home_pb = PathBuf::from(home);
    let data_home = home_pb.join("SIGINAK_PORTAL_DATA");
    if data_home.is_dir() {
        found.push(data_home);
    }
    for parent_name in ["", "Music", "Downloads", "Desktop", "Documents", "Müzik", "İndirilenler", "Masaüstü", "Belgeler", "USB"] {
        let base = if parent_name.is_empty() { home_pb.clone() } else { home_pb.join(parent_name) };
        if let Ok(rd) = fs::read_dir(&base) {
            for ent in rd.flatten().take(256) {
                let p = ent.path();
                if p.is_dir() && (has_disk_marker(&p) || is_usb_data_dir(&p)) {
                    found.push(p);
                }
            }
        }
    }
    found
}

pub fn is_usb_root_candidate(p: &Path) -> bool {
    has_disk_marker(p) || is_usb_data_dir(p)
}

fn write_synced_atomic(target: &Path, content: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = target.with_file_name(format!(
        ".{}.{}.tmp",
        target.file_name().and_then(|s| s.to_str()).unwrap_or("marker"),
        std::process::id()
    ));
    let res = (|| -> std::io::Result<()> {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(content)?;
        let _ = f.sync_all();
        drop(f);
        fs::rename(&tmp, target)?;
        Ok(())
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

pub fn write_disk_marker(root: &Path, label: Option<&str>) -> std::io::Result<PathBuf> {
    fs::create_dir_all(root)?;
    for sub in [
        "01_KIWIX_ZIM_ARSIVI",
        "02_HARITALAR_VE_POI/Web_Harita/data",
        "03_PDF_KITAP_KUTUPHANESI",
        "04_YAPAY_ZEKA_USB/Models_GGUF",
        "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate",
        "06_TASINABILIR_YAZILIMLAR/Android_APKs",
        "07_KISISEL_YEDEK_SIFRELI",
        "09_OZEL_ARSIV",
        "09_OZEL_ARSIV/Videolar",
        "09_OZEL_ARSIV/Siteler",
        "09_OZEL_ARSIV/Dokumanlar",
        "ISOs",
        "ventoy",
        "SIGINAK_DURUM",
    ] {
        let _ = fs::create_dir_all(root.join(sub));
    }
    ensure_runtime_scripts(root);
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let lbl = label
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            root.file_name()
                .and_then(|n| n.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("SIGINAK_DISK")
                .to_string()
        });
    let prev = read_disk_marker(root);
    let mut marker = prev.unwrap_or_default();
    if marker.magic.is_empty() {
        marker.magic = "SIGINAK_PORTAL_DISK_V2".into();
    }
    marker.version = "2.1.0".into();
    marker.label = lbl;
    if marker.created_at == 0 {
        marker.created_at = ts;
    }

    let path = root.join("SIGINAK_DISK.json");
    let json = serde_json::to_string_pretty(&marker).unwrap_or_else(|_| "{}".into());
    write_synced_atomic(&path, json.as_bytes())?;
    let _ = write_synced_atomic(
        &root.join("SIGINAK_DISK_OKU.txt"),
        b"Bu dosya SIGINAK PORTAL tarafindan hazir cevrimdisi disk veya USB bellegi otomatik tanimak icin olusturulmustur.\nThis file marks this folder/drive as a prepared SIGINAK PORTAL offline disk.\n",
    );
    Ok(path)
}

pub fn write_disk_manifest(root: &Path, marker: &DiskMarker) -> std::io::Result<PathBuf> {
    fs::create_dir_all(root)?;
    let path = root.join("SIGINAK_DISK.json");
    let json = serde_json::to_string_pretty(marker).unwrap_or_else(|_| "{}".into());
    write_synced_atomic(&path, json.as_bytes())?;
    Ok(path)
}

pub fn list_available_drives(active_root: &Path) -> Vec<DriveInfo> {
    let disks = Disks::new_with_refreshed_list();
    let active_canon = fs::canonicalize(active_root).unwrap_or_else(|_| active_root.to_path_buf());
    let active_norm = normalize_path_cmp(&active_canon);
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    let mut push_cand = |path: PathBuf, label: String, fs_name: String, total: u64, avail: u64, removable: bool| {
        if !path.is_dir() { return; }
        let canon = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        let key = normalize_path_cmp(&canon);
        if !seen.insert(key.clone()) { return; }
        let has_marker = has_disk_marker(&canon);
        let has_data = is_usb_data_dir(&canon);
        let (has_linux_launcher, has_windows_launcher) = has_cross_platform_launchers(&canon);
        let win_compat = classify_fs_compat(&fs_name).to_string();
        let (t_gb, f_gb) = if total > 0 {
            (((total as f64 / 1_073_741_824.0) * 10.0).round() / 10.0, ((avail as f64 / 1_073_741_824.0) * 10.0).round() / 10.0)
        } else {
            let (dt, df) = find_disk_space_for_path(&disks, &path);
            ((dt * 10.0).round() / 10.0, (df * 10.0).round() / 10.0)
        };
        out.push(DriveInfo {
            path: path.to_string_lossy().to_string(),
            label: if label.is_empty() { path.to_string_lossy().to_string() } else { label },
            fs: fs_name,
            win_compat,
            has_linux_launcher,
            has_windows_launcher,
            total_gb: t_gb,
            free_gb: f_gb,
            removable,
            has_marker,
            has_data,
            is_active: key == active_norm,
        });
    };

    for d in disks.list() {
        let mp = d.mount_point().to_path_buf();
        let mp_str = mp.to_string_lossy();
        if mp_str.starts_with("/boot")
            || mp_str.starts_with("/sys")
            || mp_str.starts_with("/proc")
            || mp_str.starts_with("/snap")
            || mp_str == "/root"
            || mp_str == "/srv"
            || mp_str.starts_with("/var/")
            || mp_str.starts_with("/tmp")
            || d.total_space() < 268_435_456
        {
            continue;
        }
        let fs_name = d.file_system().to_string_lossy().to_string();
        let label = d.name().to_string_lossy().to_string();
        push_cand(mp.clone(), label.clone(), fs_name.clone(), d.total_space(), d.available_space(), d.is_removable());
        if let Ok(rd) = fs::read_dir(&mp) {
            for e in rd.flatten().take(48) {
                let sub = e.path();
                if sub.is_dir() && is_usb_root_candidate(&sub) {
                    let prefix = if label.is_empty() { mp_str.as_ref() } else { label.as_str() };
                    let sub_lbl = format!("{} / {}", prefix, sub.file_name().unwrap_or_default().to_string_lossy());
                    push_cand(sub, sub_lbl, fs_name.clone(), d.total_space(), d.available_space(), d.is_removable());
                }
            }
        }
    }

    #[cfg(windows)]
    for letter in b'C'..=b'Z' {
        let root = PathBuf::from(format!("{}:\\", letter as char));
        if root.is_dir() {
            if let Some((tot, avail)) = win_get_disk_space(&root) {
                if tot >= 268_435_456 {
                    let (vol_name, fs_win, rem_win) = win_volume_info(&root);
                    let lbl = if vol_name.is_empty() {
                        format!("{}:\\", letter as char)
                    } else {
                        format!("{}:\\ ({})", letter as char, vol_name)
                    };
                    let removable = rem_win || letter > b'C';
                    push_cand(root.clone(), lbl.clone(), fs_win.clone(), tot, avail, removable);
                    if let Ok(rd) = fs::read_dir(&root) {
                        for e in rd.flatten().take(48) {
                            let sub = e.path();
                            if sub.is_dir() && is_usb_root_candidate(&sub) {
                                let sub_lbl = format!("{} / {}", lbl, sub.file_name().unwrap_or_default().to_string_lossy());
                                push_cand(sub, sub_lbl, fs_win.clone(), tot, avail, removable);
                            }
                        }
                    }
                }
            }
        }
    }

    for hc in collect_home_archive_candidates() {
        let fname = hc.file_name().and_then(|s| s.to_str()).unwrap_or("Klasör").to_string();
        push_cand(hc, format!("{} (Yerel Klasör)", fname), "LOCAL".into(), 0, 0, false);
    }
    if active_root.is_dir() {
        push_cand(active_root.to_path_buf(), "Aktif Hedef Klasör".into(), "".into(), 0, 0, false);
    }

    out.sort_by(|a, b| {
        b.is_active.cmp(&a.is_active)
            .then(b.has_data.cmp(&a.has_data))
            .then(b.has_marker.cmp(&a.has_marker))
            .then(b.removable.cmp(&a.removable))
            .then(a.path.cmp(&b.path))
    });
    out
}

pub fn open_folder_dialog(initial: Option<&Path>) -> Option<String> {
    #[cfg(windows)]
    {
        use std::ffi::OsString;
        use std::os::windows::ffi::{OsStrExt, OsStringExt};
        use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
        use windows_sys::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED};
        use windows_sys::Win32::UI::Shell::{SHBrowseForFolderW, SHGetPathFromIDListW, BROWSEINFOW, BIF_EDITBOX, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS};
        use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;

        unsafe extern "system" fn browse_cb(hwnd: HWND, umsg: u32, _lparam: LPARAM, lpdata: LPARAM) -> i32 {
            // BFFM_INITIALIZED = 1, BFFM_SETSELECTIONW = WM_USER (0x400) + 103 = 1127
            if umsg == 1 && lpdata != 0 {
                SendMessageW(hwnd, 1127, 1 as WPARAM, lpdata);
            }
            0
        }

        let init_wide: Option<Vec<u16>> = initial
            .filter(|p| p.is_dir())
            .map(|p| {
                let mut w: Vec<u16> = p.to_string_lossy().trim_start_matches("\\\\?\\").encode_utf16().collect();
                w.push(0);
                w
            });
        unsafe {
            let hr = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
            let title: Vec<u16> = OsString::from("SIĞINAK PORTAL — Disk / USB veya Veri Klasörü Seçin\0")
                .encode_wide()
                .collect();
            let mut disp = [0u16; 260];
            let bi = BROWSEINFOW {
                hwndOwner: std::ptr::null_mut(),
                pidlRoot: std::ptr::null_mut(),
                pszDisplayName: disp.as_mut_ptr(),
                lpszTitle: title.as_ptr(),
                ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_EDITBOX,
                lpfn: if init_wide.is_some() { Some(browse_cb) } else { None },
                lParam: init_wide.as_ref().map(|w| w.as_ptr() as LPARAM).unwrap_or(0),
                iImage: 0,
            };
            let pidl = SHBrowseForFolderW(&bi);
            if hr >= 0 {
                CoUninitialize();
            }
            if pidl.is_null() {
                return None;
            }
            let mut path_buf = [0u16; 1024];
            let ok = SHGetPathFromIDListW(pidl, path_buf.as_mut_ptr());
            CoTaskMemFree(pidl as *const _);
            if ok != 0 {
                let len = path_buf.iter().position(|&c| c == 0).unwrap_or(0);
                let s = OsString::from_wide(&path_buf[..len]).to_string_lossy().to_string();
                if !s.is_empty() { return Some(s); }
            }
            None
        }
    }
    #[cfg(not(windows))]
    {
        let start = initial
            .filter(|p| p.is_dir())
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "/".into());
        if let Ok(out) = std::process::Command::new("kdialog")
            .args(["--title", "SIĞINAK PORTAL — Klasör / Disk Seçin", "--getexistingdirectory", &start])
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() { return Some(s); }
            }
        }
        if let Ok(out) = std::process::Command::new("zenity")
            .args(["--file-selection", "--directory", "--title=SIĞINAK PORTAL — Klasör / Disk Seçin", &format!("--filename={}/", start.trim_end_matches('/'))])
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() { return Some(s); }
            }
        }
        None
    }
}

pub fn find_default_usb_root() -> PathBuf {
    if let Ok(p) = env::var("SIGINAK_USB_ROOT") {
        let pb = PathBuf::from(p);
        if pb.is_dir() { return pb; }
    }
    let saved = load_settings();
    if let Some(ref lp) = saved.last_usb_root {
        let pb = PathBuf::from(lp);
        if pb.is_dir() && is_usb_root_candidate(&pb) {
            return pb;
        }
    }
    if let Ok(appimg) = env::var("APPIMAGE") {
        for a in PathBuf::from(appimg).ancestors() {
            if is_usb_root_candidate(a) { return a.to_path_buf(); }
        }
    }
    if let Ok(exe) = env::current_exe() {
        for a in exe.ancestors() {
            if is_usb_root_candidate(a) { return a.to_path_buf(); }
        }
    }
    if let Ok(cwd) = env::current_dir() {
        for a in cwd.ancestors() {
            if is_usb_root_candidate(a) { return a.to_path_buf(); }
        }
    }

fn is_ignored_system_mount(d: &sysinfo::Disk) -> bool {
    let fs = d.file_system().to_string_lossy().to_ascii_lowercase();
    if matches!(
        fs.as_str(),
        "tmpfs" | "devtmpfs" | "proc" | "sysfs" | "squashfs" | "overlay"
            | "tracefs" | "securityfs" | "debugfs" | "pstore" | "efivarfs"
            | "hugetlbfs" | "mqueue" | "ramfs" | "autofs" | "fuse.portal"
            | "binfmt_misc" | "configfs" | "fusectl" | "nsfs"
    ) || fs.starts_with("cgroup")
    {
        return true;
    }
    let mp = d.mount_point().to_string_lossy();
    mp == "/boot"
        || mp.starts_with("/boot/")
        || mp.starts_with("/proc")
        || mp.starts_with("/sys")
        || mp.starts_with("/dev")
        || mp.starts_with("/snap")
        || mp.starts_with("/run/credentials")
        || mp.starts_with("/run/user")
        || mp.starts_with("/run/lock")
}

// Scan all mounted disks + 1st level subfolders for data folders OR SIGINAK_DISK.json marker
    let disks = Disks::new_with_refreshed_list();
    let mut best_marker: Option<PathBuf> = None;
    for d in disks.list() {
        if is_ignored_system_mount(d) { continue; }
        let mp = d.mount_point();
        if is_usb_data_dir(mp) { return mp.to_path_buf(); }
        if best_marker.is_none() && has_disk_marker(mp) {
            best_marker = Some(mp.to_path_buf());
        }
        if let Ok(rd) = fs::read_dir(mp) {
            for e in rd.flatten().take(48) {
                let sub = e.path();
                if sub.is_dir() {
                    if is_usb_data_dir(&sub) { return sub; }
                    if best_marker.is_none() && has_disk_marker(&sub) {
                        best_marker = Some(sub);
                    }
                }
            }
        }
    }

    #[cfg(unix)]
    for media_root in ["/run/media", "/media", "/mnt", "/Volumes"] {
        if let Ok(rd) = fs::read_dir(media_root) {
            for e in rd.flatten() {
                let p = e.path();
                if is_usb_root_candidate(&p) { return p; }
                if let Ok(devs) = fs::read_dir(&p) {
                    for dev in devs.flatten() {
                        if is_usb_root_candidate(&dev.path()) { return dev.path(); }
                    }
                }
            }
        }
    }
    #[cfg(windows)]
    for letter in b'D'..=b'Z' {
        let root = PathBuf::from(format!("{}:\\", letter as char));
        if !root.is_dir() {
            continue;
        }
        if is_usb_data_dir(&root) {
            return root;
        }
        if best_marker.is_none() && has_disk_marker(&root) {
            best_marker = Some(root.clone());
        }
        if let Ok(rd) = fs::read_dir(&root) {
            for e in rd.flatten().take(48) {
                let sub = e.path();
                if sub.is_dir() {
                    if is_usb_data_dir(&sub) {
                        return sub;
                    }
                    if best_marker.is_none() && has_disk_marker(&sub) {
                        best_marker = Some(sub);
                    }
                }
            }
        }
    }
    if let Some(m) = best_marker {
        return m;
    }
    for hc in collect_home_archive_candidates() {
        if has_disk_marker(&hc) || is_usb_data_dir(&hc) {
            return hc;
        }
    }
    if let Some(ref lp) = saved.last_usb_root {
        let pb = PathBuf::from(lp);
        if pb.is_dir() { return pb; }
    }

    if let Some(home) = env::var_os("HOME").or_else(|| env::var_os("USERPROFILE")) {
        let hd = PathBuf::from(home).join("SIGINAK_PORTAL_DATA");
        if hd.is_dir() { return hd; }
        return hd;
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

impl Supervisor {
    pub fn new(usb_root: PathBuf) -> Self {
        let temp_dir = app_config_dir().join("runtime");
        let _ = fs::create_dir_all(&temp_dir);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&temp_dir, fs::Permissions::from_mode(0o700));
        }
        let settings = load_settings_for_disk(&usb_root);
        let eco_on = settings.eco_mode == "on";
        Self {
            usb_root,
            temp_dir,
            kiwix: None,
            argos: None,
            rag: None,
            ai: None,
            active_ai_model: None,
            active_mmproj_file: None,
            active_whisper_file: None,
            active_tts_file: None,
            ai_config: settings.ai_config.clone(),
            settings,
            disabled_zims: HashSet::new(),
            cached_scan: None,
            pending_kiwix_manage: None,
            runtime_eco_active: eco_on,
            #[cfg(windows)]
            _win_job: create_kill_on_close_job(),
        }
    }

    fn spawn_managed(&self, cmd: &mut Command, log_name: &str) -> std::io::Result<Child> {
        let log_path = self.temp_dir.join(log_name);
        let out = fs::File::create(&log_path)?;
        let err = out.try_clone()?;
        cmd.current_dir(&self.temp_dir) // CRITICAL: never hold cwd inside USB
            .stdin(Stdio::null())
            .stdout(Stdio::from(out))
            .stderr(Stdio::from(err));

        #[cfg(unix)]
        unsafe {
            cmd.pre_exec(|| {
                libc::setpgid(0, 0);
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                Ok(())
            });
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let child = cmd.spawn()?;
        if let Some(pid) = child.id() {
            register_child_pid(pid);
        }
        #[cfg(windows)]
        if let Some(raw_h) = child.raw_handle() {
            unsafe {
                if !self._win_job.0.is_null() {
                    windows_sys::Win32::System::JobObjects::AssignProcessToJobObject(
                        self._win_job.0,
                        raw_h as windows_sys::Win32::Foundation::HANDLE,
                    );
                }
            }
        }
        Ok(child)
    }

    #[cfg(not(windows))]
    fn find_system_path_bin(name: &str) -> Option<PathBuf> {
        let path_var = std::env::var_os("PATH")?;
        for dir in std::env::split_paths(&path_var) {
            let cand = dir.join(name);
            if cand.is_file() {
                return Some(cand);
            }
        }
        None
    }

    pub fn python_bin_for_arch(&self, arch: &str) -> Option<PathBuf> {
        #[cfg(windows)]
        {
            let _ = arch;
            let cand = self.usb_root.join("05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/python_windows/python.exe");
            if cand.is_file() { Some(cand) } else { None }
        }
        #[cfg(not(windows))]
        {
            let rels: &[&str] = if arch == "aarch64" {
                &[
                    "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/python_linux_arm64/python/bin/python3",
                    "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/python_linux_arm64/bin/python3",
                    "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/python_linux/python/bin/python3",
                    "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/python_linux/bin/python3",
                ]
            } else {
                &[
                    "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/python_linux/python/bin/python3",
                    "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/python_linux/bin/python3",
                ]
            };
            for rel in rels {
                let cand = self.usb_root.join(rel);
                if cand.is_file() {
                    return Some(cand);
                }
            }
            if arch == "aarch64" {
                return Self::find_system_path_bin("python3");
            }
            None
        }
    }

    fn python_bin(&self) -> Option<PathBuf> {
        self.python_bin_for_arch(host_arch_slug())
    }

    pub fn kiwix_bin_for_arch(&self, arch: &str) -> Option<PathBuf> {
        let base = self.usb_root.join("06_TASINABILIR_YAZILIMLAR/Kiwix");
        #[cfg(windows)]
        {
            let _ = arch;
            let exact = base.join("kiwix-tools-win/kiwix-serve.exe");
            if exact.is_file() {
                return Some(exact);
            }
            find_file_named_recursive(&base.join("kiwix-tools-win"), "kiwix-serve.exe")
                .or_else(|| find_file_named_recursive(&base, "kiwix-serve.exe"))
        }
        #[cfg(not(windows))]
        {
            if arch == "aarch64" {
                let arm_exact = base.join("kiwix-tools-linux-arm64/kiwix-serve");
                if arm_exact.is_file() {
                    return Some(arm_exact);
                }
                if let Some(p) = find_file_named_recursive(&base.join("kiwix-tools-linux-arm64"), "kiwix-serve") {
                    return Some(p);
                }
            }
            let exact = base.join("kiwix-tools-linux/kiwix-tools_linux-x86_64-musl-3.8.2/kiwix-serve");
            if exact.is_file() {
                return Some(exact);
            }
            find_file_named_recursive(&base.join("kiwix-tools-linux"), "kiwix-serve")
                .or_else(|| find_file_named_recursive(&base, "kiwix-serve"))
                .or_else(|| if arch == "aarch64" { Self::find_system_path_bin("kiwix-serve") } else { None })
        }
    }

    fn kiwix_bin(&self) -> Option<PathBuf> {
        self.kiwix_bin_for_arch(host_arch_slug())
    }

    pub fn kobold_bin_for_mode_and_arch(&self, mode: &str, arch: &str) -> Option<(PathBuf, bool)> {
        let dir = self.usb_root.join("04_YAPAY_ZEKA_USB/KoboldCpp");
        #[cfg(windows)]
        let cands: &[(&str, bool)] = if mode == "cuda" {
            let _ = arch;
            &[("koboldcpp_cuda.exe", true), ("koboldcpp-nocuda.exe", false), ("koboldcpp.exe", false)]
        } else {
            let _ = arch;
            &[("koboldcpp-nocuda.exe", false), ("koboldcpp.exe", false)]
        };
        #[cfg(not(windows))]
        let cands: &[(&str, bool)] = if arch == "aarch64" {
            &[
                ("koboldcpp-linux-arm64", false),
                ("koboldcpp-linux-arm64-nocuda", false),
                ("koboldcpp-linux-aarch64", false),
                ("koboldcpp", false),
            ]
        } else if mode == "cuda" {
            &[("koboldcpp-linux-x64-cuda", true), ("koboldcpp-linux-x64-nocuda", false), ("koboldcpp-linux-x64", false), ("koboldcpp-linux-x64-oldpc", false)]
        } else {
            &[("koboldcpp-linux-x64-nocuda", false), ("koboldcpp-linux-x64", false), ("koboldcpp-linux-x64-oldpc", false)]
        };
        for &(name, is_cuda) in cands {
            let cand = dir.join(name);
            if cand.is_file() {
                return Some((cand, is_cuda));
            }
        }
        None
    }

    fn kobold_bin_for_mode(&self, mode: &str) -> Option<(PathBuf, bool)> {
        self.kobold_bin_for_mode_and_arch(mode, host_arch_slug())
    }

    fn is_alive(slot: &mut Option<Child>) -> bool {
        match slot {
            Some(c) => match c.try_wait() {
                Ok(None) => true,
                _ => {
                    if let Some(pid) = c.id() {
                        unregister_child_pid(pid);
                    }
                    *slot = None;
                    false
                }
            },
            None => false,
        }
    }

    fn format_kiwix_xml_path(p: &Path) -> String {
        let s = p.to_string_lossy();
        let trimmed = s.trim_start_matches("\\\\?\\");
        #[cfg(windows)]
        let native = trimmed.replace('/', "\\");
        #[cfg(not(windows))]
        let native = trimmed.replace('\\', "/");
        native
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    }

    fn kiwix_manage_bin(&self) -> Option<PathBuf> {
        let base = self.usb_root.join("06_TASINABILIR_YAZILIMLAR/Kiwix");
        #[cfg(windows)]
        let target = "kiwix-manage.exe";
        #[cfg(not(windows))]
        let target = "kiwix-manage";
        if let Some(kb) = self.kiwix_bin() {
            if let Some(dir) = kb.parent() {
                let sibling = dir.join(target);
                if sibling.is_file() {
                    return Some(sibling);
                }
            }
        }
        find_file_named_recursive(&base, target)
    }

    fn xml_attr(line: &str, attr: &str) -> Option<String> {
        let pat = format!("{}=\"", attr);
        let p = line.find(&pat)?;
        let rest = &line[p + pat.len()..];
        let end = rest.find('"')?;
        Some(rest[..end].to_string())
    }

    fn xml_unescape(s: &str) -> String {
        s.replace("&amp;", "&")
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
    }

    fn xml_path_fname(raw_path: &str) -> Option<String> {
        let decoded = Self::xml_unescape(raw_path).replace('\\', "/");
        Path::new(&decoded)
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
            .filter(|s| !s.is_empty())
    }

    pub fn collect_search_roots(&self) -> Vec<PathBuf> {
        resolve_search_roots(&self.usb_root, &self.settings.extra_archive_roots)
    }

    pub async fn start_kiwix(&mut self) -> Result<(), String> {
        self.pending_kiwix_manage = None;
        if Self::is_alive(&mut self.kiwix) { return Ok(()); }
        let bin = self.kiwix_bin().ok_or("kiwix-serve bulunamadı")?;
        let run_lib = self.temp_dir.join("kiwix_library.xml");
        let meta_cache = self.temp_dir.join("kiwix_meta_cache.xml");
        let roots = self.collect_search_roots();

        let mut all_disk_zims = Vec::new();
        for r in &roots {
            for d in [r.join("01_KIWIX_ZIM_ARSIVI"), r.join("02_HARITALAR_VE_POI/Kiwix_Maps")] {
                collect_files_ext(&d, "zim", &mut all_disk_zims);
            }
        }
        let mut seen_zims = HashSet::new();
        let active_zims: Vec<PathBuf> = all_disk_zims
            .into_iter()
            .filter(|z| {
                let fname = z.file_name().and_then(|s| s.to_str()).unwrap_or("");
                let key = fname.to_ascii_lowercase();
                !fname.is_empty() && !self.disabled_zims.contains(fname) && seen_zims.insert(key)
            })
            .collect();
        if active_zims.is_empty() {
            return Err("Hiç aktif .zim dosyası bulunamadı".into());
        }

        // Load template metadata + cached kiwix-manage metadata keyed by lowercase ZIM filename
        // (kiwix-manage writes path relative to batch XML dir, e.g. ../01_KIWIX_ZIM_ARSIVI/...,
        //  so matching by filename also works cleanly across USB mounts & Linux/Windows switches.)
        let mut tpl_by_fname: HashMap<String, String> = HashMap::new();
        for r in &roots {
            let tpl = r.join("01_KIWIX_ZIM_ARSIVI/kiwix_library_template.xml");
            if let Ok(xml) = fs::read_to_string(&tpl) {
                let norm_tpl = xml.replace("><book ", ">\n<book ");
                for line in norm_tpl.lines() {
                    if !line.trim_start().starts_with("<book ") { continue; }
                    if let (Some(rel), Some(ttl)) = (Self::xml_attr(line, "path"), Self::xml_attr(line, "title")) {
                        if !ttl.trim().is_empty() {
                            if let Some(fnm) = Self::xml_path_fname(&rel) {
                                tpl_by_fname.entry(fnm).or_insert_with(|| line.trim().to_string());
                            }
                        }
                    }
                }
            }
        }

        let mut cache_by_fname: HashMap<String, String> = HashMap::new();
        if let Ok(xml) = fs::read_to_string(&meta_cache) {
            let norm_cache = xml.replace("><book ", ">\n<book ");
            for line in norm_cache.lines() {
                if !line.trim_start().starts_with("<book ") { continue; }
                let id_is_fallback = Self::xml_attr(line, "id").map(|id| id.starts_with("sig_zim_")).unwrap_or(false);
                if id_is_fallback { continue; }
                if let (Some(p), Some(ttl)) = (Self::xml_attr(line, "path"), Self::xml_attr(line, "title")) {
                    if !ttl.trim().is_empty() {
                        if let Some(fnm) = Self::xml_path_fname(&p) {
                            cache_by_fname.insert(fnm, line.trim().to_string());
                        }
                    }
                }
            }
        }

        // Queue any ZIM lacking both cached and template metadata for non-blocking background enrichment
        if let Some(manage_bin) = self.kiwix_manage_bin() {
            let mut missing_for_manage = Vec::new();
            for z in &active_zims {
                let fnm = z.file_name().and_then(|s| s.to_str()).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
                if !fnm.is_empty() && !cache_by_fname.contains_key(&fnm) && !tpl_by_fname.contains_key(&fnm) {
                    missing_for_manage.push(z.clone());
                }
            }
            if !missing_for_manage.is_empty() {
                self.pending_kiwix_manage = Some(KiwixManageJob {
                    usb_root: self.usb_root.clone(),
                    temp_dir: self.temp_dir.clone(),
                    manage_bin,
                    zims: missing_for_manage,
                });
            }
        }

        let mut xml_out = String::from("<?xml version='1.0' encoding='utf-8'?>\n<library version=\"20110515\">\n");
        for (idx, z) in active_zims.iter().enumerate() {
            let fname = z.file_name().and_then(|s| s.to_str()).unwrap_or("");
            let fname_lc = fname.to_ascii_lowercase();
            let abs_xml = Self::format_kiwix_xml_path(z);
            if let Some(cached_line) = cache_by_fname.get(&fname_lc) {
                if let Some(pos) = cached_line.find("path=\"") {
                    let rest = &cached_line[pos + 6..];
                    if let Some(end) = rest.find('"') {
                        xml_out.push_str("  ");
                        xml_out.push_str(&cached_line[..pos + 6]);
                        xml_out.push_str(&abs_xml);
                        xml_out.push_str(&rest[end..]);
                        xml_out.push('\n');
                        continue;
                    }
                }
            }
            if let Some(tpl_line) = tpl_by_fname.get(&fname_lc) {
                if let Some(pos) = tpl_line.find("path=\"") {
                    let rest = &tpl_line[pos + 6..];
                    if let Some(end) = rest.find('"') {
                        xml_out.push_str("  ");
                        xml_out.push_str(&tpl_line[..pos + 6]);
                        xml_out.push_str(&abs_xml);
                        xml_out.push_str(&rest[end..]);
                        xml_out.push('\n');
                        continue;
                    }
                }
            }
            let pretty_title = fname.trim_end_matches(".zim").replace('_', " ");
            let guessed_lang = if fname.contains("_tr_") { "tur" } else { "eng" };
            xml_out.push_str(&format!(
                "  <book id=\"sig_zim_{}\" path=\"{}\" title=\"{}\" language=\"{}\"></book>\n",
                idx,
                abs_xml,
                pretty_title.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;"),
                guessed_lang
            ));
        }
        xml_out.push_str("</library>\n");
        fs::write(&run_lib, xml_out).map_err(|e| e.to_string())?;

        let mut cmd = Command::new(bin);
        cmd.args(["-k", "--address=127.0.0.1", "--port=18080", "--urlRootLocation=/kiwix", "--library"])
            .arg(&run_lib);
        let child = self.spawn_managed(&mut cmd, "kiwix.log").map_err(|e| e.to_string())?;
        self.kiwix = Some(child);
        Ok(())
    }

    async fn kill_slot(slot: &mut Option<Child>) {
        if let Some(mut c) = slot.take() {
            let still_running = matches!(c.try_wait(), Ok(None));
            if let Some(pid) = c.id() {
                unregister_child_pid(pid);
                if still_running {
                    #[cfg(unix)]
                    unsafe { libc::kill(-(pid as libc::pid_t), libc::SIGKILL); }
                    #[cfg(windows)]
                    {
                        use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
                        use std::os::windows::process::CommandExt;
                        let _ = std::process::Command::new("taskkill")
                            .args(["/F", "/T", "/PID", &pid.to_string()])
                            .creation_flags(CREATE_NO_WINDOW)
                            .stdin(Stdio::null())
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .status();
                    }
                }
            }
            if still_running {
                let _ = c.kill().await;
            }
            let _ = tokio::time::timeout(std::time::Duration::from_millis(800), c.wait()).await;
        }
    }

    pub async fn restart_kiwix(&mut self) -> Result<(), String> {
        Self::kill_slot(&mut self.kiwix).await;
        self.start_kiwix().await
    }

    pub async fn start_argos(&mut self) -> Result<(), String> {
        if Self::is_alive(&mut self.argos) { return Ok(()); }
        ensure_runtime_scripts(&self.usb_root);
        let py = self.python_bin().ok_or("Taşınabilir Python bulunamadı")?;
        let srv = self.usb_root.join("05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/ceviri_sunucu.py");
        if !srv.is_file() { return Err("ceviri_sunucu.py bulunamadı".into()); }
        let mut cmd = Command::new(py);
        cmd.env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONUTF8", "1")
            .arg(srv)
            .args(["--host", "127.0.0.1", "--port", "15000"]);
        let extras = self.collect_search_roots();
        if let Ok(joined) = std::env::join_paths(&extras) {
            cmd.env("SIGINAK_EXTRA_ROOTS", joined);
        }
        let child = self.spawn_managed(&mut cmd, "argos.log").map_err(|e| e.to_string())?;
        self.argos = Some(child);
        Ok(())
    }

    pub async fn start_rag(&mut self) -> Result<(), String> {
        if self.is_eco_blocking() {
            return Err("ECO_MODE_ACTIVE: Pil tasarruf modu aktif olduğu için RAG motoru uyutuldu.".into());
        }
        if Self::is_alive(&mut self.rag) { return Ok(()); }
        ensure_runtime_scripts(&self.usb_root);
        let py = self.python_bin().ok_or("Taşınabilir Python bulunamadı")?;
        let srv = self.usb_root.join("04_YAPAY_ZEKA_USB/RAG_Dokumanlar/usb_rag.py");
        if !srv.is_file() { return Err("usb_rag.py bulunamadı".into()); }
        let mut cmd = Command::new(py);
        cmd.env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONUTF8", "1")
            .arg(srv)
            .args([
                "--port", "15002",
            "--llm-url", "http://127.0.0.1:15001/v1/chat/completions",
            "--emb-url", "http://127.0.0.1:15001/v1/embeddings",
            "--tr-url", "http://127.0.0.1:15000/translate",
        ]);
        let child = self.spawn_managed(&mut cmd, "rag.log").map_err(|e| e.to_string())?;
        self.rag = Some(child);
        Ok(())
    }

    pub fn pick_fallback_gguf(&self) -> Option<String> {
        let mut cands = Vec::new();
        for r in self.collect_search_roots() {
            let mdir = r.join("04_YAPAY_ZEKA_USB/Models_GGUF");
            if let Ok(rd) = fs::read_dir(&mdir) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.extension().and_then(|s| s.to_str()).map_or(false, |x| x.eq_ignore_ascii_case("gguf")) {
                        let Ok(meta) = fs::metadata(&p) else { continue };
                        let sz = meta.len();
                        if !meta.is_file() || sz == 0 { continue; }
                        let fname = e.file_name().to_string_lossy().to_string();
                        let low = fname.to_ascii_lowercase();
                        if !low.contains("bge-m3") && !low.contains("mmproj") && !low.contains("whisper") && !low.contains("qwen3tts") && !low.contains("wavtokenizer") {
                            cands.push((fname, sz));
                        }
                    }
                }
            }
        }
        cands.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
        cands.into_iter().next().map(|x| x.0)
    }

    pub fn find_model_file_in_roots(&self, filename: &str) -> Option<(PathBuf, PathBuf)> {
        if filename.is_empty() || filename.contains("..") || filename.contains('/') || filename.contains('\\') {
            return None;
        }
        for r in self.collect_search_roots() {
            let mdir = r.join("04_YAPAY_ZEKA_USB/Models_GGUF");
            let cand = mdir.join(filename);
            if cand.is_file() {
                if let (Ok(cm), Ok(cf)) = (fs::canonicalize(&mdir), fs::canonicalize(&cand)) {
                    if cf.starts_with(&cm) && cf.is_file() {
                        return Some((mdir, cf));
                    }
                }
            }
        }
        None
    }

    pub fn find_companion_mmproj(&self, model_name: &str, preferred_dir: &Path) -> Option<PathBuf> {
        let mlow = model_name.to_ascii_lowercase();
        let mut dirs = vec![preferred_dir.to_path_buf()];
        for r in self.collect_search_roots() {
            let md = r.join("04_YAPAY_ZEKA_USB/Models_GGUF");
            if md != preferred_dir {
                dirs.push(md);
            }
        }
        for d in dirs {
            let Ok(rd) = fs::read_dir(&d) else { continue };
            let mut mm_files: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.file_name()
                            .and_then(|s| s.to_str())
                            .map_or(false, |n| {
                                let nl = n.to_ascii_lowercase();
                                nl.contains("mmproj") && nl.ends_with(".gguf")
                            })
                })
                .collect();
            mm_files.sort();
            let pick = |needles: &[&str]| -> Option<PathBuf> {
                for nd in needles {
                    if let Some(hit) = mm_files.iter().find(|p| {
                        let nl = p
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        nl.contains(nd)
                    }) {
                        return Some(hit.clone());
                    }
                }
                None
            };
            if mlow.contains("medgemma-2-e4b") || mlow.contains("medgemma2-e4b") {
                if let Some(p) = pick(&["medgemma-2-e4b", "medgemma2-e4b", "mmproj-medgemma-2-e4b", "mmproj-f16.gguf", "mmproj-bf16.gguf"]) {
                    return Some(p);
                }
            } else if mlow.contains("medgemma-2-26b") || mlow.contains("medgemma2-26b") {
                if let Some(p) = pick(&["medgemma-2-26b", "medgemma2-26b"]) {
                    return Some(p);
                }
            } else if mlow.contains("translategemma-12b") {
                if let Some(p) = pick(&["translategemma-12b", "translategemma"]) {
                    return Some(p);
                }
            } else if mlow.contains("translategemma-4b") {
                if let Some(p) = pick(&["translategemma-4b", "translategemma"]) {
                    return Some(p);
                }
            } else if mlow.contains("translategemma") {
                if let Some(p) = pick(&["translategemma"]) {
                    return Some(p);
                }
            } else if mlow.contains("qwen3.5-4b") || mlow.contains("qwen_qwen3.5-4b") {
                if let Some(p) = pick(&["qwen3.5-4b", "qwen_qwen3.5-4b", "mmproj-q8_0.gguf", "mmproj-f16.gguf", "mmproj-bf16.gguf"]) {
                    return Some(p);
                }
            } else if mlow.contains("vl") {
                if let Some(p) = mm_files.first() {
                    return Some(p.clone());
                }
            }
        }
        None
    }

    pub fn find_whisper_model(&self, preferred_dir: &Path) -> Option<PathBuf> {
        let mut dirs = vec![preferred_dir.to_path_buf()];
        for r in self.collect_search_roots() {
            for sub in [
                "04_YAPAY_ZEKA_USB/Models_GGUF",
                "04_YAPAY_ZEKA_USB/Whisper",
                "04_YAPAY_ZEKA_USB/Audio_Whisper_TTS",
            ] {
                let md = r.join(sub);
                if !dirs.contains(&md) {
                    dirs.push(md);
                }
            }
        }
        let mut fallback: Vec<(u8, PathBuf)> = Vec::new();
        for d in dirs {
            let Ok(rd) = fs::read_dir(&d) else { continue };
            for ent in rd.flatten() {
                let p = ent.path();
                let Ok(meta) = fs::metadata(&p) else { continue };
                if !meta.is_file() || meta.len() == 0 {
                    continue;
                }
                let Some(nm) = p.file_name().and_then(|s| s.to_str()) else { continue };
                let nl = nm.to_ascii_lowercase();
                if nl == "ggml-small-q5_1.bin" {
                    return Some(p);
                } else if nl.starts_with("ggml-") && nl.ends_with(".bin") && !nl.contains("for-tests") {
                    let prio = if nl.contains("small") { 1 } else if nl.contains("medium") { 2 } else { 3 };
                    fallback.push((prio, p));
                } else if (nl.contains("whisper") || nl.contains("qwen3-asr")) && nl.ends_with(".gguf") {
                    fallback.push((4, p));
                }
            }
        }
        fallback.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        fallback.into_iter().next().map(|x| x.1)
    }

    pub fn find_piper_binary(&self) -> Option<PathBuf> {
        if let Ok(p) = env::var("SIGINAK_PIPER_BIN") {
            let pb = PathBuf::from(p.trim());
            if pb.is_file() {
                return Some(pb);
            }
        }
        let rels: &[&str] = if cfg!(target_os = "windows") {
            &[
                "04_YAPAY_ZEKA_USB/Audio_Whisper_TTS/piper_windows/piper/piper.exe",
                "04_YAPAY_ZEKA_USB/Audio_Whisper_TTS/piper_windows/piper.exe",
                "04_YAPAY_ZEKA_USB/Audio_Whisper_TTS/piper.exe",
            ]
        } else {
            &[
                "04_YAPAY_ZEKA_USB/Audio_Whisper_TTS/piper_linux/piper/piper",
                "04_YAPAY_ZEKA_USB/Audio_Whisper_TTS/piper_linux/piper",
                "04_YAPAY_ZEKA_USB/Audio_Whisper_TTS/piper",
            ]
        };
        for r in self.collect_search_roots() {
            for rel in rels {
                let p = r.join(rel);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
        None
    }

    pub fn list_piper_voices(&self) -> Vec<(String, String, PathBuf)> {
        let mut out: Vec<(String, String, PathBuf)> = Vec::new();
        let mut seen = HashSet::new();
        for r in self.collect_search_roots() {
            for sub in ["04_YAPAY_ZEKA_USB/Audio_Whisper_TTS", "04_YAPAY_ZEKA_USB/Models_GGUF"] {
                let dir = r.join(sub);
                let Ok(rd) = fs::read_dir(&dir) else { continue };
                for ent in rd.flatten() {
                    let p = ent.path();
                    if !p.is_file() {
                        continue;
                    }
                    let Some(nm) = p.file_name().and_then(|s| s.to_str()) else { continue };
                    let nl = nm.to_ascii_lowercase();
                    if !nl.ends_with(".onnx") {
                        continue;
                    }
                    let cfg_p = PathBuf::from(format!("{}.json", p.to_string_lossy()));
                    if !cfg_p.is_file() {
                        continue;
                    }
                    if !seen.insert(nl.clone()) {
                        continue;
                    }
                    let lang = if nl.starts_with("tr_") || nl.contains("-tr_") {
                        "tr".to_string()
                    } else if nl.starts_with("en_") || nl.contains("-en_") {
                        "en".to_string()
                    } else {
                        "other".to_string()
                    };
                    let stem = nm.strip_suffix(".onnx").unwrap_or(nm).to_string();
                    out.push((stem, lang, p));
                }
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    pub fn find_kobold_tts_model(&self, preferred_dir: &Path) -> Option<(PathBuf, Option<PathBuf>)> {
        let mut dirs = vec![preferred_dir.to_path_buf()];
        for r in self.collect_search_roots() {
            for sub in ["04_YAPAY_ZEKA_USB/Models_GGUF", "04_YAPAY_ZEKA_USB/Audio_Whisper_TTS"] {
                let md = r.join(sub);
                if !dirs.contains(&md) {
                    dirs.push(md);
                }
            }
        }
        for d in dirs {
            let Ok(rd) = fs::read_dir(&d) else { continue };
            let mut tts_model: Option<PathBuf> = None;
            let mut wav_tok: Option<PathBuf> = None;
            let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
            files.sort();
            for p in &files {
                let nl = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
                if !nl.ends_with(".gguf") {
                    continue;
                }
                if nl.contains("wavtokenizer") || nl.contains("ttstokenizer") || (nl.contains("tts") && nl.contains("mmproj")) {
                    if wav_tok.is_none() {
                        wav_tok = Some(p.clone());
                    }
                } else if nl.contains("qwen3tts") || nl.contains("qwen3-tts") || nl.contains("outetts") || nl.contains("kokoro") {
                    if tts_model.is_none() {
                        tts_model = Some(p.clone());
                    }
                }
            }
            if let Some(m) = tts_model {
                return Some((m, wav_tok));
            }
        }
        None
    }

    pub fn build_kobold_ai_args(
        canon_model: Option<&Path>,
        mmproj: Option<&Path>,
        emb_path: Option<&Path>,
        whisper: Option<&Path>,
        tts: Option<(&Path, Option<&Path>)>,
        cfg: &AiConfig,
        has_cuda_bin: bool,
        mmproj_cpu_offload: bool,
    ) -> Result<Vec<String>, String> {
        let rpc_mode = normalize_rpc_mode(&cfg.rpc_mode)?;
        let mut args: Vec<String> = Vec::new();
        if rpc_mode == "host" {
            let port = cfg.rpc_port.max(1024);
            match cfg.mode.as_str() {
                "cpu" => args.push("--usecpu".into()),
                "cuda" if has_cuda_bin => {}
                _ => args.push("--usevulkan".into()),
            }
            args.extend([
                "--rpcmode".into(),
                "host".into(),
                "--rpchost".into(),
                "0.0.0.0".into(),
                "--rpcport".into(),
                port.to_string(),
                "--threads".into(),
                cfg.threads.clamp(1, 64).to_string(),
                "--skiplauncher".into(),
            ]);
            return Ok(args);
        }

        let mp_canon = canon_model.ok_or_else(|| "Model yolu eksik.".to_string())?;
        args.push("--model".into());
        args.push(mp_canon.to_string_lossy().into_owned());
        if let Some(mp) = mmproj {
            args.push("--mmproj".into());
            args.push(mp.to_string_lossy().into_owned());
            args.push("--visionmaxres".into());
            args.push("1024".into());
            if mmproj_cpu_offload || cfg.mode == "cpu" {
                args.push("--mmprojcpu".into());
            }
        }
        if let Some(ep) = emb_path {
            if cfg.use_bge_m3 {
                args.push("--embeddingsmodel".into());
                args.push(ep.to_string_lossy().into_owned());
                args.push("--embeddingsmaxctx".into());
                args.push("512".into());
            }
        }
        if let Some(wp) = whisper {
            args.push("--transcribemodel".into());
            args.push(wp.to_string_lossy().into_owned());
        }
        if let Some((tp, tok_opt)) = tts {
            args.push("--ttsmodel".into());
            args.push(tp.to_string_lossy().into_owned());
            if let Some(tok) = tok_opt {
                args.push("--ttswavtokenizer".into());
                args.push(tok.to_string_lossy().into_owned());
            }
        }
        if rpc_mode == "connect" {
            let targets = sanitize_rpc_targets(&cfg.rpc_targets)?;
            if targets.is_empty() {
                return Err("RPC connect modu seçiliyken en az bir hedef (ip:port) girilmelidir.".into());
            }
            args.push("--rpcmode".into());
            args.push("connect".into());
            args.push("--rpctargets".into());
            args.push(targets.join(","));
        }
        let model_low = cfg.model.to_ascii_lowercase();
        if model_low.contains("gemma") {
            args.push("--jinja".into());
            args.push("--useswa".into());
        }
        match cfg.mode.as_str() {
            "cpu" => args.push("--usecpu".into()),
            "cuda" if has_cuda_bin => {}
            _ => args.push("--usevulkan".into()),
        }
        args.extend([
            "--gpulayers".into(),
            cfg.gpu_layers.to_string(),
            "--contextsize".into(),
            cfg.context_size.to_string(),
            "--threads".into(),
            cfg.threads.to_string(),
            "--usemmap".into(),
            "--host".into(),
            "127.0.0.1".into(),
            "--port".into(),
            "15001".into(),
            "--skiplauncher".into(),
        ]);
        Ok(args)
    }

    pub async fn start_ai(&mut self, mut cfg: AiConfig) -> Result<(), String> {
        if self.is_eco_blocking() {
            return Err("ECO_MODE_ACTIVE: Pil <%25 tasarruf modu aktif olduğu için KoboldCpp LLM başlatılmadı.".into());
        }
        let rpc_mode = normalize_rpc_mode(&cfg.rpc_mode)?;
        cfg.rpc_mode = rpc_mode.clone();
        cfg.rpc_port = if cfg.rpc_port < 1024 { 5551 } else { cfg.rpc_port };
        let sanitized_targets = if rpc_mode == "connect" {
            let t = sanitize_rpc_targets(&cfg.rpc_targets)?;
            if t.is_empty() {
                return Err("RPC connect modu için en az bir uzak host (örn. 192.168.1.50:5551) girilmelidir.".into());
            }
            cfg.rpc_targets = t.join(",");
            t
        } else {
            let t = sanitize_rpc_targets(&cfg.rpc_targets).unwrap_or_default();
            cfg.rpc_targets = t.join(",");
            t
        };
        let _ = sanitized_targets;

        Self::kill_slot(&mut self.ai).await;
        self.active_ai_model = None;
        self.active_mmproj_file = None;
        self.active_whisper_file = None;
        self.active_tts_file = None;
        let wait_addr = if rpc_mode == "host" {
            format!("127.0.0.1:{}", cfg.rpc_port)
        } else {
            "127.0.0.1:15001".to_string()
        };
        for _ in 0..20 {
            if tokio::net::TcpStream::connect(&wait_addr).await.is_err() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        let (bin, has_cuda_bin) = self.kobold_bin_for_mode(&cfg.mode).ok_or("KoboldCpp bulunamadı")?;
        cfg.gpu_layers = cfg.gpu_layers.min(200);
        cfg.context_size = cfg.context_size.clamp(1024, 32768);
        cfg.threads = cfg.threads.clamp(1, 64);

        if rpc_mode == "host" {
            let args = Self::build_kobold_ai_args(None, None, None, None, None, &cfg, has_cuda_bin, false)?;
            let mut cmd = Command::new(bin);
            cmd.args(&args);
            let child = self.spawn_managed(&mut cmd, "koboldcpp.log").map_err(|e| e.to_string())?;
            self.active_ai_model = Some(format!("RPC Host :{}", cfg.rpc_port));
            self.ai_config = cfg;
            self.ai = Some(child);
            return Ok(());
        }

        let clean_name = Path::new(cfg.model.trim())
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let resolved = if let Some(hit) = self.find_model_file_in_roots(&clean_name) {
            cfg.model = clean_name;
            hit
        } else if let Some(fb) = self.pick_fallback_gguf() {
            if fb.contains("4B") && cfg.gpu_layers > 28 { cfg.gpu_layers = 28; }
            cfg.model = fb.clone();
            self.find_model_file_in_roots(&fb).ok_or_else(|| format!("Model bulunamadı: {}", fb))?
        } else {
            return Err(format!("Model bulunamadı: {}", clean_name));
        };
        let (mdir, canon_model) = resolved;

        let mmproj_opt = self.find_companion_mmproj(&cfg.model, &mdir);
        let mmproj_name = mmproj_opt
            .as_ref()
            .and_then(|p| p.file_name().and_then(|s| s.to_str()).map(|s| s.to_string()));
        let emb_opt = self.find_model_file_in_roots("bge-m3-Q8_0.gguf").map(|x| x.1);
        let whisper_opt = self.find_whisper_model(&mdir);
        let whisper_name = whisper_opt
            .as_ref()
            .and_then(|p| p.file_name().and_then(|s| s.to_str()).map(|s| s.to_string()));
        let kobold_tts_opt = self.find_kobold_tts_model(&mdir);
        let tts_name = kobold_tts_opt
            .as_ref()
            .and_then(|(p, _)| p.file_name().and_then(|s| s.to_str()).map(|s| s.to_string()));
        let tts_pair = kobold_tts_opt
            .as_ref()
            .map(|(m, tok)| (m.as_path(), tok.as_deref()));
        let hw = detect_hardware_summary();
        let low_vram_mmproj = hw.vram_mb > 0 && hw.vram_mb <= 4500;
        let args = Self::build_kobold_ai_args(
            Some(&canon_model),
            mmproj_opt.as_deref(),
            emb_opt.as_deref(),
            whisper_opt.as_deref(),
            tts_pair,
            &cfg,
            has_cuda_bin,
            low_vram_mmproj,
        )?;
        let mut cmd = Command::new(bin);
        cmd.args(&args);
        let child = self.spawn_managed(&mut cmd, "koboldcpp.log").map_err(|e| e.to_string())?;
        self.active_ai_model = Some(cfg.model.clone());
        self.active_mmproj_file = mmproj_name;
        self.active_whisper_file = whisper_name;
        self.active_tts_file = tts_name;
        self.ai_config = cfg;
        self.ai = Some(child);
        Ok(())
    }

    pub async fn stop_ai(&mut self) {
        Self::kill_slot(&mut self.ai).await;
        self.active_ai_model = None;
        self.active_mmproj_file = None;
        self.active_whisper_file = None;
        self.active_tts_file = None;
    }

    pub async fn stop_rag(&mut self) {
        Self::kill_slot(&mut self.rag).await;
    }

    pub fn is_eco_blocking(&self) -> bool {
        self.runtime_eco_active || self.settings.eco_mode == "on"
    }

    pub async fn enforce_eco_sleep(&mut self, active: bool) {
        self.runtime_eco_active = active;
        if active {
            self.stop_ai().await;
            self.stop_rag().await;
        }
    }

    pub async fn shutdown_all(&mut self) {
        Self::kill_slot(&mut self.ai).await;
        Self::kill_slot(&mut self.rag).await;
        Self::kill_slot(&mut self.argos).await;
        Self::kill_slot(&mut self.kiwix).await;
        self.active_ai_model = None;
        self.active_mmproj_file = None;
        self.active_whisper_file = None;
        self.active_tts_file = None;
    }

    pub fn ai_is_alive(&mut self) -> bool {
        Self::is_alive(&mut self.ai)
    }

    pub fn take_pending_kiwix_manage(&mut self) -> Option<KiwixManageJob> {
        self.pending_kiwix_manage.take()
    }

    pub fn merge_kiwix_meta_cache_xml(meta_cache: &Path, new_xml: &str) -> bool {
        let mut cache_by_fname: HashMap<String, String> = HashMap::new();
        if let Ok(xml) = fs::read_to_string(meta_cache) {
            for line in xml.lines() {
                if !line.trim_start().starts_with("<book ") { continue; }
                let id_is_fallback = Self::xml_attr(line, "id").map(|id| id.starts_with("sig_zim_")).unwrap_or(false);
                if id_is_fallback { continue; }
                if let (Some(p), Some(ttl)) = (Self::xml_attr(line, "path"), Self::xml_attr(line, "title")) {
                    if !ttl.trim().is_empty() {
                        if let Some(fnm) = Self::xml_path_fname(&p) {
                            cache_by_fname.insert(fnm, line.trim().to_string());
                        }
                    }
                }
            }
        }
        let normalized_new = new_xml.replace("><book ", ">\n<book ");
        let mut added = false;
        for line in normalized_new.lines() {
            if !line.trim_start().starts_with("<book ") { continue; }
            if let Some(p) = Self::xml_attr(line, "path") {
                if let Some(fnm) = Self::xml_path_fname(&p) {
                    let trimmed = line.trim().to_string();
                    if cache_by_fname.get(&fnm) != Some(&trimmed) {
                        cache_by_fname.insert(fnm, trimmed);
                        added = true;
                    }
                }
            }
        }
        if !added {
            return false;
        }
        let mut rebuilt = String::from("<?xml version='1.0' encoding='utf-8'?>\n<library version=\"20110515\">\n");
        let mut keys: Vec<&String> = cache_by_fname.keys().collect();
        keys.sort();
        for k in keys {
            if let Some(v) = cache_by_fname.get(k) {
                rebuilt.push_str("  ");
                rebuilt.push_str(v);
                rebuilt.push('\n');
            }
        }
        rebuilt.push_str("</library>\n");
        let tmp = meta_cache.with_extension("xml.tmp");
        if fs::write(&tmp, &rebuilt).is_ok() {
            let _ = fs::rename(&tmp, meta_cache);
        } else {
            let _ = fs::write(meta_cache, rebuilt);
        }
        true
    }

    pub fn cached_scan_any(&self) -> Option<CachedScan> {
        self.cached_scan.clone()
    }

    pub fn cached_scan_fresh(&self) -> Option<CachedScan> {
        self.cached_scan
            .as_ref()
            .filter(|c| c.at.elapsed().as_secs() <= 25)
            .cloned()
    }

    pub fn build_snapshot(
        &mut self,
        lan_enabled: bool,
        http_port: u16,
        https_port: u16,
        lan_ip: &str,
        ai_ready: bool,
        metrics: HostDiskMetrics,
        scan: CachedScan,
        hardware: HardwareSummary,
        power: PowerStatus,
    ) -> SystemSnapshot {
        self.cached_scan = Some(scan.clone());
        let data_dir = self.usb_root.join("02_HARITALAR_VE_POI/Web_Harita/data");
        let ai_alive = Self::is_alive(&mut self.ai);
        let ai_log_tail = if ai_alive && !ai_ready {
            fs::read_to_string(self.temp_dir.join("koboldcpp.log"))
                .map(|s| s.lines().filter(|l| !l.trim().is_empty()).rev().take(2).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" | "))
                .unwrap_or_default()
        } else {
            String::new()
        };

        let active_model_for_mm = if ai_alive {
            self.active_ai_model.clone().unwrap_or_else(|| self.ai_config.model.clone())
        } else {
            scan.models
                .iter()
                .find(|m| !m.is_embedding)
                .map(|m| m.filename.clone())
                .unwrap_or_else(|| self.ai_config.model.clone())
        };
        let detected_mmproj = if ai_alive && self.active_mmproj_file.is_some() {
            self.active_mmproj_file.clone()
        } else {
            self.find_companion_mmproj(&active_model_for_mm, &self.usb_root.join("04_YAPAY_ZEKA_USB/Models_GGUF"))
                .and_then(|p| p.file_name().and_then(|s| s.to_str()).map(|s| s.to_string()))
        };
        let detected_whisper = if ai_alive && self.active_whisper_file.is_some() {
            self.active_whisper_file.clone()
        } else {
            self.find_whisper_model(&self.usb_root.join("04_YAPAY_ZEKA_USB/Models_GGUF"))
                .and_then(|p| p.file_name().and_then(|s| s.to_str()).map(|s| s.to_string()))
        };
        let piper_ready = self.find_piper_binary().is_some();
        let mut tts_voices: Vec<String> = if piper_ready {
            self.list_piper_voices().into_iter().map(|(id, _, _)| id).collect()
        } else {
            Vec::new()
        };
        if let Some(kt) = self.active_tts_file.clone().or_else(|| {
            self.find_kobold_tts_model(&self.usb_root.join("04_YAPAY_ZEKA_USB/Models_GGUF"))
                .and_then(|(p, _)| p.file_name().and_then(|s| s.to_str()).map(|s| s.to_string()))
        }) {
            if !tts_voices.contains(&kt) {
                tts_voices.push(kt);
            }
        }
        let has_tts = !tts_voices.is_empty();

        SystemSnapshot {
            usb_root: self.usb_root.to_string_lossy().to_string(),
            usb_found: is_usb_root_candidate(&self.usb_root),
            marker_present: has_disk_marker(&self.usb_root),
            temp_dir: self.temp_dir.to_string_lossy().to_string(),
            lan_ip: lan_ip.to_string(),
            lan_enabled,
            http_port,
            https_port,
            lang: self.settings.lang.clone(),
            window_mode: self.settings.window_mode.clone(),
            auto_start_workers: self.settings.auto_start_workers,
            auto_start_ai: self.settings.auto_start_ai,
            auto_repair_runtimes: self.settings.auto_repair_runtimes,
            extra_archive_roots: self.settings.extra_archive_roots.clone(),
            a11y_font_scale: self.settings.a11y_font_scale.clone(),
            a11y_high_contrast: self.settings.a11y_high_contrast,
            a11y_tts_assist: self.settings.a11y_tts_assist,
            kiosk_enabled: self.settings.kiosk_enabled,
            kiosk_has_pin: self.settings.kiosk_pin_hash.is_some(),
            total_ram_gb: (metrics.total_ram_gb * 10.0).round() / 10.0,
            free_ram_gb: (metrics.free_ram_gb * 10.0).round() / 10.0,
            cpu_threads: metrics.cpu_threads,
            disk_total_gb: (metrics.disk_total_gb * 10.0).round() / 10.0,
            disk_free_gb: (metrics.disk_free_gb * 10.0).round() / 10.0,
            zim_count: scan.zim_count,
            pdf_count: scan.pdf_count,
            has_vector_pmtiles: data_dir.join("turkey_vector.pmtiles").is_file(),
            has_sat_pmtiles: data_dir.join("turkey_satellite.pmtiles").is_file(),
            has_route_graph: data_dir.join("turkey_routes.bin").is_file(),
            has_argos: self.usb_root.join("05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/ceviri_sunucu.py").is_file(),
            runtime: scan.runtime,
            models: scan.models,
            apks: scan.apks,
            personal_vault_files: scan.personal_vault_files,
            services: ServiceStates {
                kiwix: Self::is_alive(&mut self.kiwix),
                argos: Self::is_alive(&mut self.argos),
                rag: Self::is_alive(&mut self.rag),
                ai: ai_alive,
                ai_ready: ai_alive && ai_ready,
                ai_log_tail,
                active_ai_model: if ai_alive { self.active_ai_model.clone() } else { None },
                has_mmproj: detected_mmproj.is_some(),
                active_mmproj_file: detected_mmproj,
                has_whisper: detected_whisper.is_some(),
                active_whisper_file: detected_whisper,
                has_tts,
                active_tts_voices: tts_voices,
                rpc_mode: normalize_rpc_mode(&self.ai_config.rpc_mode).unwrap_or_else(|_| "disabled".into()),
                rpc_port: if self.ai_config.rpc_port < 1024 { 5551 } else { self.ai_config.rpc_port },
                rpc_targets: sanitize_rpc_targets(&self.ai_config.rpc_targets).unwrap_or_default(),
            },
            ai_config: self.ai_config.clone(),
            hardware,
            power,
        }
    }

    pub fn list_kiwix_books(&self) -> Vec<HashMap<String, String>> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let roots = self.collect_search_roots();
        let root_norms: Vec<String> = roots.iter().map(|r| normalize_path_cmp(r)).collect();
        let mut xml_paths = vec![
            self.temp_dir.join("kiwix_library.xml"),
            self.temp_dir.join("kiwix_meta_cache.xml"),
        ];
        for r in &roots {
            xml_paths.push(r.join("01_KIWIX_ZIM_ARSIVI/kiwix_library_template.xml"));
        }

        for xml_path in &xml_paths {
            if let Ok(xml) = fs::read_to_string(xml_path) {
                for line in xml.lines() {
                    if !line.trim_start().starts_with("<book ") { continue; }
                    let mut m = HashMap::new();
                    for attr in ["id", "path", "title", "description", "language", "date", "articleCount", "size"] {
                        if let Some(val) = Self::xml_attr(line, attr) {
                            m.insert(attr.into(), Self::xml_unescape(&val));
                        }
                    }
                    if let Some(rel) = m.get("path").cloned() {
                        let rel_slash = rel.replace('\\', "/");
                        let p = PathBuf::from(&rel);
                        let p_from_temp = self.temp_dir.join(&rel_slash);
                        let p_norm = normalize_path_cmp(&p);
                        let is_abs_for_cur = p.is_absolute() && root_norms.iter().any(|rn| p_norm.starts_with(rn));
                        let resolved = if is_abs_for_cur && p.is_file() {
                            Some(p)
                        } else if !p.is_absolute() {
                            roots.iter().map(|r| r.join(&rel_slash)).find(|cand| cand.is_file())
                                .or_else(|| if p_from_temp.is_file() { Some(p_from_temp) } else { None })
                        } else {
                            None
                        };
                        let Some(full) = resolved else {
                            continue;
                        };
                        let fname = full.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
                        if fname.is_empty() || seen.contains(&fname) {
                            continue;
                        }
                        seen.insert(fname.clone());
                        m.insert("filename".into(), fname.clone());
                        m.insert("enabled".into(), (!self.disabled_zims.contains(&fname)).to_string());
                        m.insert("exists".into(), "true".into());
                        if m.get("title").map(|s| s.trim().is_empty()).unwrap_or(true) {
                            m.insert("title".into(), fname.trim_end_matches(".zim").replace('_', " "));
                        }
                        out.push(m);
                    }
                }
            }
        }
        let mut disk_zims = Vec::new();
        for r in &roots {
            for d in [r.join("01_KIWIX_ZIM_ARSIVI"), r.join("02_HARITALAR_VE_POI/Kiwix_Maps")] {
                collect_files_ext(&d, "zim", &mut disk_zims);
            }
        }
        for zp in disk_zims {
            let fname = zp.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
            if fname.is_empty() || seen.contains(&fname) { continue; }
            seen.insert(fname.clone());
            let rel = zp.strip_prefix(&self.usb_root).unwrap_or(&zp).to_string_lossy().replace('\\', "/");
            let sz_kb = fs::metadata(&zp).map(|m| m.len() / 1024).unwrap_or(0);
            let mut m = HashMap::new();
            m.insert("id".into(), format!("disk_{}", fname));
            m.insert("path".into(), rel);
            m.insert("title".into(), fname.trim_end_matches(".zim").replace('_', " "));
            m.insert("filename".into(), fname.clone());
            m.insert("enabled".into(), (!self.disabled_zims.contains(&fname)).to_string());
            m.insert("exists".into(), "true".into());
            m.insert("size".into(), sz_kb.to_string());
            out.push(m);
        }
        out
    }
}

fn collect_files_ext(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            let Ok(meta) = fs::metadata(&p) else { continue };
            if meta.is_dir() {
                collect_files_ext(&p, ext, out);
            } else if meta.is_file()
                && meta.len() > 0
                && p.extension().and_then(|s| s.to_str()).map_or(false, |s| s.eq_ignore_ascii_case(ext))
            {
                out.push(p);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ph6_t01_arm64_sbc_detection_and_runtime_paths() {
        assert!(is_low_power_sbc("aarch64", 8.0));
        assert!(is_low_power_sbc("x86_64", 4.0));
        assert!(!is_low_power_sbc("x86_64", 16.0));

        let tmp = std::env::temp_dir().join(format!("sig_arm64_paths_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let kb_arm = tmp.join("04_YAPAY_ZEKA_USB/KoboldCpp/koboldcpp-linux-arm64");
        let k_arm = tmp.join("06_TASINABILIR_YAZILIMLAR/Kiwix/kiwix-tools-linux-arm64/kiwix-serve");
        let py_arm = tmp.join("05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/python_linux_arm64/python/bin/python3");
        fs::create_dir_all(kb_arm.parent().unwrap()).unwrap();
        fs::create_dir_all(k_arm.parent().unwrap()).unwrap();
        fs::create_dir_all(py_arm.parent().unwrap()).unwrap();
        fs::write(&kb_arm, b"ELF").unwrap();
        fs::write(&k_arm, b"ELF").unwrap();
        fs::write(&py_arm, b"ELF").unwrap();

        let sup = Supervisor::new(tmp.clone());
        #[cfg(not(windows))]
        {
            assert_eq!(sup.kiwix_bin_for_arch("aarch64"), Some(k_arm));
            assert_eq!(sup.python_bin_for_arch("aarch64"), Some(py_arm));
            assert_eq!(sup.kobold_bin_for_mode_and_arch("cpu", "aarch64"), Some((kb_arm, false)));
        }
        #[cfg(windows)]
        {
            // On Windows hosts, POSIX/ARM64 ELF files without .exe must not match Windows runtime lookups
            let _ = (&kb_arm, &k_arm, &py_arm);
            assert_eq!(sup.kiwix_bin_for_arch("aarch64"), None);
            assert_eq!(sup.kobold_bin_for_mode_and_arch("cpu", "aarch64"), None);
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn strip_verbatim_and_xml_path_formatting() {
        let p = Path::new(r"\\?\E:\01_KIWIX\a.zim");
        let norm = normalize_path_cmp(p);
        assert!(!norm.starts_with(r"\\?\"));
        let xml_p = Supervisor::format_kiwix_xml_path(Path::new(r"\\?\E:\Dir & More\a.zim"));
        assert!(!xml_p.contains("\\\\?\\"));
        assert!(xml_p.contains("&amp;"));
    }

    #[test]
    fn merge_kiwix_meta_cache_dedups_and_drops_fallback() {
        let tmp = std::env::temp_dir().join(format!("sig_kmeta_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let cache_p = tmp.join("kiwix_meta_cache.xml");
        fs::write(
            &cache_p,
            "<library>\n  <book id=\"sig_zim_0\" path=\"/tmp/a.zim\" title=\"fallback\"></book>\n  <book id=\"uuid1\" path=\"/tmp/b.zim\" title=\"Book B\"></book>\n</library>\n",
        ).unwrap();
        let added = Supervisor::merge_kiwix_meta_cache_xml(
            &cache_p,
            "<library><book id=\"uuid2\" path=\"../01_KIWIX_ZIM_ARSIVI/a.zim\" title=\"Real Book A\"></book></library>",
        );
        assert!(added);
        let merged = fs::read_to_string(&cache_p).unwrap();
        assert!(!merged.contains("sig_zim_0"));
        assert!(merged.contains("Real Book A"));
        assert!(merged.contains("Book B"));
        // Re-applying identical XML is a no-op
        assert!(!Supervisor::merge_kiwix_meta_cache_xml(
            &cache_p,
            "<library><book id=\"uuid2\" path=\"../01_KIWIX_ZIM_ARSIVI/a.zim\" title=\"Real Book A\"></book></library>",
        ));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[cfg(unix)]
    #[test]
    fn start_kiwix_skips_template_zims_and_queues_manage_nonblocking() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = std::env::temp_dir().join(format!("sig_kiwix_nb_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let zdir = tmp.join("01_KIWIX_ZIM_ARSIVI");
        let tdir = tmp.join("06_TASINABILIR_YAZILIMLAR/Kiwix/kiwix-tools-linux");
        let rdir = tmp.join("runtime");
        fs::create_dir_all(&zdir).unwrap();
        fs::create_dir_all(&tdir).unwrap();
        fs::create_dir_all(&rdir).unwrap();
        fs::write(zdir.join("tpl_book.zim"), b"ZIM").unwrap();
        fs::write(zdir.join("extra_book.zim"), b"ZIM").unwrap();
        fs::write(
            zdir.join("kiwix_library_template.xml"),
            "<library><book id=\"tpl1\" path=\"01_KIWIX_ZIM_ARSIVI/tpl_book.zim\" title=\"Template Book\"></book></library>",
        ).unwrap();
        let ks = tdir.join("kiwix-serve");
        let km = tdir.join("kiwix-manage");
        fs::write(&ks, "#!/bin/sh\nsleep 2\n").unwrap();
        fs::write(&km, "#!/bin/sh\nsleep 5\n").unwrap();
        fs::set_permissions(&ks, fs::Permissions::from_mode(0o755)).unwrap();
        fs::set_permissions(&km, fs::Permissions::from_mode(0o755)).unwrap();

        let mut sup = Supervisor::new(tmp.clone());
        sup.temp_dir = rdir;
        let rt = tokio::runtime::Runtime::new().unwrap();
        let t0 = std::time::Instant::now();
        rt.block_on(async {
            sup.start_kiwix().await.unwrap();
        });
        assert!(t0.elapsed().as_millis() < 1200, "start_kiwix blocked on kiwix-manage!");
        let job = sup.take_pending_kiwix_manage().expect("extra_book.zim should be queued");
        assert_eq!(job.zims.len(), 1);
        assert_eq!(job.zims[0].file_name().unwrap(), "extra_book.zim");
        let lib_xml = fs::read_to_string(sup.temp_dir.join("kiwix_library.xml")).unwrap();
        assert!(lib_xml.contains("Template Book"));
        rt.block_on(async {
            sup.shutdown_all().await;
        });
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn resolve_search_roots_deduplicates_and_preserves_order() {
        let tmp = std::env::temp_dir().join(format!("sig_roots_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let main_dir = tmp.join("main");
        let extra_a = tmp.join("extra_a");
        let extra_b = tmp.join("extra_b");
        fs::create_dir_all(&main_dir).unwrap();
        fs::create_dir_all(&extra_a).unwrap();
        fs::create_dir_all(&extra_b).unwrap();

        let resolved = resolve_search_roots(
            &main_dir,
            &[
                "".into(),
                main_dir.to_string_lossy().into_owned(),
                extra_a.to_string_lossy().into_owned(),
                extra_a.to_string_lossy().into_owned(),
                extra_b.to_string_lossy().into_owned(),
            ],
        );
        assert_eq!(resolved.len(), 3);
        assert_eq!(resolved[0], main_dir);
        assert_eq!(resolved[1], extra_a);
        assert_eq!(resolved[2], extra_b);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ph0_t04_power_sysfs_and_eco_hysteresis() {
        let tmp = std::env::temp_dir().join(format!("sig_pwr_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);

        // Peripheral mouse battery at 10% (`scope=Device`) must be ignored; system BAT0 at 19% Discharging triggers Eco
        let hid = tmp.join("hid-mouse-battery");
        let bat0 = tmp.join("BAT0");
        let ac = tmp.join("AC");
        fs::create_dir_all(&hid).unwrap();
        fs::create_dir_all(&bat0).unwrap();
        fs::create_dir_all(&ac).unwrap();
        fs::write(hid.join("type"), "Battery\n").unwrap();
        fs::write(hid.join("scope"), "Device\n").unwrap();
        fs::write(hid.join("capacity"), "10\n").unwrap();
        fs::write(hid.join("status"), "Discharging\n").unwrap();

        fs::write(bat0.join("type"), "Battery\n").unwrap();
        fs::write(bat0.join("scope"), "System\n").unwrap();
        fs::write(bat0.join("capacity"), "19\n").unwrap();
        fs::write(bat0.join("status"), "Discharging\n").unwrap();
        fs::write(ac.join("type"), "Mains\n").unwrap();
        fs::write(ac.join("online"), "0\n").unwrap();

        let (has_b, on_ac, pct) = parse_sysfs_power_supply(&tmp);
        assert!(has_b);
        assert!(!on_ac);
        assert_eq!(pct, Some(19));

        assert!(compute_eco_active("auto", 25, true, false, Some(19), false));
        // Hysteresis keeps Eco active at 27% until >30% (25+5), exits at 35% or when plugged to AC
        assert!(compute_eco_active("auto", 25, true, false, Some(27), true));
        assert!(!compute_eco_active("auto", 25, true, false, Some(35), true));
        assert!(!compute_eco_active("auto", 25, true, true, Some(12), true));
        assert!(compute_eco_active("on", 25, false, true, None, false));
        assert!(!compute_eco_active("off", 25, true, false, Some(5), true));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ph2_t01_mmproj_discovery_and_kobold_args() {
        let tmp = std::env::temp_dir().join(format!("sig_mmproj_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let mdir = tmp.join("04_YAPAY_ZEKA_USB/Models_GGUF");
        fs::create_dir_all(&mdir).unwrap();
        let model_p = mdir.join("Huihui-Qwen3.5-4B-abliterated.Q4_K_M.gguf");
        let mm_p = mdir.join("Huihui-Qwen3.5-4B-abliterated.mmproj-Q8_0.gguf");
        fs::write(&model_p, b"GGUF").unwrap();
        fs::write(&mm_p, b"GGUF").unwrap();

        let sup = Supervisor::new(tmp.clone());
        let scan = build_scan_cache(&tmp);
        assert_eq!(scan.models.len(), 1, "mmproj GGUF must not appear as standalone chat model");

        let found = sup.find_companion_mmproj("Huihui-Qwen3.5-4B-abliterated.Q4_K_M.gguf", &mdir);
        assert!(found.is_some(), "Must match HuggingFace *.mmproj-Q8_0.gguf naming");

        let args = Supervisor::build_kobold_ai_args(
            Some(&model_p),
            found.as_deref(),
            None,
            None,
            None,
            &sup.ai_config,
            false,
            true,
        ).unwrap();
        assert!(args.contains(&"--mmproj".to_string()));
        assert!(args.contains(&"--visionmaxres".to_string()));
        assert!(args.contains(&"--mmprojcpu".to_string()));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ph2_t02_whisper_discovery_and_kobold_args() {
        let tmp = std::env::temp_dir().join(format!("sig_whisper_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let mdir = tmp.join("04_YAPAY_ZEKA_USB/Models_GGUF");
        fs::create_dir_all(&mdir).unwrap();
        let model_p = mdir.join("Huihui-Qwen3.5-4B-abliterated.Q4_K_M.gguf");
        let wh_p = mdir.join("ggml-small-q5_1.bin");
        fs::write(&model_p, b"GGUF").unwrap();
        fs::write(&wh_p, b"ggml").unwrap();

        let sup = Supervisor::new(tmp.clone());
        let scan = build_scan_cache(&tmp);
        assert_eq!(scan.models.len(), 1);
        assert_eq!(sup.pick_fallback_gguf().as_deref(), Some("Huihui-Qwen3.5-4B-abliterated.Q4_K_M.gguf"));

        let found = sup.find_whisper_model(&mdir);
        assert_eq!(found.as_deref(), Some(wh_p.as_path()));

        let args = Supervisor::build_kobold_ai_args(
            Some(&model_p),
            None,
            None,
            found.as_deref(),
            None,
            &sup.ai_config,
            false,
            false,
        ).unwrap();
        assert!(args.contains(&"--transcribemodel".to_string()));
        assert!(args.contains(&wh_p.to_string_lossy().into_owned()));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ph2_t03_piper_voice_and_kobold_tts_discovery() {
        let tmp = std::env::temp_dir().join(format!("sig_piper_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let tdir = tmp.join("04_YAPAY_ZEKA_USB/Audio_Whisper_TTS");
        let pbin_dir = tdir.join(if cfg!(target_os = "windows") { "piper_windows/piper" } else { "piper_linux/piper" });
        fs::create_dir_all(&pbin_dir).unwrap();
        let pbin = pbin_dir.join(if cfg!(target_os = "windows") { "piper.exe" } else { "piper" });
        fs::write(&pbin, b"#!/bin/sh\n").unwrap();
        fs::write(tdir.join("tr_TR-fahrettin-medium.onnx"), b"onnx").unwrap();
        fs::write(tdir.join("tr_TR-fahrettin-medium.onnx.json"), b"{}").unwrap();
        fs::write(tdir.join("en_US-libritts_r-medium.onnx"), b"onnx").unwrap();
        fs::write(tdir.join("en_US-libritts_r-medium.onnx.json"), b"{}").unwrap();

        let sup = Supervisor::new(tmp.clone());
        assert_eq!(sup.find_piper_binary().as_deref(), Some(pbin.as_path()));
        let voices = sup.list_piper_voices();
        assert_eq!(voices.len(), 2);
        assert!(voices.iter().any(|(id, lang, _)| id == "tr_TR-fahrettin-medium" && lang == "tr"));
        assert!(voices.iter().any(|(id, lang, _)| id == "en_US-libritts_r-medium" && lang == "en"));

        let tts_m = tmp.join("04_YAPAY_ZEKA_USB/Models_GGUF/Qwen3TTS-0.6B-Q8_0.gguf");
        let wav_t = tmp.join("04_YAPAY_ZEKA_USB/Models_GGUF/WavTokenizer-Q8_0.gguf");
        fs::create_dir_all(tts_m.parent().unwrap()).unwrap();
        fs::write(&tts_m, b"GGUF").unwrap();
        fs::write(&wav_t, b"GGUF").unwrap();
        let scan = build_scan_cache(&tmp);
        assert_eq!(scan.models.len(), 0, "TTS/WavTokenizer GGUFs must not appear as chat LLMs");
        let args = Supervisor::build_kobold_ai_args(
            Some(&tts_m),
            None,
            None,
            None,
            Some((&tts_m, Some(&wav_t))),
            &sup.ai_config,
            false,
            false,
        ).unwrap();
        assert!(args.contains(&"--ttsmodel".to_string()));
        assert!(args.contains(&"--ttswavtokenizer".to_string()));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ph2_t04_rpc_host_connect_args_and_validation() {
        assert!(sanitize_rpc_targets("192.168.1.50:5551, siginak-gpu.local:5552").is_ok());
        assert!(sanitize_rpc_targets("-evil:5551").is_err());
        assert!(sanitize_rpc_targets("http://192.168.1.50:5551").is_err());
        assert!(sanitize_rpc_targets("192.168.1.50").is_err());
        assert!(normalize_rpc_mode("bogus").is_err());

        let tmp = std::env::temp_dir().join(format!("sig_rpc_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let sup = Supervisor::new(tmp.clone());

        let mut host_cfg = sup.ai_config.clone();
        host_cfg.rpc_mode = "host".into();
        host_cfg.rpc_port = 5566;
        let host_args = Supervisor::build_kobold_ai_args(None, None, None, None, None, &host_cfg, false, false).unwrap();
        assert!(host_args.windows(2).any(|w| w == ["--rpcmode", "host"]));
        assert!(host_args.windows(2).any(|w| w == ["--rpcport", "5566"]));
        assert!(!host_args.contains(&"--model".to_string()));

        let mut conn_cfg = sup.ai_config.clone();
        conn_cfg.rpc_mode = "connect".into();
        conn_cfg.rpc_targets = "127.0.0.1:5566, 10.0.0.5:5551".into();
        let fake_m = tmp.join("m.gguf");
        let conn_args = Supervisor::build_kobold_ai_args(Some(&fake_m), None, None, None, None, &conn_cfg, false, false).unwrap();
        assert!(conn_args.windows(2).any(|w| w == ["--rpcmode", "connect"]));
        assert!(conn_args.windows(2).any(|w| w == ["--rpctargets", "127.0.0.1:5566,10.0.0.5:5551"]));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ph2_t05_medgemma2_and_txgemma_clinical_profiles() {
        let tmp = std::env::temp_dir().join(format!("sig_ph2_t05_clin_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let mdir = tmp.join("04_YAPAY_ZEKA_USB/Models_GGUF");
        fs::create_dir_all(&mdir).unwrap();
        let mg4 = mdir.join("medgemma-2-E4B-it-UD-Q4_K_XL.gguf");
        let mg4_mm = mdir.join("mmproj-medgemma-2-E4B-it-F16.gguf");
        let mg26 = mdir.join("medgemma-2-26B-A4B-it-Q4_K_M.gguf");
        let mg26_mm = mdir.join("mmproj-medgemma-2-26B-A4B-it-Q8_0.gguf");
        let tx9 = mdir.join("google_txgemma-9b-chat-Q4_K_M.gguf");
        for p in [&mg4, &mg4_mm, &mg26, &mg26_mm, &tx9] {
            fs::write(p, b"GGUF").unwrap();
        }

        let sup = Supervisor::new(tmp.clone());
        let scan = build_scan_cache(&tmp);
        let mg4_info = scan.models.iter().find(|m| m.filename == "medgemma-2-E4B-it-UD-Q4_K_XL.gguf").unwrap();
        assert_eq!((mg4_info.recommended_layers, mg4_info.recommended_ctx), (28, 4096));
        let mg26_info = scan.models.iter().find(|m| m.filename == "medgemma-2-26B-A4B-it-Q4_K_M.gguf").unwrap();
        assert_eq!((mg26_info.recommended_layers, mg26_info.recommended_ctx), (24, 8192));
        let tx9_info = scan.models.iter().find(|m| m.filename == "google_txgemma-9b-chat-Q4_K_M.gguf").unwrap();
        assert_eq!((tx9_info.recommended_layers, tx9_info.recommended_ctx), (24, 8192));

        let found_e4b_mm = sup.find_companion_mmproj("medgemma-2-E4B-it-UD-Q4_K_XL.gguf", &mdir);
        assert_eq!(found_e4b_mm.as_deref(), Some(mg4_mm.as_path()));
        let found_26b_mm = sup.find_companion_mmproj("medgemma-2-26B-A4B-it-Q4_K_M.gguf", &mdir);
        assert_eq!(found_26b_mm.as_deref(), Some(mg26_mm.as_path()));

        let mut cfg_mg = sup.ai_config.clone();
        cfg_mg.model = "medgemma-2-E4B-it-UD-Q4_K_XL.gguf".into();
        let args_mg = Supervisor::build_kobold_ai_args(Some(&mg4), found_e4b_mm.as_deref(), None, None, None, &cfg_mg, false, false).unwrap();
        assert!(args_mg.contains(&"--jinja".to_string()));
        assert!(args_mg.contains(&"--useswa".to_string()));
        assert!(args_mg.contains(&"--mmproj".to_string()));
        assert!(args_mg.contains(&mg4_mm.to_string_lossy().into_owned()));

        let mut cfg_tx = sup.ai_config.clone();
        cfg_tx.model = "google_txgemma-9b-chat-Q4_K_M.gguf".into();
        let args_tx = Supervisor::build_kobold_ai_args(Some(&tx9), None, None, None, None, &cfg_tx, false, false).unwrap();
        assert!(args_tx.contains(&"--jinja".to_string()));
        assert!(args_tx.contains(&"--useswa".to_string()));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ph2_t06_domain_ai_catalog_mmproj_and_models() {
        let tmp = std::env::temp_dir().join(format!("sig_ph2_t06_dom_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let mdir = tmp.join("04_YAPAY_ZEKA_USB/Models_GGUF");
        fs::create_dir_all(&mdir).unwrap();
        let tg4 = mdir.join("translategemma-4b-it.Q4_K_M.gguf");
        let tg4_mm = mdir.join("translategemma-4b-it.mmproj-Q8_0.gguf");
        let tg12 = mdir.join("translategemma-12b-it.Q4_K_M.gguf");
        let tg12_mm = mdir.join("translategemma-12b-it.mmproj-Q8_0.gguf");
        let phi4 = mdir.join("microsoft_Phi-4-mini-instruct-Q4_K_M.gguf");
        let coder7 = mdir.join("Qwen2.5-Coder-7B-Instruct-Q4_K_M.gguf");
        let qwen14 = mdir.join("Qwen3-14B-Q4_K_M.gguf");
        for p in [&tg4, &tg4_mm, &tg12, &tg12_mm, &phi4, &coder7, &qwen14] {
            fs::write(p, b"GGUF").unwrap();
        }

        let sup = Supervisor::new(tmp.clone());
        let scan = build_scan_cache(&tmp);
        assert_eq!(scan.models.len(), 5, "mmprojs must be paired, not listed as standalone LLMs");
        assert_eq!(scan.models.iter().find(|m| m.filename.contains("Phi-4-mini")).unwrap().recommended_ctx, 4096);
        assert_eq!(scan.models.iter().find(|m| m.filename.contains("Coder-7B")).unwrap().recommended_layers, 24);
        assert_eq!(scan.models.iter().find(|m| m.filename.contains("Qwen3-14B")).unwrap().recommended_layers, 12);

        assert_eq!(sup.find_companion_mmproj("translategemma-4b-it.Q4_K_M.gguf", &mdir).as_deref(), Some(tg4_mm.as_path()));
        assert_eq!(sup.find_companion_mmproj("translategemma-12b-it.Q4_K_M.gguf", &mdir).as_deref(), Some(tg12_mm.as_path()));

        let mut cfg12 = sup.ai_config.clone();
        cfg12.model = "translategemma-12b-it.Q4_K_M.gguf".into();
        let args12 = Supervisor::build_kobold_ai_args(Some(&tg12), Some(&tg12_mm), None, None, None, &cfg12, false, false).unwrap();
        assert!(args12.contains(&"--jinja".to_string()));
        assert!(args12.contains(&"--useswa".to_string()));
        assert!(args12.contains(&"--mmproj".to_string()));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn local_map_source_discovery_respects_exclude_root() {
        let tmp = std::env::temp_dir().join(format!("sig_map_excl_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let ddir = tmp.join("02_HARITALAR_VE_POI/Web_Harita/data");
        fs::create_dir_all(&ddir).unwrap();
        fs::write(ddir.join("turkey_vector.pmtiles"), vec![b'P'; 120_000]).unwrap();

        let prev_cwd = env::current_dir().unwrap();
        let _ = &prev_cwd;
        let roots_with_excl = collect_local_map_source_roots(Some(&tmp));
        assert!(
            roots_with_excl.iter().all(|r| normalize_path_cmp(r) != normalize_path_cmp(&tmp)),
            "excluded root must never be returned as local map source"
        );
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn cross_platform_fs_compat_and_launcher_detection() {
        assert_eq!(classify_fs_compat("exFAT"), "full");
        assert_eq!(classify_fs_compat("exfat"), "full");
        assert_eq!(classify_fs_compat("ntfs3"), "ntfs");
        assert_eq!(classify_fs_compat("FAT32"), "fat32_4gb_limit");
        assert_eq!(classify_fs_compat("vfat"), "fat32_4gb_limit");
        assert_eq!(classify_fs_compat("ext4"), "linux_only");
        assert_eq!(classify_fs_compat("btrfs"), "linux_only");
        assert_eq!(classify_fs_compat(""), "unknown");

        let tmp = std::env::temp_dir().join(format!("sig_xplat_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        assert_eq!(has_cross_platform_launchers(&tmp), (false, false));
        fs::write(tmp.join("SIGINAK_LINUX_PORTABLE"), b"\x7fELF").unwrap();
        fs::write(tmp.join("SIGINAK_WINDOWS.exe"), b"MZ").unwrap();
        assert_eq!(has_cross_platform_launchers(&tmp), (true, true));
        provision_usb_launchers(&tmp);
        assert!(tmp.join("BASLAT_WINDOWS.bat").is_file());
        assert!(tmp.join("BASLAT_WEB_TARAYICIDA_AC.bat").is_file());
        assert!(tmp.join("BASLAT_WEB_TARAYICIDA_AC.sh").is_file());
        let _ = fs::remove_dir_all(&tmp);
    }
}

pub fn parse_sysfs_power_supply(root: &Path) -> (bool, bool, Option<u8>) {
    let mut best_pct: Option<u8> = None;
    let mut best_priority: u8 = 0;
    let mut bat_charging = false;
    let mut mains_online = false;

    let Ok(rd) = fs::read_dir(root) else {
        return (false, true, None);
    };
    for ent in rd.flatten() {
        let dir = ent.path();
        let kind = fs::read_to_string(dir.join("type")).unwrap_or_default();
        let kind_t = kind.trim();
        if kind_t.eq_ignore_ascii_case("Mains") {
            let online = fs::read_to_string(dir.join("online")).unwrap_or_default();
            if online.trim() == "1" {
                mains_online = true;
            }
            continue;
        }
        if !kind_t.eq_ignore_ascii_case("Battery") {
            continue;
        }
        let scope = fs::read_to_string(dir.join("scope")).unwrap_or_default();
        if scope.trim().eq_ignore_ascii_case("Device") {
            continue;
        }
        let Ok(cap_s) = fs::read_to_string(dir.join("capacity")) else {
            continue;
        };
        let Ok(cap) = cap_s.trim().parse::<u16>() else {
            continue;
        };
        let cap_u8 = cap.min(100) as u8;
        let status = fs::read_to_string(dir.join("status")).unwrap_or_default();
        let status_t = status.trim();
        if status_t.eq_ignore_ascii_case("Charging") || status_t.eq_ignore_ascii_case("Full") {
            bat_charging = true;
        }
        let name = ent.file_name().to_string_lossy().to_ascii_uppercase();
        let prio = if name.starts_with("BAT") || name.contains("CMB") || name.contains("MACSMC") { 2 } else { 1 };
        if prio >= best_priority {
            best_priority = prio;
            best_pct = Some(cap_u8);
        }
    }
    if best_pct.is_none() {
        return (false, true, None);
    }
    (true, bat_charging || mains_online, best_pct)
}

pub fn detect_host_battery(sim_override: Option<(u8, bool)>) -> (bool, bool, Option<u8>, bool) {
    if let Some((pct, on_ac)) = sim_override {
        return (true, on_ac, Some(pct.min(100)), true);
    }
    if let Ok(raw) = env::var("SIGINAK_BATTERY_SIM") {
        let t = raw.trim();
        if !t.is_empty() {
            let (pct_s, mode_s) = t.split_once(':').unwrap_or((t, "discharging"));
            if let Ok(p) = pct_s.trim().parse::<u8>() {
                let on_ac = mode_s.trim().eq_ignore_ascii_case("ac") || mode_s.trim().eq_ignore_ascii_case("charging");
                return (true, on_ac, Some(p.min(100)), true);
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        let mut sps = SYSTEM_POWER_STATUS {
            ACLineStatus: 255,
            BatteryFlag: 255,
            BatteryLifePercent: 255,
            SystemStatusFlag: 0,
            BatteryLifeTime: u32::MAX,
            BatteryFullLifeTime: u32::MAX,
        };
        if unsafe { GetSystemPowerStatus(&mut sps) } != 0 {
            let no_battery = (sps.BatteryFlag & 128) != 0 || sps.BatteryFlag == 255 || sps.BatteryLifePercent > 100;
            let on_ac = sps.ACLineStatus != 0;
            if !no_battery {
                return (true, on_ac, Some(sps.BatteryLifePercent), false);
            }
            return (false, on_ac, None, false);
        }
        return (false, true, None, false);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let (has_b, on_ac, pct) = parse_sysfs_power_supply(Path::new("/sys/class/power_supply"));
        (has_b, on_ac, pct, false)
    }
}

pub fn compute_eco_active(
    eco_mode: &str,
    threshold_pct: u8,
    has_battery: bool,
    on_ac: bool,
    battery_pct: Option<u8>,
    was_active: bool,
) -> bool {
    match eco_mode.trim().to_ascii_lowercase().as_str() {
        "on" => true,
        "off" => false,
        _ => {
            if !has_battery || on_ac {
                return false;
            }
            let Some(p) = battery_pct else {
                return false;
            };
            let thr = threshold_pct.clamp(5, 80);
            if was_active {
                p <= thr.saturating_add(5).min(95)
            } else {
                p <= thr
            }
        }
    }
}

