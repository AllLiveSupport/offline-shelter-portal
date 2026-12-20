use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecoveryIsoPreset {
    pub id: String,
    pub name: String,
    pub arch: String,
    pub approx_mb: u64,
    pub purpose_tr: String,
    pub purpose_en: String,
    pub checksum_url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DualPartitionPlan {
    pub disk_gb: f64,
    pub efi_boot_mb: u64,
    pub safety_free_mb: u64,
    pub iso_reserve_mb: u64,
    pub siginak_data_mb: u64,
    pub fs_type: String,
    pub linux_cmd: String,
    pub windows_steps: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FoundIsoFile {
    pub name: String,
    pub rel_path: String,
    pub size_bytes: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecoveryUsbStatus {
    pub usb_root: String,
    pub ventoy_json_present: bool,
    pub ventoy_tools_present: bool,
    pub isos: Vec<FoundIsoFile>,
    pub presets: Vec<RecoveryIsoPreset>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IsoVerifyResult {
    pub ok: bool,
    pub rel_path: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub expected_sha256: Option<String>,
    pub matched: Option<bool>,
}

pub fn curated_recovery_isos() -> Vec<RecoveryIsoPreset> {
    vec![
        RecoveryIsoPreset {
            id: "systemrescue_amd64".into(),
            name: "SystemRescue Live (x86_64)".into(),
            arch: "x86_64".into(),
            approx_mb: 980,
            purpose_tr: "Çökmüş Linux/Windows kurtarma, GParted, TestDisk, fsck, ddrescue & tarayıcı.".into(),
            purpose_en: "Offline OS/disk recovery: GParted, TestDisk, fsck, ddrescue & chroot repair.".into(),
            checksum_url: "https://www.system-rescue.org/Download/".into(),
        },
        RecoveryIsoPreset {
            id: "gparted_live".into(),
            name: "GParted Live Rescue ISO".into(),
            arch: "x86_64".into(),
            approx_mb: 520,
            purpose_tr: "Disk bölümlendirme, exFAT/NTFS/ext4 onarımı ve klonlama.".into(),
            purpose_en: "Partition resizing, exFAT/NTFS/ext4 repair and rescue imaging.".into(),
            checksum_url: "https://gparted.org/download.php".into(),
        },
        RecoveryIsoPreset {
            id: "alpine_extended".into(),
            name: "Alpine Linux Extended ISO (x86_64 / aarch64)".into(),
            arch: "multi".into(),
            approx_mb: 240,
            purpose_tr: "Ultra hafif (~240 MB) acil RAM boot işletim sistemi & donanım tanısı.".into(),
            purpose_en: "Ultra-lightweight (~240 MB) emergency RAM boot OS and hardware rescue shell.".into(),
            checksum_url: "https://alpinelinux.org/downloads/".into(),
        },
        RecoveryIsoPreset {
            id: "ventoy_release".into(),
            name: "Ventoy Multiboot Bootloader (1.0.99+)".into(),
            arch: "x86_64 + arm64".into(),
            approx_mb: 22,
            purpose_tr: "USB belleği verileri silmeden çoklu ISO boot aracı + SIĞINAK veri diski yapar (VTOYEFI 32 MB).".into(),
            purpose_en: "Installs hidden 32MB VTOYEFI boot partition while keeping exFAT /ISOs & SIGINAK data usable.".into(),
            checksum_url: "https://www.ventoy.net/en/download.html".into(),
        },
    ]
}

pub fn plan_ventoy_dual_layout(disk_gb: f64, iso_reserve_gb: f64) -> Result<DualPartitionPlan, String> {
    if !disk_gb.is_finite() || disk_gb < 16.0 {
        return Err("Kurtarma USB planı için en az 16 GB disk gerekir".into());
    }
    let total_mb = (disk_gb * 920.0).round() as u64; // Real formatted binary GiB (~115 GiB for 128 GB retail USB)
    let efi_boot_mb = 32u64;
    let safety_free_mb = ((total_mb as f64) * 0.10).ceil() as u64;
    let req_iso_mb = (iso_reserve_gb.max(0.5) * 1024.0).round() as u64;
    let max_iso_mb = total_mb.saturating_sub(efi_boot_mb + safety_free_mb + 2048);
    if req_iso_mb > max_iso_mb {
        return Err(format!(
            "ISO ayrımı ({req_iso_mb} MB) %10 boş alan + temel SIĞINAK payını aşıyor (en fazla {max_iso_mb} MB)"
        ));
    }
    let siginak_data_mb = total_mb.saturating_sub(efi_boot_mb + safety_free_mb + req_iso_mb);

    let linux_cmd = format!(
        "sudo bash ./Ventoy2Disk.sh -i -g -L SIGINAK_USB /dev/sdX  # Uyari: Sadece hedef USB cihazini secin! ISO dosyalarini /ISOs/ altina kopyalayin."
    );
    let windows_steps = vec![
        "1. Ventoy2Disk.exe programini Yonetici olarak calistirin (Option -> Partition Style: GPT secin).".into(),
        "2. Sadece kurtarma USB surucusunu secin; exFAT ana bolumunu 'SIGINAK_USB' etiketleyin (VTOYEFI = 32 MB gizli boot bolumu olusur).".into(),
        "3. SIGINAK klasorlerini (01_KIWIX_ZIM_ARSIVI .. SIGINAK_WINDOWS.exe) ana kok dizine kopyalayin.".into(),
        "4. SystemRescue vb. kurtarma .iso dosyalarini /ISOs/ klasorune koyun ve asagidan ventoy.json olusturun.".into(),
    ];

    Ok(DualPartitionPlan {
        disk_gb,
        efi_boot_mb,
        safety_free_mb,
        iso_reserve_mb: req_iso_mb,
        siginak_data_mb,
        fs_type: "Partition 1: exFAT (SIGINAK_DATA + /ISOs) | Partition 2: VTOYEFI 32MB FAT16".into(),
        linux_cmd,
        windows_steps,
    })
}

pub fn generate_ventoy_json(iso_filenames: &[String]) -> String {
    let mut aliases = Vec::new();
    for raw in iso_filenames {
        let name = Path::new(raw)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .trim();
        if name.is_empty() || !name.to_ascii_lowercase().ends_with(".iso") {
            continue;
        }
        let label = if name.to_ascii_lowercase().contains("systemrescue") {
            format!("SIGINAK Kurtarma: SystemRescue ({name})")
        } else if name.to_ascii_lowercase().contains("gparted") {
            format!("SIGINAK Disk Onarim: GParted ({name})")
        } else {
            format!("SIGINAK Rescue ISO: {name}")
        };
        aliases.push(serde_json::json!({
            "image": format!("/ISOs/{name}"),
            "alias": label
        }));
    }
    let root = serde_json::json!({
        "control": [
            { "VTOY_DEFAULT_MENU_MODE": "0" },
            { "VTOY_FILT_DOT_UNDERSCORE_FILE": "1" },
            { "VTOY_DEFAULT_SEARCH_ROOT": "/ISOs" }
        ],
        "menu_alias": aliases
    });
    serde_json::to_string_pretty(&root).unwrap_or_else(|_| "{}".into())
}

fn scan_iso_dir(root: &Path, dir: &Path, out: &mut Vec<FoundIsoFile>) {
    if !dir.is_dir() {
        return;
    }
    if let Ok(rd) = fs::read_dir(dir) {
        let mut ents: Vec<_> = rd.flatten().collect();
        ents.sort_by_key(|e| e.file_name());
        for ent in ents {
            let p = ent.path();
            if p.is_file() {
                let name = ent.file_name().to_string_lossy().to_string();
                if name.to_ascii_lowercase().ends_with(".iso") && !name.starts_with('.') {
                    let sz = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                    let rel = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                    out.push(FoundIsoFile {
                        name,
                        rel_path: rel,
                        size_bytes: sz,
                    });
                }
            }
        }
    }
}

pub fn scan_recovery_usb(usb_root: &Path) -> RecoveryUsbStatus {
    let mut isos = Vec::new();
    for rel in ["ISOs", "06_TASINABILIR_YAZILIMLAR/Kurtarma_USB"] {
        scan_iso_dir(usb_root, &usb_root.join(rel), &mut isos);
    }
    let ventoy_json_present = usb_root.join("ventoy/ventoy.json").is_file();
    let kurtarma_dir = usb_root.join("06_TASINABILIR_YAZILIMLAR/Kurtarma_USB");
    let ventoy_tools_present = kurtarma_dir.join("Ventoy2Disk.sh").is_file()
        || kurtarma_dir.join("Ventoy2Disk.exe").is_file()
        || usb_root.join("ventoy").is_dir();

    RecoveryUsbStatus {
        usb_root: usb_root.to_string_lossy().to_string(),
        ventoy_json_present,
        ventoy_tools_present,
        isos,
        presets: curated_recovery_isos(),
    }
}

pub fn is_safe_recovery_rel_path(rel_path: &str) -> Result<PathBuf, String> {
    let norm = rel_path.trim().replace('\\', "/");
    if norm.is_empty()
        || norm.starts_with('/')
        || norm.contains(':')
        || norm.contains('\0')
        || norm.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err("Geçersiz ISO yolu".into());
    }
    if !(norm.starts_with("ISOs/") || norm.starts_with("06_TASINABILIR_YAZILIMLAR/Kurtarma_USB/")) {
        return Err("ISO dosyaları yalnızca ISOs/ veya 06_TASINABILIR_YAZILIMLAR/Kurtarma_USB/ altından doğrulanabilir".into());
    }
    if !norm.to_ascii_lowercase().ends_with(".iso") {
        return Err("Yalnızca .iso uzantılı dosyalar doğrulanabilir".into());
    }
    Ok(PathBuf::from(&norm))
}

pub fn verify_recovery_iso(
    usb_root: &Path,
    rel_path: &str,
    expected_sha256: Option<&str>,
) -> Result<IsoVerifyResult, String> {
    let safe_rel = is_safe_recovery_rel_path(rel_path)?;
    let full = usb_root.join(&safe_rel);
    if !full.is_file() {
        return Err(format!("ISO dosyası bulunamadı: {}", safe_rel.display()));
    }
    let meta = fs::metadata(&full).map_err(|e| format!("Dosya bilgisi okunamadı: {e}"))?;
    let mut f = File::open(&full).map_err(|e| format!("ISO açılamadı: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 65536];
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("ISO okuma hatası: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let got_sha = hex::encode(hasher.finalize());
    let exp_clean = expected_sha256
        .map(|s| s.trim().split_whitespace().next().unwrap_or("").to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let matched = exp_clean.as_ref().map(|e| e == &got_sha);

    Ok(IsoVerifyResult {
        ok: matched.unwrap_or(true),
        rel_path: safe_rel.to_string_lossy().replace('\\', "/"),
        size_bytes: meta.len(),
        sha256: got_sha,
        expected_sha256: exp_clean,
        matched,
    })
}

pub fn write_ventoy_config(usb_root: &Path, iso_filenames: Vec<String>) -> Result<String, String> {
    let mut names = iso_filenames;
    if names.is_empty() {
        let status = scan_recovery_usb(usb_root);
        names = status.isos.into_iter().map(|i| i.name).collect();
    }
    let vdir = usb_root.join("ventoy");
    fs::create_dir_all(&vdir).map_err(|e| format!("ventoy dizini oluşturulamadı: {e}"))?;
    let json_txt = generate_ventoy_json(&names);
    let out_p = vdir.join("ventoy.json");
    fs::write(&out_p, json_txt.as_bytes()).map_err(|e| format!("ventoy.json yazılamadı: {e}"))?;
    Ok("ventoy/ventoy.json".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ph6_t02_ventoy_dual_layout_json_and_iso_sha256_verify() {
        // 1. Partition planner enforces >=10% free and minimum 16GB
        assert!(plan_ventoy_dual_layout(8.0, 2.0).is_err());
        let plan = plan_ventoy_dual_layout(128.0, 4.0).unwrap();
        assert_eq!(plan.efi_boot_mb, 32);
        assert!(plan.safety_free_mb >= (128.0 * 920.0 * 0.10) as u64);
        assert_eq!(plan.iso_reserve_mb, 4096);
        assert!(plan.siginak_data_mb > 100_000);

        // 2. Traversal / extension guard
        assert!(is_safe_recovery_rel_path("../../etc/passwd").is_err());
        assert!(is_safe_recovery_rel_path("09_OZEL_ARSIV/x.iso").is_err());
        assert!(is_safe_recovery_rel_path("ISOs/not_an_iso.txt").is_err());

        // 3. Streaming SHA-256 verification + ventoy.json write
        let tmp = std::env::temp_dir().join(format!("sig_ventoy_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("ISOs")).unwrap();
        let sample = b"SIGINAK_RESCUE_ISO_PAYLOAD";
        fs::write(tmp.join("ISOs/systemrescue-11.03-amd64.iso"), sample).unwrap();
        let expected_hex = hex::encode(Sha256::digest(sample));

        let ok_res = verify_recovery_iso(&tmp, "ISOs/systemrescue-11.03-amd64.iso", Some(&expected_hex)).unwrap();
        assert!(ok_res.ok);
        assert_eq!(ok_res.matched, Some(true));

        let bad_res = verify_recovery_iso(&tmp, "ISOs/systemrescue-11.03-amd64.iso", Some("0000dead")).unwrap();
        assert!(!bad_res.ok);
        assert_eq!(bad_res.matched, Some(false));

        let rel = write_ventoy_config(&tmp, vec![]).unwrap();
        assert_eq!(rel, "ventoy/ventoy.json");
        let vj = fs::read_to_string(tmp.join("ventoy/ventoy.json")).unwrap();
        assert!(vj.contains("systemrescue-11.03-amd64.iso"));
        assert!(vj.contains("VTOY_DEFAULT_SEARCH_ROOT"));

        let _ = fs::remove_dir_all(&tmp);
    }
}

