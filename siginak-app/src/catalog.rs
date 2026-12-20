use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    fs,
    io::{BufWriter, Read, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};
use flate2::read::{DeflateDecoder, GzDecoder};
use futures_util::stream::{self, StreamExt};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::{mpsc, Notify, RwLock, Semaphore};

#[derive(Clone, Serialize, Deserialize)]
pub struct CatalogItem {
    pub id: String,
    pub name: String,
    pub category: String,
    pub lang: String,       // "tr" | "en" | "tr-en" | "all"
    pub media: String,      // "maxi" | "nopic" | "data"
    pub rel_path: String,
    pub url: String,
    pub torrent_url: Option<String>,   // Kiwix .torrent / magnet linki (opsiyonel)
    pub size_mb: u64,
    pub description: String,
    pub tiers: Vec<String>,
    pub downloadable: bool,
    pub source_label: String,
    pub installed: bool,
    pub disk_bytes: u64,
    #[serde(default)]
    pub installed_on_target: bool,
    #[serde(default)]
    pub target_disk_bytes: u64,
    pub download_method: String,       // "direct" | "torrent" | "magnet" | "kiwix_opds"
}

#[derive(Clone, Serialize, Deserialize)]
pub struct DownloadTask {
    pub id: String,
    pub name: String,
    pub rel_path: String,
    pub url: String,
    pub torrent_url: Option<String>,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub status: String, // "queued" | "downloading" | "verifying" | "done" | "paused" | "error" | "seeding"
    pub speed_mbps: f64,
    pub sha256: Option<String>,
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirror_note: Option<String>,
    pub download_method: String,
}

#[derive(Clone, Serialize)]
pub struct CleanupCandidate {
    pub id: String,
    pub label: String,
    pub rel_path: String,
    pub size_bytes: u64,
    pub reason: String,
}

pub type DownloadMap = Arc<RwLock<HashMap<String, DownloadTask>>>;
pub type CancelFlags = Arc<RwLock<HashSet<String>>>;

struct EntrySpec {
    id: &'static str,
    name: &'static str,
    category: &'static str,
    lang: &'static str,
    media: &'static str,
    rel_path: &'static str,
    match_prefix: &'static str,
    url: &'static str,
    size_mb: u64,
    desc: &'static str,
    tiers: &'static [&'static str],
    downloadable: bool,
    source_label: &'static str,
}

/// Kiwix ZIM dosyasının .torrent URL'sini dinamik olarak üretir.
/// Kiwix'in tüm ZIM linkleri için `.torrent` sonekini eklemek yeterlidir:
///   https://download.kiwix.org/zim/wikipedia/file.zim → .../file.zim.torrent
///
/// `url` alanı `"kiwix:<kategori>/<dosya_ön eki>"` şeklindedir (ör. `"kiwix:wikipedia/wikipedia_tr_all_maxi_"`).
/// `rel_path` alanı tam dosya yolunu içerir (ör. `01_KIWIX_ZIM_ARSIVI/01_TURKCE/wikipedia_tr_all_maxi_2026-09.zim`).
pub fn compute_kiwix_torrent_url(kiwix_url: &str, rel_path: &str) -> Option<String> {
    let prefix = kiwix_url.strip_prefix("kiwix:")?;
    let (category, _file_prefix) = prefix.split_once('/')?;
    let filename = Path::new(rel_path)
        .file_name()?
        .to_str()?;
    if !filename.ends_with(".zim") {
        return None;
    }
    Some(format!(
        "https://download.kiwix.org/zim/{category}/{filename}.torrent"
    ))
}

fn catalog_specs() -> Vec<EntrySpec> {
    vec![
        // --- Kiwix Türkçe ---
        EntrySpec {
            id: "zim_wiki_tr",
            name: "Vikipedi Türkçe (Resimli)",
            category: "Kiwix Türkçe",
            lang: "tr",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/01_TURKCE/wikipedia_tr_all_maxi_2026-09.zim",
            match_prefix: "wikipedia_tr_all_maxi_",
            url: "kiwix:wikipedia/wikipedia_tr_all_maxi_",
            size_mb: 8500,
            desc: "Türkçe Vikipedi tam sürüm (görseller dahil, otomatik son sürüm).",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_ifixit_tr",
            name: "iFixit Tamir Rehberi (TR)",
            category: "Kiwix Türkçe",
            lang: "tr",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/01_TURKCE/ifixit_tr_all_2026-03.zim",
            match_prefix: "ifixit_tr_all_",
            url: "kiwix:ifixit/ifixit_tr_all_",
            size_mb: 3460,
            desc: "Adım adım cihaz, motor ve elektronik onarım kılavuzu (Türkçe).",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_wikibooks_tr",
            name: "Vikikitap Türkçe",
            category: "Kiwix Türkçe",
            lang: "tr",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/01_TURKCE/wikibooks_tr_all_maxi_2026-09.zim",
            match_prefix: "wikibooks_tr_all_maxi_",
            url: "kiwix:wikibooks/wikibooks_tr_all_maxi_",
            size_mb: 26,
            desc: "Türkçe ders ve başvuru kitapları.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_wiktionary_tr",
            name: "Vikisözlük Türkçe",
            category: "Kiwix Türkçe",
            lang: "tr",
            media: "nopic",
            rel_path: "01_KIWIX_ZIM_ARSIVI/01_TURKCE/wiktionary_tr_all_nopic_2026-10.zim",
            match_prefix: "wiktionary_tr_all_nopic_",
            url: "kiwix:wiktionary/wiktionary_tr_all_nopic_",
            size_mb: 775,
            desc: "Çevrimdışı Türkçe sözlük.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_phet_tr",
            name: "PhET İnteraktif Fizik/Kimya Simülasyonları (TR)",
            category: "Kiwix Türkçe",
            lang: "tr",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/01_TURKCE/phet_tr_all_2026-11.zim",
            match_prefix: "phet_tr_all_",
            url: "kiwix:phet/phet_tr_all_",
            size_mb: 102,
            desc: "Colorado Üniversitesi elektrik, optik, kimya ve fizik deney laboratuvarı (Türkçe).",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix PhET",
        },
        EntrySpec {
            id: "zim_wikisource_tr",
            name: "Vikikaynak Türkçe",
            category: "Kiwix Türkçe",
            lang: "tr",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/01_TURKCE/wikisource_tr_all_maxi_2026-10.zim",
            match_prefix: "wikisource_tr_all_maxi_",
            url: "kiwix:wikisource/wikisource_tr_all_maxi_",
            size_mb: 65,
            desc: "Türkçe tarihi metinler, kanunlar ve serbest kütüphane eserleri.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_wikiquote_tr",
            name: "Vikisöz Türkçe",
            category: "Kiwix Türkçe",
            lang: "tr",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/01_TURKCE/wikiquote_tr_all_full_2026-11.zim",
            match_prefix: "wikiquote_tr_all_full_",
            url: "kiwix:wikiquote/wikiquote_tr_all_full_",
            size_mb: 61,
            desc: "Türkçe özlü sözler, atasözleri ve kaynak alıntıları.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_wiki_tr_nopic",
            name: "Vikipedi Türkçe (Resimsiz Hafif)",
            category: "Kiwix Türkçe",
            lang: "tr",
            media: "nopic",
            rel_path: "01_KIWIX_ZIM_ARSIVI/01_TURKCE/wikipedia_tr_all_nopic_2026-09.zim",
            match_prefix: "wikipedia_tr_all_nopic_",
            url: "kiwix:wikipedia/wikipedia_tr_all_nopic_",
            size_mb: 3573,
            desc: "16–32 GB bellekler için görselsiz tüm Türkçe Vikipedi.",
            tiers: &[],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_wiki_tr_comp",
            name: "Vikipedi Türkçe — Bilgisayar & Teknoloji",
            category: "Kiwix Türkçe",
            lang: "tr",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/01_TURKCE/wikipedia_tr_computer_maxi_2026-10.zim",
            match_prefix: "wikipedia_tr_computer_maxi_",
            url: "kiwix:wikipedia/wikipedia_tr_computer_maxi_",
            size_mb: 98,
            desc: "Türkçe bilgisayar bilimleri, ağ, donanım ve yazılım maddeleri.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_wiki_tr_top",
            name: "Vikipedi Türkçe — En Popüler Maddeler (Hafif)",
            category: "Kiwix Türkçe",
            lang: "tr",
            media: "nopic",
            rel_path: "01_KIWIX_ZIM_ARSIVI/01_TURKCE/wikipedia_tr_top_nopic_2026-10.zim",
            match_prefix: "wikipedia_tr_top_nopic_",
            url: "kiwix:wikipedia/wikipedia_tr_top_nopic_",
            size_mb: 591,
            desc: "Acil durumlar için en sık başvurulan Türkçe Vikipedi maddeleri.",
            tiers: &[],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        // --- Kiwix TED Konferansları (Türkçe Altyazılı & Çok Dilli Videolar) ---
        EntrySpec {
            id: "ted_tech",
            name: "TED — Teknoloji & İnovasyon Videoları",
            category: "Kiwix TED & Konferans",
            lang: "tr-en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/06_TED_KONFERANSLARI/ted_mul_tech_2025-10.zim",
            match_prefix: "ted_mul_tech_",
            url: "kiwix:ted/ted_mul_tech_",
            size_mb: 113,
            desc: "Hafif TED Teknoloji video arşivi (TR altyazılı çok dilli videolar).",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix TED",
        },
        EntrySpec {
            id: "ted_nasa",
            name: "TED — NASA & Uzay Araştırmaları Videoları",
            category: "Kiwix TED & Konferans",
            lang: "tr-en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/06_TED_KONFERANSLARI/ted_mul_nasa_2026-09.zim",
            match_prefix: "ted_mul_nasa_",
            url: "kiwix:ted/ted_mul_nasa_",
            size_mb: 140,
            desc: "NASA araştırmacıları, astronomi ve uzay mühendisliği TED videoları.",
            tiers: &["128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix TED",
        },
        EntrySpec {
            id: "ted_ideas",
            name: "TED — Seçme Fikirler & Buluşlar (Ideas)",
            category: "Kiwix TED & Konferans",
            lang: "tr-en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/06_TED_KONFERANSLARI/ted_mul_ideas_2026-09.zim",
            match_prefix: "ted_mul_ideas_",
            url: "kiwix:ted/ted_mul_ideas_",
            size_mb: 257,
            desc: "İlham veren bilim insanları ve yenilikçi çözümler TED seçkisi (TR altyazı dahil).",
            tiers: &["128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix TED",
        },
        EntrySpec {
            id: "ted_life",
            name: "TED — Yaşam, Dayanıklılık & Toplum (Life)",
            category: "Kiwix TED & Konferans",
            lang: "tr-en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/06_TED_KONFERANSLARI/ted_mul_life_2026-09.zim",
            match_prefix: "ted_mul_life_",
            url: "kiwix:ted/ted_mul_life_",
            size_mb: 468,
            desc: "Yaşam, hayatta kalma psikolojisi ve insan hikayeleri TED koleksiyonu.",
            tiers: &["256g", "512g"],
            downloadable: true,
            source_label: "Kiwix TED",
        },
        EntrySpec {
            id: "ted_farming",
            name: "TED — Tarım, Toprak & Gıda Üretimi Videoları",
            category: "Kiwix TED & Konferans",
            lang: "tr-en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/06_TED_KONFERANSLARI/ted_mul_farming_2026-09.zim",
            match_prefix: "ted_mul_farming_",
            url: "kiwix:ted/ted_mul_farming_",
            size_mb: 838,
            desc: "Sürdürülebilir tarım, su ve yerel gıda üretimi üzerine TED konuşmaları.",
            tiers: &["256g", "512g"],
            downloadable: true,
            source_label: "Kiwix TED",
        },
        EntrySpec {
            id: "ted_water",
            name: "TED — Su Kaynakları & Arıtma Teknolojileri",
            category: "Kiwix TED & Konferans",
            lang: "tr-en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/06_TED_KONFERANSLARI/ted_mul_water_2026-09.zim",
            match_prefix: "ted_mul_water_",
            url: "kiwix:ted/ted_mul_water_",
            size_mb: 832,
            desc: "Temiz su elde etme, kuraklık ve arıtma çözümleri TED videoları.",
            tiers: &["256g", "512g"],
            downloadable: true,
            source_label: "Kiwix TED",
        },
        EntrySpec {
            id: "ted_robots",
            name: "TED — Robotik & Otonom Sistemler Videoları",
            category: "Kiwix TED & Konferans",
            lang: "tr-en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/06_TED_KONFERANSLARI/ted_mul_robots_2026-09.zim",
            match_prefix: "ted_mul_robots_",
            url: "kiwix:ted/ted_mul_robots_",
            size_mb: 1200,
            desc: "Arama-kurtarma robotları, otonomi ve mekatronik konuşmaları.",
            tiers: &[],
            downloadable: true,
            source_label: "Kiwix TED",
        },
        EntrySpec {
            id: "ted_energy",
            name: "TED — Enerji, Güneş & Elektrik Sistemleri",
            category: "Kiwix TED & Konferans",
            lang: "tr-en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/06_TED_KONFERANSLARI/ted_mul_energy_2026-09.zim",
            match_prefix: "ted_mul_energy_",
            url: "kiwix:ted/ted_mul_energy_",
            size_mb: 1800,
            desc: "Yenilenebilir enerji, pil ve şebekeden bağımsız güç sistemleri konuşmaları.",
            tiers: &[],
            downloadable: true,
            source_label: "Kiwix TED",
        },
        EntrySpec {
            id: "ted_engineering",
            name: "TED — Mühendislik & Altyapı Videoları",
            category: "Kiwix TED & Konferans",
            lang: "tr-en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/06_TED_KONFERANSLARI/ted_mul_engineering_2026-09.zim",
            match_prefix: "ted_mul_engineering_",
            url: "kiwix:ted/ted_mul_engineering_",
            size_mb: 2876,
            desc: "Yapı, malzeme, köprü ve pratik mühendislik çözümleri.",
            tiers: &[],
            downloadable: true,
            source_label: "Kiwix TED",
        },
        EntrySpec {
            id: "ted_medicine",
            name: "TED — Tıp, Cerrahi & Tedavi Videoları",
            category: "Kiwix TED & Konferans",
            lang: "tr-en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/06_TED_KONFERANSLARI/ted_mul_medicine_2026-09.zim",
            match_prefix: "ted_mul_medicine_",
            url: "kiwix:ted/ted_mul_medicine_",
            size_mb: 4101,
            desc: "Modern tıp, acil müdahale, aşılar ve klinik yenilikler (TR altyazılı).",
            tiers: &[],
            downloadable: true,
            source_label: "Kiwix TED",
        },
        EntrySpec {
            id: "ted_ai",
            name: "TED — Yapay Zeka (AI) Konferans Arşivi",
            category: "Kiwix TED & Konferans",
            lang: "tr-en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/06_TED_KONFERANSLARI/ted_mul_ai_2026-09.zim",
            match_prefix: "ted_mul_ai_",
            url: "kiwix:ted/ted_mul_ai_",
            size_mb: 3644,
            desc: "Yapay zeka tarihi, derin öğrenme ve gelecek konuşmaları.",
            tiers: &[],
            downloadable: true,
            source_label: "Kiwix TED",
        },
        EntrySpec {
            id: "ted_psychology",
            name: "TED — Psikoloji & Kriz Yönetimi Videoları",
            category: "Kiwix TED & Konferans",
            lang: "tr-en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/06_TED_KONFERANSLARI/ted_mul_psychology_2026-09.zim",
            match_prefix: "ted_mul_psychology_",
            url: "kiwix:ted/ted_mul_psychology_",
            size_mb: 4600,
            desc: "Travma sonrası dayanıklılık, stres kontrolü ve davranış bilimi.",
            tiers: &[],
            downloadable: true,
            source_label: "Kiwix TED",
        },
        EntrySpec {
            id: "ted_science",
            name: "TED — Genel Bilim Dev Video Arşivi",
            category: "Kiwix TED & Konferans",
            lang: "tr-en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/06_TED_KONFERANSLARI/ted_mul_science_2026-09.zim",
            match_prefix: "ted_mul_science_",
            url: "kiwix:ted/ted_mul_science_",
            size_mb: 15000,
            desc: "Tüm temel bilim alanlarında yüzlerce çevrimdışı TED videosu.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix TED",
        },
        EntrySpec {
            id: "ted_food",
            name: "TED — Gıda, Beslenme & Tarım Geleceği",
            category: "Kiwix TED & Konferans",
            lang: "tr-en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/06_TED_KONFERANSLARI/ted_mul_food_2026-09.zim",
            match_prefix: "ted_mul_food_",
            url: "kiwix:ted/ted_mul_food_",
            size_mb: 2212,
            desc: "Gıda güvenliği, beslenme ve sürdürülebilir tarım TED konuşmaları (TR altyazılı).",
            tiers: &["128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix TED",
        },
        EntrySpec {
            id: "ted_computers",
            name: "TED — Bilgisayar, Ağ & Siber Teknoloji",
            category: "Kiwix TED & Konferans",
            lang: "tr-en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/06_TED_KONFERANSLARI/ted_mul_computers_2026-09.zim",
            match_prefix: "ted_mul_computers_",
            url: "kiwix:ted/ted_mul_computers_",
            size_mb: 3073,
            desc: "Bilgi sistemleri, ağ mimarisi ve dijital dayanıklılık TED arşivi (TR altyazılı).",
            tiers: &["256g", "512g"],
            downloadable: true,
            source_label: "Kiwix TED",
        },
        EntrySpec {
            id: "ted_sustainability",
            name: "TED — Sürdürülebilirlik & Özerk Yaşam",
            category: "Kiwix TED & Konferans",
            lang: "tr-en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/06_TED_KONFERANSLARI/ted_mul_sustainability_2026-09.zim",
            match_prefix: "ted_mul_sustainability_",
            url: "kiwix:ted/ted_mul_sustainability_",
            size_mb: 5604,
            desc: "Kendi kendine yeten yaşam ve ekolojik sistemler TED koleksiyonu (TR altyazılı).",
            tiers: &["256g", "512g"],
            downloadable: true,
            source_label: "Kiwix TED",
        },
        EntrySpec {
            id: "ted_environment",
            name: "TED — Çevre, Ekosistem & Doğa Bilimleri",
            category: "Kiwix TED & Konferans",
            lang: "tr-en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/06_TED_KONFERANSLARI/ted_mul_environment_2026-09.zim",
            match_prefix: "ted_mul_environment_",
            url: "kiwix:ted/ted_mul_environment_",
            size_mb: 5955,
            desc: "Ekoloji, ormanlar, su kaynakları ve doğal denge TED arşivi (TR altyazılı).",
            tiers: &["256g", "512g"],
            downloadable: true,
            source_label: "Kiwix TED",
        },
        EntrySpec {
            id: "ted_innovation",
            name: "TED — İnovasyon, Buluşlar & Tasarım",
            category: "Kiwix TED & Konferans",
            lang: "tr-en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/06_TED_KONFERANSLARI/ted_mul_innovation_2026-09.zim",
            match_prefix: "ted_mul_innovation_",
            url: "kiwix:ted/ted_mul_innovation_",
            size_mb: 7216,
            desc: "Sahada çözüm üreten yenilikçi mühendislik ve buluşlar (TR altyazılı).",
            tiers: &["256g", "512g"],
            downloadable: true,
            source_label: "Kiwix TED",
        },
        EntrySpec {
            id: "ted_climate",
            name: "TED — İklim Değişikliği & Afet Direnci",
            category: "Kiwix TED & Konferans",
            lang: "tr-en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/06_TED_KONFERANSLARI/ted_mul_climate-change_2026-09.zim",
            match_prefix: "ted_mul_climate-change_",
            url: "kiwix:ted/ted_mul_climate-change_",
            size_mb: 6550,
            desc: "İklim krizleri, ekstrem hava olayları ve uyum stratejileri (TR altyazılı).",
            tiers: &["256g", "512g"],
            downloadable: true,
            source_label: "Kiwix TED",
        },
        EntrySpec {
            id: "ted_health",
            name: "TED — Halk Sağlığı & Salgın Yönetimi",
            category: "Kiwix TED & Konferans",
            lang: "tr-en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/06_TED_KONFERANSLARI/ted_mul_health_2026-09.zim",
            match_prefix: "ted_mul_health_",
            url: "kiwix:ted/ted_mul_health_",
            size_mb: 7475,
            desc: "Kapsamlı tıp, toplum sağlığı, beslenme ve koruyucu hekimlik (TR altyazılı).",
            tiers: &["128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix TED",
        },
        EntrySpec {
            id: "ted_education",
            name: "TED — Eğitim & Öğrenme Yöntemleri",
            category: "Kiwix TED & Konferans",
            lang: "tr-en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/06_TED_KONFERANSLARI/ted_mul_education_2026-09.zim",
            match_prefix: "ted_mul_education_",
            url: "kiwix:ted/ted_mul_education_",
            size_mb: 10950,
            desc: "Alternatif eğitim, bilim öğretimi ve pedagoji TED videoları (TR altyazılı).",
            tiers: &["256g", "512g"],
            downloadable: true,
            source_label: "Kiwix TED",
        },
        EntrySpec {
            id: "ted_technology",
            name: "TED — Büyük Teknoloji Video Koleksiyonu",
            category: "Kiwix TED & Konferans",
            lang: "tr-en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/06_TED_KONFERANSLARI/ted_mul_technology_2026-09.zim",
            match_prefix: "ted_mul_technology_",
            url: "kiwix:ted/ted_mul_technology_",
            size_mb: 16835,
            desc: "Kiwix TED arşivinin en büyük teknoloji & mühendislik video seti (TR altyazılı).",
            tiers: &["256g", "512g"],
            downloadable: true,
            source_label: "Kiwix TED",
        },
        // --- Tıp & Sağlık ---
        EntrySpec {
            id: "zim_mdwiki",
            name: "MDWiki Klinik Tıp Ansiklopedisi",
            category: "Tıp & Sağlık",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/02_TIP_VE_SAGLIK/mdwiki_en_all_maxi_2025-11.zim",
            match_prefix: "mdwiki_en_all_maxi_",
            url: "kiwix:other/mdwiki_en_all_maxi_",
            size_mb: 2200,
            desc: "WikiProjectMed hekim ve saha tıbbı ansiklopedisi.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_medline",
            name: "MedlinePlus Hasta & Hastalık Rehberi",
            category: "Tıp & Sağlık",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/02_TIP_VE_SAGLIK/medlineplus.gov_en_all_2025-01.zim",
            match_prefix: "medlineplus.gov_en_all_",
            url: "kiwix:zimit/medlineplus.gov_en_all_",
            size_mb: 1855,
            desc: "ABD Ulusal Tıp Kütüphanesi hastalık/ilaç rehberi.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_zimgit_med",
            name: "Zimgit Saha Tıbbı Kartları",
            category: "Tıp & Sağlık",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/02_TIP_VE_SAGLIK/zimgit-medicine_en_2024-08.zim",
            match_prefix: "zimgit-medicine_en_",
            url: "kiwix:other/zimgit-medicine_en_",
            size_mb: 67,
            desc: "Hafif acil ilk yardım kartları.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_milmed",
            name: "Askeri & Saha Cerrahisi (FAS)",
            category: "Tıp & Sağlık",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/02_TIP_VE_SAGLIK/irp.fas.org_en_military-medicine_2026-10.zim",
            match_prefix: "irp.fas.org_en_military-medicine_",
            url: "kiwix:zimit/irp.fas.org_en_military-medicine_",
            size_mb: 62,
            desc: "Travma, turnike, yanık ve saha cerrahisi kılavuzları.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_wiki_en_med",
            name: "Wikipedia Tıp Ansiklopedisi (Resimli EN)",
            category: "Tıp & Sağlık",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/02_TIP_VE_SAGLIK/wikipedia_en_medicine_maxi_2026-10.zim",
            match_prefix: "wikipedia_en_medicine_maxi_",
            url: "kiwix:wikipedia/wikipedia_en_medicine_maxi_",
            size_mb: 1700,
            desc: "WikiProjectMed tarafından derlenen eksiksiz resimli klinik Wikipedia tıp seti.",
            tiers: &["128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_med_se",
            name: "Medical Sciences StackExchange Q&A",
            category: "Tıp & Sağlık",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/02_TIP_VE_SAGLIK/medicalsciences.stackexchange.com_en_all_2026-10.zim",
            match_prefix: "medicalsciences.stackexchange.com_en_all_",
            url: "kiwix:stack_exchange/medicalsciences.stackexchange.com_en_all_",
            size_mb: 58,
            desc: "Hekim ve araştırmacıların tıbbi soru-cevap arşivi.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix SE",
        },
        EntrySpec {
            id: "zim_librepath",
            name: "LibrePathology Patoloji Atlası",
            category: "Tıp & Sağlık",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/02_TIP_VE_SAGLIK/librepathology_en_all_maxi_2026-11.zim",
            match_prefix: "librepathology_en_all_maxi_",
            url: "kiwix:other/librepathology_en_all_maxi_",
            size_mb: 76,
            desc: "Tanısal patoloji ve laboratuvar bulguları rehberi.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_lt_med",
            name: "LibreTexts — Tıp, Hemşirelik & Anatomi Ders Kitapları",
            category: "Tıp & Sağlık",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/02_TIP_VE_SAGLIK/libretexts.org_en_med_2025-01.zim",
            match_prefix: "libretexts.org_en_med_",
            url: "kiwix:libretexts/libretexts.org_en_med_",
            size_mb: 1100,
            desc: "Açık kaynak üniversite tıp, anatomi ve farmakoloji ders kitapları.",
            tiers: &["128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix LibreTexts",
        },
        EntrySpec {
            id: "zim_medcoe_borden",
            name: "US Army Borden Institute — Savaş & Travma Tıbbı",
            category: "Tıp & Sağlık",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/02_TIP_VE_SAGLIK/medcoe.army.mil_en_borden_2026-12c.zim",
            match_prefix: "medcoe.army.mil_en_borden_",
            url: "kiwix:zimit/medcoe.army.mil_en_borden_",
            size_mb: 5841,
            desc: "Askeri saha cerrahisi, travma, KBRN tıbbi savunma ve yanık ders kitapları.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Askeri Tıp",
        },
        EntrySpec {
            id: "zim_quickguides_med",
            name: "Hızlı Tıbbi Müdahale Videoları (QuickGuides)",
            category: "Tıp & Sağlık",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/02_TIP_VE_SAGLIK/quickguidesformedicine_en_all_2026-11.zim",
            match_prefix: "quickguidesformedicine_en_all_",
            url: "kiwix:videos/quickguidesformedicine_en_all_",
            size_mb: 503,
            desc: "Video destekli klinik muayene, yara bakımı ve acil ilk yardım eğitimleri.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_cdc",
            name: "CDC Seyahat Sağlığı, Salgın & Aşı Rehberi",
            category: "Tıp & Sağlık",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/02_TIP_VE_SAGLIK/wwwnc.cdc.gov_en_all_2024-11.zim",
            match_prefix: "wwwnc.cdc.gov_en_all_",
            url: "kiwix:zimit/wwwnc.cdc.gov_en_all_",
            size_mb: 170,
            desc: "Enfeksiyon hastalıkları, salgın önleme, parazitler ve ilaç dozları.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_nhs_med",
            name: "NHS İlaç & Etken Madde Rehberi (A–Z)",
            category: "Tıp & Sağlık",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/02_TIP_VE_SAGLIK/nhs.uk_en_medicines_2026-09b.zim",
            match_prefix: "nhs.uk_en_medicines_",
            url: "kiwix:zimit/nhs.uk_en_medicines_",
            size_mb: 15,
            desc: "Temel ilaçlar, yan etkiler, dozaj uyarıları ve etkileşim rehberi.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        // --- Hayatta Kalma & Mühendislik ---
        EntrySpec {
            id: "zim_ready",
            name: "Ready.gov Afet Hazırlık",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/ready.gov_en_all_2026-10.zim",
            match_prefix: "ready.gov_en_all_",
            url: "kiwix:zimit/ready.gov_en_all_",
            size_mb: 1945,
            desc: "Deprem, sel, yangın ve KBRN acil durum protokolleri.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_lowtech_mag",
            name: "Low-tech Magazine (Elektriksiz & Güneş Enerjili Çözümler)",
            category: "Hayatta Kalma & Tamir",
            lang: "all",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/solar.lowtechmagazine.com_mul_all_2025-01.zim",
            match_prefix: "solar.lowtechmagazine.com_mul_all_",
            url: "kiwix:zimit/solar.lowtechmagazine.com_mul_all_",
            size_mb: 668,
            desc: "Elektriksiz ve düşük teknolojili enerji, ısıtma, mekanik ve sığınak pratik çözümleri.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Zimit",
        },
        EntrySpec {
            id: "zim_water_z",
            name: "Zimgit Acil Su Arıtma",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/zimgit-water_en_2024-08.zim",
            match_prefix: "zimgit-water_en_",
            url: "kiwix:other/zimgit-water_en_",
            size_mb: 20,
            desc: "Filtreleme, klorlama ve su dezenfeksiyon rehberi.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_ifixit_en",
            name: "iFixit Tamir Ansiklopedisi (EN)",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/ifixit_en_all_2025-12.zim",
            match_prefix: "ifixit_en_all_",
            url: "kiwix:ifixit/ifixit_en_all_",
            size_mb: 4064,
            desc: "Tüm cihaz ve elektronik tamir şemaları.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_appropedia",
            name: "Appropedia Uygun Teknoloji & Enerji",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/appropedia_en_all_maxi_2026-02.zim",
            match_prefix: "appropedia_en_all_maxi_",
            url: "kiwix:other/appropedia_en_all_maxi_",
            size_mb: 555,
            desc: "Güneş enerjisi, biyogaz, tarım ve su sistemleri.",
            tiers: &["128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_energypedia",
            name: "Energypedia Yenilenebilir Saha Enerjisi",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "nopic",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/energypedia_en_all_nopic_2026-06.zim",
            match_prefix: "energypedia_en_all_nopic_",
            url: "kiwix:other/energypedia_en_all_nopic_",
            size_mb: 689,
            desc: "Güneş paneli, mikro-hidro, rüzgar ve biyogaz kurulum rehberleri.",
            tiers: &["256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_beready_uk",
            name: "BeReady UK Afet & Kriz Hazırlığı",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/beready.campaign.gov.uk_en_all_2026-11a.zim",
            match_prefix: "beready.campaign.gov.uk_en_all_",
            url: "kiwix:zimit/beready.campaign.gov.uk_en_all_",
            size_mb: 158,
            desc: "Kesinti, sel, aşırı soğuk ve sığınma acil eylem rehberi.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Zimit",
        },
        EntrySpec {
            id: "zim_100r",
            name: "100 Rabbits Şebekeden Bağımsız Yaşam (Off-Grid)",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/100r.co_en_all_2026-11.zim",
            match_prefix: "100r.co_en_all_",
            url: "kiwix:zimit/100r.co_en_all_",
            size_mb: 169,
            desc: "Düşük enerjili güneş/tekne sistemleri, yemek saklama ve çevrimdışı araçlar.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Zimit",
        },
        EntrySpec {
            id: "zim_based_cooking",
            name: "Based.Cooking Temel Yemek & Saklama Tarifleri",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/based.cooking_en_all_2026-11.zim",
            match_prefix: "based.cooking_en_all_",
            url: "kiwix:zimit/based.cooking_en_all_",
            size_mb: 22,
            desc: "Temel malzemelerle pratik yemek, ekmek, turşu ve konserve yapım tarifleri.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Zimit",
        },
        EntrySpec {
            id: "zim_ham_se",
            name: "Amatör Telsiz & Anten Mühendisliği (Ham Radio SE)",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/ham.stackexchange.com_en_all_2026-10.zim",
            match_prefix: "ham.stackexchange.com_en_all_",
            url: "kiwix:stack_exchange/ham.stackexchange.com_en_all_",
            size_mb: 74,
            desc: "HF/VHF/UHF telsiz, anten yapımı, propagasyon ve acil haberleşme soru-cevapları.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix SE",
        },
        EntrySpec {
            id: "zim_wood_se",
            name: "Marangozluk & Ahşap Yapı (Woodworking SE)",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/woodworking.stackexchange.com_en_all_2026-10.zim",
            match_prefix: "woodworking.stackexchange.com_en_all_",
            url: "kiwix:stack_exchange/woodworking.stackexchange.com_en_all_",
            size_mb: 102,
            desc: "El aletleri, ahşap birleştirme ve yapısal tamir teknikleri.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix SE",
        },
        EntrySpec {
            id: "zim_garden_se",
            name: "Tarım, Tohum & Bahçecilik (Gardening SE)",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/gardening.stackexchange.com_en_all_2026-10.zim",
            match_prefix: "gardening.stackexchange.com_en_all_",
            url: "kiwix:stack_exchange/gardening.stackexchange.com_en_all_",
            size_mb: 890,
            desc: "Sebze yetiştiriciliği, toprak iyileştirme, hastalık kontrolü ve kompost.",
            tiers: &["256g", "512g"],
            downloadable: true,
            source_label: "Kiwix SE",
        },
        EntrySpec {
            id: "zim_diy_se",
            name: "Ev Tesisatı, Elektrik & Tamir (DIY StackExchange)",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/diy.stackexchange.com_en_all_2026-10.zim",
            match_prefix: "diy.stackexchange.com_en_all_",
            url: "kiwix:stack_exchange/diy.stackexchange.com_en_all_",
            size_mb: 1989,
            desc: "Su tesisatı, elektrik panosu, yalıtım ve yapı onarımı soru-cevapları.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix SE",
        },
        EntrySpec {
            id: "zim_lrnselfreliance",
            name: "Learn Self Reliance — Kendi Kendine Yeten Yaşam Videoları",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/lrnselfreliance_en_all_2026-09.zim",
            match_prefix: "lrnselfreliance_en_all_",
            url: "kiwix:videos/lrnselfreliance_en_all_",
            size_mb: 3789,
            desc: "Tarım, barınak, su, enerji, gıda saklama ve pratik hayatta kalma video arşivi.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_prepper_food",
            name: "Canadian Prepper — Acil Gıda Depolama & Muhafaza",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/canadian-prepper_en_preppingfood_2026-10.zim",
            match_prefix: "canadian-prepper_en_preppingfood_",
            url: "kiwix:videos/canadian-prepper_en_preppingfood_",
            size_mb: 2093,
            desc: "Uzun ömürlü erzak, konserve, kurutma ve kriz dönemi beslenme planları.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_prepper_winter",
            name: "Canadian Prepper — Kış Koşullarında Hayatta Kalma",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/canadian-prepper_en_winterprepping_2026-08.zim",
            match_prefix: "canadian-prepper_en_winterprepping_",
            url: "kiwix:videos/canadian-prepper_en_winterprepping_",
            size_mb: 1279,
            desc: "Soğuk iklim ısıtma, yalıtım, yakıt ve elektrik kesintisi hazırlıkları.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_post_disaster",
            name: "Zimgit Afet Sonrası Kurtarma & Sahra Rehberi",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/zimgit-post-disaster_en_2024-05.zim",
            match_prefix: "zimgit-post-disaster_en_",
            url: "kiwix:other/zimgit-post-disaster_en_",
            size_mb: 614,
            desc: "Deprem/afet sonrası enkaz, barınma, sanitasyon, su ve ilk 72 saat kılavuzu.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Zimgit",
        },
        EntrySpec {
            id: "zim_food_prep",
            name: "Zimgit Gıda Hazırlama & Koruma El Kitabı",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/zimgit-food-preparation_en_2025-04.zim",
            match_prefix: "zimgit-food-preparation_en_",
            url: "kiwix:other/zimgit-food-preparation_en_",
            size_mb: 93,
            desc: "Elektriksiz gıda saklama, fermantasyon, tuzlama, kurutma ve pişirme.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Zimgit",
        },
        EntrySpec {
            id: "zim_knots",
            name: "Zimgit İp, Düğüm & Kurtarma Bağları Rehberi",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/zimgit-knots_en_2024-08.zim",
            match_prefix: "zimgit-knots_en_",
            url: "kiwix:other/zimgit-knots_en_",
            size_mb: 26,
            desc: "Kurtarma, tırmanış, barınak kurma ve yük taşıma düğümleri görsel arşivi.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Zimgit",
        },
        EntrySpec {
            id: "zim_survivors_maxi",
            name: "Survivors Hayatta Kalma Topluluk El Kitabı",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/survivors_en_all_maxi_2026-09.zim",
            match_prefix: "survivors_en_all_maxi_",
            url: "kiwix:other/survivors_en_all_maxi_",
            size_mb: 90,
            desc: "Doğada yaşam, tuzaklar, sığınak, ateş ve kriz dönemi temel beceriler.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_foss_cooking",
            name: "Açık Kaynak Pratik Tarifler & Ekmek Yapımı",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/foss.cooking_en_all_2026-11.zim",
            match_prefix: "foss.cooking_en_all_",
            url: "kiwix:zimit/foss.cooking_en_all_",
            size_mb: 29,
            desc: "Az malzemeyle yüksek kalorili sahra mutfağı ve maya/ekmek rehberi.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Zimit",
        },
        EntrySpec {
            id: "zim_lt_geo",
            name: "LibreTexts — Jeoloji, Su Kaynakları & Yer Bilimleri",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/libretexts.org_en_geo_2026-01.zim",
            match_prefix: "libretexts.org_en_geo_",
            url: "kiwix:libretexts/libretexts.org_en_geo_",
            size_mb: 1133,
            desc: "Yeraltı suları, mineraller, toprak yapısı ve deprem jeolojisi ders kitapları.",
            tiers: &["128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix LibreTexts",
        },
        EntrySpec {
            id: "zim_mechanics_se",
            name: "Motorlu Taşıt & Mekanik Tamir (Mechanics SE)",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/mechanics.stackexchange.com_en_all_2026-10.zim",
            match_prefix: "mechanics.stackexchange.com_en_all_",
            url: "kiwix:stack_exchange/mechanics.stackexchange.com_en_all_",
            size_mb: 326,
            desc: "Dizel/benzinli motor arızaları, jeneratör ve araç tamiri soru-cevapları.",
            tiers: &["128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix SE",
        },
        EntrySpec {
            id: "zim_cooking_se",
            name: "Gıda Bilimi & Mutfak Kimyası (Cooking SE)",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/cooking.stackexchange.com_en_all_2026-10.zim",
            match_prefix: "cooking.stackexchange.com_en_all_",
            url: "kiwix:stack_exchange/cooking.stackexchange.com_en_all_",
            size_mb: 227,
            desc: "Gıda güvenliği, bozulma tespiti ve pişirme teknikleri arşivi.",
            tiers: &["128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix SE",
        },
        EntrySpec {
            id: "zim_outdoors_se",
            name: "Doğa, Kamp & Ekstrem Arazi (Outdoors SE)",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/outdoors.stackexchange.com_en_all_2026-10.zim",
            match_prefix: "outdoors.stackexchange.com_en_all_",
            url: "kiwix:stack_exchange/outdoors.stackexchange.com_en_all_",
            size_mb: 135,
            desc: "Dağcılık, navigasyon, hipotermi önleme ve vahşi doğa çözümleri.",
            tiers: &["128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix SE",
        },
        EntrySpec {
            id: "zim_lifehacks_se",
            name: "Pratik Çözümler & Saha İpuçları (Lifehacks SE)",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/lifehacks.stackexchange.com_en_all_2026-10.zim",
            match_prefix: "lifehacks.stackexchange.com_en_all_",
            url: "kiwix:stack_exchange/lifehacks.stackexchange.com_en_all_",
            size_mb: 47,
            desc: "Kısıtlı imkânlarla günlük problemleri çözme teknikleri.",
            tiers: &["128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix SE",
        },
        EntrySpec {
            id: "zim_eng_se",
            name: "Makine, İnşaat & Yapı Mühendisliği (Engineering SE)",
            category: "Hayatta Kalma & Tamir",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/engineering.stackexchange.com_en_all_2026-10.zim",
            match_prefix: "engineering.stackexchange.com_en_all_",
            url: "kiwix:stack_exchange/engineering.stackexchange.com_en_all_",
            size_mb: 246,
            desc: "Taşıyıcı sistemler, hidrolik, termodinamik ve yapısal tasarım arşivi.",
            tiers: &["128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix SE",
        },
        // --- Bilim, Eğitim & Akademi (Kiwix) ---
        EntrySpec {
            id: "zim_phet_en",
            name: "PhET İnteraktif Bilim Simülasyonları (EN)",
            category: "Bilim & Eğitim",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/07_BILIM_VE_EGITIM/phet_en_all_2026-11.zim",
            match_prefix: "phet_en_all_",
            url: "kiwix:phet/phet_en_all_",
            size_mb: 110,
            desc: "İngilizce fizik, kimya, matematik ve biyoloji interaktif deney simülasyonları.",
            tiers: &["128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix PhET",
        },
        EntrySpec {
            id: "zim_vikidia_en",
            name: "Vikidia Çocuk & Temel Eğitim Ansiklopedisi",
            category: "Bilim & Eğitim",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/07_BILIM_VE_EGITIM/vikidia_en_all_maxi_2026-09.zim",
            match_prefix: "vikidia_en_all_maxi_",
            url: "kiwix:vikidia/vikidia_en_all_maxi_",
            size_mb: 74,
            desc: "8–15 yaş arası ve yalın İngilizce öğrenenler için resimli ansiklopedi.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_lt_k12",
            name: "LibreTexts — İlköğretim & Lise (K12) Ders Kitapları",
            category: "Bilim & Eğitim",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/07_BILIM_VE_EGITIM/libretexts.org_en_k12_2026-01.zim",
            match_prefix: "libretexts.org_en_k12_",
            url: "kiwix:libretexts/libretexts.org_en_k12_",
            size_mb: 353,
            desc: "K12 düzeyinde açık kaynak matematik, fen ve sosyal ders kitapları.",
            tiers: &["128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix LibreTexts",
        },
        EntrySpec {
            id: "zim_lt_phys",
            name: "LibreTexts — Fizik Ders Kitapları",
            category: "Bilim & Eğitim",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/07_BILIM_VE_EGITIM/libretexts.org_en_phys_2026-01.zim",
            match_prefix: "libretexts.org_en_phys_",
            url: "kiwix:libretexts/libretexts.org_en_phys_",
            size_mb: 534,
            desc: "Klasik mekanik, elektromanyetizma, termodinamik ve optik ders kitapları.",
            tiers: &["256g", "512g"],
            downloadable: true,
            source_label: "Kiwix LibreTexts",
        },
        EntrySpec {
            id: "zim_lt_eng",
            name: "LibreTexts — Mühendislik Ders Kitapları",
            category: "Bilim & Eğitim",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/07_BILIM_VE_EGITIM/libretexts.org_en_eng_2025-01.zim",
            match_prefix: "libretexts.org_en_eng_",
            url: "kiwix:libretexts/libretexts.org_en_eng_",
            size_mb: 647,
            desc: "Elektrik, makine, inşaat ve malzeme mühendisliği açık kaynak kitaplığı.",
            tiers: &["256g", "512g"],
            downloadable: true,
            source_label: "Kiwix LibreTexts",
        },
        EntrySpec {
            id: "zim_lt_math",
            name: "LibreTexts — Matematik & Kalkülüs Kitaplığı",
            category: "Bilim & Eğitim",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/07_BILIM_VE_EGITIM/libretexts.org_en_math_2026-01.zim",
            match_prefix: "libretexts.org_en_math_",
            url: "kiwix:libretexts/libretexts.org_en_math_",
            size_mb: 792,
            desc: "Cebir, analiz, diferansiyel denklemler ve lineer cebir kaynakları.",
            tiers: &["256g", "512g"],
            downloadable: true,
            source_label: "Kiwix LibreTexts",
        },
        EntrySpec {
            id: "zim_lt_chem",
            name: "LibreTexts — Kimya Ders Kitapları",
            category: "Bilim & Eğitim",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/07_BILIM_VE_EGITIM/libretexts.org_en_chem_2025-01.zim",
            match_prefix: "libretexts.org_en_chem_",
            url: "kiwix:libretexts/libretexts.org_en_chem_",
            size_mb: 2000,
            desc: "Genel kimya, organik kimya, analitik kimya ve biyokimya kitaplığı.",
            tiers: &["512g"],
            downloadable: true,
            source_label: "Kiwix LibreTexts",
        },
        EntrySpec {
            id: "zim_lt_bio",
            name: "LibreTexts — Biyoloji & Mikrobiyoloji",
            category: "Bilim & Eğitim",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/07_BILIM_VE_EGITIM/libretexts.org_en_bio_2025-01.zim",
            match_prefix: "libretexts.org_en_bio_",
            url: "kiwix:libretexts/libretexts.org_en_bio_",
            size_mb: 2100,
            desc: "Botanik, genetik, ekoloji ve hücre biyolojisi kapsamlı kitaplığı.",
            tiers: &["512g"],
            downloadable: true,
            source_label: "Kiwix LibreTexts",
        },
        EntrySpec {
            id: "zim_astro_se",
            name: "Astronomy StackExchange Q&A",
            category: "Bilim & Eğitim",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/07_BILIM_VE_EGITIM/astronomy.stackexchange.com_en_all_2026-10.zim",
            match_prefix: "astronomy.stackexchange.com_en_all_",
            url: "kiwix:stack_exchange/astronomy.stackexchange.com_en_all_",
            size_mb: 188,
            desc: "Gökyüzü, yıldız navigasyonu ve astrofizik soru-cevap arşivi.",
            tiers: &["128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix SE",
        },
        EntrySpec {
            id: "zim_nasa_apod",
            name: "NASA Günün Astronomi Fotoğrafı Arşivi (APOD)",
            category: "Bilim & Eğitim",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/07_BILIM_VE_EGITIM/apod.nasa.gov_en_all_2026-08.zim",
            match_prefix: "apod.nasa.gov_en_all_",
            url: "kiwix:zimit/apod.nasa.gov_en_all_",
            size_mb: 15906,
            desc: "NASA Astronomi Günün Fotoğrafı tüm arşivi ve açıklamaları.",
            tiers: &[],
            downloadable: true,
            source_label: "Kiwix Zimit",
        },
        // --- Yazılım, Linux & Elektronik (Kiwix) ---
        EntrySpec {
            id: "zim_archwiki",
            name: "ArchWiki Linux Teknik Rehberi",
            category: "Yazılım & Teknoloji",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/08_YAZILIM_TEKNOLOJI/archlinux_en_all_maxi_2026-10.zim",
            match_prefix: "archlinux_en_all_maxi_",
            url: "kiwix:other/archlinux_en_all_maxi_",
            size_mb: 37,
            desc: "Sistem kurtarma, ağ, şifreleme ve çekirdek için en kapsamlı Linux dokümantasyonu.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_alpinelinux",
            name: "Alpine Linux Hafif Sistem Rehberi",
            category: "Yazılım & Teknoloji",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/08_YAZILIM_TEKNOLOJI/alpinelinux_en_all_maxi_2026-10.zim",
            match_prefix: "alpinelinux_en_all_maxi_",
            url: "kiwix:other/alpinelinux_en_all_maxi_",
            size_mb: 3,
            desc: "Minimal Linux, ağ yönlendirici ve sunucu kurulum rehberi.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_electronics_se",
            name: "Electrical Engineering & Electronics SE",
            category: "Yazılım & Teknoloji",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/08_YAZILIM_TEKNOLOJI/electronics.stackexchange.com_en_all_2026-10.zim",
            match_prefix: "electronics.stackexchange.com_en_all_",
            url: "kiwix:stack_exchange/electronics.stackexchange.com_en_all_",
            size_mb: 4064,
            desc: "Devre şeması, PCB, akü/BMS, güç kaynağı, mikrodenetleyici ve arıza tespiti.",
            tiers: &["512g"],
            downloadable: true,
            source_label: "Kiwix SE",
        },
        EntrySpec {
            id: "zim_unix_se",
            name: "Unix & Linux StackExchange",
            category: "Yazılım & Teknoloji",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/08_YAZILIM_TEKNOLOJI/unix.stackexchange.com_en_all_2026-10.zim",
            match_prefix: "unix.stackexchange.com_en_all_",
            url: "kiwix:stack_exchange/unix.stackexchange.com_en_all_",
            size_mb: 1255,
            desc: "Bash, dosya sistemleri, kurtarma ve ağ yönetimi soru-cevap arşivi.",
            tiers: &["256g", "512g"],
            downloadable: true,
            source_label: "Kiwix SE",
        },
        EntrySpec {
            id: "zim_robotics_se",
            name: "Robotics StackExchange",
            category: "Yazılım & Teknoloji",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/08_YAZILIM_TEKNOLOJI/robotics.stackexchange.com_en_all_2026-10.zim",
            match_prefix: "robotics.stackexchange.com_en_all_",
            url: "kiwix:stack_exchange/robotics.stackexchange.com_en_all_",
            size_mb: 232,
            desc: "Sensörler, motor kontrolü, PID, otonom araç ve drone soru-cevapları.",
            tiers: &["256g", "512g"],
            downloadable: true,
            source_label: "Kiwix SE",
        },
        EntrySpec {
            id: "zim_arduino_se",
            name: "Arduino & Mikrodenetleyici Sistemleri SE",
            category: "Yazılım & Teknoloji",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/arduino.stackexchange.com_en_all_2026-10.zim",
            match_prefix: "arduino.stackexchange.com_en_all_",
            url: "kiwix:stack_exchange/arduino.stackexchange.com_en_all_",
            size_mb: 248,
            desc: "Gömülü devre, LoRa sensör ve otomasyon projeleri soru-cevapları.",
            tiers: &["256g", "512g"],
            downloadable: true,
            source_label: "Kiwix SE",
        },
        EntrySpec {
            id: "zim_rpi_se",
            name: "Raspberry Pi & Tek Kartlı Bilgisayarlar SE",
            category: "Yazılım & Teknoloji",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR/raspberrypi.stackexchange.com_en_all_2026-10.zim",
            match_prefix: "raspberrypi.stackexchange.com_en_all_",
            url: "kiwix:stack_exchange/raspberrypi.stackexchange.com_en_all_",
            size_mb: 285,
            desc: "Düşük güçlü sunucu, radyo düğümü ve saha cihazı yapılandırmaları.",
            tiers: &["256g", "512g"],
            downloadable: true,
            source_label: "Kiwix SE",
        },
        EntrySpec {
            id: "zim_dev_python",
            name: "DevDocs — Python Referansı",
            category: "Yazılım & Teknoloji",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/08_YAZILIM_TEKNOLOJI/devdocs_en_python_2026-10.zim",
            match_prefix: "devdocs_en_python_",
            url: "kiwix:devdocs/devdocs_en_python_",
            size_mb: 5,
            desc: "Çevrimdışı tam Python kütüphane ve dil belgeleri.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix DevDocs",
        },
        EntrySpec {
            id: "zim_dev_rust",
            name: "DevDocs — Rust Referansı",
            category: "Yazılım & Teknoloji",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/08_YAZILIM_TEKNOLOJI/devdocs_en_rust_2026-10.zim",
            match_prefix: "devdocs_en_rust_",
            url: "kiwix:devdocs/devdocs_en_rust_",
            size_mb: 6,
            desc: "Çevrimdışı tam Rust std ve dil dokümantasyonu.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix DevDocs",
        },
        EntrySpec {
            id: "zim_dev_cpp",
            name: "DevDocs — C / C++ Standart Kütüphanesi",
            category: "Yazılım & Teknoloji",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/08_YAZILIM_TEKNOLOJI/devdocs_en_cpp_2026-10.zim",
            match_prefix: "devdocs_en_cpp_",
            url: "kiwix:devdocs/devdocs_en_cpp_",
            size_mb: 8,
            desc: "Gömülü ve sistem programlama için çevrimdışı C++ referansı.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix DevDocs",
        },
        EntrySpec {
            id: "zim_dev_js",
            name: "DevDocs — JavaScript, HTML & CSS Paketi",
            category: "Yazılım & Teknoloji",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/08_YAZILIM_TEKNOLOJI/devdocs_en_javascript_2026-10.zim",
            match_prefix: "devdocs_en_javascript_",
            url: "kiwix:devdocs/devdocs_en_javascript_",
            size_mb: 3,
            desc: "MDN tabanlı çevrimdışı web/JS API dokümantasyonu.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix DevDocs",
        },
        EntrySpec {
            id: "zim_dev_bash",
            name: "DevDocs — Bash Kabuk & Git Referansı",
            category: "Yazılım & Teknoloji",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/08_YAZILIM_TEKNOLOJI/devdocs_en_bash_2026-10.zim",
            match_prefix: "devdocs_en_bash_",
            url: "kiwix:devdocs/devdocs_en_bash_",
            size_mb: 1,
            desc: "Terminal, kabuk betikleri ve otomasyon dokümantasyonu.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix DevDocs",
        },
        EntrySpec {
            id: "zim_dev_sqlite",
            name: "DevDocs — SQLite & Git Belgeleri",
            category: "Yazılım & Teknoloji",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/08_YAZILIM_TEKNOLOJI/devdocs_en_sqlite_2026-10.zim",
            match_prefix: "devdocs_en_sqlite_",
            url: "kiwix:devdocs/devdocs_en_sqlite_",
            size_mb: 4,
            desc: "Çevrimdışı veritabanı SQL sözdizimi ve sistem rehberi.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix DevDocs",
        },
        EntrySpec {
            id: "zim_cd3wd",
            name: "CD3WD Tarım, Enerji & Atölye Kütüphanesi",
            category: "Ansiklopedi & Kitaplık",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/04_ANSIKLOPEDI_VE_KITAPLIK/cd3wdproject.org_en_all_2026-11.zim",
            match_prefix: "cd3wdproject.org_en_all_",
            url: "kiwix:zimit/cd3wdproject.org_en_all_",
            size_mb: 546,
            desc: "Tarım, güneş enerjisi, demircilik, marangozluk ve saha mühendisliği arşivi.",
            tiers: &["128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_wikivoyage_en",
            name: "Wikivoyage Dünya Seyahat & Bölge Rehberi",
            category: "Ansiklopedi & Kitaplık",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/04_ANSIKLOPEDI_VE_KITAPLIK/wikivoyage_en_all_maxi_2026-09.zim",
            match_prefix: "wikivoyage_en_all_maxi_",
            url: "kiwix:wikivoyage/wikivoyage_en_all_maxi_",
            size_mb: 1022,
            desc: "Tüm dünya ülkeleri, şehir haritaları, ulaşım, güvenlik ve acil numaralar rehberi.",
            tiers: &["128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_wikiversity_en",
            name: "Wikiversity Açık Dersler & Kurslar",
            category: "Ansiklopedi & Kitaplık",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/04_ANSIKLOPEDI_VE_KITAPLIK/wikiversity_en_all_maxi_2026-11.zim",
            match_prefix: "wikiversity_en_all_maxi_",
            url: "kiwix:wikiversity/wikiversity_en_all_maxi_",
            size_mb: 2012,
            desc: "Özgür üniversite ders notları, müfredatlar ve eğitim projeleri.",
            tiers: &["256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_gutenberg_l",
            name: "Project Gutenberg — Eğitim & Referans Klasikleri",
            category: "Ansiklopedi & Kitaplık",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/04_ANSIKLOPEDI_VE_KITAPLIK/gutenberg_en_lcc-l_2026-11a.zim",
            match_prefix: "gutenberg_en_lcc-l_",
            url: "kiwix:books/gutenberg_en_lcc-l_",
            size_mb: 430,
            desc: "Eğitim bilimleri klasik kitap seçkisi (Project Gutenberg LCC-L).",
            tiers: &["128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Gutenberg",
        },
        EntrySpec {
            id: "zim_survivorlibrary",
            name: "Survivor Library — Tam Tarihi Hayatta Kalma & Zanaat Kütüphanesi (205 GB)",
            category: "Ansiklopedi & Kitaplık",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/04_ANSIKLOPEDI_VE_KITAPLIK/survivorlibrary.com_en_all_2026-09.zim",
            match_prefix: "survivorlibrary.com_en_all_",
            url: "kiwix:zimit/survivorlibrary.com_en_all_",
            size_mb: 210140,
            desc: "Demircilikten tarıma, tıptan mekaniğe 15.000+ eski PDF kitaplık (512 GB üssün kalbi).",
            tiers: &["512g"],
            downloadable: true,
            source_label: "Kiwix Survivor",
        },
        EntrySpec {
            id: "zim_gutenberg_t",
            name: "Project Gutenberg — Teknoloji, İmalat & Zanaat Klasikleri (LCC-T)",
            category: "Ansiklopedi & Kitaplık",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/04_ANSIKLOPEDI_VE_KITAPLIK/gutenberg_en_lcc-t_2026-11a.zim",
            match_prefix: "gutenberg_en_lcc-t_",
            url: "kiwix:books/gutenberg_en_lcc-t_",
            size_mb: 9114,
            desc: "Klasik mühendislik, metal işleme, elektrik ve el sanatları kitapları (8.9 GB).",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Gutenberg",
        },
        EntrySpec {
            id: "zim_gutenberg_s",
            name: "Project Gutenberg — Tarım, Ormancılık & Hayvancılık (LCC-S)",
            category: "Ansiklopedi & Kitaplık",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/04_ANSIKLOPEDI_VE_KITAPLIK/gutenberg_en_lcc-s_2026-11a.zim",
            match_prefix: "gutenberg_en_lcc-s_",
            url: "kiwix:books/gutenberg_en_lcc-s_",
            size_mb: 3263,
            desc: "Geleneksel tarım, hayvancılık, arıcılık, meyvecilik ve toprak bakımı kitapları.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Gutenberg",
        },
        EntrySpec {
            id: "zim_gutenberg_r",
            name: "Project Gutenberg — Klasik Tıp & Cerrahi Kitapları (LCC-R)",
            category: "Ansiklopedi & Kitaplık",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/04_ANSIKLOPEDI_VE_KITAPLIK/gutenberg_en_lcc-r_2026-11a.zim",
            match_prefix: "gutenberg_en_lcc-r_",
            url: "kiwix:books/gutenberg_en_lcc-r_",
            size_mb: 1462,
            desc: "Klasik anatomi, eczacılık, botanik tedavi ve hastabakıcılık eserleri.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Gutenberg",
        },
        EntrySpec {
            id: "zim_gutenberg_u",
            name: "Project Gutenberg — Askeri Bilim & Strateji (LCC-U)",
            category: "Ansiklopedi & Kitaplık",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/04_ANSIKLOPEDI_VE_KITAPLIK/gutenberg_en_lcc-u_2026-11a.zim",
            match_prefix: "gutenberg_en_lcc-u_",
            url: "kiwix:books/gutenberg_en_lcc-u_",
            size_mb: 864,
            desc: "İstihkâm, lojistik, topografya ve klasik saha taktik eserleri.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Gutenberg",
        },
        EntrySpec {
            id: "zim_wiki_en_top_nopic",
            name: "Wikipedia İngilizce — En Popüler 50K+ Madde (Resimsiz)",
            category: "Ansiklopedi & Kitaplık",
            lang: "en",
            media: "nopic",
            rel_path: "01_KIWIX_ZIM_ARSIVI/04_ANSIKLOPEDI_VE_KITAPLIK/wikipedia_en_top_nopic_2026-09.zim",
            match_prefix: "wikipedia_en_top_nopic_",
            url: "kiwix:wikipedia/wikipedia_en_top_nopic_",
            size_mb: 3307,
            desc: "16 GB bellekler için İngilizce Wikipedia en temel 50 bin madde (görselsiz).",
            tiers: &["16g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_wiki_en_top",
            name: "Wikipedia İngilizce — En Popüler 50K+ Resimli Madde",
            category: "Ansiklopedi & Kitaplık",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/04_ANSIKLOPEDI_VE_KITAPLIK/wikipedia_en_top_maxi_2026-09.zim",
            match_prefix: "wikipedia_en_top_maxi_",
            url: "kiwix:wikipedia/wikipedia_en_top_maxi_",
            size_mb: 7389,
            desc: "32 GB bellekler için İngilizce Wikipedia'nın en çok okunan maddeleri (resimli).",
            tiers: &["32g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_wiki_en_mini",
            name: "Wikipedia İngilizce — Tüm Maddeler Özet (Mini 13 GB)",
            category: "Ansiklopedi & Kitaplık",
            lang: "en",
            media: "mini",
            rel_path: "01_KIWIX_ZIM_ARSIVI/04_ANSIKLOPEDI_VE_KITAPLIK/wikipedia_en_all_mini_2026-09.zim",
            match_prefix: "wikipedia_en_all_mini_",
            url: "kiwix:wikipedia/wikipedia_en_all_mini_",
            size_mb: 13312,
            desc: "32–64 GB bellekler için milyonlarca İngilizce Wikipedia maddesinin giriş özetleri.",
            tiers: &["64g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_wiki_en_maxi",
            name: "Wikipedia İngilizce (Resimli Tam)",
            category: "Ansiklopedi & Kitaplık",
            lang: "en",
            media: "maxi",
            rel_path: "01_KIWIX_ZIM_ARSIVI/04_ANSIKLOPEDI_VE_KITAPLIK/wikipedia_en_all_maxi_2026-08.zim",
            match_prefix: "wikipedia_en_all_maxi_",
            url: "kiwix:wikipedia/wikipedia_en_all_maxi_",
            size_mb: 121500,
            desc: "Tüm İngilizce Wikipedia resimli ve tam metin arşivi (118+ GB).",
            tiers: &["256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "zim_wiki_en_nopic",
            name: "Wikipedia İngilizce (Resimsiz Hafif)",
            category: "Ansiklopedi & Kitaplık",
            lang: "en",
            media: "nopic",
            rel_path: "01_KIWIX_ZIM_ARSIVI/04_ANSIKLOPEDI_VE_KITAPLIK/wikipedia_en_all_nopic_2026-06.zim",
            match_prefix: "wikipedia_en_all_nopic_",
            url: "kiwix:wikipedia/wikipedia_en_all_nopic_",
            size_mb: 50250,
            desc: "64–128 GB diskler için resimsiz tam İngilizce Wikipedia.",
            tiers: &["128g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        // --- Harita & Uydu ---
        EntrySpec {
            id: "map_tr_web_atlas",
            name: "Türkiye Çevrimdışı Atlas, 81 İl & 207B POI Haritası",
            category: "Harita & Uydu",
            lang: "all",
            media: "data",
            rel_path: "02_HARITALAR_VE_POI/Web_Harita/poi_data/provinces.js",
            match_prefix: "provinces.js",
            url: "bundle:web_harita_core",
            size_mb: 31,
            desc: "Tüm kitlerde dahili: 81 il idari sınır, yol, akarsu, relief karoları, 207.926 POI ve Leaflet/MapLibre motorları.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Dahili Harita Paketi",
        },
        EntrySpec {
            id: "map_tr_vec",
            name: "Türkiye Vektör Harita (PMTiles)",
            category: "Harita & Uydu",
            lang: "all",
            media: "data",
            rel_path: "02_HARITALAR_VE_POI/Web_Harita/data/turkey_vector.pmtiles",
            match_prefix: "turkey_vector.pmtiles",
            url: "",
            size_mb: 1200,
            desc: "Hazır USB disk paketi: z0–z14 Türkiye binalar ve sokaklar (harici/USB kaynaklı).",
            tiers: &[],
            downloadable: false,
            source_label: "USB / Yerel Paket",
        },
        EntrySpec {
            id: "map_tr_sat",
            name: "Türkiye Uydu Görüntüleri (PMTiles)",
            category: "Harita & Uydu",
            lang: "all",
            media: "data",
            rel_path: "02_HARITALAR_VE_POI/Web_Harita/data/turkey_satellite.pmtiles",
            match_prefix: "turkey_satellite.pmtiles",
            url: "",
            size_mb: 3800,
            desc: "Hazır USB disk paketi: z0–z17 Türkiye uydu görüntüsü (harici/USB kaynaklı).",
            tiers: &[],
            downloadable: false,
            source_label: "USB / Yerel Paket",
        },
        EntrySpec {
            id: "map_tr_routes",
            name: "Türkiye Çevrimdışı Yol Grafı (TRR1)",
            category: "Harita & Uydu",
            lang: "all",
            media: "data",
            rel_path: "02_HARITALAR_VE_POI/Web_Harita/data/turkey_routes.bin",
            match_prefix: "turkey_routes.bin",
            url: "",
            size_mb: 183,
            desc: "Hazır USB disk paketi: 6.59M düğüm çevrimdışı sokak yönlendirme grafı.",
            tiers: &[],
            downloadable: false,
            source_label: "USB / Yerel Paket",
        },
        EntrySpec {
            id: "map_tr_osm_pbf",
            name: "Geofabrik Türkiye Ham OSM (PBF)",
            category: "Harita & Uydu",
            lang: "all",
            media: "data",
            rel_path: "02_HARITALAR_VE_POI/Geofabrik_TR/turkey-latest.osm.pbf",
            match_prefix: "turkey-latest.osm.pbf",
            url: "https://download.geofabrik.de/europe/turkey-latest.osm.pbf",
            size_mb: 625,
            desc: "Resmi OpenStreetMap Türkiye ham harita ve yol verisi.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Geofabrik Resmi",
        },
        EntrySpec {
            id: "map_tr_srtm_dem",
            name: "Türkiye SRTM DEM Yükseklik & Kontur Paketi (90m)",
            category: "Harita & Uydu",
            lang: "all",
            media: "data",
            rel_path: "02_HARITALAR_VE_POI/Web_Harita/dem_srtm",
            match_prefix: "N39E032.hgt",
            url: "dem:tr_srtm3",
            size_mb: 195,
            desc: "Türkiye + KKTC 3-arcsec SRTM yükseklik karoları (.hgt.gz): rota tırmanış/eğim profili, hillshade & izohips katmanı, taşkın kotu ve telsiz görüş hattı (Line-of-Sight).",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "AWS Skadi SRTM",
        },
        EntrySpec {
            id: "map_geonames_global",
            name: "Dünya Şehirleri & Koordinat Arama Veritabanı (GeoNames FTS5)",
            category: "Harita & Uydu",
            lang: "all",
            media: "data",
            rel_path: "02_HARITALAR_VE_POI/Web_Harita/data/geonames_global.sqlite",
            match_prefix: "geonames_global.sqlite",
            url: "map:geonames_global",
            size_mb: 38,
            desc: "Tüm dünya ~150 bin şehir ve yerleşim adı için sıfır-internet SQLite FTS5 coğrafi arama dizini (Tokyo, Berlin, Kahire vb. tek tık odaklama).",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "GeoNames Resmi (CC-BY)",
        },
        EntrySpec {
            id: "map_world_cities",
            name: "Dünya Haritası — Şehir & Bölge Katmanı (z0–z8)",
            category: "Harita & Uydu",
            lang: "all",
            media: "data",
            rel_path: "02_HARITALAR_VE_POI/Web_Harita/data/world_cities_z0_z8.pmtiles",
            match_prefix: "world_cities_z0_z8.pmtiles",
            url: "pmtiles:world_z0_z8",
            size_mb: 1600,
            desc: "Tüm dünya kıtaları, ülkeleri, şehirleri ve ana karayolu ağı (Protomaps küresel z0–z8 vektör PMTiles).",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Protomaps Resmi Build",
        },
        EntrySpec {
            id: "map_emea_street",
            name: "Dünya Haritası — Avrupa & Orta Doğu Sokak Katmanı (z0–z14)",
            category: "Harita & Uydu",
            lang: "all",
            media: "data",
            rel_path: "02_HARITALAR_VE_POI/Web_Harita/data/emea_street_z0_z14.pmtiles",
            match_prefix: "emea_street_z0_z14.pmtiles",
            url: "pmtiles:emea_z0_z14",
            size_mb: 38500,
            desc: "Avrupa, Orta Doğu, Kafkasya ve Akdeniz havzası sokak ve bina düzeyinde tam vektör haritası (Protomaps EMEA z0–z14, ~38.5 GB).",
            tiers: &["128g", "256g", "512g"],
            downloadable: true,
            source_label: "Protomaps EMEA Extract",
        },
        // --- Yapay Zeka ---
        EntrySpec {
            id: "ai_qwen4b",
            name: "Huihui-Qwen3.5-4B Abliterated (Q4_K_M)",
            category: "Yapay Zeka (GGUF)",
            lang: "tr-en",
            media: "data",
            rel_path: "04_YAPAY_ZEKA_USB/Models_GGUF/Huihui-Qwen3.5-4B-abliterated.Q4_K_M.gguf",
            match_prefix: "Huihui-Qwen3.5-4B",
            url: "https://huggingface.co/mradermacher/Huihui-Qwen3.5-4B-abliterated-GGUF/resolve/main/Huihui-Qwen3.5-4B-abliterated.Q4_K_M.gguf",
            size_mb: 2582,
            desc: "4 GB VRAM'e sığan hızlı sansürsüz Türkçe/İngilizce model.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "HuggingFace",
        },
        EntrySpec {
            id: "ai_qwen4b_mmproj",
            name: "Qwen3.5-4B Vizyon Projektörü (mmproj-Q8_0 — Çevrimdışı Görsel AI)",
            category: "Yapay Zeka (GGUF)",
            lang: "tr-en",
            media: "data",
            rel_path: "04_YAPAY_ZEKA_USB/Models_GGUF/Huihui-Qwen3.5-4B-abliterated.mmproj-Q8_0.gguf",
            match_prefix: "Huihui-Qwen3.5-4B-abliterated.mmproj",
            url: "https://huggingface.co/mradermacher/Huihui-Qwen3.5-4B-abliterated-GGUF/resolve/main/Huihui-Qwen3.5-4B-abliterated.mmproj-Q8_0.gguf",
            size_mb: 350,
            desc: "Qwen3.5-4B modeline fotoğraf/kamera, yara, ilaç kutusu ve belge okuma (VLM) yeteneği ekler (~350 MiB).",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "HuggingFace",
        },
        EntrySpec {
            id: "ai_qwen8b",
            name: "Qwen3-8B Resmi (Q4_K_M)",
            category: "Yapay Zeka (GGUF)",
            lang: "tr-en",
            media: "data",
            rel_path: "04_YAPAY_ZEKA_USB/Models_GGUF/Qwen3-8B-Q4_K_M.gguf",
            match_prefix: "Qwen3-8B",
            url: "https://huggingface.co/Qwen/Qwen3-8B-GGUF/resolve/main/Qwen3-8B-Q4_K_M.gguf",
            size_mb: 4795,
            desc: "16 GB RAM + 4 GB VRAM için resmi dengeli Türkçe/İngilizce model.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "HuggingFace (Qwen)",
        },
        EntrySpec {
            id: "ai_dolphin8b",
            name: "Dolphin 3.0 Llama 3.1 8B (Q4_K_M)",
            category: "Yapay Zeka (GGUF)",
            lang: "en",
            media: "data",
            rel_path: "04_YAPAY_ZEKA_USB/Models_GGUF/Dolphin3.0-Llama3.1-8B-Q4_K_M.gguf",
            match_prefix: "Dolphin3.0-Llama3.1-8B",
            url: "https://huggingface.co/bartowski/Dolphin3.0-Llama3.1-8B-GGUF/resolve/main/Dolphin3.0-Llama3.1-8B-Q4_K_M.gguf",
            size_mb: 4693,
            desc: "Teknik ve hayatta kalma görevleri odaklı 8B model.",
            tiers: &["128g", "256g", "512g"],
            downloadable: true,
            source_label: "HuggingFace",
        },
        EntrySpec {
            id: "ai_qwen14b",
            name: "Qwen3-14B Resmi (Q4_K_M)",
            category: "Yapay Zeka (GGUF)",
            lang: "tr-en",
            media: "data",
            rel_path: "04_YAPAY_ZEKA_USB/Models_GGUF/Qwen3-14B-Q4_K_M.gguf",
            match_prefix: "Qwen3-14B",
            url: "https://huggingface.co/Qwen/Qwen3-14B-GGUF/resolve/main/Qwen3-14B-Q4_K_M.gguf",
            size_mb: 8585,
            desc: "Derin akıl yürütme, tarım/kimya/hukuk analizi ve yoğun RAG + PDF sentezi (16 GB+ RAM).",
            tiers: &["256g", "512g"],
            downloadable: true,
            source_label: "HuggingFace (Qwen)",
        },
        EntrySpec {
            id: "ai_bgem3",
            name: "BGE-M3 Çok Dilli Gömme Modeli (Q8_0)",
            category: "Yapay Zeka (GGUF)",
            lang: "tr-en",
            media: "data",
            rel_path: "04_YAPAY_ZEKA_USB/Models_GGUF/bge-m3-Q8_0.gguf",
            match_prefix: "bge-m3",
            url: "https://huggingface.co/gpustack/bge-m3-GGUF/resolve/main/bge-m3-Q8_0.gguf",
            size_mb: 605,
            desc: "TR↔EN çapraz-dil anlamsal PDF RAG vektör motoru.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "HuggingFace",
        },
        EntrySpec {
            id: "ai_medgemma2_e4b",
            name: "MedGemma 2 E4B (Tıp + Görsel + Ses — HAI-DEF Uyarılı)",
            category: "Yapay Zeka (GGUF)",
            lang: "tr-en",
            media: "data",
            rel_path: "04_YAPAY_ZEKA_USB/Models_GGUF/medgemma-2-E4B-it-UD-Q4_K_XL.gguf",
            match_prefix: "medgemma-2-E4B",
            url: "hf_pair:https://huggingface.co/unsloth/medgemma-2-E4B-it-GGUF/resolve/main/medgemma-2-E4B-it-UD-Q4_K_XL.gguf|https://huggingface.co/unsloth/medgemma-2-E4B-it-GGUF/resolve/main/mmproj-F16.gguf|mmproj-medgemma-2-E4B-it-F16.gguf",
            size_mb: 5833,
            desc: "Google Gemma 4 tabanlı medikal model + mmproj (klinik/röntgen/EKG analiz). [HAI-DEF Lisansı: Araştırma/bilgi desteğidir, hekim teşhisi veya reçete yerine geçmez.]",
            tiers: &[],
            downloadable: true,
            source_label: "HuggingFace (HAI-DEF)",
        },
        EntrySpec {
            id: "ai_translategemma_4b",
            name: "TranslateGemma 4B (55 Dil Çeviri + Görsel mmproj — Q4_K_M)",
            category: "Yapay Zeka (GGUF)",
            lang: "tr-en",
            media: "data",
            rel_path: "04_YAPAY_ZEKA_USB/Models_GGUF/translategemma-4b-it.Q4_K_M.gguf",
            match_prefix: "translategemma-4b",
            url: "hf_pair:https://huggingface.co/mradermacher/translategemma-4b-it-GGUF/resolve/main/translategemma-4b-it.Q4_K_M.gguf|https://huggingface.co/mradermacher/translategemma-4b-it-GGUF/resolve/main/translategemma-4b-it.mmproj-Q8_0.gguf|translategemma-4b-it.mmproj-Q8_0.gguf",
            size_mb: 2939,
            desc: "55 dilde yüksek doğrulukta metin ve kameralı/görsel belge çevirisi modeli + mmproj projektörü.",
            tiers: &[],
            downloadable: true,
            source_label: "HuggingFace",
        },
        EntrySpec {
            id: "ai_translategemma_12b",
            name: "TranslateGemma 12B (55 Dil İleri Belge/Görsel Çeviri)",
            category: "Yapay Zeka (GGUF)",
            lang: "both",
            media: "data",
            rel_path: "04_YAPAY_ZEKA_USB/Models_GGUF/translategemma-12b-it.Q4_K_M.gguf",
            match_prefix: "translategemma-12b",
            url: "hf_pair:https://huggingface.co/mradermacher/translategemma-12b-it-GGUF/resolve/main/translategemma-12b-it.Q4_K_M.gguf|https://huggingface.co/mradermacher/translategemma-12b-it-GGUF/resolve/main/translategemma-12b-it.mmproj-Q8_0.gguf|translategemma-12b-it.mmproj-Q8_0.gguf",
            size_mb: 7529,
            desc: "55 dilde karmaşık teknik/tıbbi doküman ve fotoğraf çevirisi + mmproj (16 GB+ RAM önerilir).",
            tiers: &[],
            downloadable: true,
            source_label: "HuggingFace",
        },
        EntrySpec {
            id: "ai_phi4_mini",
            name: "Phi-4-mini 3.8B (Matematik, Fizik & Mühendislik — MIT)",
            category: "Yapay Zeka (GGUF)",
            lang: "en",
            media: "data",
            rel_path: "04_YAPAY_ZEKA_USB/Models_GGUF/microsoft_Phi-4-mini-instruct-Q4_K_M.gguf",
            match_prefix: "microsoft_Phi-4-mini",
            url: "https://huggingface.co/bartowski/microsoft_Phi-4-mini-instruct-GGUF/resolve/main/microsoft_Phi-4-mini-instruct-Q4_K_M.gguf",
            size_mb: 2376,
            desc: "MIT lisanslı çok adımlı matematik, anten/güneş/pil hesaplama ve mantık modeli.",
            tiers: &[],
            downloadable: true,
            source_label: "HuggingFace (MIT)",
        },
        EntrySpec {
            id: "ai_qwen25_coder_7b",
            name: "Qwen2.5-Coder 7B (Elektronik, C/ESP32 & Verilog — Q4_K_M)",
            category: "Yapay Zeka (GGUF)",
            lang: "tr-en",
            media: "data",
            rel_path: "04_YAPAY_ZEKA_USB/Models_GGUF/Qwen2.5-Coder-7B-Instruct-Q4_K_M.gguf",
            match_prefix: "Qwen2.5-Coder-7B",
            url: "https://huggingface.co/bartowski/Qwen2.5-Coder-7B-Instruct-GGUF/resolve/main/Qwen2.5-Coder-7B-Instruct-Q4_K_M.gguf",
            size_mb: 4466,
            desc: "Mikrodenetleyici, LoRa firmware, Verilog/VHDL ve onarım betikleri için uzman kod/donanım modeli.",
            tiers: &[],
            downloadable: true,
            source_label: "HuggingFace (Apache 2.0)",
        },
        EntrySpec {
            id: "ai_txgemma_9b",
            name: "TxGemma 9B Chat (İlaç Etkileşimi & Toksikoloji — Q4_K_M)",
            category: "Yapay Zeka (GGUF)",
            lang: "en",
            media: "data",
            rel_path: "04_YAPAY_ZEKA_USB/Models_GGUF/google_txgemma-9b-chat-Q4_K_M.gguf",
            match_prefix: "google_txgemma-9b",
            url: "https://huggingface.co/bartowski/google_txgemma-9b-chat-GGUF/resolve/main/google_txgemma-9b-chat-Q4_K_M.gguf",
            size_mb: 5494,
            desc: "Etken madde, farmakoloji ve toksikoloji ön araştırma modeli. [HAI-DEF Lisansı: Klinik karar destek amaçlıdır, hekim veya eczacı yerini tutmaz.]",
            tiers: &[],
            downloadable: true,
            source_label: "HuggingFace (HAI-DEF)",
        },
        EntrySpec {
            id: "ai_medgemma2_26b",
            name: "MedGemma 2 26B-A4B MoE (İleri Klinik — 24GB+ VRAM)",
            category: "Yapay Zeka (GGUF)",
            lang: "tr-en",
            media: "data",
            rel_path: "04_YAPAY_ZEKA_USB/Models_GGUF/medgemma-2-26B-A4B-it-Q4_K_M.gguf",
            match_prefix: "medgemma-2-26B-A4B",
            url: "hf_pair:https://huggingface.co/ggml-org/medgemma-2-26B-A4B-it-GGUF/resolve/main/medgemma-2-26B-A4B-it-Q4_K_M.gguf|https://huggingface.co/ggml-org/medgemma-2-26B-A4B-it-GGUF/resolve/main/mmproj-medgemma-2-26B-A4B-it-Q8_0.gguf|mmproj-medgemma-2-26B-A4B-it-Q8_0.gguf",
            size_mb: 16402,
            desc: "26B toplam / 4B aktif MoE ileri klinik akıl yürütme + mmproj (büyük sunucu / taşma diski önerilir). [HAI-DEF Lisansı: Kesin tıbbi tanı/reçete yerine geçmez.]",
            tiers: &[],
            downloadable: true,
            source_label: "HuggingFace (HAI-DEF)",
        },
        EntrySpec {
            id: "ai_whisper_small_q5_1",
            name: "Whisper Small (Q5_1) Çok Dilli Sesli Dikte (TR/EN)",
            category: "Yapay Zeka (AI)",
            lang: "both",
            media: "data",
            rel_path: "04_YAPAY_ZEKA_USB/Models_GGUF/ggml-small-q5_1.bin",
            match_prefix: "ggml-small",
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin",
            size_mb: 181,
            desc: "Çevrimdışı Whisper ses-metin (STT) modeli (MIT). Türkçe/İngilizce triyaj, saha günlüğü ve AI sesli diktesi için.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Whisper.cpp (MIT) · HuggingFace",
        },
        EntrySpec {
            id: "ai_piper_tr",
            name: "Piper TTS Türkçe Ses (Fahrettin · CC0 + Motor)",
            category: "Yapay Zeka (AI)",
            lang: "tr",
            media: "data",
            rel_path: "04_YAPAY_ZEKA_USB/Audio_Whisper_TTS/tr_TR-fahrettin-medium.onnx",
            match_prefix: "tr_TR-fahrettin",
            url: "tool:piper_tr",
            size_mb: 106,
            desc: "Çevrimdışı Piper Türkçe ses sentezleme (CC0 Public Domain · Fahrettin) + Linux/Windows Piper motoru (MIT). Triyaj, ilk yardım ve çevirileri internet olmadan sesli okur.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Piper MIT + NabuCasa CC0 · HF",
        },
        EntrySpec {
            id: "ai_piper_en",
            name: "Piper TTS English Voice (LibriTTS-R · CC BY 4.0)",
            category: "Yapay Zeka (AI)",
            lang: "en",
            media: "data",
            rel_path: "04_YAPAY_ZEKA_USB/Audio_Whisper_TTS/en_US-libritts_r-medium.onnx",
            match_prefix: "en_US-libritts_r",
            url: "tool:piper_en",
            size_mb: 76,
            desc: "Offline Piper English neural TTS (CC BY 4.0 · LibriTTS-R Medium) + shared Piper runtime (MIT) for spoken emergency protocols & translations.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Piper MIT + LibriTTS-R CC BY 4.0 · HF",
        },
        // --- PDF Kitaplık (100% Doğrulanmış Doğrudan PDF Bağlantıları) ---
        EntrySpec {
            id: "pdf_tr_kizilay",
            name: "Türk Kızılay İlk Yardım El Kitabı (TR)",
            category: "PDF Kitaplık",
            lang: "tr",
            media: "data",
            rel_path: "03_PDF_KITAP_KUTUPHANESI/01_TURKCE_AFAD_KIZILAY/Kizilay_Ilk_Yardim_El_Kitabi.pdf",
            match_prefix: "Kizilay_Ilk_Yardim",
            url: "https://kizilayakademi.org.tr/wp-content/uploads/2021/10/17075582_ilk-yardim-el-kitabi-web.pdf",
            size_mb: 9,
            desc: "Resmi Türk Kızılay temel yaşam desteği, kanama, kırık ve zehirlenme kitabı.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kızılay Akademi PDF",
        },
        EntrySpec {
            id: "pdf_tr_cgeh_water",
            name: "Hesperian Su Temizleme & Sanitasyon (TR)",
            category: "PDF Kitaplık",
            lang: "tr",
            media: "data",
            rel_path: "03_PDF_KITAP_KUTUPHANESI/01_TURKCE_AFAD_KIZILAY/Hesperian_TR_Su_Temizleme.pdf",
            match_prefix: "Hesperian_TR_",
            url: "https://hesperian.org/wp-content/uploads/pdf/tr_cgeh_2011/tr_cgeh_2011_06.pdf",
            size_mb: 2,
            desc: "Türkçe çevresel sağlık: güvenli içme suyu elde etme ve arıtma.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Hesperian Resmi PDF",
        },
        EntrySpec {
            id: "pdf_tr_afad",
            name: "AFAD Temel & İlk 72 Saat Rehberleri",
            category: "PDF Kitaplık",
            lang: "tr",
            media: "data",
            rel_path: "03_PDF_KITAP_KUTUPHANESI/01_TURKCE_AFAD_KIZILAY/AFAD_AFAD-TEMEL_KILAVUZ_SON.pdf",
            match_prefix: "AFAD_",
            url: "",
            size_mb: 33,
            desc: "Hazır USB AFAD arşivi (resmi site TLS eksikliği nedeniyle harici/USB pakettir).",
            tiers: &[],
            downloadable: false,
            source_label: "USB / Yerel Paket",
        },
        EntrySpec {
            id: "pdf_fm_surv",
            name: "FM 3-05.70 US Army Survival Manual",
            category: "PDF Kitaplık",
            lang: "en",
            media: "data",
            rel_path: "03_PDF_KITAP_KUTUPHANESI/03_HAYATTA_KALMA_ASKERI/FM_3-05.70_US_Army_Survival_Manual.pdf",
            match_prefix: "FM_3-05.70",
            url: "https://archive.org/download/fm-3-05.70-survival-2002/FM%203-05.70%20Survival%20%202002.pdf",
            size_mb: 20,
            desc: "Doğada barınak, su, ateş, yön bulma ve yenilebilir bitki el kitabı.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Internet Archive PDF",
        },
        EntrySpec {
            id: "pdf_wtnd",
            name: "Where There Is No Doctor (David Werner)",
            category: "PDF Kitaplık",
            lang: "en",
            media: "data",
            rel_path: "03_PDF_KITAP_KUTUPHANESI/02_TIP_VE_ILK_YARDIM/Where_There_Is_No_Doctor.pdf",
            match_prefix: "Where_There_Is_No_Doctor",
            url: "https://archive.org/download/WhereThereIsNoDoctor-English-DavidWerner/14.DavidWerner-WhereThereIsNoDoctor.pdf",
            size_mb: 8,
            desc: "Doktor olmayan koşullarda tanı, antibiyotik dozları, doğum ve travma bakımı.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Internet Archive PDF",
        },
        EntrySpec {
            id: "pdf_nwss",
            name: "Nuclear War Survival Skills (C. Kearny)",
            category: "PDF Kitaplık",
            lang: "en",
            media: "data",
            rel_path: "03_PDF_KITAP_KUTUPHANESI/03_HAYATTA_KALMA_ASKERI/Kearny_Nuclear_War_Survival_Skills.pdf",
            match_prefix: "Kearny_Nuclear",
            url: "https://archive.org/download/NuclearWarSurvivalSkills_201405/nwss.pdf",
            size_mb: 19,
            desc: "Sığınak kazısı, radyoaktif serpinti ölçer yapımı, hava/su filtrasyonu.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Internet Archive PDF",
        },
        EntrySpec {
            id: "pdf_kuphaldt_circuits",
            name: "Lessons In Electric Circuits (6 Cilt Tam Elektronik Arşivi)",
            category: "PDF Kitaplık",
            lang: "en",
            media: "data",
            rel_path: "09_OZEL_ARSIV/Siteler/electricCircuits/00_LIEC_KAYNAK.txt",
            match_prefix: "00_LIEC_KAYNAK",
            url: "tar:https://www.ibiblio.org/kuphaldt/electricCircuits/liecsrc.tar|09_OZEL_ARSIV/Siteler/electricCircuits",
            size_mb: 82,
            desc: "Tony Kuphaldt'ın açık kaynak (DSL) 2.500+ sayfalık DC/AC/Yarı İletken/Dijital/Deney seti arşivi.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "ibiblio Open Book (DSL)",
        },
        EntrySpec {
            id: "pdf_kuphaldt_dc",
            name: "Lessons In Electric Circuits Vol I — DC PDF",
            category: "PDF Kitaplık",
            lang: "en",
            media: "data",
            rel_path: "03_PDF_KITAP_KUTUPHANESI/05_RADYO_VE_ELEKTRONIK/Kuphaldt_Vol1_DC.pdf",
            match_prefix: "Kuphaldt_Vol1_DC",
            url: "https://www.ibiblio.org/kuphaldt/electricCircuits/DC/DC.pdf",
            size_mb: 5,
            desc: "Temel doğru akım (DC), Ohm yasası, devre analizi ve akü/pil kurulumu ders kitabı.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "ibiblio Open Book PDF",
        },
        EntrySpec {
            id: "pdf_kuphaldt_ac",
            name: "Lessons In Electric Circuits Vol II — AC PDF",
            category: "PDF Kitaplık",
            lang: "en",
            media: "data",
            rel_path: "03_PDF_KITAP_KUTUPHANESI/05_RADYO_VE_ELEKTRONIK/Kuphaldt_Vol2_AC.pdf",
            match_prefix: "Kuphaldt_Vol2_AC",
            url: "https://www.ibiblio.org/kuphaldt/electricCircuits/AC/AC.pdf",
            size_mb: 5,
            desc: "Alternatif akım, RLC rezonans, filtreler, transformatörler ve anten empedansı.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "ibiblio Open Book PDF",
        },
        EntrySpec {
            id: "pdf_kuphaldt_semi",
            name: "Lessons In Electric Circuits Vol III — Yarı İletkenler PDF",
            category: "PDF Kitaplık",
            lang: "en",
            media: "data",
            rel_path: "03_PDF_KITAP_KUTUPHANESI/05_RADYO_VE_ELEKTRONIK/Kuphaldt_Vol3_Semi.pdf",
            match_prefix: "Kuphaldt_Vol3_Semi",
            url: "https://www.ibiblio.org/kuphaldt/electricCircuits/Semi/SEMI.pdf",
            size_mb: 4,
            desc: "Diyotlar, BJT/MOSFET transistörler, RF yükselteç katları ve osilatörler.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "ibiblio Open Book PDF",
        },
        EntrySpec {
            id: "pdf_neets_01",
            name: "NEETS Module 01 — Elektrik & Doğru Akım (PDF)",
            category: "PDF Kitaplık",
            lang: "en",
            media: "data",
            rel_path: "03_PDF_KITAP_KUTUPHANESI/05_RADYO_VE_ELEKTRONIK/NEETS_Mod01_DC.pdf",
            match_prefix: "NEETS_Mod01",
            url: "https://archive.org/download/NEETSModule01/NEETSModule01.pdf",
            size_mb: 2,
            desc: "US Navy Elektronik Eğitim Serisi Modül 1: Madde, enerji, pil kimyası ve temel DC devreler.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "US Navy NEETS / Archive.org",
        },
        EntrySpec {
            id: "pdf_neets_10",
            name: "NEETS Module 10 — Radyo Dalga Yayılımı, İletim Hatları & Antenler",
            category: "PDF Kitaplık",
            lang: "en",
            media: "data",
            rel_path: "03_PDF_KITAP_KUTUPHANESI/05_RADYO_VE_ELEKTRONIK/NEETS_Mod10_Antennas_Wave.pdf",
            match_prefix: "NEETS_Mod10",
            url: "https://archive.org/download/NEETSModule10/NEETSModule10.pdf",
            size_mb: 3,
            desc: "US Navy Elektronik Eğitim Serisi Modül 10: İyonosferik HF yayılım, SWR, koaksiyel hat ve NVIS/Yagi anten tasarımı.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "US Navy NEETS / Archive.org",
        },
        EntrySpec {
            id: "pdf_neets_17",
            name: "NEETS Module 17 — RF Haberleşme İlkeleri (AM/FM/SSB TX-RX)",
            category: "PDF Kitaplık",
            lang: "en",
            media: "data",
            rel_path: "03_PDF_KITAP_KUTUPHANESI/05_RADYO_VE_ELEKTRONIK/NEETS_Mod17_RF_Comms.pdf",
            match_prefix: "NEETS_Mod17",
            url: "https://archive.org/download/NEETSModule17/NEETSModule17.pdf",
            size_mb: 6,
            desc: "US Navy Elektronik Eğitim Serisi Modül 17: RF verici/alıcı mimarisi, modülasyon (AM/FM/SSB), mikser ve süperheterodin katlar.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "US Navy NEETS / Archive.org",
        },
        // --- Çeviri & Android APK ---
        EntrySpec {
            id: "tr_argos",
            name: "Argos Çevrimdışı EN↔TR Modelleri (Çift Yönlü)",
            category: "Sistem & Motorlar",
            lang: "tr-en",
            media: "data",
            rel_path: "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/models/translate-en_tr-1_5",
            match_prefix: "translate-en_tr",
            url: "argos:en_tr_pair",
            size_mb: 235,
            desc: "İnternetsiz çift yönlü Türkçe↔İngilizce CTranslate2 modelleri (otomatik çıkarılır).",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Argos OpenTech",
        },
        EntrySpec {
            id: "argos_ar",
            name: "Argos Arapça Çeviri Paketi (AR ↔ EN/TR Köprülü)",
            category: "Çeviri Dil Paketleri",
            lang: "all",
            media: "data",
            rel_path: "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/models/translate-en_ar",
            match_prefix: "translate-en_ar",
            url: "argos:pair:ar",
            size_mb: 185,
            desc: "Çevrimdışı Arapça ↔ İngilizce/Türkçe (köprülü) çift yönlü CTranslate2 nöral çeviri paketi.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Argos OpenTech",
        },
        EntrySpec {
            id: "argos_fa",
            name: "Argos Farsça Çeviri Paketi (FA ↔ EN/TR Köprülü)",
            category: "Çeviri Dil Paketleri",
            lang: "all",
            media: "data",
            rel_path: "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/models/translate-en_fa",
            match_prefix: "translate-en_fa",
            url: "argos:pair:fa",
            size_mb: 175,
            desc: "Çevrimdışı Farsça ↔ İngilizce/Türkçe (köprülü) çift yönlü CTranslate2 nöral çeviri paketi.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Argos OpenTech",
        },
        EntrySpec {
            id: "argos_ru",
            name: "Argos Rusça Çeviri Paketi (RU ↔ EN/TR Köprülü)",
            category: "Çeviri Dil Paketleri",
            lang: "all",
            media: "data",
            rel_path: "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/models/translate-en_ru",
            match_prefix: "translate-en_ru",
            url: "argos:pair:ru",
            size_mb: 210,
            desc: "Çevrimdışı Rusça ↔ İngilizce/Türkçe (köprülü) çift yönlü CTranslate2 nöral çeviri paketi.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Argos OpenTech",
        },
        EntrySpec {
            id: "argos_uk",
            name: "Argos Ukraynaca Çeviri Paketi (UK ↔ EN/TR Köprülü)",
            category: "Çeviri Dil Paketleri",
            lang: "all",
            media: "data",
            rel_path: "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/models/translate-en_uk",
            match_prefix: "translate-en_uk",
            url: "argos:pair:uk",
            size_mb: 185,
            desc: "Çevrimdışı Ukraynaca ↔ İngilizce/Türkçe (köprülü) çift yönlü CTranslate2 nöral çeviri paketi.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Argos OpenTech",
        },
        EntrySpec {
            id: "argos_de",
            name: "Argos Almanca Çeviri Paketi (DE ↔ EN/TR Köprülü)",
            category: "Çeviri Dil Paketleri",
            lang: "all",
            media: "data",
            rel_path: "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/models/translate-en_de",
            match_prefix: "translate-en_de",
            url: "argos:pair:de",
            size_mb: 195,
            desc: "Çevrimdışı Almanca ↔ İngilizce/Türkçe (köprülü) çift yönlü CTranslate2 nöral çeviri paketi.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Argos OpenTech",
        },
        EntrySpec {
            id: "argos_fr",
            name: "Argos Fransızca Çeviri Paketi (FR ↔ EN/TR Köprülü)",
            category: "Çeviri Dil Paketleri",
            lang: "all",
            media: "data",
            rel_path: "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/models/translate-en_fr",
            match_prefix: "translate-en_fr",
            url: "argos:pair:fr",
            size_mb: 195,
            desc: "Çevrimdışı Fransızca ↔ İngilizce/Türkçe (köprülü) çift yönlü CTranslate2 nöral çeviri paketi.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Argos OpenTech",
        },
        EntrySpec {
            id: "argos_es",
            name: "Argos İspanyolca Çeviri Paketi (ES ↔ EN/TR Köprülü)",
            category: "Çeviri Dil Paketleri",
            lang: "all",
            media: "data",
            rel_path: "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/models/translate-en_es",
            match_prefix: "translate-en_es",
            url: "argos:pair:es",
            size_mb: 195,
            desc: "Çevrimdışı İspanyolca ↔ İngilizce/Türkçe (köprülü) çift yönlü CTranslate2 nöral çeviri paketi.",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Argos OpenTech",
        },
        EntrySpec {
            id: "ocr_tessdata_pack",
            name: "OCR PDF Tarama Dil Paketi (TR, EN, DE, FR, RU, AR, FA, ES, UK)",
            category: "Sistem & Motorlar",
            lang: "all",
            media: "data",
            rel_path: "05_TARAYICI_VE_CEVIRI/OCR_Tesseract/tessdata",
            match_prefix: "tessdata",
            url: "ocr:tessdata_pack",
            size_mb: 120,
            desc: "Taranmış PDF'leri Linux ve Windows'ta çevrimdışı aranabilir metne dönüştüren 9 dilli Tesseract modelleri.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Tesseract Official",
        },
        EntrySpec {
            id: "apk_satdump",
            name: "SatDump Android Uydu Çözücü (APK)",
            category: "Android APK",
            lang: "all",
            media: "data",
            rel_path: "06_TASINABILIR_YAZILIMLAR/Android_APKs/SatDump.apk",
            match_prefix: "SatDump",
            url: "github:SatDump/SatDump|.apk",
            size_mb: 71,
            desc: "Android üzerinde NOAA/Meteor hava uydu sinyali çözme uygulaması.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "GitHub Release",
        },
        EntrySpec {
            id: "apk_kiwix",
            name: "Kiwix Android (APK)",
            category: "Android APK",
            lang: "all",
            media: "data",
            rel_path: "06_TASINABILIR_YAZILIMLAR/Android_APKs/kiwix-android.apk",
            match_prefix: "kiwix",
            url: "https://download.kiwix.org/release/kiwix-android/kiwix.apk",
            size_mb: 94,
            desc: "Telefonda çevrimdışı ZIM okuma uygulaması.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "apk_osmand",
            name: "OsmAnd+ Android (F-Droid APK)",
            category: "Android APK",
            lang: "all",
            media: "data",
            rel_path: "06_TASINABILIR_YAZILIMLAR/Android_APKs/OsmAndPlus-fdroid.apk",
            match_prefix: "OsmAnd",
            url: "fdroid:net.osmand.plus",
            size_mb: 155,
            desc: "Çevrimdışı GPS sokak navigasyonu ve topografya.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "F-Droid Resmi",
        },
        EntrySpec {
            id: "apk_organic",
            name: "OrganicMaps Android (APK)",
            category: "Android APK",
            lang: "all",
            media: "data",
            rel_path: "06_TASINABILIR_YAZILIMLAR/Android_APKs/OrganicMaps-release.apk",
            match_prefix: "OrganicMaps",
            url: "github:organicmaps/organicmaps|-web-release.apk",
            size_mb: 63,
            desc: "Hızlı ve hafif çevrimdışı harita uygulaması.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "GitHub Release",
        },
        EntrySpec {
            id: "apk_pocketpal",
            name: "PocketPal AI Android (APK)",
            category: "Android APK",
            lang: "all",
            media: "data",
            rel_path: "06_TASINABILIR_YAZILIMLAR/Android_APKs/PocketPal-AI-release.apk",
            match_prefix: "PocketPal",
            url: "github:a-ghorbani/pocketpal-ai|.apk",
            size_mb: 290,
            desc: "4B/8B GGUF modellerini doğrudan Android telefonda çalıştırır.",
            tiers: &["32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "GitHub Release",
        },
        EntrySpec {
            id: "apk_meshtastic",
            name: "Meshtastic LoRa Mesh (APK)",
            category: "Android APK",
            lang: "all",
            media: "data",
            rel_path: "06_TASINABILIR_YAZILIMLAR/Android_APKs/Meshtastic-release.apk",
            match_prefix: "Meshtastic",
            url: "github:meshtastic/Meshtastic-Android|fdroid-universal-release.apk",
            size_mb: 39,
            desc: "EU_868 LoRa düğümleri için Android Mesh iletişim uygulaması.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "GitHub Release",
        },
        EntrySpec {
            id: "runtime_kiwix",
            name: "Kiwix ZIM Sunucusu (Linux + Windows)",
            category: "Sistem & Motorlar",
            lang: "all",
            media: "data",
            rel_path: "06_TASINABILIR_YAZILIMLAR/Kiwix/kiwix-tools-linux/kiwix-serve",
            match_prefix: "kiwix-serve",
            url: "runtime:kiwix_pair",
            size_mb: 26,
            desc: "Hem Linux hem Windows üzerinde çevrimdışı Wikipedia, Tıp ve ZIM arşivlerini sunan kiwix-tools paketi.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "runtime_koboldcpp",
            name: "KoboldCpp Yapay Zeka Motoru (Linux + Windows)",
            category: "Sistem & Motorlar",
            lang: "all",
            media: "data",
            rel_path: "04_YAPAY_ZEKA_USB/KoboldCpp/koboldcpp-linux-x64-nocuda",
            match_prefix: "koboldcpp",
            url: "runtime:kobold_pair",
            size_mb: 195,
            desc: "Qwen/Gemma ve bge-m3 RAG modellerini hem Linux hem Windows USB üzerinde internet olmadan çalıştıran LLM motoru.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "GitHub Release",
        },
        EntrySpec {
            id: "runtime_python_ocr_argos",
            name: "Taşınabilir Python 3.12 + OCR & Çeviri Motorları (Linux + Windows)",
            category: "Sistem & Motorlar",
            lang: "all",
            media: "data",
            rel_path: "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/python_linux/python/bin/python3",
            match_prefix: "python3",
            url: "runtime:python_pair",
            size_mb: 168,
            desc: "Python 3.12 (Linux + Windows) + PyMuPDF 1.28 + CTranslate2 + SentencePiece + NumPy + sunucu betikleri.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "Astral + Python + PyPI",
        },
        EntrySpec {
            id: "tool_cyberchef",
            name: "CyberChef Çevrimdışı Şifreleme & Veri Araçları",
            category: "Sistem & Motorlar",
            lang: "all",
            media: "data",
            rel_path: "06_TASINABILIR_YAZILIMLAR/Guvenlik/CyberChef",
            match_prefix: "CyberChef",
            url: "tool:cyberchef",
            size_mb: 80,
            desc: "Tarayıcı içi şifreleme, kod çözme, hash ve teknik analiz İsviçre çakısı (/cyberchef).",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "GitHub Release",
        },
        EntrySpec {
            id: "tool_kiwix_desktop",
            name: "Kiwix Desktop Masaüstü (Linux + Windows)",
            category: "Sistem & Motorlar",
            lang: "all",
            media: "data",
            rel_path: "06_TASINABILIR_YAZILIMLAR/Kiwix/kiwix-desktop-win",
            match_prefix: "kiwix-desktop",
            url: "tool:kiwix_desktop",
            size_mb: 310,
            desc: "Doğrudan ZIM dosyalarını açabilen bağımsız Linux AppImage ve Windows masaüstü okuyucu.",
            tiers: &[],
            downloadable: true,
            source_label: "Kiwix Resmi",
        },
        EntrySpec {
            id: "tool_keepassxc",
            name: "KeePassXC Çevrimdışı Şifre Kasası (Linux + Windows)",
            category: "Sistem & Motorlar",
            lang: "all",
            media: "data",
            rel_path: "06_TASINABILIR_YAZILIMLAR/Guvenlik/KeePassXC-Win64",
            match_prefix: "KeePassXC",
            url: "tool:keepassxc",
            size_mb: 84,
            desc: "Anahtar, kimlik ve acil erişim şifrelerini çevrimdışı AES-256 ile koruyan kasa.",
            tiers: &[],
            downloadable: true,
            source_label: "GitHub Release",
        },
        EntrySpec {
            id: "tool_veracrypt",
            name: "VeraCrypt Disk & Konteyner Şifreleme (Linux + Windows)",
            category: "Sistem & Motorlar",
            lang: "all",
            media: "data",
            rel_path: "06_TASINABILIR_YAZILIMLAR/Guvenlik/VeraCrypt-1.26.31-x86_64.AppImage",
            match_prefix: "VeraCrypt",
            url: "tool:veracrypt",
            size_mb: 56,
            desc: "Gizli ve şifreli disk bölümleri oluşturmak için taşınabilir şifreleme aracı.",
            tiers: &[],
            downloadable: true,
            source_label: "GitHub Release",
        },
        EntrySpec {
            id: "tool_satdump",
            name: "SatDump Uydu Görüntü & SDR Çözücü",
            category: "Sistem & Motorlar",
            lang: "all",
            media: "data",
            rel_path: "06_TASINABILIR_YAZILIMLAR/Uydu_SatDump/SatDump-Win64",
            match_prefix: "SatDump",
            url: "tool:satdump",
            size_mb: 46,
            desc: "RTL-SDR ile NOAA/Meteor uydu hava durumu fotoğraflarını canlı indirme ve çözme aracı.",
            tiers: &[],
            downloadable: true,
            source_label: "GitHub Release",
        },
        EntrySpec {
            id: "tool_firefox",
            name: "Firefox Taşınabilir Tarayıcı (Linux + Windows)",
            category: "Sistem & Motorlar",
            lang: "all",
            media: "data",
            rel_path: "05_TARAYICI_VE_CEVIRI/Firefox_Linux",
            match_prefix: "Firefox",
            url: "tool:firefox",
            size_mb: 165,
            desc: "Linux (.tar.xz) ve Windows kurulum paketleriyle taşınabilir Firefox kurulumu.",
            tiers: &[],
            downloadable: true,
            source_label: "Mozilla Resmi",
        },
        EntrySpec {
            id: "tool_ollama",
            name: "Ollama Taşınabilir İkincil AI Motoru (Linux + Windows)",
            category: "Sistem & Motorlar",
            lang: "all",
            media: "data",
            rel_path: "04_YAPAY_ZEKA_USB/Ollama_Linux",
            match_prefix: "Ollama",
            url: "tool:ollama",
            size_mb: 1700,
            desc: "İsteğe bağlı alternatif yerel LLM sunucu ikilileri (tar.zst / win64.zip).",
            tiers: &[],
            downloadable: true,
            source_label: "GitHub Release",
        },
        EntrySpec {
            id: "tool_nomad",
            name: "Project NOMAD Tıbbi & Bitkisel Bilgi Veritabanı",
            category: "Sistem & Motorlar",
            lang: "all",
            media: "data",
            rel_path: "06_TASINABILIR_YAZILIMLAR/Project_NOMAD",
            match_prefix: "Project_NOMAD",
            url: "tool:nomad",
            size_mb: 18,
            desc: "Tıbbi Triyaj & Kasa bölümünde kullanılan açık kaynak Project NOMAD bilgi deposu.",
            tiers: &[],
            downloadable: true,
            source_label: "GitHub Release",
        },
        EntrySpec {
            id: "bio_pill_catalog_db",
            name: "Çevrimdışı İlaç & Etken Madde Kataloğu (TİTCK + OpenFDA + Pillbox FTS5)",
            category: "Biyomedikal & Botanik",
            lang: "all",
            media: "data",
            rel_path: "04_YAPAY_ZEKA_USB/BioMed_ONNX/pill_catalog.db",
            match_prefix: "pill_catalog",
            url: "biomed:pill_catalog",
            size_mb: 68,
            desc: "100.000+ ilaç kaydı (TİTCK İTS GTIN, OpenFDA NDC ve NIH Pillbox fiziksel damga/şekil/renk) ile <50 ms çevrimdışı FTS5 veritabanı.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "TİTCK + OpenFDA + NIH",
        },
        EntrySpec {
            id: "bio_pill_images",
            name: "NIH Pillbox Referans Tablet Fotoğrafları (8.600+ Görsel)",
            category: "Biyomedikal & Botanik",
            lang: "all",
            media: "data",
            rel_path: "04_YAPAY_ZEKA_USB/BioMed_ONNX/Pillbox_Images",
            match_prefix: "Pillbox_Images",
            url: "tool:pillbox_images",
            size_mb: 1036,
            desc: "ABD Ulusal Tıp Kütüphanesi (NIH) Pillbox tablet ve kapsül referans fotoğraf arşivi (64 GB+ kartlar için).",
            tiers: &["64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "NIH NLM Pillbox",
        },
        EntrySpec {
            id: "bio_flora_fungi_db",
            name: "Bitki & Mantar Toksikoloji Kataloğu + Ölümcül İkizler (DanishFungi + TR Core)",
            category: "Biyomedikal & Botanik",
            lang: "all",
            media: "data",
            rel_path: "04_YAPAY_ZEKA_USB/BioMed_ONNX/flora_fungi.db",
            match_prefix: "flora_fungi",
            url: "biomed:flora_fungi",
            size_mb: 4,
            desc: "1.600+ mantar & bitki türü, DanishFungi DF20/FungiCLEF toksisite verisi ve Türkiye/Avrupa Ölümcül İkiz çapraz tablosu.",
            tiers: &["16g", "32g", "64g", "128g", "256g", "512g"],
            downloadable: true,
            source_label: "DanishFungi + NOMAD",
        },
        EntrySpec {
            id: "bio_fungi_images",
            name: "DanishFungi (DF20) 300px Referans Mantar Fotoğrafları (1.600+ Tür)",
            category: "Biyomedikal & Botanik",
            lang: "all",
            media: "data",
            rel_path: "04_YAPAY_ZEKA_USB/BioMed_ONNX/DanishFungi_300px",
            match_prefix: "DanishFungi_300px",
            url: "tool:df20_300px",
            size_mb: 6125,
            desc: "FungiCLEF / DanishFungi 2020 300px referans mantar görselleri arşivi (256 GB+ kartlar için yan yana görsel doğrulama).",
            tiers: &["256g", "512g"],
            downloadable: true,
            source_label: "CTU / DanishFungi",
        },
    ]
}

fn has_valid_zim_magic(p: &Path) -> bool {
    let Ok(mut f) = fs::File::open(p) else { return false };
    let mut b = [0u8; 4];
    use std::io::Read;
    f.read_exact(&mut b).is_ok() && &b == b"ZIM\x04"
}

fn is_transient_download_name(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    low.ends_with(".part")
        || low.ends_with(".part.segs")
        || low.ends_with(".aria2")
        || low.ends_with(".torrent")
        || low.ends_with(".bitmap")
        || low.ends_with(".tmp")
        || low.starts_with(".sync_tmp")
}

fn find_prefix_match(usb_root: &Path, rel_path: &str, prefix: &str, exts: &[&str]) -> Option<(PathBuf, u64)> {
    let exact = usb_root.join(rel_path);
    if exact.is_file() {
        let len = fs::metadata(&exact).map(|m| m.len()).unwrap_or(0);
        if len > 0 {
            let zim_ok = !rel_path.ends_with(".zim") || has_valid_zim_magic(&exact);
            if zim_ok {
                return Some((exact, len));
            }
        }
    } else if exact.is_dir() {
        let sz = dir_size(&exact);
        if sz > 0 { return Some((exact, sz)); }
    }
    if prefix.is_empty() { return None; }
    let parent = exact.parent()?;
    if let Ok(rd) = fs::read_dir(parent) {
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if is_transient_download_name(&name) {
                continue;
            }
            if name.starts_with(prefix) {
                let ext_ok = exts.is_empty()
                    || p.is_dir()
                    || p.extension().and_then(|s| s.to_str()).map_or(false, |s| exts.iter().any(|x| s.eq_ignore_ascii_case(x)));
                if ext_ok {
                    let sz = if p.is_dir() { dir_size(&p) } else { fs::metadata(&p).map(|m| m.len()).unwrap_or(0) };
                    if sz > 0 {
                        let zim_ok = !name.to_ascii_lowercase().ends_with(".zim") || has_valid_zim_magic(&p);
                        if zim_ok {
                            return Some((p, sz));
                        }
                    }
                }
            }
        }
    }
    None
}

pub fn build_catalog_for_root(usb_root: &Path) -> Vec<CatalogItem> {
    build_catalog_for_roots(&[usb_root.to_path_buf()])
}

pub fn build_catalog_for_roots(roots: &[PathBuf]) -> Vec<CatalogItem> {
    let primary_root = roots.first().map(|p| p.as_path()).unwrap_or_else(|| Path::new("."));
    let specs = catalog_specs();
    let mut items = Vec::with_capacity(specs.len() + 32);
    let mut known_paths: HashSet<String> = HashSet::new();

    for sp in specs {
        let exts: &[&str] = if sp.rel_path.ends_with(".zim") {
            &["zim"]
        } else if sp.rel_path.ends_with(".pdf") {
            &["pdf"]
        } else if sp.rel_path.ends_with(".apk") {
            &["apk"]
        } else if sp.rel_path.ends_with(".gguf") {
            &["gguf"]
        } else {
            &[]
        };
        let min_viable_zim = if sp.rel_path.ends_with(".zim") {
            ((sp.size_mb as f64 * 0.35) as u64 * 1024 * 1024).max(5 * 1024 * 1024)
        } else {
            0
        };

        let check_root = |r: &Path| -> Option<(u64, String)> {
            if let Some((ok, sz, rel)) = is_runtime_or_pack_installed(r, sp.id) {
                if ok && sz >= min_viable_zim {
                    return Some((sz, rel));
                }
                return None;
            }
            if let Some((p, sz)) = find_prefix_match(r, sp.rel_path, sp.match_prefix, exts) {
                if sz >= min_viable_zim {
                    let rel = p.strip_prefix(r).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                    return Some((sz, rel));
                }
            }
            None
        };

        let target_hit = check_root(primary_root);
        let any_hit = target_hit.clone().or_else(|| {
            roots.iter().skip(1).find_map(|r| check_root(r))
        });

        let (installed_on_target, target_disk_bytes) = match &target_hit {
            Some((sz, _)) => (true, *sz),
            None => (false, 0),
        };

        let (installed, disk_bytes, actual_rel) = match any_hit {
            Some((sz, rel)) => {
                known_paths.insert(rel.clone());
                if let Some(fname) = Path::new(&rel).file_name().and_then(|s| s.to_str()) {
                    known_paths.insert(fname.to_ascii_lowercase());
                }
                (true, sz, rel)
            }
            None => {
                known_paths.insert(sp.rel_path.to_string());
                if let Some(fname) = Path::new(&sp.rel_path).file_name().and_then(|s| s.to_str()) {
                    known_paths.insert(fname.to_ascii_lowercase());
                }
                (false, 0, sp.rel_path.to_string())
            }
        };
        let mut eff_url = sp.url.to_string();
        let mut eff_dl = sp.downloadable;
        let mut eff_src = sp.source_label.to_string();
        let mut eff_mb = sp.size_mb;
        if matches!(sp.id, "map_tr_vec" | "map_tr_sat" | "map_tr_routes") && !installed {
            let fname = match sp.id {
                "map_tr_vec" => "turkey_vector.pmtiles",
                "map_tr_sat" => "turkey_satellite.pmtiles",
                _ => "turkey_routes.bin",
            };
            if let Some(src_f) = crate::supervisor::find_local_map_data_file(fname, Some(primary_root)) {
                if let Ok(m) = fs::metadata(&src_f) {
                    if m.is_file() && m.len() > 100_000 {
                        eff_dl = true;
                        eff_url = format!("local_map:{}", fname);
                        eff_src = "Proje Harita Paketi".into();
                        eff_mb = (m.len() / (1024 * 1024)).max(1);
                    }
                }
            }
        }
        let torrent_url = if sp.url.starts_with("kiwix:") {
            compute_kiwix_torrent_url(sp.url, &actual_rel)
        } else {
            None
        };
        items.push(CatalogItem {
            id: sp.id.into(),
            name: sp.name.into(),
            category: sp.category.into(),
            lang: sp.lang.into(),
            media: sp.media.into(),
            rel_path: actual_rel,
            url: eff_url,
            torrent_url,
            size_mb: eff_mb,
            description: sp.desc.into(),
            tiers: {
                let mut tv: Vec<String> = sp.tiers.iter().map(|s| s.to_string()).collect();
                if !tv.is_empty() && !tv.iter().any(|t| t == "1024g") {
                    tv.push("1024g".into());
                    tv.push("max".into());
                }
                tv
            },
            downloadable: eff_dl,
            source_label: eff_src,
            installed,
            disk_bytes,
            installed_on_target,
            target_disk_bytes,
            // Varsayılan yöntem doğrudan HTTP'dir; torrent isteğe bağlı olarak (DlReq.download_method) seçilir.
            download_method: "direct".to_string(),
        });
    }

    // Auto-discover remaining .zim files across primary + overflow roots not already matched cleanly
    let mut extra_zims = Vec::new();
    for r in roots {
        for dir in [r.join("01_KIWIX_ZIM_ARSIVI"), r.join("02_HARITALAR_VE_POI/Kiwix_Maps")] {
            collect_ext(&dir, "zim", &mut extra_zims);
        }
    }
    extra_zims.sort();
    for zp in extra_zims {
        let matched_root = roots.iter().find(|r| zp.starts_with(r));
        let is_on_primary = matched_root.map_or(false, |r| r == primary_root);
        let rel = matched_root
            .and_then(|r| zp.strip_prefix(r).ok())
            .unwrap_or_else(|| zp.strip_prefix(primary_root).unwrap_or(&zp))
            .to_string_lossy()
            .replace('\\', "/");
        let fname = zp.file_name().unwrap_or_default().to_string_lossy().to_string();
        if known_paths.contains(&rel) || known_paths.contains(&fname.to_ascii_lowercase()) { continue; }
        known_paths.insert(fname.to_ascii_lowercase());
        let bytes = fs::metadata(&zp).map(|m| m.len()).unwrap_or(0);
        let lang = if fname.contains("_tr_") { "tr" } else { "en" };
        let cat = if rel.contains("Kiwix_Maps") {
            "Harita & Uydu"
        } else if rel.contains("01_TURKCE") {
            "Kiwix Türkçe"
        } else if rel.contains("06_TED") || fname.starts_with("ted_") {
            "Kiwix TED & Konferans"
        } else if rel.contains("07_BILIM") {
            "Bilim & Eğitim"
        } else if rel.contains("08_YAZILIM") {
            "Yazılım & Teknoloji"
        } else if rel.contains("02_TIP") {
            "Tıp & Sağlık"
        } else if rel.contains("04_ANSIKLOPEDI") {
            "Ansiklopedi & Kitaplık"
        } else {
            "Hayatta Kalma & Tamir"
        };
        items.push(CatalogItem {
            id: format!("disk_{}", fname),
            name: fname.trim_end_matches(".zim").replace('_', " "),
            category: cat.into(),
            lang: lang.into(),
            media: if fname.contains("nopic") { "nopic".into() } else { "maxi".into() },
            rel_path: rel,
            url: "".into(),
            torrent_url: None,
            size_mb: (bytes / (1024 * 1024)).max(1),
            description: "Diskte otomatik algılanan Kiwix ZIM arşivi.".into(),
            tiers: vec![],
            downloadable: bytes >= 5 * 1024 * 1024,
            source_label: "Yerel Disk".into(),
            installed: bytes >= 5 * 1024 * 1024,
            disk_bytes: bytes,
            installed_on_target: is_on_primary && bytes >= 5 * 1024 * 1024,
            target_disk_bytes: if is_on_primary { bytes } else { 0 },
            download_method: "local".into(),
        });
    }
    items
}

fn collect_ext(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            let Ok(meta) = fs::metadata(&p) else { continue };
            if meta.is_dir() {
                collect_ext(&p, ext, out);
            } else if meta.is_file()
                && meta.len() > 0
                && p.extension().and_then(|s| s.to_str()).map_or(false, |s| s.eq_ignore_ascii_case(ext))
            {
                out.push(p);
            }
        }
    }
}

static DIR_SIZE_CACHE: OnceLock<Mutex<HashMap<PathBuf, (u64, Instant)>>> = OnceLock::new();
const DIR_SIZE_TTL: Duration = Duration::from_secs(180);

pub fn invalidate_dir_size_cache(prefix: Option<&Path>) {
    if let Some(m) = DIR_SIZE_CACHE.get() {
        if let Ok(mut guard) = m.lock() {
            match prefix {
                Some(p) => guard.retain(|k, _| !k.starts_with(p)),
                None => guard.clear(),
            }
        }
    }
}

fn dir_size_uncached(p: &Path) -> u64 {
    let mut sum = 0u64;
    if let Ok(rd) = fs::read_dir(p) {
        for e in rd.flatten() {
            let path = e.path();
            if path.is_dir() { sum += dir_size_uncached(&path); }
            else if let Ok(m) = e.metadata() { sum += m.len(); }
        }
    }
    sum
}

pub fn dir_size(p: &Path) -> u64 {
    if !p.exists() {
        return 0;
    }
    let cache = DIR_SIZE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = p.to_path_buf();
    let now = Instant::now();
    if let Ok(guard) = cache.lock() {
        if let Some((sz, ts)) = guard.get(&key) {
            if now.duration_since(*ts) < DIR_SIZE_TTL {
                return *sz;
            }
        }
    }
    let sz = dir_size_uncached(p);
    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 512 {
            guard.retain(|_, (_, ts)| now.duration_since(*ts) < DIR_SIZE_TTL);
            if guard.len() > 512 {
                guard.clear();
            }
        }
        guard.insert(key, (sz, Instant::now()));
    }
    sz
}

#[derive(Clone, Serialize)]
pub struct PresetSolution {
    pub tier: String,
    pub lang: String,
    pub real_usb_mb: u64,
    pub budget_mb: u64,
    pub selected: Vec<String>,
    pub missing_ids: Vec<String>,
    pub total_mb: u64,
    pub installed_mb: u64,
    pub missing_mb: u64,
    pub highlights: Vec<String>,
}

pub fn real_usb_formatted_mb(tier: &str) -> u64 {
    // Retail capacity is decimal GB while the OS reports binary GiB (÷1.0737).
    // Values below are usable binary MiB after ~3.8% partition/exFAT/controller overhead:
    // 16 GB -> ~14.4 GiB | 32 GB -> ~28.8 GiB | 64 GB -> ~57.5 GiB | 128 GB -> ~115.0 GiB
    // 256 GB -> ~230.0 GiB | 512 GB -> ~460.0 GiB | 1 TB -> ~931.3 GiB | max -> disk-sized (0 = dynamic)
    match tier {
        "16g" => 14_720,
        "32g" => 29_440,
        "64g" => 58_880,
        "128g" => 117_760,
        "256g" => 235_520,
        "512g" => 471_040,
        "1024g" => 953_674,
        "max" => 0, // "Tüm disk": gerçek boş alana göre indirme anında belirlenir
        _ => 117_760,
    }
}

fn tier_budget_mb(tier: &str) -> u64 {
    // "max" = sınırsız: tüm uygun içerikler seçilir, gerçek disk sınırı indirme sırasında uygulanır.
    if tier == "max" {
        return u64::MAX;
    }
    // Strictly <= 90% of REAL formatted binary USB capacity (leaves >=10% safety headroom)
    (real_usb_formatted_mb(tier) * 90) / 100
}

/// Disk üreticisinin etiketlediği ondalık GB değerinden (ör. 128) en uygun kit tier'ını önerir.
/// Not: `total_gb` işletim sisteminin bildirdiği GiB ise `capacity_tier_from_gib` kullanılmalı.
pub fn capacity_tier_from_gb(retail_gb: f64) -> &'static str {
    if retail_gb >= 2048.0 {
        "max"
    } else if retail_gb >= 1000.0 {
        "1024g"
    } else if retail_gb >= 512.0 {
        "512g"
    } else if retail_gb >= 256.0 {
        "256g"
    } else if retail_gb >= 128.0 {
        "128g"
    } else if retail_gb >= 64.0 {
        "64g"
    } else if retail_gb >= 32.0 {
        "32g"
    } else {
        "16g"
    }
}

/// İşletim sisteminin gösterdiği GiB değerinden (ör. 128 GB disk -> ~119 GiB) tier önerir.
pub fn capacity_tier_from_gib(os_gib: f64) -> &'static str {
    // Biçimlendirilmiş kullanılabilir GiB değerleri: 16G≈14.4 | 32G≈28.8 | 64G≈57.5
    // 128G≈115 | 256G≈230 | 512G≈460 | 1TB≈931. Eşikler bu değerlerin altına güvenli pay bırakır.
    if os_gib >= 1900.0 {
        "max"
    } else if os_gib >= 900.0 {
        "1024g"
    } else if os_gib >= 400.0 {
        "512g"
    } else if os_gib >= 200.0 {
        "256g"
    } else if os_gib >= 100.0 {
        "128g"
    } else if os_gib >= 50.0 {
        "64g"
    } else if os_gib >= 25.0 {
        "32g"
    } else {
        "16g"
    }
}

fn preset_priority_order(tier: &str, lang: &str) -> Vec<&'static str> {
    const CORE_TR_PDF: &[&str] = &["runtime_kiwix", "runtime_koboldcpp", "runtime_python_ocr_argos", "tr_argos", "ocr_tessdata_pack", "map_tr_web_atlas", "ai_whisper_small_q5_1", "ai_piper_tr", "pdf_tr_kizilay", "pdf_tr_cgeh_water", "apk_kiwix", "apk_osmand", "apk_meshtastic"];
    const CORE_EN_PDF: &[&str] = &["runtime_kiwix", "runtime_koboldcpp", "runtime_python_ocr_argos", "tr_argos", "ocr_tessdata_pack", "map_tr_web_atlas", "ai_whisper_small_q5_1", "ai_piper_en", "pdf_fm_surv", "pdf_wtnd", "pdf_nwss", "apk_kiwix", "apk_osmand", "apk_meshtastic"];
    const CORE_BOTH_PDF: &[&str] = &["runtime_kiwix", "runtime_koboldcpp", "runtime_python_ocr_argos", "tr_argos", "ocr_tessdata_pack", "map_tr_web_atlas", "ai_whisper_small_q5_1", "ai_piper_tr", "pdf_tr_kizilay", "pdf_tr_cgeh_water", "pdf_fm_surv", "pdf_wtnd", "pdf_nwss", "apk_kiwix", "apk_osmand", "apk_meshtastic"];
    const SURV_TINY: &[&str] = &["zim_water_z", "zim_zimgit_med", "zim_knots", "zim_food_prep", "zim_based_cooking", "zim_nhs_med", "zim_foss_cooking"];
    const TR_EXTRAS: &[&str] = &["zim_wiktionary_tr", "zim_phet_tr", "zim_wiki_tr_comp", "zim_wikisource_tr", "zim_wikiquote_tr", "zim_wikibooks_tr"];
    const ARGOS_EXTRAS: &[&str] = &["argos_ar", "argos_fa", "argos_ru", "argos_uk", "argos_de", "argos_fr", "argos_es"];
    const RADIO_PDF_ESSENTIALS: &[&str] = &["pdf_kuphaldt_dc", "pdf_kuphaldt_ac", "pdf_kuphaldt_semi", "pdf_neets_01", "pdf_neets_10", "pdf_neets_17", "zim_lowtech_mag"];
    const DOMAIN_AI_EXTRA: &[&str] = &["ai_medgemma2_e4b", "ai_translategemma_4b", "ai_phi4_mini", "ai_qwen25_coder_7b", "ai_txgemma_9b"];
    const MED_ALL: &[&str] = &["zim_medcoe_borden", "zim_mdwiki", "zim_medline", "zim_wiki_en_med", "zim_lt_med", "zim_quickguides_med", "zim_cdc", "zim_librepath", "zim_milmed", "zim_med_se"];
    const SURV_MED: &[&str] = &[
        "zim_lrnselfreliance", "zim_ready", "zim_lowtech_mag", "zim_ifixit_en", "zim_prepper_food", "zim_prepper_winter",
        "zim_post_disaster", "zim_appropedia", "zim_cd3wd", "zim_energypedia", "zim_beready_uk",
        "zim_100r", "zim_survivors_maxi", "zim_ham_se", "zim_outdoors_se", "zim_diy_se",
        "zim_garden_se", "zim_mechanics_se", "zim_cooking_se", "zim_wood_se", "zim_lifehacks_se",
    ];
    const STEM_ALL: &[&str] = &[
        "zim_gutenberg_s", "zim_gutenberg_r", "zim_gutenberg_u", "zim_gutenberg_t", "zim_gutenberg_l",
        "zim_lt_geo", "zim_lt_eng", "zim_lt_phys", "zim_lt_math", "zim_lt_chem", "zim_lt_bio", "zim_lt_k12",
        "zim_electronics_se", "zim_eng_se", "zim_arduino_se", "zim_rpi_se", "zim_unix_se", "zim_robotics_se",
        "zim_astro_se", "zim_phet_en", "zim_wikivoyage_en", "zim_wikiversity_en",
        "pdf_kuphaldt_circuits", "pdf_kuphaldt_dc", "pdf_kuphaldt_ac", "pdf_kuphaldt_semi",
        "pdf_neets_01", "pdf_neets_10", "pdf_neets_17",
    ];
    const TED_ALL: &[&str] = &[
        "ted_tech", "ted_nasa", "ted_ideas", "ted_life", "ted_farming", "ted_water", "ted_robots",
        "ted_energy", "ted_food", "ted_engineering", "ted_computers", "ted_medicine", "ted_ai",
        "ted_psychology", "ted_sustainability", "ted_environment", "ted_innovation", "ted_climate",
        "ted_health", "ted_education", "ted_science", "ted_technology",
    ];

    let mut v: Vec<&'static str> = Vec::with_capacity(140);
    // 1 TB / Max: her iki dilde tam Vikipedi sürümlerini en başta seç (diğer sürümler çakışma kuralıyla atlanır).
    if tier == "1024g" || tier == "max" {
        v.extend_from_slice(&["zim_wiki_tr", "zim_wiki_en_maxi"]);
    }
    const DEV_MINI: &[&str] = &[
        "zim_archwiki", "zim_alpinelinux", "zim_dev_python", "zim_dev_rust",
        "zim_dev_cpp", "zim_dev_js", "zim_dev_bash", "zim_dev_sqlite", "zim_nasa_apod",
    ];
    match lang {
        "tr" => match tier {
            "16g" => {
                v.extend_from_slice(CORE_TR_PDF);
                v.extend_from_slice(&["ai_qwen4b", "ai_bgem3", "bio_pill_catalog_db", "bio_flora_fungi_db", "tool_cyberchef"]);
                v.extend_from_slice(SURV_TINY);
                v.extend_from_slice(&["zim_wiki_tr_nopic", "zim_ifixit_tr"]);
                v.extend_from_slice(TR_EXTRAS);
                v.extend_from_slice(&["zim_post_disaster", "apk_pocketpal", "apk_organic", "apk_satdump", "ted_tech", "ted_ideas", "ted_nasa"]);
                v.extend_from_slice(DEV_MINI);
            }
            "32g" => {
                v.extend_from_slice(CORE_TR_PDF);
                v.extend_from_slice(&["ai_qwen8b", "ai_qwen4b", "ai_qwen4b_mmproj", "ai_whisper_small_q5_1", "ai_piper_tr", "ai_bgem3", "bio_pill_catalog_db", "bio_flora_fungi_db", "tool_cyberchef", "apk_satdump", "apk_pocketpal", "apk_organic", "map_tr_routes", "map_tr_vec", "map_tr_osm_pbf", "map_tr_srtm_dem", "map_geonames_global"]);
                v.extend_from_slice(RADIO_PDF_ESSENTIALS);
                v.extend_from_slice(SURV_TINY);
                v.extend_from_slice(&["zim_wiki_tr", "zim_ifixit_tr"]);
                v.extend_from_slice(TR_EXTRAS);
                v.extend_from_slice(&["zim_ready", "zim_mdwiki", "zim_post_disaster"]);
                v.extend_from_slice(DEV_MINI);
                v.extend_from_slice(TED_ALL);
            }
            "64g" => {
                v.extend_from_slice(CORE_TR_PDF);
                v.extend_from_slice(&["ai_qwen8b", "ai_qwen4b", "ai_qwen4b_mmproj", "ai_whisper_small_q5_1", "ai_piper_tr", "ai_bgem3", "bio_pill_catalog_db", "bio_flora_fungi_db", "tool_cyberchef", "apk_satdump", "apk_pocketpal", "apk_organic", "map_tr_routes", "map_tr_vec", "map_tr_sat", "map_tr_osm_pbf", "map_tr_srtm_dem", "map_geonames_global", "map_world_cities"]);
                v.extend_from_slice(RADIO_PDF_ESSENTIALS);
                v.extend_from_slice(&["argos_ar", "argos_fa", "argos_ru", "argos_uk", "argos_de"]);
                v.extend_from_slice(SURV_TINY);
                v.extend_from_slice(&["zim_wiki_tr", "zim_ifixit_tr"]);
                v.extend_from_slice(TR_EXTRAS);
                v.extend_from_slice(&["zim_ready", "zim_mdwiki", "zim_medline", "zim_post_disaster"]);
                v.extend_from_slice(DEV_MINI);
                v.extend_from_slice(&["bio_pill_images"]);
                v.extend_from_slice(TED_ALL);
                v.extend_from_slice(SURV_MED);
            }
            "128g" => {
                v.extend_from_slice(CORE_TR_PDF);
                v.extend_from_slice(&["ai_qwen14b", "ai_qwen4b", "ai_qwen4b_mmproj", "ai_whisper_small_q5_1", "ai_piper_tr", "ai_bgem3", "bio_pill_catalog_db", "bio_flora_fungi_db", "tool_cyberchef", "apk_satdump", "apk_pocketpal", "apk_organic", "map_tr_routes", "map_tr_vec", "map_tr_sat", "map_tr_osm_pbf", "map_tr_srtm_dem", "map_geonames_global", "map_world_cities"]);
                v.extend_from_slice(RADIO_PDF_ESSENTIALS);
                v.extend_from_slice(ARGOS_EXTRAS);
                v.extend_from_slice(SURV_TINY);
                v.extend_from_slice(&["zim_wiki_tr", "zim_wiki_en_nopic", "zim_ifixit_tr"]);
                v.extend_from_slice(TR_EXTRAS);
                v.extend_from_slice(&["zim_ready", "zim_mdwiki", "zim_medline", "zim_post_disaster", "bio_pill_images"]);
                v.extend_from_slice(DOMAIN_AI_EXTRA);
                v.extend_from_slice(TED_ALL);
                v.extend_from_slice(MED_ALL);
                v.extend_from_slice(&["map_emea_street"]);
                v.extend_from_slice(SURV_MED);
                v.extend_from_slice(DEV_MINI);
            }
            "256g" => {
                v.extend_from_slice(CORE_BOTH_PDF);
                v.extend_from_slice(&["ai_qwen14b", "ai_dolphin8b", "ai_qwen4b", "ai_qwen4b_mmproj", "ai_whisper_small_q5_1", "ai_piper_tr", "ai_bgem3", "ai_medgemma2_e4b", "bio_pill_catalog_db", "bio_flora_fungi_db", "tool_cyberchef", "apk_satdump", "apk_pocketpal", "apk_organic", "map_tr_routes", "map_tr_vec", "map_tr_sat", "map_tr_osm_pbf", "map_tr_srtm_dem", "map_geonames_global", "map_world_cities", "map_emea_street", "bio_pill_images", "bio_fungi_images"]);
                v.extend_from_slice(RADIO_PDF_ESSENTIALS);
                v.extend_from_slice(ARGOS_EXTRAS);
                v.extend_from_slice(SURV_TINY);
                v.extend_from_slice(&["zim_wiki_tr", "zim_wiki_en_maxi", "zim_ifixit_tr"]);
                v.extend_from_slice(DOMAIN_AI_EXTRA);
                v.extend_from_slice(TR_EXTRAS);
                v.extend_from_slice(MED_ALL);
                v.extend_from_slice(SURV_MED);
                v.extend_from_slice(TED_ALL);
                v.extend_from_slice(STEM_ALL);
                v.extend_from_slice(DEV_MINI);
            }
            _ => {
                v.extend_from_slice(CORE_BOTH_PDF);
                v.extend_from_slice(&["ai_qwen14b", "ai_dolphin8b", "ai_qwen4b", "ai_qwen4b_mmproj", "ai_whisper_small_q5_1", "ai_piper_tr", "ai_bgem3", "ai_medgemma2_e4b", "bio_pill_catalog_db", "bio_flora_fungi_db", "tool_cyberchef", "apk_satdump", "apk_pocketpal", "apk_organic", "map_tr_routes", "map_tr_vec", "map_tr_sat", "map_tr_osm_pbf", "map_tr_srtm_dem", "map_geonames_global", "map_world_cities", "map_emea_street"]);
                v.extend_from_slice(RADIO_PDF_ESSENTIALS);
                v.extend_from_slice(ARGOS_EXTRAS);
                v.extend_from_slice(SURV_TINY);
                v.extend_from_slice(&["zim_wiki_tr", "zim_ifixit_tr", "bio_pill_images", "bio_fungi_images"]);
                v.extend_from_slice(DOMAIN_AI_EXTRA);
                v.extend_from_slice(TR_EXTRAS);
                v.extend_from_slice(TED_ALL);
                v.extend_from_slice(&["zim_survivorlibrary", "zim_wiki_en_nopic"]);
                v.extend_from_slice(MED_ALL);
                v.extend_from_slice(SURV_MED);
                v.extend_from_slice(STEM_ALL);
                v.extend_from_slice(DEV_MINI);
            }
        },
        "en" => match tier {
            "16g" => {
                v.extend_from_slice(CORE_EN_PDF);
                v.extend_from_slice(&["ai_qwen4b", "ai_bgem3", "bio_pill_catalog_db", "bio_flora_fungi_db", "tool_cyberchef"]);
                v.extend_from_slice(SURV_TINY);
                v.extend_from_slice(&["zim_wiki_en_top_nopic", "zim_ifixit_en", "zim_mdwiki", "zim_ready", "zim_post_disaster", "zim_appropedia", "zim_cd3wd", "apk_pocketpal", "apk_organic", "apk_satdump"]);
                v.extend_from_slice(DEV_MINI);
            }
            "32g" => {
                v.extend_from_slice(CORE_EN_PDF);
                v.extend_from_slice(&["ai_qwen4b", "ai_qwen4b_mmproj", "ai_whisper_small_q5_1", "ai_piper_en", "ai_bgem3", "bio_pill_catalog_db", "bio_flora_fungi_db", "tool_cyberchef", "apk_satdump", "apk_pocketpal", "apk_organic", "map_tr_routes", "map_tr_vec", "map_tr_osm_pbf", "map_tr_srtm_dem", "map_geonames_global"]);
                v.extend_from_slice(RADIO_PDF_ESSENTIALS);
                v.extend_from_slice(SURV_TINY);
                v.extend_from_slice(&["zim_wiki_en_mini", "zim_ifixit_en", "zim_mdwiki", "zim_medline", "zim_ready", "zim_post_disaster", "zim_appropedia", "zim_cd3wd"]);
                v.extend_from_slice(DEV_MINI);
                v.extend_from_slice(SURV_MED);
                v.extend_from_slice(TED_ALL);
            }
            "64g" => {
                v.extend_from_slice(CORE_EN_PDF);
                v.extend_from_slice(&["ai_qwen8b", "ai_qwen4b", "ai_qwen4b_mmproj", "ai_whisper_small_q5_1", "ai_piper_en", "ai_bgem3", "bio_pill_catalog_db", "bio_flora_fungi_db", "tool_cyberchef", "apk_satdump", "apk_pocketpal", "apk_organic", "map_tr_routes", "map_tr_vec", "map_tr_sat", "map_tr_osm_pbf", "map_tr_srtm_dem", "map_geonames_global", "map_world_cities"]);
                v.extend_from_slice(RADIO_PDF_ESSENTIALS);
                v.extend_from_slice(&["argos_ar", "argos_fa", "argos_ru", "argos_uk", "argos_de"]);
                v.extend_from_slice(SURV_TINY);
                v.extend_from_slice(&["zim_wiki_en_mini", "zim_medcoe_borden", "zim_lrnselfreliance", "zim_ifixit_en", "bio_pill_images"]);
                v.extend_from_slice(MED_ALL);
                v.extend_from_slice(SURV_MED);
                v.extend_from_slice(&["zim_gutenberg_s", "zim_gutenberg_r", "zim_gutenberg_u", "zim_gutenberg_t"]);
                v.extend_from_slice(STEM_ALL);
                v.extend_from_slice(DEV_MINI);
                v.extend_from_slice(TED_ALL);
            }
            "128g" => {
                v.extend_from_slice(CORE_EN_PDF);
                v.extend_from_slice(&["ai_qwen14b", "ai_qwen4b", "ai_qwen4b_mmproj", "ai_whisper_small_q5_1", "ai_piper_en", "ai_bgem3", "bio_pill_catalog_db", "bio_flora_fungi_db", "tool_cyberchef", "apk_satdump", "apk_pocketpal", "apk_organic", "map_tr_routes", "map_tr_vec", "map_tr_sat", "map_tr_osm_pbf", "map_tr_srtm_dem", "map_geonames_global", "map_world_cities"]);
                v.extend_from_slice(RADIO_PDF_ESSENTIALS);
                v.extend_from_slice(ARGOS_EXTRAS);
                v.extend_from_slice(SURV_TINY);
                v.extend_from_slice(&["zim_wiki_en_nopic", "bio_pill_images"]);
                v.extend_from_slice(DOMAIN_AI_EXTRA);
                v.extend_from_slice(MED_ALL);
                v.extend_from_slice(&["map_emea_street"]);
                v.extend_from_slice(SURV_MED);
                v.extend_from_slice(STEM_ALL);
                v.extend_from_slice(DEV_MINI);
                v.extend_from_slice(TED_ALL);
            }
            "256g" => {
                v.extend_from_slice(CORE_EN_PDF);
                v.extend_from_slice(&["ai_qwen14b", "ai_dolphin8b", "ai_qwen4b", "ai_qwen4b_mmproj", "ai_whisper_small_q5_1", "ai_piper_en", "ai_bgem3", "ai_medgemma2_e4b", "bio_pill_catalog_db", "bio_flora_fungi_db", "tool_cyberchef", "apk_satdump", "apk_pocketpal", "apk_organic", "map_tr_routes", "map_tr_vec", "map_tr_sat", "map_tr_osm_pbf", "map_tr_srtm_dem", "map_geonames_global", "map_world_cities", "map_emea_street", "bio_pill_images", "bio_fungi_images"]);
                v.extend_from_slice(RADIO_PDF_ESSENTIALS);
                v.extend_from_slice(ARGOS_EXTRAS);
                v.extend_from_slice(SURV_TINY);
                v.extend_from_slice(&["zim_wiki_en_maxi"]);
                v.extend_from_slice(DOMAIN_AI_EXTRA);
                v.extend_from_slice(MED_ALL);
                v.extend_from_slice(SURV_MED);
                v.extend_from_slice(STEM_ALL);
                v.extend_from_slice(DEV_MINI);
                v.extend_from_slice(TED_ALL);
            }
            _ => {
                v.extend_from_slice(CORE_EN_PDF);
                v.extend_from_slice(&["ai_qwen14b", "ai_dolphin8b", "ai_qwen4b", "ai_qwen4b_mmproj", "ai_whisper_small_q5_1", "ai_piper_en", "ai_bgem3", "ai_medgemma2_e4b", "bio_pill_catalog_db", "bio_flora_fungi_db", "tool_cyberchef", "apk_satdump", "apk_pocketpal", "apk_organic", "map_tr_routes", "map_tr_vec", "map_tr_sat", "map_tr_osm_pbf", "map_tr_srtm_dem", "map_geonames_global", "map_world_cities", "map_emea_street"]);
                v.extend_from_slice(RADIO_PDF_ESSENTIALS);
                v.extend_from_slice(ARGOS_EXTRAS);
                v.extend_from_slice(SURV_TINY);
                v.extend_from_slice(&["zim_survivorlibrary", "zim_wiki_en_maxi", "bio_pill_images", "bio_fungi_images"]);
                v.extend_from_slice(DOMAIN_AI_EXTRA);
                v.extend_from_slice(MED_ALL);
                v.extend_from_slice(SURV_MED);
                v.extend_from_slice(STEM_ALL);
                v.extend_from_slice(DEV_MINI);
                v.extend_from_slice(TED_ALL);
            }
        },
        _ => match tier {
            "16g" => {
                v.extend_from_slice(CORE_BOTH_PDF);
                v.extend_from_slice(&["ai_qwen4b", "ai_bgem3", "bio_pill_catalog_db", "bio_flora_fungi_db", "tool_cyberchef"]);
                v.extend_from_slice(SURV_TINY);
                v.extend_from_slice(&["zim_wiki_tr_nopic", "zim_ifixit_tr", "zim_wiki_en_top_nopic", "zim_mdwiki", "zim_post_disaster", "zim_wiktionary_tr", "zim_phet_tr", "zim_wikibooks_tr", "zim_wikisource_tr"]);
                v.extend_from_slice(DEV_MINI);
            }
            "32g" => {
                v.extend_from_slice(CORE_BOTH_PDF);
                v.extend_from_slice(&["ai_qwen4b", "ai_qwen4b_mmproj", "ai_whisper_small_q5_1", "ai_piper_tr", "ai_piper_en", "ai_bgem3", "bio_pill_catalog_db", "bio_flora_fungi_db", "tool_cyberchef", "apk_satdump", "apk_pocketpal", "apk_organic", "map_tr_routes", "map_tr_vec", "map_tr_osm_pbf", "map_tr_srtm_dem", "map_geonames_global"]);
                v.extend_from_slice(RADIO_PDF_ESSENTIALS);
                v.extend_from_slice(SURV_TINY);
                v.extend_from_slice(&["zim_wiki_tr", "zim_wiki_en_top", "zim_ifixit_tr", "zim_mdwiki", "zim_ready"]);
                v.extend_from_slice(TR_EXTRAS);
                v.extend_from_slice(&["zim_medline", "zim_ifixit_en", "zim_post_disaster", "zim_appropedia", "zim_cd3wd"]);
                v.extend_from_slice(DEV_MINI);
                v.extend_from_slice(TED_ALL);
            }
            "64g" => {
                v.extend_from_slice(CORE_BOTH_PDF);
                v.extend_from_slice(&["ai_qwen8b", "ai_qwen4b", "ai_qwen4b_mmproj", "ai_whisper_small_q5_1", "ai_piper_tr", "ai_piper_en", "ai_bgem3", "bio_pill_catalog_db", "bio_flora_fungi_db", "tool_cyberchef", "apk_satdump", "apk_pocketpal", "apk_organic", "map_tr_routes", "map_tr_vec", "map_tr_sat", "map_tr_osm_pbf", "map_tr_srtm_dem", "map_geonames_global", "map_world_cities"]);
                v.extend_from_slice(RADIO_PDF_ESSENTIALS);
                v.extend_from_slice(&["argos_ar", "argos_fa", "argos_ru", "argos_uk", "argos_de"]);
                v.extend_from_slice(SURV_TINY);
                v.extend_from_slice(&["zim_wiki_tr", "zim_wiki_en_mini", "zim_ifixit_tr", "bio_pill_images"]);
                v.extend_from_slice(TR_EXTRAS);
                v.extend_from_slice(MED_ALL);
                v.extend_from_slice(SURV_MED);
                v.extend_from_slice(&["zim_gutenberg_r", "zim_gutenberg_s", "zim_gutenberg_u"]);
                v.extend_from_slice(DEV_MINI);
                v.extend_from_slice(TED_ALL);
                v.extend_from_slice(STEM_ALL);
            }
            "128g" => {
                v.extend_from_slice(CORE_BOTH_PDF);
                v.extend_from_slice(&["ai_qwen14b", "ai_qwen4b", "ai_qwen4b_mmproj", "ai_whisper_small_q5_1", "ai_piper_tr", "ai_piper_en", "ai_bgem3", "bio_pill_catalog_db", "bio_flora_fungi_db", "tool_cyberchef", "apk_satdump", "apk_pocketpal", "apk_organic", "map_tr_routes", "map_tr_vec", "map_tr_sat", "map_tr_osm_pbf", "map_tr_srtm_dem", "map_geonames_global", "map_world_cities"]);
                v.extend_from_slice(RADIO_PDF_ESSENTIALS);
                v.extend_from_slice(ARGOS_EXTRAS);
                v.extend_from_slice(SURV_TINY);
                v.extend_from_slice(&["zim_wiki_tr", "zim_wiki_en_nopic", "zim_ifixit_tr", "bio_pill_images"]);
                v.extend_from_slice(DOMAIN_AI_EXTRA);
                v.extend_from_slice(TR_EXTRAS);
                v.extend_from_slice(MED_ALL);
                v.extend_from_slice(&["map_emea_street"]);
                v.extend_from_slice(SURV_MED);
                v.extend_from_slice(STEM_ALL);
                v.extend_from_slice(DEV_MINI);
                v.extend_from_slice(TED_ALL);
            }
            "256g" => {
                v.extend_from_slice(CORE_BOTH_PDF);
                v.extend_from_slice(&["ai_qwen14b", "ai_dolphin8b", "ai_qwen4b", "ai_qwen4b_mmproj", "ai_whisper_small_q5_1", "ai_piper_tr", "ai_piper_en", "ai_bgem3", "ai_medgemma2_e4b", "bio_pill_catalog_db", "bio_flora_fungi_db", "tool_cyberchef", "apk_satdump", "apk_pocketpal", "apk_organic", "map_tr_routes", "map_tr_vec", "map_tr_sat", "map_tr_osm_pbf", "map_tr_srtm_dem", "map_geonames_global", "map_world_cities", "map_emea_street", "bio_pill_images", "bio_fungi_images"]);
                v.extend_from_slice(RADIO_PDF_ESSENTIALS);
                v.extend_from_slice(ARGOS_EXTRAS);
                v.extend_from_slice(SURV_TINY);
                v.extend_from_slice(&["zim_wiki_tr", "zim_wiki_en_maxi", "zim_ifixit_tr"]);
                v.extend_from_slice(DOMAIN_AI_EXTRA);
                v.extend_from_slice(TR_EXTRAS);
                v.extend_from_slice(MED_ALL);
                v.extend_from_slice(SURV_MED);
                v.extend_from_slice(STEM_ALL);
                v.extend_from_slice(DEV_MINI);
                v.extend_from_slice(TED_ALL);
            }
            _ => {
                v.extend_from_slice(CORE_BOTH_PDF);
                v.extend_from_slice(&["ai_qwen14b", "ai_dolphin8b", "ai_qwen4b", "ai_qwen4b_mmproj", "ai_whisper_small_q5_1", "ai_piper_tr", "ai_piper_en", "ai_bgem3", "ai_medgemma2_e4b", "bio_pill_catalog_db", "bio_flora_fungi_db", "tool_cyberchef", "apk_satdump", "apk_pocketpal", "apk_organic", "map_tr_routes", "map_tr_vec", "map_tr_sat", "map_tr_osm_pbf", "map_tr_srtm_dem", "map_geonames_global", "map_world_cities", "map_emea_street"]);
                v.extend_from_slice(RADIO_PDF_ESSENTIALS);
                v.extend_from_slice(ARGOS_EXTRAS);
                v.extend_from_slice(SURV_TINY);
                v.extend_from_slice(&["zim_survivorlibrary", "zim_wiki_en_maxi", "zim_wiki_tr", "zim_ifixit_tr", "bio_pill_images", "bio_fungi_images"]);
                v.extend_from_slice(DOMAIN_AI_EXTRA);
                v.extend_from_slice(TR_EXTRAS);
                v.extend_from_slice(MED_ALL);
                v.extend_from_slice(SURV_MED);
                v.extend_from_slice(STEM_ALL);
                v.extend_from_slice(DEV_MINI);
                v.extend_from_slice(TED_ALL);
            }
        },
    }
    // 1 TB ve Max profilleri: temel "tam" listeye ek arşivler eklenir.
    if tier == "1024g" || tier == "max" {
        v.extend_from_slice(&[
            "zim_wikivoyage_en",
            "zim_wikiversity_en",
            "zim_vikidia_en",
            "zim_gutenberg_l",
            "zim_nasa_apod",
            "zim_astro_se",
            "zim_phet_en",
            "argos_fr",
            "argos_es",
            "ted_health",
            "ted_science",
            "ted_technology",
        ]);
    }
    v
}

pub fn solve_preset_detailed(items: &[CatalogItem], tier: &str, lang: &str) -> PresetSolution {
    let by_id: HashMap<&str, &CatalogItem> = items.iter().map(|it| (it.id.as_str(), it)).collect();
    let budget = tier_budget_mb(tier);
    let order = preset_priority_order(tier, lang);

    // Check target disk ONLY (installed_on_target) so overflow/extra archive folders
    // never falsely inflate the "Installed on USB" counter when preparing a disk.
    let has_wiki_tr_maxi_installed = by_id.get("zim_wiki_tr").map_or(false, |it| it.installed_on_target);
    let has_wiki_en_maxi_installed = by_id.get("zim_wiki_en_maxi").map_or(false, |it| it.installed_on_target);
    let has_wiki_en_nopic_installed = by_id.get("zim_wiki_en_nopic").map_or(false, |it| it.installed_on_target);

    let mut seen: HashSet<&str> = HashSet::new();
    let mut selected = Vec::new();
    let mut missing_ids = Vec::new();
    let mut used_mb: u64 = 0;
    let mut installed_mb: u64 = 0;
    let mut missing_mb: u64 = 0;
    let mut wiki_tr_picked = false;
    let mut wiki_tr_full_picked = has_wiki_tr_maxi_installed;
    let mut wiki_en_picked = false;
    let mut wiki_en_full_picked = has_wiki_en_maxi_installed || has_wiki_en_nopic_installed;

    for id in order {
        if !seen.insert(id) {
            continue;
        }
        let Some(it) = by_id.get(id).copied() else { continue };
        if !it.downloadable {
            continue;
        }
        let is_wiki_tr = id == "zim_wiki_tr" || id == "zim_wiki_tr_nopic" || id == "zim_wiki_tr_top";
        let is_wiki_en = matches!(id, "zim_wiki_en_maxi" | "zim_wiki_en_nopic" | "zim_wiki_en_mini" | "zim_wiki_en_top" | "zim_wiki_en_top_nopic");
        if is_wiki_tr {
            if wiki_tr_picked { continue; }
            if !it.installed_on_target && id != "zim_wiki_tr" && has_wiki_tr_maxi_installed { continue; }
        }
        if id == "zim_wiki_tr_comp" && !it.installed_on_target && wiki_tr_full_picked {
            continue;
        }
        if is_wiki_en {
            if wiki_en_picked { continue; }
            if !it.installed_on_target && id != "zim_wiki_en_maxi" && (has_wiki_en_maxi_installed || (has_wiki_en_nopic_installed && id != "zim_wiki_en_nopic")) {
                continue;
            }
        }
        if id == "zim_wiki_en_med" && !it.installed_on_target && wiki_en_full_picked {
            continue;
        }

        if used_mb + it.size_mb <= budget {
            used_mb += it.size_mb;
            if is_wiki_tr {
                wiki_tr_picked = true;
                if id == "zim_wiki_tr" { wiki_tr_full_picked = true; }
            }
            if is_wiki_en {
                wiki_en_picked = true;
                if matches!(id, "zim_wiki_en_maxi" | "zim_wiki_en_nopic" | "zim_wiki_en_mini") {
                    wiki_en_full_picked = true;
                }
            }
            selected.push(it.id.clone());
            if it.installed_on_target {
                installed_mb += it.size_mb;
            } else {
                missing_ids.push(it.id.clone());
                missing_mb += it.size_mb;
            }
        }
    }

    // "max" = diskin izin verdiği ölçüde katalogdaki TÜM indirilebilir içerikler
    // (çakışan küçük Vikipedi sürümleri hariç; zaten en büyük sürüm seçilmişse onlar atlanır).
    if tier == "max" {
        let overlap_skip = [
            "zim_wiki_tr_nopic",
            "zim_wiki_tr_comp",
            "zim_wiki_tr_top",
            "zim_wiki_en_nopic",
            "zim_wiki_en_mini",
            "zim_wiki_en_top",
            "zim_wiki_en_top_nopic",
            "zim_wiki_en_med",
        ];
        let mut rest: Vec<&CatalogItem> = items
            .iter()
            .filter(|it| it.downloadable && !seen.contains(it.id.as_str()))
            .filter(|it| it.installed_on_target || !overlap_skip.contains(&it.id.as_str()))
            .collect();
        rest.sort_by(|a, b| a.id.cmp(&b.id));
        for it in rest {
            seen.insert(it.id.as_str());
            used_mb += it.size_mb;
            selected.push(it.id.clone());
            if it.installed_on_target {
                installed_mb += it.size_mb;
            } else {
                missing_ids.push(it.id.clone());
                missing_mb += it.size_mb;
            }
        }
    }

    let mut hi: Vec<&CatalogItem> = selected
        .iter()
        .filter_map(|id| by_id.get(id.as_str()).copied())
        .filter(|it| it.size_mb >= 400 || it.id.starts_with("zim_wiki_") || it.id.starts_with("ai_qwen"))
        .collect();
    hi.sort_by(|a, b| b.size_mb.cmp(&a.size_mb));
    let highlights = hi.into_iter().take(5).map(|it| it.name.clone()).collect();

    PresetSolution {
        tier: tier.to_string(),
        lang: lang.to_string(),
        real_usb_mb: real_usb_formatted_mb(tier),
        budget_mb: budget,
        selected,
        missing_ids,
        total_mb: used_mb,
        installed_mb,
        missing_mb,
        highlights,
    }
}

#[allow(dead_code)]
pub fn solve_preset(items: &[CatalogItem], tier: &str, lang: &str) -> Vec<String> {
    solve_preset_detailed(items, tier, lang).selected
}

pub fn scan_cleanup(usb_root: &Path) -> Vec<CleanupCandidate> {
    let mut out = Vec::new();
    // Note: Ollama_Linux / Ollama_Windows are catalog tools (tool_ollama) and should not be flagged as bloat.

    let mut zip_sz = 0u64;
    for p in [
        "06_TASINABILIR_YAZILIMLAR/Guvenlik/CyberChef_v11.6.0.zip",
        "06_TASINABILIR_YAZILIMLAR/Guvenlik/KeePassXC-2.7.12-Win64.zip",
        "06_TASINABILIR_YAZILIMLAR/Kiwix/kiwix-desktop_windows_x64_2.5.1.zip",
        "06_TASINABILIR_YAZILIMLAR/Kiwix/kiwix-tools_linux-x86_64-musl-3.8.2.tar.gz",
        "06_TASINABILIR_YAZILIMLAR/Kiwix/kiwix-tools_win-x86_64-3.8.1.zip",
        "06_TASINABILIR_YAZILIMLAR/Uydu_SatDump/SatDump-Windows_x64_Portable.zip",
    ] {
        if let Ok(m) = fs::metadata(usb_root.join(p)) { zip_sz += m.len(); }
    }
    if zip_sz > 0 {
        out.push(CleanupCandidate {
            id: "extracted_zips".into(),
            label: "Çıkarılmış Uygulamaların Kurulum (.zip/.tar.gz) Arşivleri".into(),
            rel_path: "06_TASINABILIR_YAZILIMLAR/*.zip".into(),
            size_bytes: zip_sz,
            reason: "Açılmış klasörleri yanlarında çalışır halde zaten mevcut.".into(),
        });
    }

    let mut argos_sz = 0u64;
    for p in [
        "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/translate-en_tr-1_5.argosmodel",
        "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/translate-tr_en-1_5.argosmodel",
        "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/wheels_linux_cp312",
        "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/wheels_win_cp312",
    ] {
        let full = usb_root.join(p);
        argos_sz += if full.is_dir() { dir_size(&full) } else { fs::metadata(&full).map(|m| m.len()).unwrap_or(0) };
    }
    if argos_sz > 0 {
        out.push(CleanupCandidate {
            id: "argos_wheels".into(),
            label: "Kurulu Argos Ham Paketleri (.argosmodel + wheels_*)".into(),
            rel_path: "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/".into(),
            size_bytes: argos_sz,
            reason: "Kurulum sonrası models/ ve python_* içine zaten çıkarılmış.".into(),
        });
    }

    let mut hesp_sz = 0u64;
    for sub in ["01_TURKCE_AFAD_KIZILAY", "02_TIP_VE_ILK_YARDIM"] {
        if let Ok(rd) = fs::read_dir(usb_root.join("03_PDF_KITAP_KUTUPHANESI").join(sub)) {
            for e in rd.flatten() {
                if e.path().is_dir() && e.file_name().to_string_lossy().starts_with("Hesperian_") {
                    hesp_sz += dir_size(&e.path());
                }
            }
        }
    }
    if hesp_sz > 0 {
        out.push(CleanupCandidate {
            id: "hesperian_split".into(),
            label: "Bölünmüş Hesperian Bölüm Klasörleri".into(),
            rel_path: "03_PDF_KITAP_KUTUPHANESI/*/Hesperian_*/".into(),
            size_bytes: hesp_sz,
            reason: "Tamamı yanlarındaki tek parça _FULL.pdf / _Tam_Kitap.pdf içinde zaten var.".into(),
        });
    }

    let orphan_files = collect_orphan_download_files(usb_root);
    let orphan_sz: u64 = orphan_files.iter().filter_map(|p| fs::metadata(p).ok().map(|m| m.len())).sum();
    if !orphan_files.is_empty() {
        out.push(CleanupCandidate {
            id: "orphan_parts".into(),
            label: format!("Yarıda Kalmış / Yetim İndirme Artıkları ({} dosya)", orphan_files.len()),
            rel_path: "**/*.part / *.aria2 / *.torrent.bitmap".into(),
            size_bytes: orphan_sz,
            reason: "Önceki yarıda kalan kurulumlardan artan geçici parçalar; temizlenirse taze kurulum hatasız ilerler.".into(),
        });
    }
    out
}

pub fn collect_orphan_download_files(usb_root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        if depth > 4 || out.len() > 2000 {
            return;
        }
        let Ok(rd) = fs::read_dir(dir) else { return };
        for ent in rd.flatten() {
            let p = ent.path();
            let name = ent.file_name().to_string_lossy().to_string();
            if p.is_dir() {
                if !matches!(name.as_str(), ".git" | "node_modules" | "target") {
                    walk(&p, depth + 1, out);
                }
            } else if is_transient_download_name(&name) {
                out.push(p);
            }
        }
    }
    walk(usb_root, 0, &mut out);
    out
}

pub fn run_cleanup(usb_root: &Path, ids: &[String]) -> u64 {
    let mut freed = 0u64;
    let id_set: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
    if id_set.contains("ollama") {
        for d in ["04_YAPAY_ZEKA_USB/Ollama_Linux", "04_YAPAY_ZEKA_USB/Ollama_Windows"] {
            let p = usb_root.join(d);
            if p.is_dir() { freed += dir_size(&p); let _ = fs::remove_dir_all(&p); }
        }
    }
    if id_set.contains("extracted_zips") {
        for p in [
            "06_TASINABILIR_YAZILIMLAR/Guvenlik/CyberChef_v11.6.0.zip",
            "06_TASINABILIR_YAZILIMLAR/Guvenlik/KeePassXC-2.7.12-Win64.zip",
            "06_TASINABILIR_YAZILIMLAR/Kiwix/kiwix-desktop_windows_x64_2.5.1.zip",
            "06_TASINABILIR_YAZILIMLAR/Kiwix/kiwix-tools_linux-x86_64-musl-3.8.2.tar.gz",
            "06_TASINABILIR_YAZILIMLAR/Kiwix/kiwix-tools_win-x86_64-3.8.1.zip",
            "06_TASINABILIR_YAZILIMLAR/Uydu_SatDump/SatDump-Windows_x64_Portable.zip",
        ] {
            let fp = usb_root.join(p);
            if let Ok(m) = fs::metadata(&fp) { freed += m.len(); let _ = fs::remove_file(&fp); }
        }
    }
    if id_set.contains("argos_wheels") {
        for p in [
            "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/translate-en_tr-1_5.argosmodel",
            "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/translate-tr_en-1_5.argosmodel",
            "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/wheels_linux_cp312",
            "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/wheels_win_cp312",
        ] {
            let fp = usb_root.join(p);
            if fp.is_dir() { freed += dir_size(&fp); let _ = fs::remove_dir_all(&fp); }
            else if let Ok(m) = fs::metadata(&fp) { freed += m.len(); let _ = fs::remove_file(&fp); }
        }
    }
    if id_set.contains("hesperian_split") {
        for sub in ["01_TURKCE_AFAD_KIZILAY", "02_TIP_VE_ILK_YARDIM"] {
            if let Ok(rd) = fs::read_dir(usb_root.join("03_PDF_KITAP_KUTUPHANESI").join(sub)) {
                for e in rd.flatten() {
                    if e.path().is_dir() && e.file_name().to_string_lossy().starts_with("Hesperian_") {
                        freed += dir_size(&e.path());
                        let _ = fs::remove_dir_all(e.path());
                    }
                }
            }
        }
    }
    if id_set.contains("orphan_parts") {
        for p in collect_orphan_download_files(usb_root) {
            if let Ok(m) = fs::metadata(&p) {
                freed += m.len();
            }
            let _ = fs::remove_file(&p);
        }
    }
    freed
}

#[derive(Clone, Serialize, Deserialize)]
pub struct RemoteKiwixEntry {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub category: String,
    pub language: String,
    pub name: String,
    pub flavour: String,
    pub updated: String,
    pub article_count: u64,
    pub media_count: u64,
    pub size_bytes: u64,
    pub size_mb: u64,
    pub url: String,
    pub filename: String,
    pub rel_path: String,
    pub installed: bool,
}

#[derive(Serialize)]
pub struct RemoteKiwixResponse {
    pub total_results: u64,
    pub start: u64,
    pub count: u32,
    pub entries: Vec<RemoteKiwixEntry>,
}

fn xml_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

fn extract_tag_text(block: &str, tag: &str) -> String {
    let open = format!("<{}", tag);
    let close = format!("</{}>", tag);
    let Some(s0) = block.find(&open) else { return String::new() };
    let rest = &block[s0..];
    let Some(gt) = rest.find('>') else { return String::new() };
    let inner = &rest[gt + 1..];
    let Some(e0) = inner.find(&close) else { return String::new() };
    xml_unescape(inner[..e0].trim())
}

fn extract_attr(tag_slice: &str, attr: &str) -> Option<String> {
    let pat = format!("{}=\"", attr);
    let pos = tag_slice.find(&pat)?;
    let rest = &tag_slice[pos + pat.len()..];
    let end = rest.find('"')?;
    Some(xml_unescape(&rest[..end]))
}

pub fn sanitize_remote_zim_filename(raw: &str) -> Option<String> {
    let base = raw.trim().rsplit(['/', '\\']).next()?.trim();
    if base.is_empty() || base.contains("..") || !base.to_ascii_lowercase().ends_with(".zim") {
        return None;
    }
    if base.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+' | '~')) {
        Some(base.to_string())
    } else {
        None
    }
}

pub fn target_rel_path_for_remote_zim(category: &str, language: &str, filename: &str) -> String {
    let cl = category.to_ascii_lowercase();
    let fl = filename.to_ascii_lowercase();
    let folder = if cl.contains("ted") || fl.starts_with("ted_") {
        "01_KIWIX_ZIM_ARSIVI/06_TED_KONFERANSLARI"
    } else if language.split(',').any(|l| l.trim() == "tur") || fl.contains("_tr_") {
        "01_KIWIX_ZIM_ARSIVI/01_TURKCE"
    } else if cl.contains("ifixit") || cl.contains("survival") {
        "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR"
    } else if fl.contains("med") || fl.contains("pathol") {
        "01_KIWIX_ZIM_ARSIVI/02_TIP_VE_SAGLIK"
    } else if cl.contains("phet") || cl.contains("education") || cl.contains("libretexts") || cl.contains("vikidia") || cl.contains("devdocs") {
        "01_KIWIX_ZIM_ARSIVI/07_BILIM_VE_EGITIM"
    } else if cl.contains("gutenberg") || cl.contains("books") || cl.contains("wikisource") || cl.contains("wikivoyage") || cl.contains("wikipedia") || cl.contains("wikiversity") {
        "01_KIWIX_ZIM_ARSIVI/04_ANSIKLOPEDI_VE_KITAPLIK"
    } else {
        "01_KIWIX_ZIM_ARSIVI/05_INDIRILEN_KIWIX"
    };
    format!("{}/{}", folder, filename)
}

/// Fetches live catalog search entries from official Kiwix OPDS v2 API with full pagination across all 2,500+ ZIM packs.
pub async fn fetch_remote_kiwix_opds(
    client: &reqwest::Client,
    usb_root: &Path,
    query: &str,
    category: &str,
    lang: &str,
    start: u64,
    count: u32,
) -> Result<RemoteKiwixResponse, String> {
    let clamped_count = count.clamp(5, 200);
    let mut url = format!(
        "https://library.kiwix.org/catalog/v2/entries?start={}&count={}",
        start, clamped_count
    );
    if !query.trim().is_empty() {
        url.push_str("&q=");
        for b in query.trim().as_bytes() {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.') {
                url.push(*b as char);
            } else {
                url.push_str(&format!("%{:02X}", b));
            }
        }
    }
    if !category.trim().is_empty() {
        url.push_str("&category=");
        for b in category.trim().as_bytes() {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.') {
                url.push(*b as char);
            } else {
                url.push_str(&format!("%{:02X}", b));
            }
        }
    }
    if !lang.trim().is_empty() && lang != "all" {
        url.push_str("&lang=");
        for b in lang.trim().as_bytes() {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_') {
                url.push(*b as char);
            }
        }
    }

    let xml = client
        .get(&url)
        .timeout(std::time::Duration::from_secs(18))
        .send()
        .await
        .map_err(|e| format!("Kiwix çevrimiçi katalog erişilemedi: {}", e))?
        .error_for_status()
        .map_err(|e| format!("Kiwix katalog HTTP hatası: {}", e))?
        .text()
        .await
        .map_err(|e| e.to_string())?;

    let mut installed_names = HashSet::new();
    let mut on_disk = Vec::new();
    collect_ext(&usb_root.join("01_KIWIX_ZIM_ARSIVI"), "zim", &mut on_disk);
    collect_ext(&usb_root.join("02_HARITALAR_VE_POI/Kiwix_Maps"), "zim", &mut on_disk);
    for zp in on_disk {
        if let Some(f) = zp.file_name().and_then(|s| s.to_str()) {
            installed_names.insert(f.to_string());
        }
    }

    let total_results = extract_tag_text(&xml, "totalResults")
        .parse::<u64>()
        .unwrap_or(0);

    let mut entries = Vec::new();
    let mut cursor = xml.as_str();
    while let Some(s) = cursor.find("<entry>") {
        let after = &cursor[s + 7..];
        let Some(e) = after.find("</entry>") else { break };
        let block = &after[..e];
        cursor = &after[e + 8..];

        let mut dl_url = String::new();
        let mut size_bytes = 0u64;
        let mut lcursor = block;
        while let Some(lp) = lcursor.find("<link ") {
            let lrest = &lcursor[lp..];
            let Some(lend) = lrest.find('>') else { break };
            let ltag = &lrest[..lend + 1];
            lcursor = &lrest[lend + 1..];
            if ltag.contains("acquisition/open-access") {
                if let Some(h) = extract_attr(ltag, "href") {
                    let clean_u = h
                        .strip_suffix(".meta4")
                        .or_else(|| h.strip_suffix(".torrent"))
                        .unwrap_or(&h)
                        .to_string();
                    // Normalize to download.kiwix.org so download_single_file runs full multi-mirror discovery
                    dl_url = clean_u.replace("https://lb.download.kiwix.org/", "https://download.kiwix.org/");
                }
                if let Some(len_s) = extract_attr(ltag, "length") {
                    size_bytes = len_s.parse::<u64>().unwrap_or(0);
                }
                break;
            }
        }
        if dl_url.is_empty() { continue; }
        let fname_raw = dl_url.rsplit('/').next().unwrap_or("");
        let Some(filename) = sanitize_remote_zim_filename(fname_raw) else { continue };

        let title = extract_tag_text(block, "title");
        let summary = extract_tag_text(block, "summary");
        let category_v = extract_tag_text(block, "category");
        let language_v = extract_tag_text(block, "language");
        let name_v = extract_tag_text(block, "name");
        let flavour = extract_tag_text(block, "flavour");
        let updated = extract_tag_text(block, "updated");
        let article_count = extract_tag_text(block, "articleCount").parse::<u64>().unwrap_or(0);
        let media_count = extract_tag_text(block, "mediaCount").parse::<u64>().unwrap_or(0);
        let rel_path = target_rel_path_for_remote_zim(&category_v, &language_v, &filename);
        let installed = installed_names.contains(&filename);

        entries.push(RemoteKiwixEntry {
            id: format!("remote_{}", filename.trim_end_matches(".zim")),
            title: if title.is_empty() { filename.clone() } else { title },
            summary,
            category: category_v,
            language: language_v,
            name: name_v,
            flavour,
            updated,
            article_count,
            media_count,
            size_bytes,
            size_mb: (size_bytes / (1024 * 1024)).max(1),
            url: dl_url,
            filename,
            rel_path,
            installed,
        });
    }

    Ok(RemoteKiwixResponse {
        total_results,
        start,
        count: clamped_count,
        entries,
    })
}

fn extract_zim_date_key(fname: &str) -> (u32, &str) {
    let stem = fname.trim_end_matches(".zim");
    if let Some((_, tail)) = stem.rsplit_once('_') {
        let digits: String = tail.chars().filter(|c| c.is_ascii_digit()).take(6).collect();
        if let Ok(ym) = digits.parse::<u32>() {
            return (ym, fname);
        }
    }
    (0, fname)
}

async fn resolve_kiwix_live(client: &reqwest::Client, spec: &str) -> Result<(String, String), String> {
    let rest = spec.trim_start_matches("kiwix:");
    let (dir, prefix) = rest.split_once('/').ok_or("Geçersiz Kiwix şablonu")?;
    let canonical_base = format!("https://download.kiwix.org/zim/{}/", dir);
    let mirror_bases = [
        format!("https://download.kiwix.org/zim/{}/", dir),
        format!("https://lb.download.kiwix.org/zim/{}/", dir),
        format!("https://ftp.fau.de/kiwix/zim/{}/", dir),
        format!("https://mirrors.dotsrc.org/kiwix/zim/{}/", dir),
        format!("https://ftpmirror.your.org/pub/kiwix/zim/{}/", dir),
    ];

    static DIR_CACHE: OnceLock<tokio::sync::Mutex<HashMap<String, (Instant, String)>>> = OnceLock::new();
    let cache = DIR_CACHE.get_or_init(|| tokio::sync::Mutex::new(HashMap::new()));

    let cached_html = {
        let g = cache.lock().await;
        g.get(&canonical_base)
            .filter(|(ts, _)| ts.elapsed() < Duration::from_secs(120))
            .map(|(_, h)| h.clone())
    };
    let html = if let Some(h) = cached_html {
        h
    } else {
        let mut fetched_opt: Option<String> = None;
        let mut last_err = String::from("Kiwix indeksine erişilemedi");
        for base in &mirror_bases {
            match client
                .get(base)
                .timeout(std::time::Duration::from_secs(15))
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(txt) = resp.text().await {
                        if txt.contains(".zim") {
                            fetched_opt = Some(txt);
                            break;
                        }
                    }
                }
                Ok(resp) => {
                    last_err = format!("Kiwix indeks HTTP {} ({base})", resp.status());
                }
                Err(e) => {
                    last_err = format!("Kiwix indeks erişilemedi ({base}): {e}");
                }
            }
        }
        let fetched = fetched_opt.ok_or(last_err)?;
        let mut g = cache.lock().await;
        if g.len() > 48 {
            g.clear();
        }
        g.insert(canonical_base.clone(), (Instant::now(), fetched.clone()));
        fetched
    };

    let mut best: Option<String> = None;
    for quote in ['"', '\''] {
        let pat = format!("href={quote}");
        let mut search = html.as_str();
        while let Some(pos) = search.find(&pat) {
            let after = &search[pos + pat.len()..];
            if let Some(end) = after.find(quote) {
                let raw_href = &after[..end];
                let fname = raw_href.rsplit('/').next().unwrap_or(raw_href);
                if fname.starts_with(prefix)
                    && fname.ends_with(".zim")
                    && !fname.contains(".meta4")
                    && !fname.contains(".torrent")
                    && best.as_ref().map_or(true, |b| extract_zim_date_key(fname) > extract_zim_date_key(b.as_str()))
                {
                    best = Some(fname.to_string());
                }
            }
            search = &search[pos + pat.len()..];
        }
    }
    let fname = best.ok_or_else(|| format!("Kiwix dizininde eşleşen ZIM bulunamadı: {}", prefix))?;
    Ok((format!("{}{}", canonical_base, fname), fname))
}

async fn resolve_fdroid_live(client: &reqwest::Client, pkg: &str) -> Result<String, String> {
    let api_url = format!("https://f-droid.org/api/v1/packages/{}", pkg);
    let json: serde_json::Value = client
        .get(&api_url)
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("F-Droid API hatası: {}", e))?
        .error_for_status()
        .map_err(|e| format!("F-Droid HTTP hatası: {}", e))?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let ver = json["suggestedVersionCode"]
        .as_u64()
        .ok_or("F-Droid sürüm kodu alınamadı")?;
    Ok(format!("https://f-droid.org/repo/{}_{}.apk", pkg, ver))
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct RuntimeHealth {
    pub has_kiwix_lin: bool,
    pub has_kiwix_win: bool,
    pub has_kobold_lin: bool,
    pub has_kobold_win: bool,
    pub has_python_lin: bool,
    pub has_python_win: bool,
    pub has_tessdata: bool,
    pub has_argos_models: bool,
    pub has_web_harita: bool,
    pub has_whisper: bool,
    pub has_piper_tts: bool,
    pub has_kiwix_bin: bool,
    pub has_kobold_bin: bool,
    pub has_python_bin: bool,
    pub runtimes_ready: bool,
    pub missing_runtime_ids: Vec<String>,
    pub missing_runtime_mb: u64,
    pub kit_tier: Option<String>,
    pub kit_lang: Option<String>,
    pub kit_inferred: bool,
    pub kit_completed: bool,
    pub kit_completed_at: Option<u64>,
    pub missing_kit_ids: Vec<String>,
    pub missing_kit_mb: u64,
}

fn check_runtime_parts(usb_root: &Path) -> RuntimeHealth {
    let k_dir = usb_root.join("06_TASINABILIR_YAZILIMLAR/Kiwix");
    let has_kiwix_lin = find_named_file_recursive(&k_dir.join("kiwix-tools-linux"), "kiwix-serve").is_some();
    let has_kiwix_win = find_named_file_recursive(&k_dir.join("kiwix-tools-win"), "kiwix-serve.exe").is_some();

    let kb_dir = usb_root.join("04_YAPAY_ZEKA_USB/KoboldCpp");
    let has_kobold_lin = if cfg!(target_arch = "aarch64") {
        ["koboldcpp-linux-arm64", "koboldcpp-linux-arm64-nocuda", "koboldcpp-linux-aarch64", "koboldcpp"]
    } else {
        ["koboldcpp-linux-x64-nocuda", "koboldcpp-linux-x64", "koboldcpp-linux-x64-oldpc", "koboldcpp-linux-x64-cuda"]
    }
        .iter()
        .any(|n| fs::metadata(kb_dir.join(n)).map(|m| m.is_file() && m.len() > 5_000_000).unwrap_or(false));
    let has_kobold_win = ["koboldcpp-nocuda.exe", "koboldcpp.exe"]
        .iter()
        .any(|n| fs::metadata(kb_dir.join(n)).map(|m| m.is_file() && m.len() > 5_000_000).unwrap_or(false));

    let py_base = usb_root.join("05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate");
    let py_lin_dir = py_base.join("python_linux");
    let py_win_dir = py_base.join("python_windows");
    let lin_py_ok = [py_lin_dir.join("python/bin/python3"), py_lin_dir.join("bin/python3")]
        .iter()
        .any(|p| p.is_file());
    let lin_sp_ok = find_python_linux_site_packages(&py_lin_dir)
        .map(|sp| sp.join("fitz").is_dir() && sp.join("ctranslate2").is_dir())
        .unwrap_or(false);
    let has_python_lin = lin_py_ok && lin_sp_ok;

    let win_pth_ok = fs::read_to_string(py_win_dir.join("python312._pth"))
        .map(|s| s.contains("site-packages"))
        .unwrap_or(false);
    let has_python_win = py_win_dir.join("python.exe").is_file()
        && win_pth_ok
        && py_win_dir.join("Lib/site-packages/fitz").is_dir()
        && py_win_dir.join("Lib/site-packages/ctranslate2").is_dir();

    let tess_dir = usb_root.join("05_TARAYICI_VE_CEVIRI/OCR_Tesseract/tessdata");
    let has_tessdata = fs::metadata(tess_dir.join("tur.traineddata")).map(|m| m.is_file() && m.len() > 100_000).unwrap_or(false)
        && fs::metadata(tess_dir.join("eng.traineddata")).map(|m| m.is_file() && m.len() > 100_000).unwrap_or(false);

    let mdir = py_base.join("models");
    let mut has_en_tr = false;
    let mut has_tr_en = false;
    if let Ok(rd) = fs::read_dir(&mdir) {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_dir() {
                let n = ent.file_name().to_string_lossy().to_string();
                if n.starts_with("translate-en_tr") && p.join("model/model.bin").is_file() {
                    has_en_tr = true;
                } else if n.starts_with("translate-tr_en") && p.join("model/model.bin").is_file() {
                    has_tr_en = true;
                }
            }
        }
    }
    let has_argos_models = has_en_tr && has_tr_en;

    #[cfg(windows)]
    let (has_kiwix_bin, has_kobold_bin, has_python_bin) = (has_kiwix_win, has_kobold_win, has_python_win);
    #[cfg(not(windows))]
    let (has_kiwix_bin, has_kobold_bin, has_python_bin) = (has_kiwix_lin, has_kobold_lin, has_python_lin);

    let mut missing_runtime_ids = Vec::new();
    let mut missing_runtime_mb: u64 = 0;
    if !(has_kiwix_lin && has_kiwix_win) {
        missing_runtime_ids.push("runtime_kiwix".into());
        missing_runtime_mb += 26;
    }
    if !(has_kobold_lin && has_kobold_win) {
        missing_runtime_ids.push("runtime_koboldcpp".into());
        missing_runtime_mb += 195;
    }
    if !(has_python_lin && has_python_win) {
        missing_runtime_ids.push("runtime_python_ocr_argos".into());
        missing_runtime_mb += 168;
    }
    if !has_argos_models {
        missing_runtime_ids.push("tr_argos".into());
        missing_runtime_mb += 235;
    }
    if !has_tessdata {
        missing_runtime_ids.push("ocr_tessdata_pack".into());
        missing_runtime_mb += 98;
    }
    let web_dir = usb_root.join("02_HARITALAR_VE_POI/Web_Harita");
    let has_web_harita = web_dir.join("leaflet/leaflet.js").is_file()
        && web_dir.join("poi_data/provinces.js").is_file();
    if !has_web_harita {
        missing_runtime_ids.push("map_tr_web_atlas".into());
        missing_runtime_mb += 31;
    }

    let has_whisper = matches!(
        is_runtime_or_pack_installed(usb_root, "ai_whisper_small_q5_1"),
        Some((true, _, _))
    );
    if !has_whisper {
        missing_runtime_ids.push("ai_whisper_small_q5_1".into());
        missing_runtime_mb += 181;
    }

    let has_piper_tts = matches!(
        is_runtime_or_pack_installed(usb_root, "ai_piper_tr"),
        Some((true, _, _))
    ) || matches!(
        is_runtime_or_pack_installed(usb_root, "ai_piper_en"),
        Some((true, _, _))
    );
    if !has_piper_tts {
        missing_runtime_ids.push("ai_piper_tr".into());
        missing_runtime_mb += 106;
    }

    RuntimeHealth {
        has_kiwix_lin,
        has_kiwix_win,
        has_kobold_lin,
        has_kobold_win,
        has_python_lin,
        has_python_win,
        has_tessdata,
        has_argos_models,
        has_web_harita,
        has_whisper,
        has_piper_tts,
        has_kiwix_bin,
        has_kobold_bin,
        has_python_bin,
        runtimes_ready: missing_runtime_ids.is_empty(),
        missing_runtime_ids,
        missing_runtime_mb,
        ..Default::default()
    }
}

pub fn infer_kit_from_items(items: &[CatalogItem]) -> Option<(String, String)> {
    let installed_data: Vec<&CatalogItem> = items
        .iter()
        .filter(|i| i.installed && !i.id.starts_with("runtime_"))
        .collect();
    if installed_data.is_empty() {
        return None;
    }
    let total_mb: u64 = installed_data.iter().map(|i| i.disk_bytes / (1024 * 1024)).sum();
    let tier = if total_mb >= 850_000 {
        "max"
    } else if total_mb >= 430_000 {
        "1024g"
    } else if total_mb >= 230_000 {
        "512g"
    } else if total_mb >= 115_000 {
        "256g"
    } else if total_mb >= 58_000 {
        "128g"
    } else if total_mb >= 29_000 {
        "64g"
    } else if total_mb >= 14_800 {
        "32g"
    } else {
        "16g"
    };
    let has_tr = installed_data.iter().any(|i| i.lang == "tr");
    let has_en = installed_data.iter().any(|i| i.lang == "en");
    let lang = match (has_tr, has_en) {
        (true, true) => "both",
        (true, false) => "tr",
        (false, true) => "en",
        _ => "both",
    };
    Some((tier.to_string(), lang.to_string()))
}

pub fn compute_runtime_health(usb_root: &Path, items_opt: Option<&[CatalogItem]>) -> RuntimeHealth {
    let mut h = check_runtime_parts(usb_root);
    if !usb_root.is_dir() {
        return h;
    }
    let marker = crate::supervisor::read_disk_marker(usb_root);
    if let Some(ref m) = marker {
        if let Some(ref t) = m.active_kit_tier {
            let l = m.active_kit_lang.clone().unwrap_or_else(|| "both".into());
            h.kit_tier = Some(t.clone());
            h.kit_lang = Some(l.clone());
            h.kit_inferred = false;
            h.kit_completed = m.kit_completed && h.runtimes_ready;
            h.kit_completed_at = m.kit_completed_at;
            if !m.kit_completed || items_opt.is_some() {
                let owned_items;
                let items_ref_opt = if let Some(v) = items_opt {
                    Some(v)
                } else if crate::supervisor::is_usb_data_dir(usb_root) {
                    owned_items = build_catalog_for_root(usb_root);
                    Some(&owned_items[..])
                } else {
                    None
                };
                if let Some(items) = items_ref_opt {
                    let sol = solve_preset_detailed(items, t, &l);
                    h.missing_kit_ids = sol.missing_ids;
                    h.missing_kit_mb = sol.missing_mb;
                    if h.missing_kit_ids.is_empty() && h.runtimes_ready {
                        h.kit_completed = true;
                    } else if !m.kit_completed {
                        h.kit_completed = false;
                    }
                }
            }
            return h;
        }
    }
    // Pre-existing / legacy disk (like dist_release): infer tier/lang from existing data if present
    let owned_items;
    let items_ref = match items_opt {
        Some(v) => v,
        None => {
            if !crate::supervisor::is_usb_data_dir(usb_root) {
                return h;
            }
            owned_items = build_catalog_for_root(usb_root);
            &owned_items
        }
    };
    if let Some((inf_tier, inf_lang)) = infer_kit_from_items(items_ref) {
        let sol = solve_preset_detailed(items_ref, &inf_tier, &inf_lang);
        h.kit_tier = Some(inf_tier);
        h.kit_lang = Some(inf_lang);
        h.kit_inferred = true;
        h.kit_completed = h.runtimes_ready && sol.missing_ids.is_empty();
        h.missing_kit_ids = sol.missing_ids;
        h.missing_kit_mb = sol.missing_mb;
    }
    h
}

pub fn find_named_file_recursive(dir: &Path, filename: &str) -> Option<(PathBuf, u64)> {
    if !dir.is_dir() {
        return None;
    }
    let exact = dir.join(filename);
    if let Ok(m) = fs::metadata(&exact) {
        if m.is_file() && m.len() > 100_000 {
            return Some((exact, m.len()));
        }
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        if let Ok(rd) = fs::read_dir(&d) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.is_dir() {
                    stack.push(p);
                } else if ent.file_name().to_string_lossy() == filename {
                    if let Ok(m) = ent.metadata() {
                        if m.is_file() && m.len() > 100_000 {
                            return Some((p, m.len()));
                        }
                    }
                }
            }
        }
    }
    None
}

fn find_python_linux_site_packages(py_lin_dir: &Path) -> Option<PathBuf> {
    let lib_dir = py_lin_dir.join("python/lib");
    if let Ok(rd) = fs::read_dir(&lib_dir) {
        for ent in rd.flatten() {
            let name = ent.file_name().to_string_lossy().to_string();
            if name.starts_with("python3.") && ent.path().is_dir() {
                return Some(ent.path().join("site-packages"));
            }
        }
    }
    if py_lin_dir.join("python").is_dir() {
        return Some(py_lin_dir.join("python/lib/python3.12/site-packages"));
    }
    None
}

fn is_runtime_or_pack_installed(usb_root: &Path, id: &str) -> Option<(bool, u64, String)> {
    match id {
        "runtime_kiwix" => {
            let kdir = usb_root.join("06_TASINABILIR_YAZILIMLAR/Kiwix");
            let lin = find_named_file_recursive(&kdir.join("kiwix-tools-linux"), "kiwix-serve");
            let win = find_named_file_recursive(&kdir.join("kiwix-tools-win"), "kiwix-serve.exe");
            let fallback_rel = "06_TASINABILIR_YAZILIMLAR/Kiwix/kiwix-tools-linux/kiwix-serve".to_string();
            if let (Some((lp, _)), Some(_)) = (lin, win) {
                let rel = lp.strip_prefix(usb_root).unwrap_or(&lp).to_string_lossy().replace('\\', "/");
                let sz = dir_size(&kdir.join("kiwix-tools-linux")) + dir_size(&kdir.join("kiwix-tools-win"));
                Some((true, sz, rel))
            } else {
                Some((false, 0, fallback_rel))
            }
        }
        "runtime_koboldcpp" => {
            let kdir = usb_root.join("04_YAPAY_ZEKA_USB/KoboldCpp");
            let lin_cands: &[&str] = if cfg!(target_arch = "aarch64") {
                &["koboldcpp-linux-arm64", "koboldcpp-linux-arm64-nocuda", "koboldcpp-linux-aarch64", "koboldcpp"]
            } else {
                &["koboldcpp-linux-x64-nocuda", "koboldcpp-linux-x64", "koboldcpp-linux-x64-oldpc"]
            };
            let win_cands = ["koboldcpp-nocuda.exe", "koboldcpp.exe"];
            let lin = lin_cands.iter().find_map(|n| {
                let p = kdir.join(n);
                fs::metadata(&p).ok().filter(|m| m.is_file() && m.len() > 5_000_000).map(|m| (p, m.len()))
            });
            let win = win_cands.iter().find_map(|n| {
                let p = kdir.join(n);
                fs::metadata(&p).ok().filter(|m| m.is_file() && m.len() > 5_000_000).map(|m| (p, m.len()))
            });
            let fallback_rel = format!("04_YAPAY_ZEKA_USB/KoboldCpp/{}", lin_cands[0]);
            if let (Some((lp, lsz)), Some((_, wsz))) = (lin, win) {
                let rel = lp.strip_prefix(usb_root).unwrap_or(&lp).to_string_lossy().replace('\\', "/");
                Some((true, lsz + wsz, rel))
            } else {
                Some((false, 0, fallback_rel))
            }
        }
        "runtime_python_ocr_argos" => {
            let base = usb_root.join("05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate");
            let py_lin_dir = base.join("python_linux");
            let py_win_dir = base.join("python_windows");
            let lin_py = [
                py_lin_dir.join("python/bin/python3"),
                py_lin_dir.join("bin/python3"),
            ]
            .into_iter()
            .find(|p| p.is_file());
            let lin_sp_ok = find_python_linux_site_packages(&py_lin_dir)
                .map(|sp| sp.join("fitz").is_dir() && sp.join("ctranslate2").is_dir())
                .unwrap_or(false);
            let win_py = py_win_dir.join("python.exe");
            let win_sp = py_win_dir.join("Lib/site-packages");
            let win_pth_ok = fs::read_to_string(py_win_dir.join("python312._pth"))
                .map(|s| s.contains("site-packages"))
                .unwrap_or(false);
            let win_ok = win_py.is_file() && win_pth_ok && win_sp.join("fitz").is_dir() && win_sp.join("ctranslate2").is_dir();
            let fallback_rel = "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/python_linux/python/bin/python3".to_string();
            if let (Some(lp), true, true) = (lin_py, lin_sp_ok, win_ok) {
                let rel = lp.strip_prefix(usb_root).unwrap_or(&lp).to_string_lossy().replace('\\', "/");
                let sz = dir_size(&py_lin_dir) + dir_size(&py_win_dir);
                Some((true, sz, rel))
            } else {
                Some((false, 0, fallback_rel))
            }
        }
        "ocr_tessdata_pack" => {
            let tdir = usb_root.join("05_TARAYICI_VE_CEVIRI/OCR_Tesseract/tessdata");
            let tur_ok = fs::metadata(tdir.join("tur.traineddata")).map(|m| m.is_file() && m.len() > 100_000).unwrap_or(false);
            let eng_ok = fs::metadata(tdir.join("eng.traineddata")).map(|m| m.is_file() && m.len() > 100_000).unwrap_or(false);
            let rel = "05_TARAYICI_VE_CEVIRI/OCR_Tesseract/tessdata".to_string();
            if tur_ok && eng_ok {
                Some((true, dir_size(&tdir), rel))
            } else {
                Some((false, 0, rel))
            }
        }
        "tr_argos" | "argos_ar" | "argos_fa" | "argos_ru" | "argos_uk" | "argos_de" | "argos_fr" | "argos_es" => {
            let code = id.strip_prefix("argos_").unwrap_or("tr");
            Some(check_argos_pair_installed(usb_root, code))
        }
        "map_tr_web_atlas" => {
            let web = usb_root.join("02_HARITALAR_VE_POI/Web_Harita");
            let rel = "02_HARITALAR_VE_POI/Web_Harita/poi_data/provinces.js".to_string();
            if web.join("leaflet/leaflet.js").is_file() && web.join("poi_data/provinces.js").is_file() {
                let sz = dir_size(&web.join("leaflet"))
                    + dir_size(&web.join("maplibre"))
                    + dir_size(&web.join("map_data"))
                    + dir_size(&web.join("poi_data"))
                    + dir_size(&web.join("relief_tiles"));
                Some((true, sz.max(1_000_000), rel))
            } else {
                Some((false, 0, rel))
            }
        }
        "tool_cyberchef" => {
            let gdir = usb_root.join("06_TASINABILIR_YAZILIMLAR/Guvenlik");
            let unpacked = gdir.join("CyberChef");
            let mut has_html = fs::read_dir(&unpacked)
                .ok()
                .map(|rd| rd.flatten().any(|e| e.file_name().to_string_lossy().ends_with(".html")))
                .unwrap_or(false);
            if !has_html {
                if let Some((zp, _)) = find_prefix_match(usb_root, "06_TASINABILIR_YAZILIMLAR/Guvenlik/CyberChef_v11.6.0.zip", "CyberChef", &["zip"]) {
                    if extract_zip_archive(&zp, &unpacked).is_ok() {
                        has_html = fs::read_dir(&unpacked)
                            .ok()
                            .map(|rd| rd.flatten().any(|e| e.file_name().to_string_lossy().ends_with(".html")))
                            .unwrap_or(false);
                    }
                }
            }
            if has_html {
                Some((true, dir_size(&unpacked), "06_TASINABILIR_YAZILIMLAR/Guvenlik/CyberChef".into()))
            } else {
                Some((false, 0, "06_TASINABILIR_YAZILIMLAR/Guvenlik/CyberChef".into()))
            }
        }
        "tool_kiwix_desktop" => {
            let kdir = usb_root.join("06_TASINABILIR_YAZILIMLAR/Kiwix");
            let win_d = kdir.join("kiwix-desktop-win");
            let appimg = find_prefix_match(usb_root, "06_TASINABILIR_YAZILIMLAR/Kiwix/kiwix-desktop.AppImage", "kiwix-desktop", &["AppImage", "zip"]);
            let sz = dir_size(&win_d) + appimg.as_ref().map(|x| x.1).unwrap_or(0);
            if sz > 5_000_000 {
                Some((true, sz, "06_TASINABILIR_YAZILIMLAR/Kiwix".into()))
            } else {
                Some((false, 0, "06_TASINABILIR_YAZILIMLAR/Kiwix/kiwix-desktop-win".into()))
            }
        }
        "tool_keepassxc" => {
            let gdir = usb_root.join("06_TASINABILIR_YAZILIMLAR/Guvenlik");
            let wdir = gdir.join("KeePassXC-Win64");
            let app = find_prefix_match(usb_root, "06_TASINABILIR_YAZILIMLAR/Guvenlik/KeePassXC.AppImage", "KeePassXC", &["AppImage", "zip"]);
            let sz = dir_size(&wdir) + app.as_ref().map(|x| x.1).unwrap_or(0);
            if sz > 1_000_000 {
                Some((true, sz, "06_TASINABILIR_YAZILIMLAR/Guvenlik/KeePassXC-Win64".into()))
            } else {
                Some((false, 0, "06_TASINABILIR_YAZILIMLAR/Guvenlik/KeePassXC-Win64".into()))
            }
        }
        "tool_veracrypt" => {
            let app = find_prefix_match(usb_root, "06_TASINABILIR_YAZILIMLAR/Guvenlik/VeraCrypt.AppImage", "VeraCrypt", &["AppImage", "exe"]);
            if let Some((p, sz)) = app {
                let rel = p.strip_prefix(usb_root).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                Some((true, sz, rel))
            } else {
                Some((false, 0, "06_TASINABILIR_YAZILIMLAR/Guvenlik/VeraCrypt-1.26.31-x86_64.AppImage".into()))
            }
        }
        "tool_satdump" => {
            let sdir = usb_root.join("06_TASINABILIR_YAZILIMLAR/Uydu_SatDump");
            let sz = dir_size(&sdir);
            if sz > 1_000_000 {
                Some((true, sz, "06_TASINABILIR_YAZILIMLAR/Uydu_SatDump/SatDump-Win64".into()))
            } else {
                Some((false, 0, "06_TASINABILIR_YAZILIMLAR/Uydu_SatDump/SatDump-Win64".into()))
            }
        }
        "tool_firefox" => {
            let b = usb_root.join("05_TARAYICI_VE_CEVIRI");
            let sz = dir_size(&b.join("Firefox_Linux")) + dir_size(&b.join("Firefox_Windows"));
            if sz > 5_000_000 {
                Some((true, sz, "05_TARAYICI_VE_CEVIRI/Firefox_Linux".into()))
            } else {
                Some((false, 0, "05_TARAYICI_VE_CEVIRI/Firefox_Linux".into()))
            }
        }
        "tool_ollama" => {
            let b = usb_root.join("04_YAPAY_ZEKA_USB");
            let sz = dir_size(&b.join("Ollama_Linux")) + dir_size(&b.join("Ollama_Windows"));
            if sz > 5_000_000 {
                Some((true, sz, "04_YAPAY_ZEKA_USB/Ollama_Linux".into()))
            } else {
                Some((false, 0, "04_YAPAY_ZEKA_USB/Ollama_Linux".into()))
            }
        }
        "tool_nomad" => {
            let d1 = usb_root.join("06_TASINABILIR_YAZILIMLAR/Project_NOMAD");
            let d2 = usb_root.join("03_PDF_KITAP_KUTUPHANESI/04_NOMAD_SAGLIK_JSON");
            let ok1 = d1.join("package.json").is_file() || d1.join("collections").is_dir();
            let ok2 = dir_size(&d2) > 10_000;
            if ok1 || ok2 {
                let sz = dir_size(&d1) + dir_size(&d2);
                Some((true, sz.max(100_000), if ok1 { "06_TASINABILIR_YAZILIMLAR/Project_NOMAD" } else { "03_PDF_KITAP_KUTUPHANESI/04_NOMAD_SAGLIK_JSON" }.into()))
            } else {
                Some((false, 0, "06_TASINABILIR_YAZILIMLAR/Project_NOMAD".into()))
            }
        }
        "pdf_kuphaldt_circuits" => {
            let d = usb_root.join("09_OZEL_ARSIV/Siteler/electricCircuits");
            let sz = dir_size(&d);
            if sz > 1_000_000 {
                Some((true, sz, "09_OZEL_ARSIV/Siteler/electricCircuits/00_LIEC_KAYNAK.txt".into()))
            } else {
                Some((false, 0, "09_OZEL_ARSIV/Siteler/electricCircuits/00_LIEC_KAYNAK.txt".into()))
            }
        }
        "ai_qwen4b_mmproj" => {
            let mdir = usb_root.join("04_YAPAY_ZEKA_USB/Models_GGUF");
            let mut hit: Option<PathBuf> = None;
            if let Ok(rd) = fs::read_dir(&mdir) {
                for ent in rd.flatten() {
                    let p = ent.path();
                    if let Some(nm) = p.file_name().and_then(|s| s.to_str()) {
                        let nl = nm.to_ascii_lowercase();
                        if p.is_file() && nl.contains("mmproj") && nl.ends_with(".gguf")
                            && (nl.contains("qwen3.5-4b") || nl.contains("qwen_qwen3.5-4b") || nl == "mmproj-q8_0.gguf" || nl == "mmproj-f16.gguf")
                        {
                            hit = Some(p);
                            break;
                        }
                    }
                }
            }
            if let Some(p) = hit {
                let sz = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                let rel = format!("04_YAPAY_ZEKA_USB/Models_GGUF/{}", p.file_name().and_then(|s| s.to_str()).unwrap_or(""));
                Some((sz > 1_000_000, sz, rel))
            } else {
                Some((false, 0, "04_YAPAY_ZEKA_USB/Models_GGUF/Huihui-Qwen3.5-4B-abliterated.mmproj-Q8_0.gguf".into()))
            }
        }
        "ai_whisper_small_q5_1" => {
            let mdir = usb_root.join("04_YAPAY_ZEKA_USB/Models_GGUF");
            let mut hit: Option<PathBuf> = None;
            if let Ok(rd) = fs::read_dir(&mdir) {
                for ent in rd.flatten() {
                    let p = ent.path();
                    if let Some(nm) = p.file_name().and_then(|s| s.to_str()) {
                        let nl = nm.to_ascii_lowercase();
                        if p.is_file() && ((nl.starts_with("ggml-") && nl.ends_with(".bin") && !nl.contains("for-tests")) || ((nl.contains("whisper") || nl.contains("asr")) && nl.ends_with(".gguf"))) {
                            hit = Some(p);
                            break;
                        }
                    }
                }
            }
            if let Some(p) = hit {
                let sz = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                let rel = format!("04_YAPAY_ZEKA_USB/Models_GGUF/{}", p.file_name().and_then(|s| s.to_str()).unwrap_or(""));
                Some((sz > 10_000_000, sz, rel))
            } else {
                Some((false, 0, "04_YAPAY_ZEKA_USB/Models_GGUF/ggml-small-q5_1.bin".into()))
            }
        }
        "ai_piper_tr" | "ai_piper_en" => {
            let tdir = usb_root.join("04_YAPAY_ZEKA_USB/Audio_Whisper_TTS");
            let (onnx_name, cfg_name) = if id == "ai_piper_tr" {
                ("tr_TR-fahrettin-medium.onnx", "tr_TR-fahrettin-medium.onnx.json")
            } else {
                ("en_US-libritts_r-medium.onnx", "en_US-libritts_r-medium.onnx.json")
            };
            let onnx_p = tdir.join(onnx_name);
            let cfg_p = tdir.join(cfg_name);
            let sz = fs::metadata(&onnx_p).map(|m| m.len()).unwrap_or(0)
                + fs::metadata(&cfg_p).map(|m| m.len()).unwrap_or(0);
            let has_lin = tdir.join("piper_linux/piper/piper").is_file() || tdir.join("piper_linux/piper").is_file();
            let has_win = tdir.join("piper_windows/piper/piper.exe").is_file() || tdir.join("piper_windows/piper.exe").is_file();
            let ok = sz > 10_000_000 && cfg_p.is_file() && has_lin && has_win;
            let bin_sz = if ok { dir_size(&tdir.join("piper_linux")) + dir_size(&tdir.join("piper_windows")) } else { 0 };
            Some((ok, sz + bin_sz, format!("04_YAPAY_ZEKA_USB/Audio_Whisper_TTS/{onnx_name}")))
        }
        "bio_pill_catalog_db" => {
            let p = usb_root.join("04_YAPAY_ZEKA_USB/BioMed_ONNX/pill_catalog.db");
            let sz = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            // Seed-only auto-DB is ~110 KB; full TİTCK+OpenFDA+Pillbox catalog DB is >5 MB
            Some((p.is_file() && sz > 5_000_000, sz, "04_YAPAY_ZEKA_USB/BioMed_ONNX/pill_catalog.db".into()))
        }
        "bio_pill_images" => {
            let d = usb_root.join("04_YAPAY_ZEKA_USB/BioMed_ONNX/Pillbox_Images");
            let sz = dir_size(&d);
            Some((d.is_dir() && sz > 50_000_000, sz, "04_YAPAY_ZEKA_USB/BioMed_ONNX/Pillbox_Images".into()))
        }
        "bio_flora_fungi_db" => {
            let p = usb_root.join("04_YAPAY_ZEKA_USB/BioMed_ONNX/flora_fungi.db");
            let sz = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            Some((p.is_file() && sz > 400_000, sz, "04_YAPAY_ZEKA_USB/BioMed_ONNX/flora_fungi.db".into()))
        }
        "bio_fungi_images" => {
            let d = usb_root.join("04_YAPAY_ZEKA_USB/BioMed_ONNX/DanishFungi_300px");
            let sz = dir_size(&d);
            Some((d.is_dir() && sz > 100_000_000, sz, "04_YAPAY_ZEKA_USB/BioMed_ONNX/DanishFungi_300px".into()))
        }
        "map_tr_srtm_dem" => {
            let d = usb_root.join("02_HARITALAR_VE_POI/Web_Harita/dem_srtm");
            let st = crate::dem::DemEngine::new(vec![d.clone()]).status();
            Some((d.is_dir() && (st.tile_count >= 5 || st.total_bytes >= 5_000_000), st.total_bytes, "02_HARITALAR_VE_POI/Web_Harita/dem_srtm".into()))
        }
        "map_geonames_global" => {
            let rel = "02_HARITALAR_VE_POI/Web_Harita/data/geonames_global.sqlite";
            let p = usb_root.join(rel);
            let sz = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            Some((p.is_file() && sz > 2_000_000, sz, rel.into()))
        }
        "map_world_cities" => {
            let rel = "02_HARITALAR_VE_POI/Web_Harita/data/world_cities_z0_z8.pmtiles";
            let p = usb_root.join(rel);
            let sz = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            Some((p.is_file() && sz > 50_000_000, sz, rel.into()))
        }
        "map_emea_street" => {
            let rel = "02_HARITALAR_VE_POI/Web_Harita/data/emea_street_z0_z14.pmtiles";
            let p = usb_root.join(rel);
            let sz = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            Some((p.is_file() && sz > 1_000_000_000, sz, rel.into()))
        }
        _ => None,
    }
}

fn ensure_tess_configs_local(tessdir: &Path) {
    let cfg_dir = tessdir.join("configs");
    let _ = fs::create_dir_all(&cfg_dir);
    let _ = fs::write(cfg_dir.join("hocr"), "tessedit_create_hocr 1\nhocr_font_info 0\n");
    let _ = fs::write(cfg_dir.join("pdf"), "tessedit_create_pdf 1\n");
    let _ = fs::write(cfg_dir.join("txt"), "tessedit_create_txt 1\n");
}

fn copy_dir_recursive_fallback(src: &Path, dst: &Path) -> Result<(), String> {
    if src.is_file() {
        if let Some(p) = dst.parent() {
            let _ = fs::create_dir_all(p);
        }
        fs::copy(src, dst).map_err(|e| format!("Dosya kopyalanamadı: {}", e))?;
        return Ok(());
    }
    if src.is_dir() {
        fs::create_dir_all(dst).map_err(|e| format!("Klasör oluşturulamadı: {}", e))?;
        for ent in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
            copy_dir_recursive_fallback(&ent.path(), &dst.join(ent.file_name()))?;
        }
    }
    Ok(())
}

fn chmod_exec(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(m) = fs::metadata(path) {
            if m.is_file() {
                let mut perms = m.permissions();
                perms.set_mode(perms.mode() | 0o755);
                let _ = fs::set_permissions(path, perms);
            }
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}

fn chmod_tree_exec(dir: &Path) {
    #[cfg(unix)]
    {
        if let Ok(rd) = fs::read_dir(dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.is_dir() {
                    chmod_tree_exec(&p);
                } else if p.is_file() {
                    chmod_exec(&p);
                }
            }
        }
    }
    #[cfg(not(unix))]
    let _ = dir;
}

fn sanitize_archive_rel(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            std::path::Component::Normal(s) => out.push(s),
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir | std::path::Component::RootDir | std::path::Component::Prefix(_) => {
                return None;
            }
        }
    }
    if out.as_os_str().is_empty() { None } else { Some(out) }
}

fn extract_tar_reader<R: std::io::Read>(reader: R, dest_dir: &Path, strip_top_dir: bool) -> Result<(), String> {
    fs::create_dir_all(dest_dir).map_err(|e| format!("Hedef klasör oluşturulamadı: {}", e))?;
    let mut archive = tar::Archive::new(reader);
    let mut deferred_links: Vec<(PathBuf, PathBuf, bool)> = Vec::new();
    let mut total_extracted: u64 = 0;

    let entries = archive.entries().map_err(|e| format!("Tar girişleri okunamadı: {}", e))?;
    for ent_res in entries {
        let mut entry = ent_res.map_err(|e| format!("Tar öğesi bozuk: {}", e))?;
        let raw_rel = entry.path().map_err(|e| e.to_string())?.to_path_buf();
        let Some(mut clean_rel) = sanitize_archive_rel(&raw_rel) else { continue; };
        if strip_top_dir {
            let mut comps = clean_rel.components();
            let _ = comps.next();
            let stripped: PathBuf = comps.collect();
            if stripped.as_os_str().is_empty() { continue; }
            clean_rel = stripped;
        }
        let out = dest_dir.join(&clean_rel);
        let etype = entry.header().entry_type();
        if etype.is_dir() {
            fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        } else if etype.is_symlink() || etype.is_hard_link() {
            if let Ok(Some(target)) = entry.link_name() {
                deferred_links.push((out, target.to_path_buf(), etype.is_symlink()));
            }
        } else if etype.is_file() {
            if let Some(par) = out.parent() {
                let _ = fs::create_dir_all(par);
            }
            if out.symlink_metadata().is_ok() {
                let _ = fs::remove_file(&out);
            }
            let copied = {
                let mut wf = fs::File::create(&out).map_err(|e| format!("Dosya yazılamadı ({}): {}", out.display(), e))?;
                std::io::copy(&mut entry, &mut wf).map_err(|e| format!("Tar açma hatası ({}): {}", out.display(), e))?
            };
            total_extracted = total_extracted.saturating_add(copied);
            if total_extracted > MAX_ZIP_TOTAL_BYTES * 8 {
                return Err("Tar toplam çıkarım boyut sınırı aşıldı".into());
            }
            #[cfg(unix)]
            if let Ok(mode) = entry.header().mode() {
                use std::os::unix::fs::PermissionsExt;
                let perm = fs::Permissions::from_mode((mode & 0o777).max(0o644));
                let _ = fs::set_permissions(&out, perm);
            }
        }
    }

    let canon_dest = dest_dir.canonicalize().unwrap_or_else(|_| dest_dir.to_path_buf());
    for _pass in 0..4 {
        if deferred_links.is_empty() {
            break;
        }
        let mut remaining = Vec::new();
        let mut progressed = false;
        for (out, target_raw, is_sym) in deferred_links {
            if let Some(par) = out.parent() {
                let _ = fs::create_dir_all(par);
            }
            let src_cand = if is_sym {
                out.parent().unwrap_or(dest_dir).join(&target_raw)
            } else {
                match sanitize_archive_rel(&target_raw) {
                    Some(cr) => dest_dir.join(cr),
                    None => continue,
                }
            };
            let ok_inside = src_cand.canonicalize().ok().filter(|c| c.starts_with(&canon_dest));
            if let Some(resolved_src) = ok_inside {
                if out.symlink_metadata().is_ok() {
                    let _ = fs::remove_file(&out);
                }
                #[cfg(unix)]
                {
                    let link_done = is_sym && std::os::unix::fs::symlink(&target_raw, &out).is_ok();
                    if !link_done {
                        let _ = copy_dir_recursive_fallback(&resolved_src, &out);
                    }
                }
                #[cfg(not(unix))]
                {
                    let _ = copy_dir_recursive_fallback(&resolved_src, &out);
                }
                progressed = true;
            } else {
                remaining.push((out, target_raw, is_sym));
            }
        }
        deferred_links = remaining;
        if !progressed {
            break;
        }
    }
    Ok(())
}

fn extract_tar_plain_archive(tar_path: &Path, dest_dir: &Path, strip_top_dir: bool) -> Result<(), String> {
    let f = fs::File::open(tar_path).map_err(|e| format!("Tar açılamadı: {}", e))?;
    extract_tar_reader(std::io::BufReader::new(f), dest_dir, strip_top_dir)
}

fn extract_tar_gz_archive(gz_path: &Path, dest_dir: &Path) -> Result<(), String> {
    let f = fs::File::open(gz_path).map_err(|e| format!("Tar.gz açılamadı: {}", e))?;
    let gz = GzDecoder::new(std::io::BufReader::new(f));
    extract_tar_reader(gz, dest_dir, false)
}

fn extract_tar_gz_stripped(gz_path: &Path, dest_dir: &Path) -> Result<(), String> {
    let f = fs::File::open(gz_path).map_err(|e| format!("Tar.gz açılamadı: {}", e))?;
    let gz = GzDecoder::new(std::io::BufReader::new(f));
    extract_tar_reader(gz, dest_dir, true)
}

fn extract_tar_zst_archive(zst_path: &Path, dest_dir: &Path) -> Result<(), String> {
    let f = fs::File::open(zst_path).map_err(|e| format!("Tar.zst açılamadı: {}", e))?;
    let dec = ruzstd::StreamingDecoder::new(std::io::BufReader::new(f))
        .map_err(|e| format!("Zstd başlık hatası: {}", e))?;
    extract_tar_reader(dec, dest_dir, false)
}

fn extract_tar_xz_archive(xz_path: &Path, dest_dir: &Path) -> Result<(), String> {
    let tmp_tar = xz_path.with_extension("tar.tmp");
    {
        let f = fs::File::open(xz_path).map_err(|e| format!("Tar.xz açılamadı: {}", e))?;
        let mut br = std::io::BufReader::new(f);
        let out_f = fs::File::create(&tmp_tar).map_err(|e| format!("Geçici tar oluşturulamadı: {}", e))?;
        let mut bw = BufWriter::new(out_f);
        lzma_rs::xz_decompress(&mut br, &mut bw).map_err(|e| format!("XZ açma hatası: {}", e))?;
        bw.flush().map_err(|e| e.to_string())?;
    }
    let res = extract_tar_plain_archive(&tmp_tar, dest_dir, false);
    let _ = fs::remove_file(&tmp_tar);
    res
}

pub fn runtime_arch_profile(arch: &str) -> (&'static str, &'static str, &'static str, &'static str) {
    if arch == "aarch64" {
        (
            "kiwix-tools_linux-aarch64",
            "koboldcpp-linux-arm64",
            "aarch64-unknown-linux-gnu-install_only_stripped.tar.gz",
            "https://download.mozilla.org/?product=firefox-latest-ssl&os=linux64-aarch64&lang=tr",
        )
    } else {
        (
            "kiwix-tools_linux-x86_64-musl-",
            "koboldcpp-linux-x64-nocuda",
            "x86_64-unknown-linux-gnu-install_only_stripped.tar.gz",
            "https://download.mozilla.org/?product=firefox-latest-ssl&os=linux64&lang=tr",
        )
    }
}

async fn resolve_kiwix_tools_urls(client: &reqwest::Client) -> (String, String) {
    let (lin_pat, _, _, _) = runtime_arch_profile(std::env::consts::ARCH);
    let mut lin = if std::env::consts::ARCH == "aarch64" {
        "https://download.kiwix.org/release/kiwix-tools/kiwix-tools_linux-aarch64-3.8.2.tar.gz".to_string()
    } else {
        "https://download.kiwix.org/release/kiwix-tools/kiwix-tools_linux-x86_64-musl-3.8.2.tar.gz".to_string()
    };
    let mut win = "https://download.kiwix.org/release/kiwix-tools/kiwix-tools_win-x86_64-3.8.1.zip".to_string();
    let index_url = "https://download.kiwix.org/release/kiwix-tools/";
    if let Ok(resp) = client.get(index_url).timeout(std::time::Duration::from_secs(15)).send().await {
        if let Ok(html) = resp.text().await {
            let mut best_lin = String::new();
            let mut best_win = String::new();
            for chunk in html.split("href=\"").skip(1) {
                if let Some((fname, _)) = chunk.split_once('"') {
                    if fname.starts_with(lin_pat) && fname.ends_with(".tar.gz") && !fname.contains("sha256") {
                        if fname > best_lin.as_str() { best_lin = fname.to_string(); }
                    } else if fname.starts_with("kiwix-tools_win-x86_64-") && fname.ends_with(".zip") && !fname.contains("sha256") {
                        if fname > best_win.as_str() { best_win = fname.to_string(); }
                    }
                }
            }
            if !best_lin.is_empty() { lin = format!("{}{}", index_url, best_lin); }
            if !best_win.is_empty() { win = format!("{}{}", index_url, best_win); }
        }
    }
    (lin, win)
}

async fn resolve_koboldcpp_urls(client: &reqwest::Client) -> (String, String) {
    let (_, kobold_name, _, _) = runtime_arch_profile(std::env::consts::ARCH);
    let mut lin = format!("https://github.com/LostRuins/koboldcpp/releases/latest/download/{kobold_name}");
    let mut win = "https://github.com/LostRuins/koboldcpp/releases/latest/download/koboldcpp-nocuda.exe".to_string();
    if let Ok(resp) = client
        .get("https://api.github.com/repos/LostRuins/koboldcpp/releases/latest")
        .header("User-Agent", "SiginakApp/2.1")
        .timeout(std::time::Duration::from_secs(12))
        .send()
        .await
    {
        if let Ok(json) = resp.json::<serde_json::Value>().await {
            if let Some(assets) = json["assets"].as_array() {
                for a in assets {
                    let name = a["name"].as_str().unwrap_or("");
                    let dl = a["browser_download_url"].as_str().unwrap_or("");
                    if name == kobold_name && !dl.is_empty() {
                        lin = dl.to_string();
                    } else if name == "koboldcpp-nocuda.exe" && !dl.is_empty() {
                        win = dl.to_string();
                    }
                }
            }
        }
    }
    (lin, win)
}

async fn resolve_python_standalone_linux_url(client: &reqwest::Client) -> String {
    let (_, _, py_suffix, _) = runtime_arch_profile(std::env::consts::ARCH);
    let fallback = format!("https://github.com/astral-sh/python-build-standalone/releases/download/20261201/cpython-3.12.16%2B20261201-{py_suffix}");
    if let Ok(resp) = client
        .get("https://api.github.com/repos/astral-sh/python-build-standalone/releases/latest")
        .header("User-Agent", "SiginakApp/2.1")
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
    {
        if let Ok(json) = resp.json::<serde_json::Value>().await {
            if let Some(assets) = json["assets"].as_array() {
                for a in assets {
                    let name = a["name"].as_str().unwrap_or("");
                    let dl = a["browser_download_url"].as_str().unwrap_or("");
                    if name.contains("cpython-3.12.")
                        && name.ends_with(py_suffix)
                        && !dl.is_empty()
                    {
                        return dl.to_string();
                    }
                }
            }
        }
    }
    fallback
}

async fn resolve_pypi_wheel_url(
    client: &reqwest::Client,
    pkg: &str,
    ver: Option<&str>,
    is_windows: bool,
) -> Result<(String, String), String> {
    let api_url = match ver {
        Some(v) => format!("https://pypi.org/pypi/{}/{}/json", pkg, v),
        None => format!("https://pypi.org/pypi/{}/json", pkg),
    };
    let json: serde_json::Value = client
        .get(&api_url)
        .header("User-Agent", "SiginakApp/2.1")
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("PyPI erişilemedi ({}): {}", pkg, e))?
        .error_for_status()
        .map_err(|e| format!("PyPI HTTP hatası ({}): {}", pkg, e))?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let urls = json["urls"].as_array().ok_or_else(|| format!("PyPI urls yok: {}", pkg))?;
    let mut best: Option<(i32, String, String)> = None;
    for u in urls {
        if u["packagetype"].as_str() != Some("bdist_wheel") {
            continue;
        }
        let fn_name = u["filename"].as_str().unwrap_or("");
        let dl = u["url"].as_str().unwrap_or("");
        if fn_name.is_empty() || dl.is_empty() {
            continue;
        }
        let py_compat = fn_name.contains("cp312-") || fn_name.contains("-abi3-") || fn_name.contains("py3-none-any");
        if !py_compat {
            continue;
        }
        let plat_ok = if is_windows {
            fn_name.contains("win_amd64") || fn_name.ends_with("-none-any.whl")
        } else if cfg!(target_arch = "aarch64") {
            fn_name.ends_with("-none-any.whl")
                || (fn_name.contains("manylinux")
                    && fn_name.contains("aarch64")
                    && !fn_name.contains("musllinux")
                    && !fn_name.contains("macosx"))
        } else {
            fn_name.ends_with("-none-any.whl")
                || (fn_name.contains("manylinux")
                    && fn_name.contains("x86_64")
                    && !fn_name.contains("musllinux")
                    && !fn_name.contains("macosx")
                    && !fn_name.contains("aarch64")
                    && !fn_name.contains("i686"))
        };
        if !plat_ok {
            continue;
        }
        let mut score = 10;
        if fn_name.contains("cp312-") { score += 20; }
        if fn_name.contains("manylinux_2_28") { score += 5; }
        if best.as_ref().map_or(true, |(bs, _, _)| score > *bs) {
            best = Some((score, fn_name.to_string(), dl.to_string()));
        }
    }
    best.map(|(_, fn_name, dl)| (fn_name, dl))
        .ok_or_else(|| format!("Uygun cp312 wheel bulunamadı ({} win={})", pkg, is_windows))
}

async fn resolve_kiwix_desktop_urls(client: &reqwest::Client) -> (String, String) {
    let mut lin = "https://download.kiwix.org/release/kiwix-desktop/kiwix-desktop_x86_64_2.5.1.appimage".to_string();
    let mut win = "https://download.kiwix.org/release/kiwix-desktop/kiwix-desktop_windows_x64_2.5.1.zip".to_string();
    let index_url = "https://download.kiwix.org/release/kiwix-desktop/";
    if let Ok(resp) = client.get(index_url).timeout(std::time::Duration::from_secs(15)).send().await {
        if let Ok(html) = resp.text().await {
            let mut best_lin = String::new();
            let mut best_win = String::new();
            for chunk in html.split("href=\"").skip(1) {
                if let Some((fname, _)) = chunk.split_once('"') {
                    let fl = fname.to_ascii_lowercase();
                    if fl.starts_with("kiwix-desktop_x86_64_") && fl.ends_with(".appimage") && !fl.contains(".md5") {
                        if fname > best_lin.as_str() { best_lin = fname.to_string(); }
                    } else if fl.starts_with("kiwix-desktop_windows_x64_") && fl.ends_with(".zip") && !fl.contains(".md5") {
                        if fname > best_win.as_str() { best_win = fname.to_string(); }
                    }
                }
            }
            if !best_lin.is_empty() { lin = format!("{}{}", index_url, best_lin); }
            if !best_win.is_empty() { win = format!("{}{}", index_url, best_win); }
        }
    }
    (lin, win)
}

async fn resolve_github_latest_json(client: &reqwest::Client, repo: &str) -> Result<serde_json::Value, String> {
    let api_url = format!("https://api.github.com/repos/{}/releases/latest", repo);
    client
        .get(&api_url)
        .header("User-Agent", "SiginakApp/2.1")
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("GitHub API hatası: {}", e))?
        .error_for_status()
        .map_err(|e| format!("GitHub HTTP hatası: {}", e))?
        .json::<serde_json::Value>()
        .await
        .map_err(|e| e.to_string())
}

fn pick_github_asset_from_json(json: &serde_json::Value, include_subs: &[&str], exclude_subs: &[&str], suffix: &str) -> Option<(String, String)> {
    let assets = json["assets"].as_array()?;
    let suf_low = suffix.to_ascii_lowercase();
    for a in assets {
        let name = a["name"].as_str().unwrap_or("");
        let nl = name.to_ascii_lowercase();
        let dl = a["browser_download_url"].as_str().unwrap_or("");
        if dl.is_empty() || !nl.ends_with(&suf_low) {
            continue;
        }
        if include_subs.iter().all(|s| nl.contains(&s.to_ascii_lowercase()))
            && !exclude_subs.iter().any(|s| nl.contains(&s.to_ascii_lowercase()))
        {
            return Some((name.to_string(), dl.to_string()));
        }
    }
    None
}

async fn resolve_github_asset(client: &reqwest::Client, spec: &str, default_ext: &str) -> Result<String, String> {
    let rest = spec.trim_start_matches("github:");
    let (repo, filter) = rest.split_once('|').unwrap_or((rest, default_ext));
    let known_exts = [".tar.zst", ".tar.gz", ".tar.xz", ".appimage", ".zip", ".exe", ".apk", ".deb"];
    let inferred_ext = known_exts
        .iter()
        .find(|e| filter.to_ascii_lowercase().ends_with(*e))
        .copied()
        .unwrap_or_else(|| if filter.starts_with('.') { filter } else { default_ext });
    let json = resolve_github_latest_json(client, repo).await?;
    let assets = json["assets"].as_array().ok_or("Release asset listesi boş")?;
    let mut fallback: Option<String> = None;
    for a in assets {
        let name = a["name"].as_str().unwrap_or("");
        let dl = a["browser_download_url"].as_str().unwrap_or("");
        if name.to_ascii_lowercase().ends_with(&inferred_ext.to_ascii_lowercase()) {
            if name.contains(filter) {
                return Ok(dl.to_string());
            }
            if fallback.is_none() {
                fallback = Some(dl.to_string());
            }
        }
    }
    fallback.ok_or_else(|| format!("{} içinde {} dosyası bulunamadı", repo, inferred_ext))
}

async fn resolve_github_apk(client: &reqwest::Client, spec: &str) -> Result<String, String> {
    resolve_github_asset(client, spec, ".apk").await
}

fn check_argos_pair_installed(usb_root: &Path, code: &str) -> (bool, u64, String) {
    let mdir = usb_root.join("05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/models");
    let en_code_pfx = format!("translate-en_{code}");
    let code_en_pfx = format!("translate-{code}_en");
    let mut en_to: Option<PathBuf> = None;
    let mut to_en: Option<PathBuf> = None;

    if let Ok(rd) = fs::read_dir(&mdir) {
        for ent in rd.flatten() {
            let p = ent.path();
            if !p.is_dir() || !p.join("model/model.bin").is_file() {
                continue;
            }
            let name = ent.file_name().to_string_lossy().to_ascii_lowercase();
            let mut match_en_to = name.starts_with(&en_code_pfx);
            let mut match_to_en = name.starts_with(&code_en_pfx);
            if !match_en_to && !match_to_en {
                if let Ok(raw) = fs::read_to_string(p.join("metadata.json")) {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                        let fc = v["from_code"].as_str().unwrap_or("").to_ascii_lowercase();
                        let tc = v["to_code"].as_str().unwrap_or("").to_ascii_lowercase();
                        if fc == "en" && tc == code {
                            match_en_to = true;
                        } else if fc == code && tc == "en" {
                            match_to_en = true;
                        }
                    }
                }
            }
            if match_en_to && en_to.is_none() {
                en_to = Some(p);
            } else if match_to_en && to_en.is_none() {
                to_en = Some(p);
            }
        }
    }

    let fallback_rel = format!(
        "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/models/translate-en_{code}"
    );
    if let (Some(p1), Some(p2)) = (en_to, to_en) {
        let sz = dir_size(&p1) + dir_size(&p2);
        let rel = p1.strip_prefix(usb_root).unwrap_or(&p1).to_string_lossy().replace('\\', "/");
        (true, sz, rel)
    } else {
        (false, 0, fallback_rel)
    }
}

async fn resolve_argos_urls_for(client: &reqwest::Client, code: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let resp = client
        .get("https://raw.githubusercontent.com/argosopentech/argospm-index/main/index.json")
        .timeout(std::time::Duration::from_secs(18))
        .send()
        .await;
    if let Ok(r) = resp {
        if let Ok(list) = r.json::<Vec<serde_json::Value>>().await {
            for want in [("en", code), (code, "en")] {
                if let Some(item) = list.iter().find(|p| p["from_code"] == want.0 && p["to_code"] == want.1) {
                    if let Some(links) = item["links"].as_array() {
                        if let Some(u) = links.iter().filter_map(|v| v.as_str()).find(|s| s.starts_with("https://")) {
                            out.push(u.to_string());
                        }
                    }
                }
            }
        }
    }
    if out.len() < 2 && code == "tr" {
        out = vec![
            "https://argos-net.com/v1/translate-en_tr-1_5.argosmodel".into(),
            "https://argos-net.com/v1/translate-tr_en-1_5.argosmodel".into(),
        ];
    }
    if out.len() < 2 {
        return Err(format!("{code}↔en Argos paket bağlantıları argospm-index'ten alınamadı (çevrimiçi indeks erişimi gerekir)."));
    }
    Ok(out)
}

fn validate_magic_bytes(rel_path: &str, head: &[u8]) -> Result<(), String> {
    if head.len() < 4 {
        return Err("İndirilen dosya çok küçük veya boş".into());
    }
    let trim = String::from_utf8_lossy(&head[..head.len().min(64)]).to_ascii_lowercase();
    if trim.contains("<!doctype html") || trim.contains("<html") {
        return Err("Sunucu dosya yerine HTML hata sayfası döndürdü".into());
    }
    let lower = rel_path.to_ascii_lowercase();
    if lower.ends_with(".pdf") && &head[..4] != b"%PDF" {
        return Err("Geçersiz PDF dosya başlığı (%PDF değil)".into());
    }
    if (lower.ends_with(".apk") || lower.ends_with(".argosmodel") || lower.ends_with(".zip")) && &head[..2] != b"PK" {
        return Err("Geçersiz ZIP/APK arşivi".into());
    }
    if lower.ends_with(".gguf") && &head[..4] != b"GGUF" {
        return Err("Geçersiz GGUF model dosyası".into());
    }
    if lower.ends_with(".zim") && &head[..3] != b"ZIM" {
        return Err("Geçersiz ZIM arşivi".into());
    }
    if lower.ends_with(".appimage") && &head[..4] != b"\x7fELF" {
        return Err("Geçersiz Linux AppImage ikilisi".into());
    }
    if lower.ends_with(".zst") && &head[..4] != b"\x28\xb5\x2f\xfd" {
        return Err("Geçersiz Zstd arşivi".into());
    }
    if lower.ends_with(".xz") && (head.len() < 6 || &head[..6] != b"\xfd7zXZ\x00") {
        return Err("Geçersiz XZ arşivi".into());
    }
    if lower.ends_with(".exe") && &head[..2] != b"MZ" {
        return Err("Geçersiz Windows EXE başlığı".into());
    }
    Ok(())
}

fn le_u16(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

fn le_u32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

const MAX_ZIP_ENTRY_BYTES: u64 = 512 * 1024 * 1024;
const MAX_ZIP_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;

fn sanitize_zip_rel(raw: &str) -> Option<PathBuf> {
    let norm = raw.replace('\\', "/");
    if norm.is_empty() || norm.contains('\0') || norm.contains("..") {
        return None;
    }
    if norm.as_bytes().get(1) == Some(&b':') || norm.starts_with('/') {
        return None;
    }
    let mut rel = PathBuf::new();
    for comp in Path::new(&norm).components() {
        match comp {
            Component::Normal(p) => {
                if p.to_string_lossy().contains(':') {
                    return None;
                }
                rel.push(p);
            }
            Component::CurDir => {}
            _ => return None,
        }
    }
    if rel.as_os_str().is_empty() { None } else { Some(rel) }
}

/// Pure-Rust ZIP extractor (method 0 Store + method 8 Deflate) with Zip Slip & decompression bomb limits.
fn extract_zip_archive(zip_path: &Path, dest_dir: &Path) -> Result<(), String> {
    let mut f = fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let file_len = f.metadata().map_err(|e| e.to_string())?.len();
    if file_len < 22 {
        return Err("ZIP arşivi bozuk veya eksik".into());
    }
    let tail_len = file_len.min(65_557) as usize;
    f.seek(SeekFrom::Start(file_len - tail_len as u64)).map_err(|e| e.to_string())?;
    let mut tail = vec![0u8; tail_len];
    f.read_exact(&mut tail).map_err(|e| e.to_string())?;

    let mut eocd = None;
    for i in (0..=tail.len() - 22).rev() {
        if &tail[i..i + 4] == b"PK\x05\x06" {
            eocd = Some(i);
            break;
        }
    }
    let eocd_pos = eocd.ok_or("ZIP EOCD kaydı bulunamadı")?;
    let total_entries = le_u16(&tail, eocd_pos + 10) as usize;
    let cd_size = le_u32(&tail, eocd_pos + 12) as usize;
    let cd_offset = le_u32(&tail, eocd_pos + 16) as u64;
    if cd_offset >= file_len || cd_size > 64 * 1024 * 1024 {
        return Err("ZIP merkez dizini geçersiz".into());
    }
    let cd_read_len = (cd_size as u64).min(file_len - cd_offset) as usize;
    f.seek(SeekFrom::Start(cd_offset)).map_err(|e| e.to_string())?;
    let mut cd = vec![0u8; cd_read_len];
    f.read_exact(&mut cd).map_err(|e| e.to_string())?;

    fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    let mut pos = 0usize;
    let mut total_extracted = 0u64;
    for _ in 0..total_entries {
        if pos.checked_add(46).map_or(true, |end| end > cd.len()) || &cd[pos..pos + 4] != b"PK\x01\x02" {
            break;
        }
        let method = le_u16(&cd, pos + 10);
        let comp_size = le_u32(&cd, pos + 20) as u64;
        let name_len = le_u16(&cd, pos + 28) as usize;
        let extra_len = le_u16(&cd, pos + 30) as usize;
        let comm_len = le_u16(&cd, pos + 32) as usize;
        let local_off = le_u32(&cd, pos + 42) as u64;

        let name_end = pos.checked_add(46).and_then(|v| v.checked_add(name_len)).ok_or("ZIP kayıt başlığı bozuk")?;
        let next_pos = name_end.checked_add(extra_len).and_then(|v| v.checked_add(comm_len)).ok_or("ZIP kayıt başlığı bozuk")?;
        if next_pos > cd.len() {
            break;
        }
        let name = String::from_utf8_lossy(&cd[pos + 46..name_end]).to_string();
        pos = next_pos;

        let Some(rel) = sanitize_zip_rel(&name) else {
            continue;
        };
        let out_path = dest_dir.join(rel);
        if name.ends_with('/') || name.ends_with('\\') {
            let _ = fs::create_dir_all(&out_path);
            continue;
        }
        if local_off.checked_add(30).map_or(true, |e| e > file_len) {
            continue;
        }
        f.seek(SeekFrom::Start(local_off)).map_err(|e| e.to_string())?;
        let mut lhdr = [0u8; 30];
        f.read_exact(&mut lhdr).map_err(|e| e.to_string())?;
        if &lhdr[..4] != b"PK\x03\x04" {
            continue;
        }
        let l_name_len = le_u16(&lhdr, 26) as u64;
        let l_extra_len = le_u16(&lhdr, 28) as u64;
        let d_start = local_off.checked_add(30).and_then(|v| v.checked_add(l_name_len)).and_then(|v| v.checked_add(l_extra_len)).ok_or("ZIP offset taşması")?;
        if d_start.checked_add(comp_size).map_or(true, |e| e > file_len) {
            return Err(format!("ZIP bozuk veri boyutu ({})", name));
        }
        if let Some(p) = out_path.parent() {
            let _ = fs::create_dir_all(p);
        }
        f.seek(SeekFrom::Start(d_start)).map_err(|e| e.to_string())?;
        let limited = (&mut f).take(comp_size);
        let mut out_file = fs::File::create(&out_path).map_err(|e| e.to_string())?;
        let copied = match method {
            0 => {
                let mut reader = limited.take(MAX_ZIP_ENTRY_BYTES + 1);
                std::io::copy(&mut reader, &mut out_file).map_err(|e| e.to_string())?
            }
            8 => {
                let dec = DeflateDecoder::new(limited);
                let mut reader = dec.take(MAX_ZIP_ENTRY_BYTES + 1);
                std::io::copy(&mut reader, &mut out_file).map_err(|e| format!("ZIP açma hatası ({}): {}", name, e))?
            }
            m => return Err(format!("Desteklenmeyen ZIP sıkıştırma metodu: {}", m)),
        };
        if copied > MAX_ZIP_ENTRY_BYTES {
            let _ = fs::remove_file(&out_path);
            return Err(format!("ZIP tek dosya sınırı aşıldı: {}", name));
        }
        total_extracted = total_extracted.saturating_add(copied);
        if total_extracted > MAX_ZIP_TOTAL_BYTES {
            let _ = fs::remove_file(&out_path);
            return Err("ZIP toplam çıkarım boyut sınırı aşıldı".into());
        }
    }
    Ok(())
}

const DL_WRITE_BUF: usize = 8 * 1024 * 1024; // 8 MiB single-handle sequential BufWriter eliminates exFAT/NTFS thrashing
const PARALLEL_THRESHOLD: u64 = 4 * 1024 * 1024;
const SMALL_PARALLEL_CHUNK_SIZE: u64 = 2 * 1024 * 1024;
const LARGE_PARALLEL_CHUNK_SIZE: u64 = 4 * 1024 * 1024; // 4 MiB chunks maximize high-BDP throughput
const SINGLE_HOST_STREAMS: usize = 6;
const MULTI_MIRROR_STREAMS: usize = 8;
const MAX_INFLIGHT_WINDOW: u64 = 24; // Friendly concurrency prevents mirror TCP RSTs while keeping queues saturated

struct PreferIpv4Resolver {
    dns_cache: Mutex<HashMap<String, (Instant, Vec<std::net::SocketAddr>)>>,
    v4_failed_hosts: Mutex<HashSet<String>>,
}

impl PreferIpv4Resolver {
    fn new() -> Self {
        Self {
            dns_cache: Mutex::new(HashMap::new()),
            v4_failed_hosts: Mutex::new(HashSet::new()),
        }
    }
}

fn prefer_ipv4_resolver() -> &'static Arc<PreferIpv4Resolver> {
    static RES: OnceLock<Arc<PreferIpv4Resolver>> = OnceLock::new();
    RES.get_or_init(|| Arc::new(PreferIpv4Resolver::new()))
}

fn record_ipv4_connect_failure(host: &str) {
    if !host.is_empty() {
        if let Ok(mut g) = prefer_ipv4_resolver().v4_failed_hosts.lock() {
            g.insert(host.to_ascii_lowercase());
        }
    }
}

impl reqwest::dns::Resolve for PreferIpv4Resolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let resolver = prefer_ipv4_resolver().clone();
        let host = name.as_str().to_string();
        Box::pin(async move {
            let host_low = host.to_ascii_lowercase();
            let allow_v6 = resolver
                .v4_failed_hosts
                .lock()
                .map(|g| g.contains(&host_low))
                .unwrap_or(false);

            if let Ok(ip) = host.parse::<std::net::IpAddr>() {
                return Ok(Box::new(std::iter::once(std::net::SocketAddr::new(ip, 0))) as reqwest::dns::Addrs);
            }

            if !allow_v6 {
                if let Ok(g) = resolver.dns_cache.lock() {
                    if let Some((ts, cached)) = g.get(&host_low) {
                        if ts.elapsed() < Duration::from_secs(120) && !cached.is_empty() {
                            return Ok(Box::new(cached.clone().into_iter()) as reqwest::dns::Addrs);
                        }
                    }
                }
            }

            let addrs: Vec<std::net::SocketAddr> = tokio::net::lookup_host((host.as_str(), 0))
                .await
                .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)?
                .collect();

            let mut v4: Vec<std::net::SocketAddr> = Vec::new();
            let mut v6: Vec<std::net::SocketAddr> = Vec::new();
            for a in addrs {
                if a.is_ipv4() {
                    v4.push(a);
                } else {
                    v6.push(a);
                }
            }

            let ordered: Vec<std::net::SocketAddr> = if !v4.is_empty() && !allow_v6 {
                // Strictly return IPv4 addresses when available so broken/throttled dual-stack IPv6
                // routes (0.02-0.2 MB/s vs 15+ MB/s IPv4) can never win hyper's 300ms Happy Eyeballs race.
                if let Ok(mut g) = resolver.dns_cache.lock() {
                    if g.len() > 256 {
                        g.clear();
                    }
                    g.insert(host_low, (Instant::now(), v4.clone()));
                }
                v4
            } else {
                v4.extend(v6);
                v4
            };
            Ok(Box::new(ordered.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

pub fn build_fast_dl_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent("SIGINAK-PORTAL/2.1")
        .http1_only()
        .dns_resolver(prefer_ipv4_resolver().clone())
        .pool_max_idle_per_host(32)
        .pool_idle_timeout(Duration::from_secs(45))
        .tcp_keepalive(Some(Duration::from_secs(15)))
        .tcp_nodelay(true)
        .connect_timeout(Duration::from_secs(5))
        .build()
        .expect("dl_client")
}

pub fn sort_items_for_fast_queue(items: &mut [CatalogItem]) {
    items.sort_by_key(|it| {
        let tier_prio: u8 = if it.id.starts_with("runtime_")
            || it.id == "tr_argos"
            || it.id == "ocr_tessdata_pack"
            || it.id == "map_tr_web_atlas"
        {
            0
        } else if it.size_mb < 120 {
            1
        } else {
            2
        };
        (tier_prio, it.size_mb, it.id.clone())
    });
}

fn url_host(url: &str) -> String {
    url.split("://")
        .nth(1)
        .unwrap_or("")
        .split('/')
        .next()
        .unwrap_or("")
        .split('@')
        .last()
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn find_mount_for_path(path: &Path) -> Option<(PathBuf, String, bool, u64)> {
    let probe = fs::canonicalize(path)
        .or_else(|_| path.parent().map(fs::canonicalize).transpose().map(|o| o.unwrap_or_else(|| path.to_path_buf())))
        .unwrap_or_else(|_| path.to_path_buf());
    let probe_str = probe.to_string_lossy().to_string();
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let mut best: Option<(usize, PathBuf, String, bool, u64)> = None;
    for d in disks.list() {
        let mp = d.mount_point().to_path_buf();
        let mp_str = mp.to_string_lossy();
        let matches = probe.starts_with(&mp)
            || (probe_str.len() >= mp_str.len() && probe_str.starts_with(mp_str.as_ref()));
        if matches {
            let len = mp_str.len();
            if best.as_ref().map_or(true, |b| len > b.0) {
                best = Some((
                    len,
                    mp,
                    d.file_system().to_string_lossy().to_ascii_lowercase(),
                    d.is_removable(),
                    d.available_space(),
                ));
            }
        }
    }
    best.map(|(_, mp, fs, rem, avail)| (mp, fs, rem, avail))
}

fn is_slow_flash_or_usb(path: &Path) -> bool {
    if let Some((_, fs, rem, _)) = find_mount_for_path(path) {
        return rem || fs.contains("exfat") || fs.contains("vfat") || fs.contains("fat32") || fs == "fat" || fs.contains("msdos");
    }
    false
}

async fn acquire_heavy_download_slot(usb_root: &Path, size_mb: u64) -> Option<tokio::sync::OwnedSemaphorePermit> {
    if size_mb < 100 {
        return None;
    }
    static HEAVY_USB_SEM: OnceLock<Arc<Semaphore>> = OnceLock::new();
    static HEAVY_SSD_SEM: OnceLock<Arc<Semaphore>> = OnceLock::new();
    let sem = if is_slow_flash_or_usb(usb_root) {
        HEAVY_USB_SEM.get_or_init(|| Arc::new(Semaphore::new(1))).clone()
    } else {
        HEAVY_SSD_SEM.get_or_init(|| Arc::new(Semaphore::new(2))).clone()
    };
    sem.acquire_owned().await.ok()
}

/// Returns `(stage_dir, is_host_ssd_staged)` preferring fast local SSD (`/var/tmp` / `%LOCALAPPDATA%`)
/// for compressed archives & SQLite builds when destination is removable USB and host SSD has sufficient space.
fn resolve_fast_stage_dir(usb_root: &Path, tag: &str, min_needed_mb: u64) -> (PathBuf, bool) {
    #[cfg(unix)]
    let host_base = if Path::new("/var/tmp").is_dir() {
        PathBuf::from("/var/tmp/siginak_dl_stage")
    } else {
        std::env::temp_dir().join("siginak_dl_stage")
    };
    #[cfg(not(unix))]
    let host_base = std::env::temp_dir().join("siginak_dl_stage");

    let _ = fs::create_dir_all(&host_base);
    if let (Some((usb_mp, _, _, _)), Some((host_mp, _, host_rem, host_avail))) =
        (find_mount_for_path(usb_root), find_mount_for_path(&host_base))
    {
        let req_bytes = min_needed_mb.saturating_mul(2).saturating_add(1024).saturating_mul(1024 * 1024);
        if host_mp != usb_mp && !host_rem && host_avail >= req_bytes {
            let staged = host_base.join(format!("{}_{}", tag, std::process::id()));
            if fs::create_dir_all(&staged).is_ok() {
                return (staged, true);
            }
        }
    }
    let fb = usb_root.join(format!(".tmp_{tag}"));
    let _ = fs::create_dir_all(&fb);
    (fb, false)
}

fn copy_file_atomic_buffered(src: &Path, dst: &Path) -> Result<(), String> {
    if let Some(par) = dst.parent() {
        let _ = fs::create_dir_all(par);
    }
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    let part = PathBuf::from(format!("{}.part", dst.display()));
    {
        let mut rf = fs::File::open(src).map_err(|e| format!("Geçici dosya açılamadı: {e}"))?;
        let wf = fs::File::create(&part).map_err(|e| format!("Hedef dosya açılamadı: {e}"))?;
        let mut bw = BufWriter::with_capacity(DL_WRITE_BUF, wf);
        let mut buf = vec![0u8; 4 * 1024 * 1024];
        loop {
            let n = rf.read(&mut buf).map_err(|e| format!("Okuma hatası: {e}"))?;
            if n == 0 {
                break;
            }
            bw.write_all(&buf[..n]).map_err(|e| format!("Disk yazma hatası: {e}"))?;
        }
        bw.flush().map_err(|e| format!("Disk flush hatası: {e}"))?;
    }
    if dst.exists() {
        let _ = fs::remove_file(dst);
    }
    fs::rename(&part, dst).map_err(|e| format!("Hedef dosya taşınamadı: {e}"))?;
    let _ = fs::remove_file(src);
    Ok(())
}

#[derive(Clone, Debug)]
struct MirrorHealthEntry {
    ewma_mbps: f64,
    cooldown_until: Option<Instant>,
    fails: u32,
}

fn mirror_health_cache() -> &'static Mutex<HashMap<String, MirrorHealthEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<String, MirrorHealthEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn record_global_mirror_health(host: &str, mbps_opt: Option<f64>, failed: bool, cooldown_secs: u64) {
    if host.is_empty() {
        return;
    }
    if let Ok(mut g) = mirror_health_cache().lock() {
        let ent = g.entry(host.to_string()).or_insert(MirrorHealthEntry {
            ewma_mbps: 2.0,
            cooldown_until: None,
            fails: 0,
        });
        if failed {
            ent.fails = ent.fails.saturating_add(1);
            ent.ewma_mbps = (ent.ewma_mbps * 0.5).max(0.1);
            ent.cooldown_until = Some(Instant::now() + Duration::from_secs(cooldown_secs));
        } else if let Some(mbps) = mbps_opt {
            ent.fails = 0;
            ent.cooldown_until = None;
            ent.ewma_mbps = ent.ewma_mbps * 0.55 + mbps.clamp(0.05, 500.0) * 0.45;
        }
    }
}

fn get_global_mirror_score(host: &str) -> (bool, f64) {
    if let Ok(g) = mirror_health_cache().lock() {
        if let Some(ent) = g.get(host) {
            let cooling = ent.cooldown_until.map_or(false, |until| Instant::now() < until);
            return (cooling, ent.ewma_mbps);
        }
    }
    (false, 2.5)
}

fn is_kiwix_zim_url(url: &str) -> bool {
    let low = url.to_ascii_lowercase();
    low.ends_with(".zim")
        && (low.contains("://download.kiwix.org/")
            || low.contains("://lb.download.kiwix.org/")
            || low.contains("://mirror.download.kiwix.org/")
            || low.contains("/kiwix/zim/"))
}

fn canonical_kiwix_zim_url(url: &str) -> Option<String> {
    url.find("/zim/").map(|idx| format!("https://download.kiwix.org{}", &url[idx..]))
}

pub fn extract_urls_from_meta4(xml: &str, expect_suffix: &str) -> Vec<String> {
    let mut out = Vec::new();
    let scan = xml.find("<file ").map(|i| &xml[i..]).unwrap_or("");
    let mut rest = scan;
    while let Some(pos) = rest.find("<url") {
        let after = &rest[pos..];
        let Some(gt) = after.find('>') else { break };
        let val_start = &after[gt + 1..];
        let Some(end) = val_start.find("</url>") else { break };
        let cand = val_start[..end].trim();
        if cand.starts_with("https://")
            && (expect_suffix.is_empty() || cand.ends_with(expect_suffix))
            && !out.iter().any(|x| x == cand)
        {
            out.push(cand.to_string());
        }
        rest = &val_start[end + 6..];
    }
    out
}

pub fn extract_urls_from_torrent_bytes(raw: &[u8], expect_suffix: &str) -> Vec<String> {
    let mut out = Vec::new();
    // 1) Preferred: structured bencode parse (extracts url-list cleanly without scanning SHA-1 pieces)
    if let Ok(meta) = crate::torrent::parse_torrent_bytes(raw) {
        for cand in meta.webseeds {
            let clean = !cand.chars().any(|c| c.is_control() || c.is_whitespace() || c == '"' || c == '<' || c == '>');
            if clean
                && cand.starts_with("https://")
                && (expect_suffix.is_empty() || cand.ends_with(expect_suffix))
                && !cand.contains(".torrent")
                && !cand.contains(".meta4")
                && !out.iter().any(|x| x == &cand)
            {
                out.push(cand);
            }
        }
    }
    // 2) Defensive ASCII fallback with UTF-8 char-boundary safety for malformed .torrent blobs
    let text = String::from_utf8_lossy(raw);
    let mut rest = text.as_ref();
    while let Some(pos) = rest.find("https://") {
        let after = &rest[pos..];
        let mut limit = after.len().min(1024);
        while limit > 0 && !after.is_char_boundary(limit) {
            limit -= 1;
        }
        if let Some(zpos) = after[..limit].find(".zim") {
            let cand = &after[..zpos + 4];
            let clean = !cand.chars().any(|c| c.is_control() || c.is_whitespace() || c == '"' || c == '<' || c == '>');
            if clean
                && (expect_suffix.is_empty() || cand.ends_with(expect_suffix))
                && !cand.contains(".torrent")
                && !cand.contains(".meta4")
                && !out.iter().any(|x| x == cand)
            {
                out.push(cand.to_string());
            }
            rest = &after[zpos + 4..];
        } else {
            rest = &after[8..];
        }
    }
    out
}

pub fn expand_kiwix_known_mirrors(canonical_url: &str) -> Vec<String> {
    let Some(idx) = canonical_url.find("/zim/") else {
        return Vec::new();
    };
    let zim_tail = &canonical_url[idx..];
    [
        "https://lb.download.kiwix.org",
        "https://ftp.fau.de/kiwix",
        "https://mirrors.dotsrc.org/kiwix",
        "https://ftpmirror.your.org/pub/kiwix",
        "https://mirror-sites-fr.mblibrary.info/mirror-sites/download.kiwix.org",
        "https://mirror-sites-ca.mblibrary.info/mirror-sites/download.kiwix.org",
        "https://mirror.accum.se/mirror/kiwix.org",
        "https://ftp.nluug.nl/pub/kiwix",
        "https://ny.mirror.driftle.ss/kiwix",
        "https://mirror-sites-in.mblibrary.info/mirror-sites/download.kiwix.org",
    ]
    .iter()
    .map(|base| format!("{base}{zim_tail}"))
    .collect()
}

#[derive(Clone, Debug)]
struct MirrorSeed {
    url: String,
    host: String,
    mbps: f64,
}

async fn probe_single_mirror_speed(
    client: &reqwest::Client,
    url: String,
    validate_as: String,
) -> Option<(u64, MirrorSeed)> {
    let t0 = Instant::now();
    let host = url_host(&url);
    let resp = tokio::time::timeout(
        Duration::from_secs(7),
        client
            .get(&url)
            .header(reqwest::header::RANGE, "bytes=0-2097151")
            .send(),
    )
    .await
    .ok()?
    .ok()?;
    if resp.status() != reqwest::StatusCode::PARTIAL_CONTENT {
        return None;
    }
    let final_url = resp.url().to_string();
    let final_host = url_host(&final_url);
    let cr = resp
        .headers()
        .get(reqwest::header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())?;
    let total_len = cr.rsplit('/').next()?.trim().parse::<u64>().ok()?;
    if total_len < PARALLEL_THRESHOLD {
        return None;
    }
    let mut head = Vec::with_capacity(64);
    let mut got = 0usize;
    let mut first_byte_at: Option<Instant> = None;
    let mut stream = resp.bytes_stream();
    let deadline = Instant::now() + Duration::from_millis(5500);
    while let Some(nxt) = tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), stream.next())
        .await
        .ok()
        .flatten()
    {
        if let Ok(b) = nxt {
            if first_byte_at.is_none() && !b.is_empty() {
                first_byte_at = Some(Instant::now());
            }
            if head.len() < 64 {
                let take = (64 - head.len()).min(b.len());
                head.extend_from_slice(&b[..take]);
            }
            got += b.len();
        } else {
            break;
        }
    }
    if got < 65_536 && (total_len as usize) >= 65_536 {
        record_global_mirror_health(&host, None, true, 30);
        return None;
    }
    if validate_magic_bytes(&validate_as, &head[..head.len().min(64)]).is_err() {
        record_global_mirror_health(&host, None, true, 60);
        return None;
    }
    let total_dt = t0.elapsed().as_secs_f64().max(0.05);
    let xfer_dt = first_byte_at.map(|t| t.elapsed().as_secs_f64()).unwrap_or(total_dt).max(0.04);
    let mib = got as f64 / 1_048_576.0;
    let mbps = (mib / xfer_dt) * 0.75 + (mib / total_dt) * 0.25;
    record_global_mirror_health(&final_host, Some(mbps), false, 0);
    Some((total_len, MirrorSeed { url: final_url, host: final_host, mbps }))
}

async fn discover_and_rank_mirrors(
    client: &reqwest::Client,
    url: &str,
    validate_as: &str,
    cancels: &CancelFlags,
    task_id: &str,
) -> Option<(u64, Vec<MirrorSeed>)> {
    if cancels.read().await.contains(task_id) || !is_kiwix_zim_url(url) {
        return None;
    }
    let canonical = canonical_kiwix_zim_url(url).unwrap_or_else(|| url.to_string());
    let expect_fname = canonical.rsplit('/').next().unwrap_or("");
    let meta4_url = format!("{canonical}.meta4");
    let torrent_url = format!("{canonical}.torrent");

    let (m4_res, tor_res) = tokio::join!(
        tokio::time::timeout(Duration::from_secs(4), async {
            client.get(&meta4_url).send().await.ok()?.text().await.ok()
        }),
        tokio::time::timeout(Duration::from_secs(4), async {
            client.get(&torrent_url).send().await.ok()?.bytes().await.ok()
        }),
    );

    let mut cands: Vec<String> = Vec::new();
    if let Ok(Some(tor)) = tor_res {
        for u in extract_urls_from_torrent_bytes(&tor, expect_fname) {
            if !cands.iter().any(|x| x == &u) {
                cands.push(u);
            }
        }
    }
    if let Ok(Some(xml)) = m4_res {
        for u in extract_urls_from_meta4(&xml, expect_fname) {
            if !cands.iter().any(|x| x == &u) {
                cands.push(u);
            }
        }
    }
    for u in expand_kiwix_known_mirrors(&canonical) {
        if !cands.iter().any(|x| x == &u) {
            cands.push(u);
        }
    }
    for extra in [&canonical, url] {
        if extra.starts_with("https://") && !cands.iter().any(|x| x == extra) {
            cands.push(extra.to_string());
        }
    }
    if cands.is_empty() {
        return None;
    }

    // Prioritize mirrors using global EWMA score before racing top 14 candidates concurrently
    cands.sort_by(|a, b| {
        let (ca, sa) = get_global_mirror_score(&url_host(a));
        let (cb, sb) = get_global_mirror_score(&url_host(b));
        ca.cmp(&cb)
            .then_with(|| sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal))
    });
    cands.truncate(14);

    let probed: Vec<(u64, MirrorSeed)> = stream::iter(cands.clone())
        .map(|cand| {
            let c = client.clone();
            let v = validate_as.to_string();
            async move { probe_single_mirror_speed(&c, cand, v).await }
        })
        .buffer_unordered(6)
        .filter_map(|x| async move { x })
        .collect()
        .await;

    if probed.is_empty() {
        return None;
    }

    // Pick majority total_len so mismatched/stale mirrors are safely excluded
    let mut len_counts: HashMap<u64, usize> = HashMap::new();
    for (len, _) in &probed {
        *len_counts.entry(*len).or_insert(0) += 1;
    }
    let agreed_len = len_counts
        .into_iter()
        .max_by_key(|(_, cnt)| *cnt)
        .map(|(len, _)| len)?;

    let mut seen_hosts: HashSet<String> = HashSet::new();
    let mut seeds: Vec<MirrorSeed> = probed
        .into_iter()
        .filter(|(len, _)| *len == agreed_len)
        .map(|(_, s)| s)
        .collect();
    seeds.sort_by(|a, b| b.mbps.partial_cmp(&a.mbps).unwrap_or(std::cmp::Ordering::Equal));
    seeds.retain(|s| seen_hosts.insert(s.host.clone()));
    if seeds.is_empty() {
        return None;
    }

    // Keep up to 7 verified working mirrors >= 0.12 MB/s (or top 4) so multi-socket mirrors contribute cleanly
    let keep_n = seeds
        .iter()
        .enumerate()
        .take_while(|(idx, s)| *idx < 4 || (*idx < 7 && s.mbps >= 0.12))
        .count()
        .max(1);
    seeds.truncate(keep_n);
    // Append additional unprobed alternate mirrors at low weight so if a primary mirror fails mid-file, workers can still pivot
    for cand in cands {
        if seeds.len() >= 8 {
            break;
        }
        let h = url_host(&cand);
        if seen_hosts.insert(h.clone()) {
            seeds.push(MirrorSeed {
                url: cand,
                host: h,
                mbps: 0.5,
            });
        }
    }
    Some((agreed_len, seeds))
}

async fn probe_range_support(client: &reqwest::Client, url: &str) -> Option<(u64, String)> {
    if let Ok(r) = tokio::time::timeout(Duration::from_secs(7), client.head(url).send()).await {
        if let Ok(r) = r {
            if r.status().is_success() {
                let final_url = r.url().to_string();
                let accept_ranges = r
                    .headers()
                    .get(reqwest::header::ACCEPT_RANGES)
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.to_ascii_lowercase().contains("bytes"))
                    .unwrap_or(false);
                let len = r.content_length().unwrap_or(0);
                if accept_ranges && len >= PARALLEL_THRESHOLD {
                    return Some((len, final_url));
                }
            }
        }
    }
    // Many CDNs strip HEAD headers or use redirects; fallback to a 1-byte GET Range probe and drain it for socket reuse.
    if let Ok(Ok(r)) = tokio::time::timeout(
        Duration::from_secs(8),
        client.get(url).header(reqwest::header::RANGE, "bytes=0-0").send(),
    )
    .await
    {
        if r.status() == reqwest::StatusCode::PARTIAL_CONTENT {
            let final_url = r.url().to_string();
            let len_opt = r
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(|cr| cr.rsplit('/').next())
                .and_then(|s| s.trim().parse::<u64>().ok());
            let _ = tokio::time::timeout(Duration::from_secs(2), r.bytes()).await;
            if let Some(len) = len_opt {
                if len >= PARALLEL_THRESHOLD {
                    return Some((len, final_url));
                }
            }
        }
    }
    None
}

#[derive(Clone, Debug)]
struct MirrorSlot {
    url: String,
    host: String,
    ewma_mbps: f64,
    active: usize,
    fails: u32,
    cooldown_until: Option<Instant>,
}

struct MirrorPool {
    slots: std::sync::Mutex<Vec<MirrorSlot>>,
}

impl MirrorPool {
    fn new(seeds: Vec<MirrorSeed>) -> Self {
        let slots = seeds
            .into_iter()
            .map(|s| MirrorSlot {
                url: s.url,
                host: s.host,
                ewma_mbps: s.mbps.max(0.5),
                active: 0,
                fails: 0,
                cooldown_until: None,
            })
            .collect();
        Self {
            slots: std::sync::Mutex::new(slots),
        }
    }

    fn pick(&self, avoid_host: Option<&str>) -> (usize, String, String) {
        let mut guard = self.slots.lock().unwrap();
        let now = Instant::now();
        let multi = guard.len() > 1;
        let mut best_idx = 0usize;
        let mut best_score = f64::NEG_INFINITY;

        for pass in 0..3 {
            let mut found = false;
            for (idx, sl) in guard.iter().enumerate() {
                let cooling = sl.cooldown_until.map_or(false, |u| now < u);
                if pass == 0 && (cooling || sl.active >= 5 || avoid_host == Some(sl.host.as_str())) {
                    continue;
                }
                if pass == 1 && (cooling || avoid_host == Some(sl.host.as_str())) {
                    continue;
                }
                let score = sl.ewma_mbps.max(0.2) / ((sl.active as f64 + 1.0).powf(0.85));
                if !found || score > best_score {
                    best_score = score;
                    best_idx = idx;
                    found = true;
                }
            }
            if found {
                break;
            }
            if !multi {
                break;
            }
        }
        guard[best_idx].active += 1;
        (best_idx, guard[best_idx].url.clone(), guard[best_idx].host.clone())
    }

    fn report_success(&self, idx: usize, bytes: usize, elapsed_secs: f64) {
        let host_opt = if let Ok(mut g) = self.slots.lock() {
            if let Some(sl) = g.get_mut(idx) {
                sl.active = sl.active.saturating_sub(1);
                sl.fails = 0;
                sl.cooldown_until = None;
                let mbps = (bytes as f64 / 1_048_576.0) / elapsed_secs.max(0.02);
                sl.ewma_mbps = sl.ewma_mbps * 0.65 + mbps.clamp(0.1, 500.0) * 0.35;
                Some((sl.host.clone(), mbps))
            } else {
                None
            }
        } else {
            None
        };
        if let Some((h, mbps)) = host_opt {
            record_global_mirror_health(&h, Some(mbps), false, 0);
        }
    }

    fn report_slow_or_fail(&self, idx: usize, severe: bool) {
        let host_opt = if let Ok(mut g) = self.slots.lock() {
            let multi = g.len() > 1;
            if let Some(sl) = g.get_mut(idx) {
                sl.active = sl.active.saturating_sub(1);
                sl.fails = sl.fails.saturating_add(1);
                sl.ewma_mbps = (sl.ewma_mbps * 0.45).max(0.1);
                if multi {
                    let secs = if severe { 35 } else { 15 };
                    sl.cooldown_until = Some(Instant::now() + Duration::from_secs(secs));
                }
                Some(sl.host.clone())
            } else {
                None
            }
        } else {
            None
        };
        if let Some(h) = host_opt {
            record_global_mirror_health(&h, None, true, if severe { 35 } else { 15 });
        }
    }

    fn fastest_other_mbps(&self, exclude_idx: usize) -> f64 {
        let Ok(g) = self.slots.lock() else { return 0.0; };
        let now = Instant::now();
        g.iter()
            .enumerate()
            .filter(|(i, sl)| *i != exclude_idx && sl.cooldown_until.map_or(true, |u| now >= u))
            .map(|(_, sl)| sl.ewma_mbps)
            .fold(0.0f64, f64::max)
    }

    fn update_slot_url(&self, idx: usize, new_url: String) {
        if let Ok(mut g) = self.slots.lock() {
            if let Some(sl) = g.get_mut(idx) {
                sl.host = url_host(&new_url);
                sl.url = new_url;
            }
        }
    }

    fn describe_active(&self, workers: usize) -> String {
        let Ok(g) = self.slots.lock() else {
            return format!("⚡ {}x akış", workers);
        };
        let now = Instant::now();
        let healthy: Vec<&MirrorSlot> = g
            .iter()
            .filter(|s| s.cooldown_until.map_or(true, |u| now >= u))
            .collect();
        let show = if healthy.is_empty() { g.iter().collect::<Vec<_>>() } else { healthy };
        if g.len() > 1 {
            let names: Vec<String> = show
                .iter()
                .take(3)
                .map(|s| s.host.strip_prefix("www.").unwrap_or(&s.host).to_string())
                .collect();
            format!("⚡ {}x akış • {} yansı ({})", workers, show.len(), names.join(", "))
        } else if let Some(first) = g.first() {
            format!("⚡ {}x akış ({})", workers, first.host)
        } else {
            format!("⚡ {}x akış", workers)
        }
    }
}

#[derive(Clone)]
struct InFlightInfo {
    started_at: Instant,
    last_host: String,
    hedges: u8,
}

async fn download_parallel_range(
    client: &reqwest::Client,
    task_id: &str,
    orig_url: &str,
    mirrors: Vec<MirrorSeed>,
    part: &Path,
    meta_path: &Path,
    total_len: u64,
    base_offset: u64,
    downloads: &DownloadMap,
    cancels: &CancelFlags,
    validate_as: &str,
) -> Result<(u64, Option<String>), String> {
    if meta_path.is_file() {
        let _ = fs::remove_file(meta_path);
        let _ = fs::remove_file(part);
    }

    let mut resume_offset = 0u64;
    if part.is_file() {
        let existing_len = fs::metadata(part).map(|m| m.len()).unwrap_or(0);
        if existing_len >= total_len {
            if existing_len == total_len {
                return Ok((total_len, None));
            }
            let _ = fs::remove_file(part);
        } else if existing_len > 0 {
            let mut head = [0u8; 64];
            let valid_head = fs::File::open(part)
                .and_then(|mut f| f.read(&mut head))
                .ok()
                .map(|n| n >= 16 && validate_magic_bytes(validate_as, &head[..n]).is_ok())
                .unwrap_or(false);
            if valid_head {
                resume_offset = existing_len;
            } else {
                let _ = fs::remove_file(part);
            }
        }
    }

    let remaining = total_len.saturating_sub(resume_offset);
    if remaining == 0 {
        return Ok((total_len, None));
    }

    let chunk_size = if remaining >= 64 * 1024 * 1024 {
        LARGE_PARALLEL_CHUNK_SIZE
    } else {
        SMALL_PARALLEL_CHUNK_SIZE
    };
    let total_chunks = (remaining + chunk_size - 1) / chunk_size;
    let committed_bytes = Arc::new(AtomicU64::new(resume_offset));
    let buffered_bytes = Arc::new(AtomicU64::new(0));
    let inflight_bytes = Arc::new(AtomicU64::new(0));
    let wire_bytes = Arc::new(AtomicU64::new(0));
    let next_assign = Arc::new(AtomicU64::new(0));
    let next_write = Arc::new(AtomicU64::new(0));
    let win_notify = Arc::new(Notify::new());
    let abort = Arc::new(AtomicBool::new(false));
    let paused = Arc::new(AtomicBool::new(false));
    let first_err = Arc::new(tokio::sync::Mutex::new(None::<String>));
    let in_flight: Arc<std::sync::Mutex<HashMap<u64, InFlightInfo>>> =
        Arc::new(std::sync::Mutex::new(HashMap::new()));

    let multi_mirror = mirrors.len() > 1;
    let workers = if multi_mirror {
        MULTI_MIRROR_STREAMS
    } else {
        SINGLE_HOST_STREAMS
    }
    .min(total_chunks as usize)
    .max(1);
    let pool = Arc::new(MirrorPool::new(mirrors));

    let (tx, mut rx) = mpsc::channel::<(u64, Vec<u8>)>(40);
    let part_writer = part.to_path_buf();
    let nw_writer = next_write.clone();
    let win_writer = win_notify.clone();
    let committed_w = committed_bytes.clone();
    let buffered_w = buffered_bytes.clone();
    let abort_w_hdl = abort.clone();
    let in_flight_w = in_flight.clone();
    let val_writer = validate_as.to_string();
    let fresh_hash = resume_offset == 0;

    // Single persistent buffered sequential file writer: keeps 1 OS handle open 0 -> EOF,
    // deduplicates hedged chunk wins cleanly, and eliminates exFAT/NTFS ValidDataLength thrashing.
    let writer_handle = tokio::task::spawn_blocking(move || -> Result<(u64, Option<String>), String> {
        let f = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(resume_offset > 0)
            .truncate(resume_offset == 0)
            .open(&part_writer)
            .map_err(|e| format!("Dosya açılamadı: {}", e))?;
        let mut bw = BufWriter::with_capacity(DL_WRITE_BUF, f);
        let mut pending: BTreeMap<u64, Vec<u8>> = BTreeMap::new();
        let mut expected_idx = 0u64;
        let mut written_bytes = resume_offset;
        let mut hasher = if fresh_hash { Some(Sha256::new()) } else { None };
        let mut checked_head = resume_offset > 0;

        while let Some((idx, buf)) = rx.blocking_recv() {
            if idx < expected_idx || pending.contains_key(&idx) {
                continue;
            }
            let blen = buf.len() as u64;
            pending.insert(idx, buf);
            buffered_w.fetch_add(blen, Ordering::Relaxed);
            while let Some(chunk) = pending.remove(&expected_idx) {
                let clen = chunk.len() as u64;
                buffered_w.fetch_sub(clen, Ordering::Relaxed);
                if !checked_head && chunk.len() >= 4 {
                    checked_head = true;
                    if let Err(e) = validate_magic_bytes(&val_writer, &chunk[..chunk.len().min(64)]) {
                        abort_w_hdl.store(true, Ordering::SeqCst);
                        return Err(e);
                    }
                }
                if let Some(ref mut h) = hasher {
                    h.update(&chunk);
                }
                if let Err(e) = bw.write_all(&chunk) {
                    abort_w_hdl.store(true, Ordering::SeqCst);
                    return Err(format!("Disk yazma hatası: {}", e));
                }
                written_bytes += clen;
                committed_w.store(written_bytes, Ordering::Release);
                if let Ok(mut inf) = in_flight_w.lock() {
                    inf.remove(&expected_idx);
                }
                expected_idx += 1;
                nw_writer.store(expected_idx, Ordering::Release);
                win_writer.notify_waiters();
            }
        }
        bw.flush().map_err(|e| format!("Disk flush hatası: {}", e))?;
        if written_bytes != total_len {
            return Err(format!("Parça indirmesi eksik kaldı ({} / {})", written_bytes, total_len));
        }
        let sha_opt = hasher.map(|h| hex::encode(h.finalize()));
        Ok((written_bytes, sha_opt))
    });

    let comm_mon = committed_bytes.clone();
    let buff_mon = buffered_bytes.clone();
    let infl_mon = inflight_bytes.clone();
    let wire_mon = wire_bytes.clone();
    let abort_mon = abort.clone();
    let paused_mon = paused.clone();
    let cancels_mon = cancels.clone();
    let downloads_mon = downloads.clone();
    let win_mon = win_notify.clone();
    let pool_mon = pool.clone();
    let tid_mon = task_id.to_string();

    let mon_handle = tokio::spawn(async move {
        let mut ring: VecDeque<(Instant, u64)> = VecDeque::with_capacity(16);
        let t_start = Instant::now();
        ring.push_back((t_start, 0));
        let mut max_seen = resume_offset;
        while !abort_mon.load(Ordering::Relaxed) {
            tokio::time::sleep(Duration::from_millis(250)).await;
            if cancels_mon.read().await.contains(&tid_mon) {
                paused_mon.store(true, Ordering::SeqCst);
                abort_mon.store(true, Ordering::SeqCst);
                win_mon.notify_waiters();
                break;
            }
            let now = Instant::now();
            let w_tot = wire_mon.load(Ordering::Relaxed);
            ring.push_back((now, w_tot));
            while ring.len() > 2 && now.duration_since(ring.front().unwrap().0) > Duration::from_secs(3) {
                ring.pop_front();
            }
            let (old_t, old_b) = ring.front().copied().unwrap_or((t_start, 0));
            let dt = now.duration_since(old_t).as_secs_f64().max(0.2);
            let mbps = (w_tot.saturating_sub(old_b) as f64 / 1_048_576.0) / dt;
            let raw_prog = (comm_mon.load(Ordering::Relaxed)
                + buff_mon.load(Ordering::Relaxed)
                + infl_mon.load(Ordering::Relaxed))
            .min(total_len);
            if raw_prog > max_seen {
                max_seen = raw_prog;
            }
            let note = pool_mon.describe_active(workers);
            let mut map = downloads_mon.write().await;
            if let Some(t) = map.get_mut(&tid_mon) {
                t.downloaded_bytes = base_offset + max_seen;
                t.total_bytes = base_offset + total_len;
                t.speed_mbps = (mbps * 100.0).round() / 100.0;
                t.mirror_note = Some(note);
            }
        }
    });

    let mut handles = Vec::with_capacity(workers);
    let max_attempts: u8 = if multi_mirror { 6 } else { 4 };
    let hdr_timeout = Duration::from_secs(if multi_mirror { 7 } else { 12 });
    let read_timeout = Duration::from_millis(if multi_mirror { 4500 } else { 7500 });

    for _ in 0..workers {
        let client_w = client.clone();
        let orig_u = orig_url.to_string();
        let infl_w = inflight_bytes.clone();
        let wire_w = wire_bytes.clone();
        let next_assign_w = next_assign.clone();
        let next_write_w = next_write.clone();
        let win_w = win_notify.clone();
        let abort_w = abort.clone();
        let err_w = first_err.clone();
        let tx_w = tx.clone();
        let val_as = validate_as.to_string();
        let pool_w = pool.clone();
        let in_fl_w = in_flight.clone();

        handles.push(tokio::spawn(async move {
            'outer: loop {
                if abort_w.load(Ordering::Relaxed) {
                    break;
                }
                let nw = next_write_w.load(Ordering::Acquire);
                if nw >= total_chunks {
                    break;
                }

                let mut is_hedge = false;
                let mut avoid_host: Option<String> = None;
                let my_idx = match next_assign_w.try_update(Ordering::AcqRel, Ordering::Acquire, |cur| {
                    if cur >= total_chunks || cur >= nw + MAX_INFLIGHT_WINDOW {
                        None
                    } else {
                        Some(cur + 1)
                    }
                }) {
                    Ok(idx) => {
                        if let Ok(mut inf) = in_fl_w.lock() {
                            inf.insert(
                                idx,
                                InFlightInfo {
                                    started_at: Instant::now(),
                                    last_host: String::new(),
                                    hedges: 0,
                                },
                            );
                        }
                        idx
                    }
                    Err(cur) => {
                        // Look for any slow/straggler head-of-line chunk to hedge speculatively
                        let now = Instant::now();
                        let hedge_cand = if let Ok(mut inf) = in_fl_w.lock() {
                            let limit = (nw + 4).min(total_chunks);
                            let mut found = None;
                            for cand_idx in nw..limit {
                                if let Some(entry) = inf.get_mut(&cand_idx) {
                                    let thresh = if entry.hedges == 0 {
                                        Duration::from_millis(2400)
                                    } else {
                                        Duration::from_millis(4800)
                                    };
                                    if entry.hedges < 2 && now.duration_since(entry.started_at) >= thresh {
                                        entry.hedges += 1;
                                        entry.started_at = now;
                                        let h = if entry.last_host.is_empty() {
                                            None
                                        } else {
                                            Some(entry.last_host.clone())
                                        };
                                        found = Some((cand_idx, h));
                                        break;
                                    }
                                }
                            }
                            found
                        } else {
                            None
                        };
                        if let Some((h_idx, av)) = hedge_cand {
                            is_hedge = true;
                            avoid_host = av;
                            h_idx
                        } else if cur >= total_chunks && next_write_w.load(Ordering::Acquire) >= total_chunks {
                            break;
                        } else {
                            tokio::select! {
                                _ = win_w.notified() => {},
                                _ = tokio::time::sleep(Duration::from_millis(120)) => {},
                            }
                            continue;
                        }
                    }
                };

                let c_start = resume_offset + my_idx * chunk_size;
                let c_end = (c_start + chunk_size - 1).min(total_len - 1);
                let expect_len = (c_end - c_start + 1) as usize;
                let mut attempt = 0u8;
                let chunk_ok: Vec<u8>;

                'retry: loop {
                    if abort_w.load(Ordering::Relaxed) {
                        return;
                    }
                    if next_write_w.load(Ordering::Acquire) > my_idx {
                        continue 'outer;
                    }
                    let (m_idx, m_url, m_host) = pool_w.pick(avoid_host.as_deref());
                    if let Ok(mut inf) = in_fl_w.lock() {
                        if let Some(entry) = inf.get_mut(&my_idx) {
                            entry.last_host = m_host.clone();
                        }
                    }
                    let req_t0 = Instant::now();
                    let req_fut = client_w
                        .get(&m_url)
                        .header(reqwest::header::RANGE, format!("bytes={}-{}", c_start, c_end))
                        .send();
                    let resp = match tokio::time::timeout(hdr_timeout, req_fut).await {
                        Ok(Ok(r)) if r.status() == reqwest::StatusCode::PARTIAL_CONTENT || r.status().is_success() => r,
                        Ok(Ok(r)) => {
                            if (r.status() == reqwest::StatusCode::FORBIDDEN || r.status() == reqwest::StatusCode::GONE)
                                && m_url != orig_u
                                && !multi_mirror
                            {
                                pool_w.update_slot_url(m_idx, orig_u.clone());
                            }
                            let severe = r.status().as_u16() == 403 || r.status().as_u16() == 429 || r.status().is_server_error();
                            pool_w.report_slow_or_fail(m_idx, severe);
                            avoid_host = Some(m_host);
                            if attempt < max_attempts && (severe || multi_mirror) {
                                attempt += 1;
                                tokio::time::sleep(Duration::from_millis(200)).await;
                                continue 'retry;
                            }
                            *err_w.lock().await = Some(format!("HTTP {} (parça {})", r.status(), my_idx));
                            abort_w.store(true, Ordering::SeqCst);
                            win_w.notify_waiters();
                            return;
                        }
                        Ok(Err(e)) => {
                            if e.is_connect() {
                                record_ipv4_connect_failure(&m_host);
                            }
                            if !multi_mirror && m_url != orig_u {
                                pool_w.update_slot_url(m_idx, orig_u.clone());
                            }
                            pool_w.report_slow_or_fail(m_idx, true);
                            avoid_host = Some(m_host);
                            if attempt < max_attempts {
                                attempt += 1;
                                tokio::time::sleep(Duration::from_millis(200)).await;
                                continue 'retry;
                            }
                            *err_w.lock().await = Some(format!("Akış hatası: {}", e));
                            abort_w.store(true, Ordering::SeqCst);
                            win_w.notify_waiters();
                            return;
                        }
                        Err(_) => {
                            if !multi_mirror && m_url != orig_u {
                                pool_w.update_slot_url(m_idx, orig_u.clone());
                            }
                            pool_w.report_slow_or_fail(m_idx, true);
                            avoid_host = Some(m_host);
                            if attempt < max_attempts {
                                attempt += 1;
                                continue 'retry;
                            }
                            *err_w.lock().await = Some("Bağlantı zaman aşımı".into());
                            abort_w.store(true, Ordering::SeqCst);
                            win_w.notify_waiters();
                            return;
                        }
                    };

                    let mut stream = resp.bytes_stream();
                    let mut buf = Vec::with_capacity(expect_len);
                    let mut chunk_added = 0u64;
                    let mut failed = false;

                    loop {
                        let nxt = match tokio::time::timeout(read_timeout, stream.next()).await {
                            Ok(opt) => opt,
                            Err(_) => {
                                failed = true;
                                break;
                            }
                        };
                        let Some(res_bytes) = nxt else { break };
                        if abort_w.load(Ordering::Relaxed) {
                            if !is_hedge {
                                infl_w.fetch_sub(chunk_added, Ordering::Relaxed);
                            }
                            pool_w.report_slow_or_fail(m_idx, false);
                            return;
                        }
                        if next_write_w.load(Ordering::Acquire) > my_idx {
                            if !is_hedge {
                                infl_w.fetch_sub(chunk_added, Ordering::Relaxed);
                            }
                            pool_w.report_slow_or_fail(m_idx, false);
                            continue 'outer;
                        }
                        match res_bytes {
                            Ok(bytes) => {
                                let rem = expect_len.saturating_sub(buf.len());
                                let take = &bytes[..bytes.len().min(rem)];
                                if take.is_empty() {
                                    break;
                                }
                                buf.extend_from_slice(take);
                                let tlen = take.len() as u64;
                                chunk_added += tlen;
                                wire_w.fetch_add(tlen, Ordering::Relaxed);
                                if !is_hedge {
                                    infl_w.fetch_add(tlen, Ordering::Relaxed);
                                }
                                if c_start == 0 && buf.len() >= 16 && buf.len() - take.len() < 16 {
                                    if let Err(e) = validate_magic_bytes(&val_as, &buf[..buf.len().min(64)]) {
                                        *err_w.lock().await = Some(e);
                                        abort_w.store(true, Ordering::SeqCst);
                                        win_w.notify_waiters();
                                        return;
                                    }
                                }
                                if buf.len() >= expect_len {
                                    break;
                                }
                                // Fast mirror switch if current stream trickles (< 120 KB/s after 2.8s) while a faster mirror exists
                                if multi_mirror && req_t0.elapsed() >= Duration::from_millis(2800) {
                                    let mbps = (buf.len() as f64 / 1_048_576.0) / req_t0.elapsed().as_secs_f64();
                                    if mbps < 0.12 && pool_w.fastest_other_mbps(m_idx) > 0.6 {
                                        failed = true;
                                        break;
                                    }
                                }
                            }
                            Err(_) => {
                                failed = true;
                                break;
                            }
                        }
                    }

                    if !failed && buf.len() == expect_len {
                        pool_w.report_success(m_idx, buf.len(), req_t0.elapsed().as_secs_f64());
                        if !is_hedge {
                            infl_w.fetch_sub(chunk_added, Ordering::Relaxed);
                        }
                        chunk_ok = buf;
                        break;
                    }
                    if !is_hedge {
                        infl_w.fetch_sub(chunk_added, Ordering::Relaxed);
                    }
                    pool_w.report_slow_or_fail(m_idx, false);
                    avoid_host = Some(m_host);
                    if attempt < max_attempts && !abort_w.load(Ordering::Relaxed) {
                        attempt += 1;
                        tokio::time::sleep(Duration::from_millis(150)).await;
                        continue 'retry;
                    }
                    *err_w.lock().await = Some("Parça akışı tamamlanamadı".into());
                    abort_w.store(true, Ordering::SeqCst);
                    win_w.notify_waiters();
                    return;
                }

                if tx_w.send((my_idx, chunk_ok)).await.is_err() {
                    abort_w.store(true, Ordering::SeqCst);
                    return;
                }
            }
        }));
    }

    drop(tx);
    for h in handles {
        let _ = h.await;
    }
    abort.store(true, Ordering::SeqCst);
    win_notify.notify_waiters();
    let _ = mon_handle.await;

    let writer_res = writer_handle.await.map_err(|e| e.to_string())?;
    if paused.load(Ordering::Relaxed) || cancels.read().await.contains(task_id) {
        return Err("__PAUSED__".into());
    }
    if let Some(e) = first_err.lock().await.take() {
        return Err(e);
    }
    writer_res
}

async fn download_single_file(
    client: &reqwest::Client,
    task_id: &str,
    url: &str,
    dest: &Path,
    expected_mb: u64,
    base_offset: u64,
    downloads: &DownloadMap,
    cancels: &CancelFlags,
    validate_as: &str,
) -> Result<(u64, String), String> {
    if let Some(parent) = dest.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let part = PathBuf::from(format!("{}.part", dest.display()));
    let meta_path = PathBuf::from(format!("{}.part.segs", dest.display()));

    let range_plan = if is_kiwix_zim_url(url) {
        discover_and_rank_mirrors(client, url, validate_as, cancels, task_id).await
    } else {
        None
    };
    let range_plan = match range_plan {
        Some(p) => Some(p),
        None => probe_range_support(client, url).await.map(|(len, res_url)| {
            let host = url_host(&res_url);
            (
                len,
                vec![MirrorSeed {
                    url: res_url,
                    host,
                    mbps: 5.0,
                }],
            )
        }),
    };

    if let Some((total_len, mirrors)) = range_plan {
        match download_parallel_range(
            client,
            task_id,
            url,
            mirrors,
            &part,
            &meta_path,
            total_len,
            base_offset,
            downloads,
            cancels,
            validate_as,
        )
        .await
        {
            Ok((dl, sha_opt)) => {
                let mut head = [0u8; 64];
                if let Ok(mut rf) = fs::File::open(&part) {
                    if let Ok(n) = rf.read(&mut head) {
                        if let Err(e) = validate_magic_bytes(validate_as, &head[..n]) {
                            let _ = fs::remove_file(&part);
                            return Err(e);
                        }
                    }
                }
                if dest.exists() {
                    let _ = tokio::fs::remove_file(dest).await;
                }
                tokio::fs::rename(&part, dest).await.map_err(|e| e.to_string())?;
                let sha = match sha_opt {
                    Some(s) if !s.is_empty() => s,
                    _ => {
                        let d_clone = dest.to_path_buf();
                        tokio::task::spawn_blocking(move || compute_sha256(&d_clone).ok())
                            .await
                            .ok()
                            .flatten()
                            .unwrap_or_default()
                    }
                };
                return Ok((dl, sha));
            }
            Err(e) if e == "__PAUSED__" => return Err(e),
            Err(_) => {
                // Preserve valid .part progress on fallback so single-stream can resume cleanly instead of restarting from 0
                let _ = fs::remove_file(&meta_path);
                let mut keep = false;
                if let Ok(mut rf) = fs::File::open(&part) {
                    let mut head = [0u8; 64];
                    if let Ok(n) = rf.read(&mut head) {
                        keep = n >= 16 && validate_magic_bytes(validate_as, &head[..n]).is_ok();
                    }
                }
                if !keep {
                    let _ = fs::remove_file(&part);
                }
            }
        }
    }

    let mut cand_urls: Vec<String> = vec![url.to_string()];
    if is_kiwix_zim_url(url) {
        let canonical = canonical_kiwix_zim_url(url).unwrap_or_else(|| url.to_string());
        for m in expand_kiwix_known_mirrors(&canonical) {
            if !cand_urls.contains(&m) {
                cand_urls.push(m);
            }
        }
    }

    let max_attempts = if cand_urls.len() > 1 { 6 } else { 4 };
    let mut last_err = String::from("İndirme başarısız oldu");
    let mut downloaded = 0u64;
    let mut sha_single_opt: Option<String> = None;
    let mut head_buf: Vec<u8> = Vec::with_capacity(64);
    let mut completed = false;

    for attempt in 0..max_attempts {
        if cancels.read().await.contains(task_id) {
            return Err("__PAUSED__".into());
        }
        let cur_url = &cand_urls[attempt % cand_urls.len()];
        let existing = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        let mut req = client.get(cur_url);
        if existing > 0 {
            req = req.header(reqwest::header::RANGE, format!("bytes={}-", existing));
        }
        let resp = match req.send().await {
            Ok(r) => r,
            Err(e) => {
                last_err = format!("Bağlantı hatası: {}", e);
                tokio::time::sleep(Duration::from_millis(600 * (attempt as u64 + 1))).await;
                continue;
            }
        };

        if !resp.status().is_success() && resp.status() != reqwest::StatusCode::PARTIAL_CONTENT {
            last_err = format!("HTTP {} ({})", resp.status(), cur_url);
            tokio::time::sleep(Duration::from_millis(400 * (attempt as u64 + 1))).await;
            continue;
        }

        if let Some(ct) = resp.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()) {
            let ctl = ct.to_ascii_lowercase();
            if ctl.contains("text/html") || ctl.contains("application/xhtml") {
                last_err = format!("Sunucu dosya yerine HTML döndürdü ({})", ctl);
                continue;
            }
        }

        let is_partial = resp.status() == reqwest::StatusCode::PARTIAL_CONTENT;
        let total = base_offset + if is_partial {
            existing + resp.content_length().unwrap_or(0)
        } else {
            resp.content_length().unwrap_or(expected_mb * 1024 * 1024)
        };

        downloaded = if is_partial { existing } else { 0 };
        head_buf.clear();
        if is_partial {
            if let Ok(mut rf) = fs::File::open(&part) {
                let mut b = [0u8; 64];
                if let Ok(n) = rf.read(&mut b) {
                    head_buf.extend_from_slice(&b[..n]);
                }
            }
        }

        let (wtx, mut wrx) = mpsc::channel::<Vec<u8>>(16);
        let part_single = part.clone();
        let fresh_single = !is_partial;
        let writer_task = tokio::task::spawn_blocking(move || -> Result<Option<String>, String> {
            let f = fs::OpenOptions::new()
                .create(true)
                .write(true)
                .append(!fresh_single)
                .truncate(fresh_single)
                .open(&part_single)
                .map_err(|e| e.to_string())?;
            let mut bw = BufWriter::with_capacity(DL_WRITE_BUF, f);
            let mut hasher = if fresh_single { Some(Sha256::new()) } else { None };
            while let Some(buf) = wrx.blocking_recv() {
                if !buf.is_empty() {
                    if let Some(ref mut h) = hasher {
                        h.update(&buf);
                    }
                    bw.write_all(&buf).map_err(|e| e.to_string())?;
                }
            }
            bw.flush().map_err(|e| e.to_string())?;
            Ok(hasher.map(|h| hex::encode(h.finalize())))
        });

        let mut stream = resp.bytes_stream();
        let t_start = std::time::Instant::now();
        let mut last_ui = std::time::Instant::now();
        let mut write_buf: Vec<u8> = Vec::with_capacity(2 * 1024 * 1024);
        let mut stream_err: Option<String> = None;

        while let Some(chunk) = stream.next().await {
            if cancels.read().await.contains(task_id) {
                let _ = wtx.send(std::mem::take(&mut write_buf)).await;
                drop(wtx);
                let _ = writer_task.await;
                return Err("__PAUSED__".into());
            }
            let bytes = match chunk {
                Ok(b) => b,
                Err(e) => {
                    stream_err = Some(format!("Akış kesildi: {}", e));
                    break;
                }
            };
            if head_buf.len() < 64 {
                let need = 64 - head_buf.len();
                head_buf.extend_from_slice(&bytes[..bytes.len().min(need)]);
                if head_buf.len() >= 16 {
                    if let Err(e) = validate_magic_bytes(validate_as, &head_buf) {
                        drop(wtx);
                        let _ = writer_task.await;
                        let _ = fs::remove_file(&part);
                        return Err(e);
                    }
                }
            }
            write_buf.extend_from_slice(&bytes);
            downloaded += bytes.len() as u64;
            if write_buf.len() >= 2 * 1024 * 1024 {
                if wtx.send(std::mem::take(&mut write_buf)).await.is_err() {
                    break;
                }
            }
            if last_ui.elapsed().as_millis() >= 250 {
                last_ui = std::time::Instant::now();
                let secs = t_start.elapsed().as_secs_f64().max(0.1);
                let mbps = ((downloaded.saturating_sub(if is_partial { existing } else { 0 })) as f64 / 1_048_576.0) / secs;
                let mut map = downloads.write().await;
                if let Some(t) = map.get_mut(task_id) {
                    t.downloaded_bytes = base_offset + downloaded;
                    t.total_bytes = total;
                    t.speed_mbps = (mbps * 100.0).round() / 100.0;
                    t.mirror_note = Some(format!("Tek akış yedek ({}/{})", attempt + 1, max_attempts));
                }
            }
        }
        if !write_buf.is_empty() {
            let _ = wtx.send(write_buf).await;
        }
        drop(wtx);
        sha_single_opt = writer_task.await.map_err(|e| e.to_string())??;

        if let Some(se) = stream_err {
            last_err = se;
            tokio::time::sleep(Duration::from_millis(700 * (attempt as u64 + 1))).await;
            continue;
        }
        completed = true;
        break;
    }

    if !completed {
        return Err(last_err);
    }

    if let Err(e) = validate_magic_bytes(validate_as, &head_buf) {
        let _ = fs::remove_file(&part);
        return Err(e);
    }

    if dest.exists() {
        let _ = tokio::fs::remove_file(dest).await;
    }
    tokio::fs::rename(&part, dest).await.map_err(|e| e.to_string())?;
    let sha = match sha_single_opt {
        Some(s) if !s.is_empty() => s,
        _ => {
            let d_clone = dest.to_path_buf();
            tokio::task::spawn_blocking(move || compute_sha256(&d_clone).ok())
                .await
                .ok()
                .flatten()
                .unwrap_or_default()
        }
    };
    Ok((downloaded, sha))
}

async fn download_batch_parallel(
    client: &reqwest::Client,
    parent_id: &str,
    jobs: Vec<(String, PathBuf, u64, String)>, // (url, dest, mb_hint, validate_as)
    base_offset: u64,
    concurrency: usize,
    downloads: &DownloadMap,
    cancels: &CancelFlags,
    require_all: bool,
) -> Result<(u64, String, Vec<PathBuf>), String> {
    if jobs.is_empty() {
        return Ok((0, String::new(), Vec::new()));
    }
    let sub_dl: DownloadMap = Arc::new(RwLock::new(HashMap::new()));
    let sub_cn: CancelFlags = Arc::new(RwLock::new(HashSet::new()));
    let total_est: u64 = jobs.iter().map(|j| j.2 * 1024 * 1024).sum();
    {
        let mut s_map = sub_dl.write().await;
        for (idx, (u, dest, mb, _)) in jobs.iter().enumerate() {
            s_map.insert(
                format!("sub_{idx}"),
                DownloadTask {
                    id: format!("sub_{idx}"),
                    name: dest.file_name().unwrap_or_default().to_string_lossy().to_string(),
                    rel_path: dest.to_string_lossy().to_string(),
                    url: u.clone(),
                    torrent_url: None,
                    downloaded_bytes: 0,
                    total_bytes: mb * 1024 * 1024,
                    status: "queued".into(),
                    speed_mbps: 0.0,
                    sha256: None,
                    error: None,
                    mirror_note: None,
                    download_method: "direct".into(),
                },
            );
        }
    }

    let stop_mon = Arc::new(AtomicBool::new(false));
    let stop_m = stop_mon.clone();
    let sub_dl_m = sub_dl.clone();
    let sub_cn_m = sub_cn.clone();
    let dl_m = downloads.clone();
    let cn_m = cancels.clone();
    let pid_m = parent_id.to_string();
    let n_jobs = jobs.len();
    let mon = tokio::spawn(async move {
        while !stop_m.load(Ordering::Relaxed) {
            tokio::time::sleep(Duration::from_millis(250)).await;
            if cn_m.read().await.contains(&pid_m) {
                let mut sc = sub_cn_m.write().await;
                for i in 0..n_jobs {
                    sc.insert(format!("sub_{i}"));
                }
            }
            let (dl_sum, tot_sum, spd_sum) = {
                let sm = sub_dl_m.read().await;
                let mut d = 0u64;
                let mut tot = 0u64;
                let mut spd = 0.0f64;
                for t in sm.values() {
                    d += t.downloaded_bytes;
                    tot += t.total_bytes;
                    if t.status == "downloading" {
                        spd += t.speed_mbps;
                    }
                }
                (d, tot.max(total_est), spd)
            };
            if let Some(pt) = dl_m.write().await.get_mut(&pid_m) {
                pt.downloaded_bytes = base_offset + dl_sum;
                pt.total_bytes = base_offset + tot_sum;
                pt.speed_mbps = (spd_sum * 100.0).round() / 100.0;
                pt.mirror_note = Some(format!("⚡ {}x paralel parça indirme", concurrency.min(n_jobs)));
            }
        }
    });

    let results: Vec<(PathBuf, Result<(u64, String), String>)> = stream::iter(jobs.into_iter().enumerate())
        .map(|(idx, (u, dst, mb, val))| {
            let c = client.clone();
            let sd = sub_dl.clone();
            let sc = sub_cn.clone();
            let sid = format!("sub_{idx}");
            async move {
                if let Some(t) = sd.write().await.get_mut(&sid) {
                    t.status = "downloading".into();
                }
                let res = download_single_file(&c, &sid, &u, &dst, mb, 0, &sd, &sc, &val).await;
                if let Some(t) = sd.write().await.get_mut(&sid) {
                    if let Ok((b, ref s)) = res {
                        t.status = "done".into();
                        t.downloaded_bytes = b;
                        t.total_bytes = b;
                        t.sha256 = Some(s.clone());
                        t.speed_mbps = 0.0;
                    } else {
                        t.status = "error".into();
                        t.speed_mbps = 0.0;
                    }
                }
                (dst, res)
            }
        })
        .buffer_unordered(concurrency.max(1))
        .collect()
        .await;

    stop_mon.store(true, Ordering::SeqCst);
    let _ = mon.await;

    if cancels.read().await.contains(parent_id) {
        return Err("__PAUSED__".into());
    }
    let mut tot_dl = 0u64;
    let mut last_sha = String::new();
    let mut ok_paths = Vec::new();
    for (dst, res) in results {
        match res {
            Ok((b, sha)) => {
                tot_dl += b;
                last_sha = sha;
                ok_paths.push(dst);
            }
            Err(e) if e == "__PAUSED__" => return Err(e),
            Err(e) => {
                if require_all {
                    return Err(e);
                }
            }
        }
    }
    Ok((tot_dl, last_sha, ok_paths))
}

pub async fn download_item_task(
    usb_root: PathBuf,
    item: CatalogItem,
    downloads: DownloadMap,
    cancels: CancelFlags,
    sem: Arc<Semaphore>,
    client: reqwest::Client,
) {
    if !item.downloadable || item.url.is_empty() {
        let mut map = downloads.write().await;
        map.insert(item.id.clone(), DownloadTask {
            id: item.id,
            name: item.name,
            rel_path: item.rel_path,
            url: "".into(),
            torrent_url: item.torrent_url.clone(),
            downloaded_bytes: 0,
            total_bytes: 0,
            status: "error".into(),
            speed_mbps: 0.0,
            sha256: None,
            error: Some("Bu öğe çevrimiçi indirilemez; hazır USB disk paketinden gelir.".into()),
            mirror_note: None,
            download_method: item.download_method.clone(),
        });
        return;
    }

    {
        let mut map = downloads.write().await;
        map.entry(item.id.clone()).or_insert_with(|| DownloadTask {
            id: item.id.clone(),
            name: item.name.clone(),
            rel_path: item.rel_path.clone(),
            url: item.url.clone(),
            torrent_url: item.torrent_url.clone(),
            downloaded_bytes: 0,
            total_bytes: item.size_mb * 1024 * 1024,
            status: "queued".into(),
            speed_mbps: 0.0,
            sha256: None,
            error: None,
            mirror_note: None,
            download_method: item.download_method.clone(),
        });
    }

    let _heavy_permit = acquire_heavy_download_slot(&usb_root, item.size_mb).await;
    if cancels.read().await.contains(&item.id) {
        let mut map = downloads.write().await;
        if let Some(t) = map.get_mut(&item.id) {
            t.status = "paused".into();
        }
        return;
    }

    let _permit = match sem.acquire().await {
        Ok(p) => p,
        Err(_) => return,
    };

    if cancels.read().await.contains(&item.id) {
        let mut map = downloads.write().await;
        if let Some(t) = map.get_mut(&item.id) {
            t.status = "paused".into();
        }
        return;
    }

    {
        let mut map = downloads.write().await;
        if let Some(t) = map.get_mut(&item.id) {
            t.status = "downloading".into();
        }
    }

    // Special multi-file ZIP bundle handler for bidirectional Argos packs (EN<->TR or EN<->XX)
    if item.url == "argos:en_tr_pair" || item.url.starts_with("argos:pair:") {
        let code = item.url.strip_prefix("argos:pair:").unwrap_or("tr").to_string();
        let urls = match resolve_argos_urls_for(&client, &code).await {
            Ok(v) => v,
            Err(e) => {
                let mut map = downloads.write().await;
                if let Some(t) = map.get_mut(&item.id) {
                    t.status = "error".into();
                    t.error = Some(e);
                }
                return;
            }
        };
        let models_dir = usb_root.join("05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/models");
        let base_dl_dir = usb_root.join("05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate");
        let mut cum_bytes = 0u64;
        let mut last_sha = String::new();
        for (idx, u) in urls.iter().enumerate() {
            let def_name = format!("translate-{}.argosmodel", if idx == 0 { format!("en_{code}") } else { format!("{code}_en") });
            let fname = u.rsplit('/').next().unwrap_or(&def_name).to_string();
            let tmp_pkg = base_dl_dir.join(&fname);
            {
                let mut map = downloads.write().await;
                if let Some(t) = map.get_mut(&item.id) {
                    t.url = u.clone();
                }
            }
            let total_est = (item.size_mb / 2).max(40);
            match download_single_file(&client, &item.id, u, &tmp_pkg, total_est, cum_bytes, &downloads, &cancels, &fname).await {
                Ok((dl, sha)) => {
                    cum_bytes += dl;
                    last_sha = sha;
                    let m_dir = models_dir.clone();
                    let p_clone = tmp_pkg.clone();
                    let res = tokio::task::spawn_blocking(move || extract_zip_archive(&p_clone, &m_dir)).await;
                    let _ = fs::remove_file(&tmp_pkg);
                    if let Ok(Err(e)) = res {
                        let mut map = downloads.write().await;
                        if let Some(t) = map.get_mut(&item.id) {
                            t.status = "error".into();
                            t.error = Some(e);
                        }
                        return;
                    }
                }
                Err(e) => {
                    let mut map = downloads.write().await;
                    if let Some(t) = map.get_mut(&item.id) {
                        if e == "__PAUSED__" {
                            t.status = "paused".into();
                        } else {
                            t.status = "error".into();
                            t.error = Some(e);
                        }
                    }
                    return;
                }
            }
        }
        let _ = client
            .post("http://127.0.0.1:15000/reload")
            .timeout(std::time::Duration::from_millis(800))
            .send()
            .await;
        let mut map = downloads.write().await;
        if let Some(t) = map.get_mut(&item.id) {
            t.status = "done".into();
            t.downloaded_bytes = cum_bytes;
            t.total_bytes = cum_bytes;
            t.sha256 = Some(last_sha);
        }
        return;
    }

    // Cross-platform Kiwix Serve bundle handler (Linux musl + Windows x64)
    if item.url == "runtime:kiwix_pair" {
        let (lin_url, win_url) = resolve_kiwix_tools_urls(&client).await;
        let kiwix_base = usb_root.join("06_TASINABILIR_YAZILIMLAR/Kiwix");
        let lin_dir = kiwix_base.join("kiwix-tools-linux");
        let win_dir = kiwix_base.join("kiwix-tools-win");
        let _ = fs::create_dir_all(&lin_dir);
        let _ = fs::create_dir_all(&win_dir);

        let mut cum_bytes: u64 = 0;
        let mut last_sha = String::new();
        let tasks = [
            (lin_url, kiwix_base.join(".tmp_kiwix_linux.tar.gz"), lin_dir.clone(), false, "kiwix.tar.gz"),
            (win_url, kiwix_base.join(".tmp_kiwix_win.zip"), win_dir.clone(), true, "kiwix.zip"),
        ];
        for (url, tmp_arch, target_dir, is_zip, vname) in tasks {
            let need = if is_zip {
                find_named_file_recursive(&target_dir, "kiwix-serve.exe").is_none()
            } else {
                find_named_file_recursive(&target_dir, "kiwix-serve").is_none()
            };
            if !need {
                continue;
            }
            if cancels.read().await.contains(&item.id) {
                if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "paused".into(); }
                return;
            }
            match download_single_file(&client, &item.id, &url, &tmp_arch, 13, cum_bytes, &downloads, &cancels, vname).await {
                Ok((bytes, sha)) => {
                    cum_bytes += bytes;
                    last_sha = sha;
                    if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "verifying".into(); }
                    let p_clone = tmp_arch.clone();
                    let d_clone = target_dir.clone();
                    let ext_res = tokio::task::spawn_blocking(move || {
                        let r = if is_zip {
                            extract_zip_archive(&p_clone, &d_clone)
                        } else {
                            extract_tar_gz_archive(&p_clone, &d_clone)?;
                            chmod_tree_exec(&d_clone);
                            Ok(())
                        };
                        let _ = fs::remove_file(&p_clone);
                        r
                    }).await;
                    if let Err(e) = ext_res.map_err(|e| e.to_string()).and_then(|r| r) {
                        if let Some(t) = downloads.write().await.get_mut(&item.id) {
                            t.status = "error".into();
                            t.speed_mbps = 0.0;
                            t.error = Some(format!("Kiwix çıkarma hatası: {}", e));
                        }
                        return;
                    }
                }
                Err(e) if e == "__PAUSED__" => {
                    if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "paused".into(); t.speed_mbps = 0.0; }
                    return;
                }
                Err(e) => {
                    if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "error".into(); t.speed_mbps = 0.0; t.error = Some(e); }
                    return;
                }
            }
        }
        if find_named_file_recursive(&lin_dir, "kiwix-serve").is_none() || find_named_file_recursive(&win_dir, "kiwix-serve.exe").is_none() {
            if let Some(t) = downloads.write().await.get_mut(&item.id) {
                t.status = "error".into();
                t.speed_mbps = 0.0;
                t.error = Some("Kiwix ikilileri çıkarıldıktan sonra bulunamadı".into());
            }
            return;
        }
        if let Some(t) = downloads.write().await.get_mut(&item.id) {
            t.status = "done".into();
            if cum_bytes > 0 {
                t.downloaded_bytes = cum_bytes;
                t.total_bytes = cum_bytes;
            }
            t.speed_mbps = 0.0;
            if !last_sha.is_empty() { t.sha256 = Some(last_sha); }
        }
        return;
    }

    // Cross-platform KoboldCpp engine handler (Linux ELF + Windows EXE)
    if item.url == "runtime:kobold_pair" {
        let (lin_url, win_url) = resolve_koboldcpp_urls(&client).await;
        let kdir = usb_root.join("04_YAPAY_ZEKA_USB/KoboldCpp");
        let _ = fs::create_dir_all(&kdir);
        let (_, kobold_lin_name, _, _) = runtime_arch_profile(std::env::consts::ARCH);
        let lin_dst = kdir.join(kobold_lin_name);
        let win_dst = kdir.join("koboldcpp-nocuda.exe");
        let mut cum_bytes: u64 = 0;
        let mut last_sha = String::new();

        for (url, dst, is_win, exp_mb) in [
            (lin_url, lin_dst.clone(), false, 105u64),
            (win_url, win_dst.clone(), true, 90u64),
        ] {
            let already = fs::metadata(&dst).map(|m| m.is_file() && m.len() > 5_000_000).unwrap_or(false);
            if already {
                if !is_win { chmod_exec(&dst); }
                continue;
            }
            if cancels.read().await.contains(&item.id) {
                if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "paused".into(); }
                return;
            }
            match download_single_file(&client, &item.id, &url, &dst, exp_mb, cum_bytes, &downloads, &cancels, "kobold.bin").await {
                Ok((bytes, sha)) => {
                    let mut head = [0u8; 4];
                    let ok_magic = fs::File::open(&dst).ok().and_then(|mut f| f.read_exact(&mut head).ok()).map_or(false, |_| {
                        if is_win { &head[..2] == b"MZ" } else { &head == b"\x7fELF" }
                    });
                    if !ok_magic {
                        let _ = fs::remove_file(&dst);
                        if let Some(t) = downloads.write().await.get_mut(&item.id) {
                            t.status = "error".into();
                            t.speed_mbps = 0.0;
                            t.error = Some(format!("KoboldCpp çalıştırılabilir başlığı doğrulamadı ({})", dst.display()));
                        }
                        return;
                    }
                    if !is_win { chmod_exec(&dst); }
                    cum_bytes += bytes;
                    last_sha = sha;
                }
                Err(e) if e == "__PAUSED__" => {
                    if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "paused".into(); t.speed_mbps = 0.0; }
                    return;
                }
                Err(e) => {
                    if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "error".into(); t.speed_mbps = 0.0; t.error = Some(e); }
                    return;
                }
            }
        }
        if let Some(t) = downloads.write().await.get_mut(&item.id) {
            t.status = "done".into();
            if cum_bytes > 0 {
                t.downloaded_bytes = cum_bytes;
                t.total_bytes = cum_bytes;
            }
            t.speed_mbps = 0.0;
            if !last_sha.is_empty() { t.sha256 = Some(last_sha); }
        }
        return;
    }

    // Cross-platform Portable Python 3.12 + PyMuPDF + CTranslate2 + SentencePiece + NumPy + PyYAML + Server scripts
    if item.url == "runtime:python_pair" {
        let base = usb_root.join("05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate");
        let py_lin_dir = base.join("python_linux");
        let py_win_dir = base.join("python_windows");
        let (stage_dir, _staged_ssd) = resolve_fast_stage_dir(&usb_root, "py_stage", 120);
        crate::supervisor::ensure_runtime_scripts(&usb_root);

        let mut cum_bytes: u64 = 0;
        let mut last_sha = String::new();

        // 1) Linux standalone Python 3.12
        let lin_py_exists = py_lin_dir.join("python/bin/python3").is_file() || py_lin_dir.join("bin/python3").is_file();
        if !lin_py_exists {
            let lin_py_url = resolve_python_standalone_linux_url(&client).await;
            let tmp_tgz = stage_dir.join("python_lin.tar.gz");
            match download_single_file(&client, &item.id, &lin_py_url, &tmp_tgz, 34, cum_bytes, &downloads, &cancels, "python.tar.gz").await {
                Ok((bytes, sha)) => {
                    cum_bytes += bytes;
                    last_sha = sha;
                    if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "verifying".into(); }
                    let p_cl = tmp_tgz.clone();
                    let d_cl = py_lin_dir.clone();
                    let res = tokio::task::spawn_blocking(move || {
                        extract_tar_gz_archive(&p_cl, &d_cl)?;
                        chmod_tree_exec(&d_cl.join("python/bin"));
                        let _ = fs::remove_file(&p_cl);
                        Ok::<(), String>(())
                    }).await;
                    if let Err(e) = res.map_err(|e| e.to_string()).and_then(|r| r) {
                        if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "error".into(); t.speed_mbps = 0.0; t.error = Some(e); }
                        return;
                    }
                }
                Err(e) if e == "__PAUSED__" => {
                    if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "paused".into(); t.speed_mbps = 0.0; }
                    return;
                }
                Err(e) => {
                    if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "error".into(); t.speed_mbps = 0.0; t.error = Some(e); }
                    return;
                }
            }
        }
        chmod_tree_exec(&py_lin_dir.join("python/bin"));
        let lin_sp = find_python_linux_site_packages(&py_lin_dir).unwrap_or_else(|| py_lin_dir.join("python/lib/python3.12/site-packages"));
        let _ = fs::create_dir_all(&lin_sp);

        // 2) Windows embeddable Python 3.12.10
        if !py_win_dir.join("python.exe").is_file() {
            if cancels.read().await.contains(&item.id) {
                if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "paused".into(); }
                return;
            }
            let win_py_url = "https://www.python.org/ftp/python/3.12.10/python-3.12.10-embed-amd64.zip";
            let tmp_zip = stage_dir.join("python_win.zip");
            match download_single_file(&client, &item.id, win_py_url, &tmp_zip, 11, cum_bytes, &downloads, &cancels, "python.zip").await {
                Ok((bytes, sha)) => {
                    cum_bytes += bytes;
                    last_sha = sha;
                    if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "verifying".into(); }
                    let p_cl = tmp_zip.clone();
                    let d_cl = py_win_dir.clone();
                    let res = tokio::task::spawn_blocking(move || {
                        extract_zip_archive(&p_cl, &d_cl)?;
                        let _ = fs::remove_file(&p_cl);
                        Ok::<(), String>(())
                    }).await;
                    if let Err(e) = res.map_err(|e| e.to_string()).and_then(|r| r) {
                        if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "error".into(); t.speed_mbps = 0.0; t.error = Some(e); }
                        return;
                    }
                }
                Err(e) if e == "__PAUSED__" => {
                    if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "paused".into(); t.speed_mbps = 0.0; }
                    return;
                }
                Err(e) => {
                    if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "error".into(); t.speed_mbps = 0.0; t.error = Some(e); }
                    return;
                }
            }
        }
        let win_sp = py_win_dir.join("Lib/site-packages");
        let _ = fs::create_dir_all(&win_sp);
        let _ = fs::write(
            py_win_dir.join("python312._pth"),
            "python312.zip\r\n.\r\nLib\\site-packages\r\nimport site\r\n",
        );

        // 3) Python wheels for BOTH Linux & Windows fetched concurrently via download_batch_parallel
        let pkgs: [(&str, Option<&str>, &str, u64, u64); 5] = [
            ("PyMuPDF", Some("1.28.2"), "fitz", 25, 19),
            ("ctranslate2", None, "ctranslate2", 27, 22),
            ("sentencepiece", None, "sentencepiece", 2, 2),
            ("numpy", None, "numpy", 15, 13),
            ("pyyaml", None, "yaml", 1, 1),
        ];
        let mut wheel_targets: Vec<(PathBuf, PathBuf)> = Vec::new();
        let mut wheel_jobs: Vec<(String, PathBuf, u64, String)> = Vec::new();
        for (pkg, ver_opt, mod_dir, lin_mb, win_mb) in pkgs {
            for (is_win, target_sp, exp_mb) in [
                (false, &lin_sp, lin_mb),
                (true, &win_sp, win_mb),
            ] {
                if target_sp.join(mod_dir).is_dir() {
                    continue;
                }
                if cancels.read().await.contains(&item.id) {
                    if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "paused".into(); }
                    let _ = fs::remove_dir_all(&stage_dir);
                    return;
                }
                let (fn_name, dl_url) = match resolve_pypi_wheel_url(&client, pkg, ver_opt, is_win).await {
                    Ok(v) => v,
                    Err(e) => {
                        if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "error".into(); t.speed_mbps = 0.0; t.error = Some(e); }
                        let _ = fs::remove_dir_all(&stage_dir);
                        return;
                    }
                };
                let whl_tmp = stage_dir.join(&fn_name);
                wheel_targets.push((whl_tmp.clone(), target_sp.clone()));
                wheel_jobs.push((dl_url, whl_tmp, exp_mb, "wheel.zip".to_string()));
            }
        }
        if !wheel_jobs.is_empty() {
            match download_batch_parallel(&client, &item.id, wheel_jobs, cum_bytes, 4, &downloads, &cancels, true).await {
                Ok((b, s, _)) => {
                    cum_bytes += b;
                    if !s.is_empty() { last_sha = s; }
                    if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "verifying".into(); }
                    let ex_res = tokio::task::spawn_blocking(move || -> Result<(), String> {
                        for (p_cl, sp_cl) in wheel_targets {
                            extract_zip_archive(&p_cl, &sp_cl)?;
                            let _ = fs::remove_file(&p_cl);
                        }
                        Ok(())
                    }).await;
                    if let Err(e) = ex_res.map_err(|e| e.to_string()).and_then(|r| r) {
                        if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "error".into(); t.speed_mbps = 0.0; t.error = Some(e); }
                        let _ = fs::remove_dir_all(&stage_dir);
                        return;
                    }
                }
                Err(e) if e == "__PAUSED__" => {
                    if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "paused".into(); t.speed_mbps = 0.0; }
                    return;
                }
                Err(e) => {
                    if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "error".into(); t.speed_mbps = 0.0; t.error = Some(e); }
                    let _ = fs::remove_dir_all(&stage_dir);
                    return;
                }
            }
        }
        let _ = fs::remove_dir_all(&stage_dir);
        crate::supervisor::ensure_runtime_scripts(&usb_root);

        if let Some(t) = downloads.write().await.get_mut(&item.id) {
            t.status = "done".into();
            if cum_bytes > 0 {
                t.downloaded_bytes = cum_bytes;
                t.total_bytes = cum_bytes;
            }
            t.speed_mbps = 0.0;
            if !last_sha.is_empty() { t.sha256 = Some(last_sha); }
        }
        return;
    }

    if item.url == "ocr:tessdata_pack" {
        let tess_dir = usb_root.join("05_TARAYICI_VE_CEVIRI/OCR_Tesseract/tessdata");
        let _ = fs::create_dir_all(&tess_dir);
        ensure_tess_configs_local(&tess_dir);
        let langs = ["tur", "eng", "deu", "fra", "rus", "ara", "fas", "spa", "ukr", "osd"];
        let jobs: Vec<(String, PathBuf, u64, String)> = langs
            .iter()
            .map(|l| {
                let fname = format!("{l}.traineddata");
                (
                    format!("https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/main/{fname}"),
                    tess_dir.join(&fname),
                    15,
                    fname,
                )
            })
            .collect();
        match download_batch_parallel(&client, &item.id, jobs, 0, 5, &downloads, &cancels, true).await {
            Ok((cum_bytes, last_sha, _)) => {
                let mut map = downloads.write().await;
                if let Some(t) = map.get_mut(&item.id) {
                    t.status = "done".into();
                    t.downloaded_bytes = cum_bytes;
                    t.total_bytes = cum_bytes;
                    t.speed_mbps = 0.0;
                    t.sha256 = Some(last_sha);
                }
            }
            Err(e) => {
                let mut map = downloads.write().await;
                if let Some(t) = map.get_mut(&item.id) {
                    t.speed_mbps = 0.0;
                    if e == "__PAUSED__" {
                        t.status = "paused".into();
                    } else {
                        t.status = "error".into();
                        t.error = Some(e);
                    }
                }
            }
        }
        return;
    }

    if item.url == "bundle:web_harita_core" {
        let root_c = usb_root.clone();
        let ok = tokio::task::spawn_blocking(move || crate::supervisor::ensure_web_harita_assets(&root_c))
            .await
            .unwrap_or(false);
        let sz = dir_size(&usb_root.join("02_HARITALAR_VE_POI/Web_Harita/map_data"))
            + dir_size(&usb_root.join("02_HARITALAR_VE_POI/Web_Harita/poi_data"))
            + dir_size(&usb_root.join("02_HARITALAR_VE_POI/Web_Harita/relief_tiles"))
            + dir_size(&usb_root.join("02_HARITALAR_VE_POI/Web_Harita/maplibre"));
        let mut map = downloads.write().await;
        if let Some(t) = map.get_mut(&item.id) {
            if ok {
                t.status = "done".into();
                t.downloaded_bytes = sz.max(30_000_000);
                t.total_bytes = sz.max(30_000_000);
                t.speed_mbps = 0.0;
            } else {
                t.status = "error".into();
                t.error = Some("Dahili harita paketi diske çıkarılamadı.".into());
            }
        }
        return;
    }

    if let Some(fname) = item.url.strip_prefix("local_map:") {
        let Some(src_path) = crate::supervisor::find_local_map_data_file(fname, Some(&usb_root)) else {
            let mut map = downloads.write().await;
            if let Some(t) = map.get_mut(&item.id) {
                t.status = "error".into();
                t.error = Some("Yerel proje harita veri kaynağı bulunamadı.".into());
            }
            return;
        };
        let dst_path = usb_root.join("02_HARITALAR_VE_POI/Web_Harita/data").join(fname);
        let id_c = item.id.clone();
        let dl_map = downloads.clone();
        let cn_map = cancels.clone();
        let total = fs::metadata(&src_path).map(|m| m.len()).unwrap_or(0);
        if let Some(t) = dl_map.write().await.get_mut(&id_c) {
            t.total_bytes = total;
        }
        let copy_res = tokio::task::spawn_blocking(move || -> Result<u64, String> {
            use std::io::Write;
            if let Some(par) = dst_path.parent() {
                fs::create_dir_all(par).map_err(|e| e.to_string())?;
            }
            let tmp_dst = PathBuf::from(format!("{}.part", dst_path.display()));
            let mut src_f = fs::File::open(&src_path).map_err(|e| e.to_string())?;
            let mut out_f = fs::File::create(&tmp_dst).map_err(|e| e.to_string())?;
            let mut buf = vec![0u8; 4 * 1024 * 1024];
            let mut copied = 0u64;
            loop {
                if cn_map.blocking_read().contains(&id_c) {
                    return Err("__PAUSED__".into());
                }
                let n = src_f.read(&mut buf).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                out_f.write_all(&buf[..n]).map_err(|e| e.to_string())?;
                copied += n as u64;
                if let Some(t) = dl_map.blocking_write().get_mut(&id_c) {
                    t.downloaded_bytes = copied;
                }
            }
            out_f.flush().map_err(|e| e.to_string())?;
            let _ = fs::remove_file(&dst_path);
            fs::rename(&tmp_dst, &dst_path).map_err(|e| e.to_string())?;
            Ok(copied)
        })
        .await;
        let mut map = downloads.write().await;
        if let Some(t) = map.get_mut(&item.id) {
            match copy_res {
                Ok(Ok(bytes)) => {
                    t.status = "done".into();
                    t.downloaded_bytes = bytes;
                    t.total_bytes = bytes;
                    t.speed_mbps = 0.0;
                }
                Ok(Err(e)) if e == "__PAUSED__" => {
                    t.status = "paused".into();
                }
                Ok(Err(e)) => {
                    t.status = "error".into();
                    t.error = Some(e);
                }
                Err(e) => {
                    t.status = "error".into();
                    t.error = Some(e.to_string());
                }
            }
        }
        return;
    }

    if item.url == "tool:cyberchef" || item.url.starts_with("tool:") {
        let mut cum_bytes: u64 = 0;
        let mut last_sha = String::new();
        let set_err = |msg: String| {
            let d = downloads.clone();
            let id = item.id.clone();
            async move {
                if let Some(t) = d.write().await.get_mut(&id) {
                    t.status = "error".into();
                    t.speed_mbps = 0.0;
                    t.error = Some(msg);
                }
            }
        };
        let mut archive_jobs: Vec<(String, PathBuf, &str, bool)> = Vec::new(); // (url, dst_or_dir, validate_ext, extract_flag)

        match item.url.as_str() {
            "tool:cyberchef" => {
                let gdir = usb_root.join("06_TASINABILIR_YAZILIMLAR/Guvenlik");
                let _ = fs::create_dir_all(&gdir);
                match resolve_github_asset(&client, "github:gchq/CyberChef|.zip", ".zip").await {
                    Ok(u) => archive_jobs.push((u, gdir.join("CyberChef"), "CyberChef.zip", true)),
                    Err(e) => { set_err(e).await; return; }
                }
            }
            "tool:kiwix_desktop" => {
                let kdir = usb_root.join("06_TASINABILIR_YAZILIMLAR/Kiwix");
                let _ = fs::create_dir_all(&kdir);
                let (lin_u, win_u) = resolve_kiwix_desktop_urls(&client).await;
                let lin_name = lin_u.rsplit('/').next().unwrap_or("kiwix-desktop_x86_64.AppImage");
                archive_jobs.push((lin_u.clone(), kdir.join(lin_name), "kiwix.AppImage", false));
                archive_jobs.push((win_u, kdir.join("kiwix-desktop-win"), "kiwix-win.zip", true));
            }
            "tool:keepassxc" => {
                let gdir = usb_root.join("06_TASINABILIR_YAZILIMLAR/Guvenlik");
                let _ = fs::create_dir_all(&gdir);
                let json = match resolve_github_latest_json(&client, "keepassxreboot/keepassxc").await {
                    Ok(j) => j,
                    Err(e) => { set_err(e).await; return; }
                };
                if let Some((nm, u)) = pick_github_asset_from_json(&json, &["x86_64"], &["arm64", ".sig", ".zsync", ".digest"], ".AppImage") {
                    archive_jobs.push((u, gdir.join(nm), "kpxc.AppImage", false));
                }
                if let Some((_, u)) = pick_github_asset_from_json(&json, &["x64"], &["arm64"], ".zip") {
                    archive_jobs.push((u, gdir.join("KeePassXC-Win64"), "kpxc-win.zip", true));
                }
                if archive_jobs.is_empty() {
                    set_err("KeePassXC release varlıkları bulunamadı".into()).await;
                    return;
                }
            }
            "tool:veracrypt" => {
                let gdir = usb_root.join("06_TASINABILIR_YAZILIMLAR/Guvenlik");
                let _ = fs::create_dir_all(&gdir);
                let json = match resolve_github_latest_json(&client, "veracrypt/VeraCrypt").await {
                    Ok(j) => j,
                    Err(e) => { set_err(e).await; return; }
                };
                if let Some((nm, u)) = pick_github_asset_from_json(&json, &["x86_64"], &["gtk2-legacy", "aarch64"], ".AppImage")
                    .or_else(|| pick_github_asset_from_json(&json, &["x86_64"], &["aarch64"], ".AppImage"))
                {
                    archive_jobs.push((u, gdir.join(nm), "veracrypt.AppImage", false));
                }
                if let Some((nm, u)) = pick_github_asset_from_json(&json, &["Portable"], &[".sig"], ".exe") {
                    archive_jobs.push((u, gdir.join(nm), "veracrypt.exe", false));
                }
                if archive_jobs.is_empty() {
                    set_err("VeraCrypt release varlıkları bulunamadı".into()).await;
                    return;
                }
            }
            "tool:satdump" => {
                let sdir = usb_root.join("06_TASINABILIR_YAZILIMLAR/Uydu_SatDump");
                let _ = fs::create_dir_all(&sdir);
                let json = match resolve_github_latest_json(&client, "SatDump/SatDump").await {
                    Ok(j) => j,
                    Err(e) => { set_err(e).await; return; }
                };
                if let Some((_, u)) = pick_github_asset_from_json(&json, &["Windows_x64_Portable"], &["arm64"], ".zip") {
                    archive_jobs.push((u, sdir.join("SatDump-Win64"), "satdump-win.zip", true));
                }
                if let Some((nm, u)) = pick_github_asset_from_json(&json, &["amd64"], &["arm64"], ".deb") {
                    archive_jobs.push((u, sdir.join(nm), "satdump.deb", false));
                }
                if archive_jobs.is_empty() {
                    set_err("SatDump release varlıkları bulunamadı".into()).await;
                    return;
                }
            }
            "tool:firefox" => {
                let fdir = usb_root.join("05_TARAYICI_VE_CEVIRI");
                let _ = fs::create_dir_all(&fdir);
                let (_, _, _, firefox_lin_url) = runtime_arch_profile(std::env::consts::ARCH);
                archive_jobs.push((
                    firefox_lin_url.into(),
                    fdir.join("Firefox_Linux"),
                    "firefox.tar.xz",
                    true,
                ));
                let wdir = fdir.join("Firefox_Windows");
                let _ = fs::create_dir_all(&wdir);
                archive_jobs.push((
                    "https://download.mozilla.org/?product=firefox-latest-ssl&os=win64&lang=tr".into(),
                    wdir.join("Firefox_Setup_Win64.exe"),
                    "firefox.exe",
                    false,
                ));
            }
            "tool:ollama" => {
                let odir = usb_root.join("04_YAPAY_ZEKA_USB");
                let _ = fs::create_dir_all(&odir);
                let json = match resolve_github_latest_json(&client, "ollama/ollama").await {
                    Ok(j) => j,
                    Err(e) => { set_err(e).await; return; }
                };
                if let Some((_, u)) = pick_github_asset_from_json(&json, &["linux-amd64"], &["rocm", "mlx", "jetpack", "arm64"], ".tar.zst") {
                    archive_jobs.push((u, odir.join("Ollama_Linux"), "ollama.tar.zst", true));
                }
                if let Some((_, u)) = pick_github_asset_from_json(&json, &["windows-amd64"], &["rocm", "mlx", "arm64"], ".zip") {
                    archive_jobs.push((u, odir.join("Ollama_Windows"), "ollama-win.zip", true));
                }
                if archive_jobs.is_empty() {
                    set_err("Ollama release varlıkları bulunamadı".into()).await;
                    return;
                }
            }
            "tool:nomad" => {
                let ndir = usb_root.join("06_TASINABILIR_YAZILIMLAR/Project_NOMAD");
                let _ = fs::create_dir_all(&ndir);
                let json = match resolve_github_latest_json(&client, "Crosstalk-Solutions/project-nomad").await {
                    Ok(j) => j,
                    Err(e) => { set_err(e).await; return; }
                };
                let tb = json["tarball_url"]
                    .as_str()
                    .filter(|s| s.starts_with("https://"))
                    .unwrap_or("https://api.github.com/repos/Crosstalk-Solutions/project-nomad/tarball")
                    .to_string();
                archive_jobs.push((tb, ndir, "nomad_strip.tar.gz", true));
            }
            "tool:piper_tr" | "tool:piper_en" => {
                let tdir = usb_root.join("04_YAPAY_ZEKA_USB/Audio_Whisper_TTS");
                let _ = fs::create_dir_all(&tdir);
                if !(tdir.join("piper_linux/piper/piper").is_file() || tdir.join("piper_linux/piper").is_file()) {
                    archive_jobs.push((
                        "https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_linux_x86_64.tar.gz".into(),
                        tdir.join("piper_linux"),
                        "piper-lin.tar.gz",
                        true,
                    ));
                }
                if !(tdir.join("piper_windows/piper/piper.exe").is_file() || tdir.join("piper_windows/piper.exe").is_file()) {
                    archive_jobs.push((
                        "https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_windows_amd64.zip".into(),
                        tdir.join("piper_windows"),
                        "piper-win.zip",
                        true,
                    ));
                }
                if item.url == "tool:piper_tr" {
                    archive_jobs.push((
                        "https://huggingface.co/csukuangfj/vits-piper-tr_TR-fahrettin-medium/resolve/main/tr_TR-fahrettin-medium.onnx".into(),
                        tdir.join("tr_TR-fahrettin-medium.onnx"),
                        "tr-piper.onnx",
                        false,
                    ));
                    archive_jobs.push((
                        "https://huggingface.co/csukuangfj/vits-piper-tr_TR-fahrettin-medium/resolve/main/tr_TR-fahrettin-medium.onnx.json".into(),
                        tdir.join("tr_TR-fahrettin-medium.onnx.json"),
                        "tr-piper.onnx.json",
                        false,
                    ));
                } else {
                    archive_jobs.push((
                        "https://huggingface.co/rhasspy/piper-voices/resolve/main/en/en_US/libritts_r/medium/en_US-libritts_r-medium.onnx".into(),
                        tdir.join("en_US-libritts_r-medium.onnx"),
                        "en-piper.onnx",
                        false,
                    ));
                    archive_jobs.push((
                        "https://huggingface.co/rhasspy/piper-voices/resolve/main/en/en_US/libritts_r/medium/en_US-libritts_r-medium.onnx.json".into(),
                        tdir.join("en_US-libritts_r-medium.onnx.json"),
                        "en-piper.onnx.json",
                        false,
                    ));
                }
            }
            "tool:pillbox_images" => {
                let pdir = usb_root.join("04_YAPAY_ZEKA_USB/BioMed_ONNX/Pillbox_Images");
                let _ = fs::create_dir_all(&pdir);
                archive_jobs.push((
                    "https://ftp.nlm.nih.gov/projects/pillbox/pillbox_production_images_full_202008.zip".into(),
                    pdir,
                    "pillbox_images.zip",
                    true,
                ));
            }
            "tool:df20_300px" => {
                let fdir = usb_root.join("04_YAPAY_ZEKA_USB/BioMed_ONNX/DanishFungi_300px");
                let _ = fs::create_dir_all(&fdir);
                archive_jobs.push((
                    "http://ptak.felk.cvut.cz/plants/DanishFungiDataset/DF20-300px.tar.gz".into(),
                    fdir,
                    "df20_300px.tar.gz",
                    true,
                ));
            }
            _ => {
                set_err(format!("Bilinmeyen araç protokolü: {}", item.url)).await;
                return;
            }
        }

        for (u, dst, vext, extract) in archive_jobs {
            if cancels.read().await.contains(&item.id) {
                if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "paused".into(); }
                return;
            }
            let tmp_dl = if extract { dst.with_extension("dl.tmp") } else { dst.clone() };
            let mb_hint = (item.size_mb / 2).max(15);
            match download_single_file(&client, &item.id, &u, &tmp_dl, mb_hint, cum_bytes, &downloads, &cancels, vext).await {
                Ok((bytes, sha)) => {
                    cum_bytes += bytes;
                    last_sha = sha;
                    if extract {
                        if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "verifying".into(); }
                        let src_cl = tmp_dl.clone();
                        let dst_cl = dst.clone();
                        let v_owned = vext.to_string();
                        let ex_res = tokio::task::spawn_blocking(move || {
                            let r = if v_owned.ends_with(".zip") {
                                extract_zip_archive(&src_cl, &dst_cl)
                            } else if v_owned.ends_with(".tar.zst") {
                                extract_tar_zst_archive(&src_cl, &dst_cl)
                            } else if v_owned.ends_with(".tar.xz") {
                                extract_tar_xz_archive(&src_cl, &dst_cl)
                            } else if v_owned == "nomad_strip.tar.gz" {
                                extract_tar_gz_stripped(&src_cl, &dst_cl)
                            } else {
                                extract_tar_gz_archive(&src_cl, &dst_cl)
                            };
                            if r.is_ok() {
                                chmod_tree_exec(&dst_cl);
                            }
                            let _ = fs::remove_file(&src_cl);
                            r
                        }).await;
                        if let Err(e) = ex_res.map_err(|e| e.to_string()).and_then(|r| r) {
                            set_err(format!("Arşiv çıkarma hatası: {}", e)).await;
                            return;
                        }
                    } else if vext.ends_with(".AppImage") {
                        chmod_exec(&dst);
                    }
                }
                Err(e) if e == "__PAUSED__" => {
                    if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "paused".into(); t.speed_mbps = 0.0; }
                    return;
                }
                Err(e) => {
                    set_err(e).await;
                    return;
                }
            }
        }

        let mut map = downloads.write().await;
        if let Some(t) = map.get_mut(&item.id) {
            t.status = "done".into();
            if cum_bytes > 0 {
                t.downloaded_bytes = cum_bytes;
                t.total_bytes = cum_bytes;
            }
            if !last_sha.is_empty() { t.sha256 = Some(last_sha); }
            t.speed_mbps = 0.0;
        }
        return;
    }

    if let Some(rest) = item.url.strip_prefix("tar:") {
        let (turl, rel_dir) = rest.split_once('|').unwrap_or((rest, "09_OZEL_ARSIV/Siteler/archive"));
        let target_dir = usb_root.join(rel_dir);
        let tmp_tar = target_dir.with_extension("tar.tmp");
        let _ = fs::create_dir_all(&target_dir);
        match download_single_file(&client, &item.id, turl, &tmp_tar, item.size_mb, 0, &downloads, &cancels, "archive.tar").await {
            Ok((bytes, sha)) => {
                if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "verifying".into(); }
                let src = tmp_tar.clone();
                let dst = target_dir.clone();
                let ext = tokio::task::spawn_blocking(move || {
                    extract_tar_plain_archive(&src, &dst, false)?;
                    let _ = fs::remove_file(&src);
                    let _ = fs::write(dst.join("00_LIEC_KAYNAK.txt"), "Lessons In Electric Circuits open-source archive unpacked cleanly.\n");
                    Ok::<(), String>(())
                }).await;
                let mut map = downloads.write().await;
                if let Some(t) = map.get_mut(&item.id) {
                    match ext.map_err(|e| e.to_string()).and_then(|r| r) {
                        Ok(()) => {
                            t.status = "done".into();
                            t.downloaded_bytes = bytes;
                            t.total_bytes = bytes;
                            t.sha256 = Some(sha);
                            t.speed_mbps = 0.0;
                        }
                        Err(e) => {
                            t.status = "error".into();
                            t.error = Some(e);
                        }
                    }
                }
            }
            Err(e) if e == "__PAUSED__" => {
                if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "paused".into(); }
            }
            Err(e) => {
                if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "error".into(); t.error = Some(e); }
            }
        }
        return;
    }

    if let Some(rest) = item.url.strip_prefix("hf_pair:") {
        let parts: Vec<&str> = rest.split('|').collect();
        if parts.len() == 3 {
            let main_url = parts[0];
            let mm_url = parts[1];
            let mm_fname = parts[2];
            let main_dest = usb_root.join(&item.rel_path);
            let mm_dest = main_dest.parent().unwrap_or(&usb_root).join(mm_fname);
            let mut cum = 0u64;
            let mut last_sha = String::new();
            for (u, dst, mb_hint) in [(main_url, main_dest.clone(), item.size_mb.saturating_sub(950).max(500)), (mm_url, mm_dest, 950)] {
                match download_single_file(&client, &item.id, u, &dst, mb_hint, cum, &downloads, &cancels, "model.gguf").await {
                    Ok((b, s)) => { cum += b; last_sha = s; }
                    Err(e) if e == "__PAUSED__" => {
                        if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "paused".into(); t.speed_mbps = 0.0; }
                        return;
                    }
                    Err(e) => {
                        if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "error".into(); t.speed_mbps = 0.0; t.error = Some(e); }
                        return;
                    }
                }
            }
            let mut map = downloads.write().await;
            if let Some(t) = map.get_mut(&item.id) {
                t.status = "done".into();
                t.downloaded_bytes = cum;
                t.total_bytes = cum;
                t.sha256 = Some(last_sha);
                t.speed_mbps = 0.0;
            }
            return;
        }
    }

    if item.url == "biomed:pill_catalog" {
        crate::supervisor::ensure_runtime_scripts(&usb_root);
        let bio_dir = usb_root.join("04_YAPAY_ZEKA_USB/BioMed_ONNX");
        let (cache_dir, staged_ssd) = resolve_fast_stage_dir(&usb_root, "pill_build", 150);
        let db_path = bio_dir.join("pill_catalog.db");
        let db_build_target = if staged_ssd { cache_dir.join("pill_catalog.db") } else { db_path.clone() };
        let builder_py = bio_dir.join("biomed_builder.py");
        let Some(py_bin) = crate::ocr::find_python_bin(&usb_root) else {
            let _ = fs::remove_dir_all(&cache_dir);
            let mut map = downloads.write().await;
            if let Some(t) = map.get_mut(&item.id) {
                t.status = "error".into();
                t.error = Some("Python 3 bulunamadı (önce Taşınabilir Python paketini indirin)".into());
            }
            return;
        };

        let specs_dl: [(&str, &str, u64); 7] = [
            ("https://cdn.jsdelivr.net/gh/muratyasar7/titck-ilac-listesi@main/names.json", "titck_names.json", 2),
            ("https://download.open.fda.gov/drug/ndc/drug-ndc-0001-of-0001.json.zip", "drug-ndc-0001-of-0001.json.zip", 27),
            ("https://data.lhncbc.nlm.nih.gov/public/Pills/ALLXML/PillProjectDisc1.xml", "PillProjectDisc1.xml", 1),
            ("https://data.lhncbc.nlm.nih.gov/public/Pills/ALLXML/PillProjectDisc2.xml", "PillProjectDisc2.xml", 1),
            ("https://data.lhncbc.nlm.nih.gov/public/Pills/ALLXML/PillProjectDisc3.xml", "PillProjectDisc3.xml", 1),
            ("https://data.lhncbc.nlm.nih.gov/public/Pills/ALLXML/PillProjectDisc4.xml", "PillProjectDisc4.xml", 1),
            ("https://data.lhncbc.nlm.nih.gov/public/Pills/ALLXML/PillProjectDisc5.xml", "PillProjectDisc5.xml", 1),
        ];
        let jobs: Vec<(String, PathBuf, u64, String)> = specs_dl
            .iter()
            .map(|(u, fname, mb)| (u.to_string(), cache_dir.join(fname), *mb, fname.to_string()))
            .collect();
        let cum = match download_batch_parallel(&client, &item.id, jobs, 0, 4, &downloads, &cancels, false).await {
            Ok((dl, _, _)) => dl,
            Err(e) if e == "__PAUSED__" => {
                if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "paused".into(); t.speed_mbps = 0.0; }
                return;
            }
            Err(e) => {
                let _ = fs::remove_dir_all(&cache_dir);
                if let Some(t) = downloads.write().await.get_mut(&item.id) {
                    t.status = "error".into();
                    t.error = Some(e);
                    t.speed_mbps = 0.0;
                }
                return;
            }
        };
        let titck_p = cache_dir.join("titck_names.json");
        let ndc_p = cache_dir.join("drug-ndc-0001-of-0001.json.zip");
        if !titck_p.is_file() && !ndc_p.is_file() {
            let _ = fs::remove_dir_all(&cache_dir);
            let mut map = downloads.write().await;
            if let Some(t) = map.get_mut(&item.id) {
                t.status = "error".into();
                t.error = Some("TİTCK veya OpenFDA ilaç veri kaynakları indirilemedi".into());
            }
            return;
        }
        if let Some(t) = downloads.write().await.get_mut(&item.id) {
            t.status = "verifying".into();
        }
        let py_cl = py_bin.clone();
        let builder_cl = builder_py.clone();
        let db_cl = db_build_target.clone();
        let db_final = db_path.clone();
        let cache_cl = cache_dir.clone();
        let compile_res = tokio::task::spawn_blocking(move || -> Result<String, String> {
            let mut cmd = std::process::Command::new(&py_cl);
            cmd.env("PYTHONIOENCODING", "utf-8")
                .env("PYTHONUTF8", "1")
                .arg(&builder_cl)
                .arg("--db")
                .arg(&db_cl)
                .arg("--rebuild");
            if titck_p.is_file() { cmd.arg("--titck").arg(&titck_p); }
            if ndc_p.is_file() { cmd.arg("--openfda-ndc").arg(&ndc_p); }
            let mut xmls = Vec::new();
            for disc in 1..=5 {
                let xp = cache_cl.join(format!("PillProjectDisc{disc}.xml"));
                if xp.is_file() { xmls.push(xp); }
            }
            if !xmls.is_empty() {
                cmd.arg("--pillbox-xml");
                for xp in &xmls { cmd.arg(xp); }
            }
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            let out = cmd.output().map_err(|e| format!("biomed_builder çalıştırılamadı: {e}"))?;
            if !out.status.success() {
                let err_txt = String::from_utf8_lossy(&out.stderr);
                let _ = fs::remove_dir_all(&cache_cl);
                return Err(format!("SQLite FTS5 derleme hatası: {}", err_txt.trim()));
            }
            if db_cl != db_final {
                copy_file_atomic_buffered(&db_cl, &db_final)?;
            }
            let _ = fs::remove_dir_all(&cache_cl);
            Ok(compute_sha256(&db_final).unwrap_or_default())
        }).await;

        let mut map = downloads.write().await;
        if let Some(t) = map.get_mut(&item.id) {
            match compile_res.map_err(|e| e.to_string()).and_then(|r| r) {
                Ok(sha) => {
                    let final_sz = fs::metadata(&db_path).map(|m| m.len()).unwrap_or(cum);
                    t.status = "done".into();
                    t.downloaded_bytes = final_sz;
                    t.total_bytes = final_sz;
                    t.sha256 = Some(sha);
                    t.speed_mbps = 0.0;
                }
                Err(e) => {
                    t.status = "error".into();
                    t.error = Some(e);
                    t.speed_mbps = 0.0;
                }
            }
        }
        return;
    }

    if item.url == "biomed:flora_fungi" {
        crate::supervisor::ensure_runtime_scripts(&usb_root);
        let bio_dir = usb_root.join("04_YAPAY_ZEKA_USB/BioMed_ONNX");
        let cache_dir = bio_dir.join("_flora_cache");
        let _ = fs::create_dir_all(&cache_dir);
        let db_path = bio_dir.join("flora_fungi.db");
        let builder_py = bio_dir.join("flora_builder.py");
        let Some(py_bin) = crate::ocr::find_python_bin(&usb_root) else {
            let mut map = downloads.write().await;
            if let Some(t) = map.get_mut(&item.id) {
                t.status = "error".into();
                t.error = Some("Python 3 bulunamadı (önce Taşınabilir Python paketini indirin)".into());
            }
            return;
        };
        let df_zip = cache_dir.join("DanishFungi2024.zip");
        let dl_res = download_single_file(
            &client,
            &item.id,
            "http://ptak.felk.cvut.cz/plants/DanishFungiDataset/DanishFungi2024.zip",
            &df_zip,
            27,
            0,
            &downloads,
            &cancels,
            "DanishFungi2024.zip",
        )
        .await;
        let cum = match dl_res {
            Ok((dl, _)) => dl,
            Err(e) if e == "__PAUSED__" => {
                if let Some(t) = downloads.write().await.get_mut(&item.id) { t.status = "paused".into(); t.speed_mbps = 0.0; }
                return;
            }
            Err(e) => {
                let mut map = downloads.write().await;
                if let Some(t) = map.get_mut(&item.id) {
                    t.status = "error".into();
                    t.error = Some(e);
                }
                return;
            }
        };
        if let Some(t) = downloads.write().await.get_mut(&item.id) {
            t.status = "verifying".into();
        }
        let nomad_cand1 = usb_root.join("03_PDF_KITAP_KUTUPHANESI/04_NOMAD_SAGLIK_JSON/natural_remedies.json");
        let nomad_cand2 = usb_root.join("06_TASINABILIR_YAZILIMLAR/Project_NOMAD/collections/natural_remedies.json");
        let nomad_opt = if nomad_cand1.is_file() {
            Some(nomad_cand1)
        } else if nomad_cand2.is_file() {
            Some(nomad_cand2)
        } else {
            None
        };
        let py_cl = py_bin.clone();
        let builder_cl = builder_py.clone();
        let db_cl = db_path.clone();
        let cache_cl = cache_dir.clone();
        let compile_res = tokio::task::spawn_blocking(move || -> Result<String, String> {
            let mut cmd = std::process::Command::new(&py_cl);
            cmd.env("PYTHONIOENCODING", "utf-8")
                .env("PYTHONUTF8", "1")
                .arg(&builder_cl)
                .arg("--db")
                .arg(&db_cl)
                .arg("--danish-zip")
                .arg(&df_zip)
                .arg("--rebuild");
            if let Some(np) = nomad_opt {
                cmd.arg("--nomad-json").arg(np);
            }
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            let out = cmd.output().map_err(|e| format!("flora_builder çalıştırılamadı: {e}"))?;
            let _ = fs::remove_dir_all(&cache_cl);
            if !out.status.success() {
                return Err(format!("flora_fungi.db derleme hatası: {}", String::from_utf8_lossy(&out.stderr).trim()));
            }
            Ok(compute_sha256(&db_cl).unwrap_or_default())
        })
        .await;

        let mut map = downloads.write().await;
        if let Some(t) = map.get_mut(&item.id) {
            match compile_res.map_err(|e| e.to_string()).and_then(|r| r) {
                Ok(sha) => {
                    let final_sz = fs::metadata(&db_path).map(|m| m.len()).unwrap_or(cum);
                    t.status = "done".into();
                    t.downloaded_bytes = final_sz;
                    t.total_bytes = final_sz;
                    t.sha256 = Some(sha);
                    t.speed_mbps = 0.0;
                }
                Err(e) => {
                    t.status = "error".into();
                    t.error = Some(e);
                    t.speed_mbps = 0.0;
                }
            }
        }
        return;
    }

    if item.url == "dem:tr_srtm3" {
        let dem_dir = usb_root.join("02_HARITALAR_VE_POI/Web_Harita/dem_srtm");
        if let Err(e) = fs::create_dir_all(&dem_dir) {
            if let Some(t) = downloads.write().await.get_mut(&item.id) {
                t.status = "error".into();
                t.error = Some(format!("DEM klasörü oluşturulamadı: {e}"));
            }
            return;
        }
        let mut candidates = Vec::with_capacity(160);
        for lat in 35..=42 {
            for lon in 25..=44 {
                let ns = format!("N{:02}", lat);
                let tile = format!("{ns}E{:03}", lon);
                candidates.push((ns, tile));
            }
        }
        let cum_bytes = Arc::new(AtomicU64::new(0));
        let net_failures = Arc::new(AtomicUsize::new(0));
        let saved_tiles = Arc::new(AtomicUsize::new(0));
        let start_t = Instant::now();

        let _ = stream::iter(candidates.into_iter())
            .map(|(ns, tile)| {
                let c = client.clone();
                let dd = dem_dir.clone();
                let cum_b = cum_bytes.clone();
                let nf = net_failures.clone();
                let st_cnt = saved_tiles.clone();
                let dl_m = downloads.clone();
                let cn_m = cancels.clone();
                let tid = item.id.clone();
                async move {
                    if cn_m.read().await.contains(&tid) {
                        return;
                    }
                    let dst = dd.join(format!("{tile}.hgt.gz"));
                    let raw_dst = dd.join(format!("{tile}.hgt"));
                    if let Ok(m) = fs::metadata(&dst) {
                        if m.is_file() && m.len() >= 50_000 {
                            cum_b.fetch_add(m.len(), Ordering::Relaxed);
                            st_cnt.fetch_add(1, Ordering::Relaxed);
                            return;
                        }
                    }
                    if let Ok(m) = fs::metadata(&raw_dst) {
                        if m.is_file() && m.len() >= 500_000 {
                            cum_b.fetch_add(m.len(), Ordering::Relaxed);
                            st_cnt.fetch_add(1, Ordering::Relaxed);
                            return;
                        }
                    }
                    let u = format!("https://s3.amazonaws.com/elevation-tiles-prod/skadi/{ns}/{tile}.hgt.gz");
                    match c.get(&u).timeout(Duration::from_secs(30)).send().await {
                        Ok(resp) if resp.status() == reqwest::StatusCode::NOT_FOUND => return,
                        Ok(resp) if resp.status().is_success() => {
                            if let Ok(bytes) = resp.bytes().await {
                                let ds = tokio::task::spawn_blocking(move || crate::dem::downsample_srtm1_to_srtm3_gz(&bytes)).await;
                                if let Ok(Ok(gz_out)) = ds {
                                    let part = dd.join(format!("{tile}.hgt.gz.part"));
                                    if fs::write(&part, &gz_out).is_ok() && fs::rename(&part, &dst).is_ok() {
                                        let cur = cum_b.fetch_add(gz_out.len() as u64, Ordering::Relaxed) + gz_out.len() as u64;
                                        st_cnt.fetch_add(1, Ordering::Relaxed);
                                        let dt = start_t.elapsed().as_secs_f64().max(0.1);
                                        let mbps = (cur as f64 / 1_048_576.0) / dt;
                                        if let Some(t) = dl_m.write().await.get_mut(&tid) {
                                            t.downloaded_bytes = cur;
                                            t.speed_mbps = (mbps * 100.0).round() / 100.0;
                                            t.mirror_note = Some("⚡ 12x paralel DEM karoları".into());
                                        }
                                    }
                                }
                            }
                        }
                        Ok(_) | Err(_) => {
                            nf.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
            })
            .buffer_unordered(12)
            .collect::<Vec<_>>()
            .await;

        if cancels.read().await.contains(&item.id) {
            if let Some(t) = downloads.write().await.get_mut(&item.id) {
                t.status = "paused".into();
                t.speed_mbps = 0.0;
            }
            return;
        }

        let tot_saved = saved_tiles.load(Ordering::Relaxed);
        let tot_nf = net_failures.load(Ordering::Relaxed);
        let tot_cum = cum_bytes.load(Ordering::Relaxed);
        let mut map = downloads.write().await;
        if let Some(t) = map.get_mut(&item.id) {
            if tot_saved >= 5 {
                t.status = "done".into();
                t.downloaded_bytes = tot_cum;
                t.total_bytes = tot_cum;
                t.speed_mbps = 0.0;
            } else {
                t.status = "error".into();
                t.speed_mbps = 0.0;
                t.error = Some(format!(
                    "SRTM DEM karoları indirilemedi (kaydedilen: {tot_saved}, ağ hatası: {tot_nf})"
                ));
            }
        }
        return;
    }

    if item.url == "map:geonames_global" {
        crate::supervisor::ensure_runtime_scripts(&usb_root);
        let data_dir = usb_root.join("02_HARITALAR_VE_POI/Web_Harita/data");
        let _ = fs::create_dir_all(&data_dir);
        let zip_cache = data_dir.join("_cache_cities500.zip");
        let db_part = data_dir.join("geonames_global.sqlite.part");
        let db_final = data_dir.join("geonames_global.sqlite");
        let builder_py = usb_root.join("04_YAPAY_ZEKA_USB/BioMed_ONNX/geonames_builder.py");
        let Some(py_bin) = crate::ocr::find_python_bin(&usb_root) else {
            if let Some(t) = downloads.write().await.get_mut(&item.id) {
                t.status = "error".into();
                t.error = Some("Python 3 bulunamadı (önce Taşınabilir Python paketini indirin)".into());
            }
            return;
        };
        let dl_res = download_single_file(
            &client,
            &item.id,
            "https://download.geonames.org/export/dump/cities500.zip",
            &zip_cache,
            14,
            0,
            &downloads,
            &cancels,
            "cities500.zip",
        )
        .await;
        if let Err(e) = dl_res {
            let _ = fs::remove_file(&zip_cache);
            if let Some(t) = downloads.write().await.get_mut(&item.id) {
                if e == "__PAUSED__" {
                    t.status = "paused".into();
                } else {
                    t.status = "error".into();
                    t.error = Some(e);
                }
                t.speed_mbps = 0.0;
            }
            return;
        }
        if let Some(t) = downloads.write().await.get_mut(&item.id) {
            t.status = "verifying".into();
        }
        let build_res = tokio::task::spawn_blocking(move || -> Result<(u64, String), String> {
            let mut cmd = std::process::Command::new(&py_bin);
            cmd.arg(&builder_py)
                .arg("--db")
                .arg(&db_part)
                .arg("--cities-zip")
                .arg(&zip_cache)
                .arg("--rebuild");
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            let out = cmd.output().map_err(|e| format!("geonames_builder çalıştırılamadı: {e}"))?;
            let _ = fs::remove_file(&zip_cache);
            if !out.status.success() {
                let _ = fs::remove_file(&db_part);
                return Err(format!("GeoNames FTS5 derleme hatası: {}", String::from_utf8_lossy(&out.stderr).trim()));
            }
            let sz = fs::metadata(&db_part).map(|m| m.len()).unwrap_or(0);
            if sz <= 2_000_000 {
                let _ = fs::remove_file(&db_part);
                return Err(format!("Oluşan GeoNames veritabanı beklenenden küçük ({sz} bayt)"));
            }
            if db_final.is_file() {
                let _ = fs::remove_file(&db_final);
            }
            fs::rename(&db_part, &db_final).map_err(|e| format!("Veritabanı taşınamadı: {e}"))?;
            let sha = compute_sha256(&db_final).unwrap_or_default();
            Ok((sz, sha))
        })
        .await;
        let mut map = downloads.write().await;
        if let Some(t) = map.get_mut(&item.id) {
            match build_res.map_err(|e| e.to_string()).and_then(|r| r) {
                Ok((sz, sha)) => {
                    t.status = "done".into();
                    t.downloaded_bytes = sz;
                    t.total_bytes = sz;
                    t.sha256 = Some(sha);
                    t.speed_mbps = 0.0;
                }
                Err(e) => {
                    t.status = "error".into();
                    t.error = Some(e);
                    t.speed_mbps = 0.0;
                }
            }
        }
        return;
    }

    if item.url == "pmtiles:world_z0_z8" || item.url == "pmtiles:emea_z0_z14" {
        let is_emea = item.url == "pmtiles:emea_z0_z14";
        let data_dir = usb_root.join("02_HARITALAR_VE_POI/Web_Harita/data");
        let tools_dir = usb_root.join("06_TASINABILIR_YAZILIMLAR/Harita_Araclari");
        let _ = fs::create_dir_all(&data_dir);
        let _ = fs::create_dir_all(&tools_dir);

        let pm_exe = tools_dir.join(if cfg!(target_os = "windows") { "pmtiles.exe" } else { "pmtiles" });
        if !pm_exe.is_file() {
            let rel_res = resolve_github_latest_json(&client, "protomaps/go-pmtiles").await;
            let asset_res = rel_res.and_then(|json| {
                let os_tag = if cfg!(target_os = "windows") { "Windows" } else { "Linux" };
                let arch_tag = if cfg!(target_arch = "aarch64") { "arm64" } else { "x86_64" };
                let ext = if cfg!(target_os = "windows") { ".zip" } else { ".tar.gz" };
                pick_github_asset_from_json(&json, &[os_tag, arch_tag], &[], ext)
                    .ok_or_else(|| format!("go-pmtiles ({os_tag}/{arch_tag}{ext}) sürümü bulunamadı"))
            });
            let (asset_name, asset_url) = match asset_res {
                Ok(v) => v,
                Err(e) => {
                    if let Some(t) = downloads.write().await.get_mut(&item.id) {
                        t.status = "error".into();
                        t.error = Some(e);
                    }
                    return;
                }
            };
            let arc_path = tools_dir.join(&asset_name);
            match download_single_file(&client, &item.id, &asset_url, &arc_path, 6, 0, &downloads, &cancels, "go-pmtiles").await {
                Ok(_) => {
                    let td = tools_dir.clone();
                    let ap = arc_path.clone();
                    let exe_cl = pm_exe.clone();
                    let ex_res = tokio::task::spawn_blocking(move || -> Result<(), String> {
                        if ap.to_string_lossy().to_ascii_lowercase().ends_with(".zip") {
                            extract_zip_archive(&ap, &td)?;
                        } else {
                            extract_tar_gz_archive(&ap, &td)?;
                        }
                        let _ = fs::remove_file(&ap);
                        #[cfg(unix)]
                        if exe_cl.is_file() {
                            use std::os::unix::fs::PermissionsExt;
                            let _ = fs::set_permissions(&exe_cl, fs::Permissions::from_mode(0o755));
                        }
                        if !exe_cl.is_file() {
                            return Err("go-pmtiles çıkarıldı ancak çalıştırılabilir dosya bulunamadı".into());
                        }
                        Ok(())
                    })
                    .await;
                    if let Err(e) = ex_res.map_err(|e| e.to_string()).and_then(|r| r) {
                        if let Some(t) = downloads.write().await.get_mut(&item.id) {
                            t.status = "error".into();
                            t.error = Some(e);
                        }
                        return;
                    }
                }
                Err(e) => {
                    let _ = fs::remove_file(&arc_path);
                    if let Some(t) = downloads.write().await.get_mut(&item.id) {
                        t.status = if e == "__PAUSED__" { "paused".into() } else { "error".into() };
                        if e != "__PAUSED__" {
                            t.error = Some(e);
                        }
                    }
                    return;
                }
            }
        }

        let build_url_res: Result<String, String> = async {
            let txt = client
                .get("https://build-metadata.protomaps.dev/builds.json")
                .timeout(std::time::Duration::from_secs(30))
                .send()
                .await
                .map_err(|e| format!("Protomaps build listesi alınamadı: {e}"))?
                .error_for_status()
                .map_err(|e| format!("Protomaps HTTP hatası: {e}"))?
                .text()
                .await
                .map_err(|e| format!("Protomaps JSON okunamadı: {e}"))?;
            let val: serde_json::Value = serde_json::from_str(&txt).map_err(|e| format!("Protomaps JSON hatası: {e}"))?;
            let arr = val.as_array().ok_or("Protomaps build dizisi boş")?;
            let latest = arr
                .iter()
                .filter_map(|x| x["key"].as_str())
                .filter(|k| k.ends_with(".pmtiles"))
                .max()
                .ok_or("Geçerli Protomaps .pmtiles build anahtarı bulunamadı")?;
            Ok(format!("https://build.protomaps.com/{latest}"))
        }
        .await;
        let src_pm_url = match build_url_res {
            Ok(u) => u,
            Err(e) => {
                if let Some(t) = downloads.write().await.get_mut(&item.id) {
                    t.status = "error".into();
                    t.error = Some(e);
                }
                return;
            }
        };

        let dst_final = usb_root.join(&item.rel_path);
        let dst_part = data_dir.join(format!("{}.part", dst_final.file_name().unwrap().to_string_lossy()));
        let expected_total = item.size_mb.saturating_mul(1024 * 1024);
        {
            let mut map = downloads.write().await;
            if let Some(t) = map.get_mut(&item.id) {
                t.status = "downloading".into();
                t.url = src_pm_url.clone();
                t.total_bytes = expected_total;
            }
        }

        let mut cmd = std::process::Command::new(&pm_exe);
        cmd.arg("extract").arg(&src_pm_url).arg(&dst_part);
        if is_emea {
            cmd.arg("--bbox=-26,12,65,72.5").arg("--maxzoom=14");
        } else {
            cmd.arg("--maxzoom=8");
        }
        cmd.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                if let Some(t) = downloads.write().await.get_mut(&item.id) {
                    t.status = "error".into();
                    t.error = Some(format!("pmtiles extract başlatılamadı: {e}"));
                }
                return;
            }
        };

        let t_start = std::time::Instant::now();
        let mut canceled = false;
        let exit_ok = loop {
            if cancels.read().await.contains(&item.id) {
                let _ = child.kill();
                let _ = child.wait();
                canceled = true;
                break false;
            }
            let cur_sz = fs::metadata(&dst_part).map(|m| m.len()).unwrap_or(0);
            let dt = t_start.elapsed().as_secs_f64().max(0.2);
            let mbps = (cur_sz as f64 / (1024.0 * 1024.0)) / dt;
            if let Some(t) = downloads.write().await.get_mut(&item.id) {
                t.downloaded_bytes = cur_sz;
                t.total_bytes = expected_total.max(cur_sz);
                t.speed_mbps = mbps;
            }
            match child.try_wait() {
                Ok(Some(status)) => break status.success(),
                Ok(None) => tokio::time::sleep(std::time::Duration::from_millis(800)).await,
                Err(_) => break false,
            }
        };
        if canceled {
            if let Some(t) = downloads.write().await.get_mut(&item.id) {
                t.status = "paused".into();
                t.speed_mbps = 0.0;
            }
            return;
        }
        let min_bytes = if is_emea { 500_000_000u64 } else { 50_000_000u64 };
        let final_sz = fs::metadata(&dst_part).map(|m| m.len()).unwrap_or(0);
        if exit_ok && final_sz > min_bytes {
            if dst_final.is_file() {
                let _ = fs::remove_file(&dst_final);
            }
            if let Err(e) = fs::rename(&dst_part, &dst_final) {
                if let Some(t) = downloads.write().await.get_mut(&item.id) {
                    t.status = "error".into();
                    t.error = Some(format!("PMTiles dosyası taşınamadı: {e}"));
                }
                return;
            }
            let sha = if final_sz < 3_000_000_000 {
                let df = dst_final.clone();
                tokio::task::spawn_blocking(move || compute_sha256(&df).ok()).await.ok().flatten()
            } else {
                None
            };
            if let Some(t) = downloads.write().await.get_mut(&item.id) {
                t.status = "done".into();
                t.downloaded_bytes = final_sz;
                t.total_bytes = final_sz;
                t.sha256 = sha;
                t.speed_mbps = 0.0;
            }
        } else {
            let mut err_msg = String::new();
            if let Some(mut se) = child.stderr.take() {
                use std::io::Read;
                let _ = se.read_to_string(&mut err_msg);
            }
            if let Some(t) = downloads.write().await.get_mut(&item.id) {
                t.status = "error".into();
                t.speed_mbps = 0.0;
                t.error = Some(format!(
                    "Protomaps PMTiles extract tamamlanamadı ({final_sz} bayt): {}",
                    err_msg.trim().chars().take(240).collect::<String>()
                ));
            }
        }
        return;
    }

    // Resolve dynamic mirrors (Kiwix directories, GitHub releases, F-Droid API)
    let mut final_url = item.url.clone();
    let mut dest = usb_root.join(&item.rel_path);
    if item.url.starts_with("kiwix:") {
        match resolve_kiwix_live(&client, &item.url).await {
            Ok((u, fname)) => {
                final_url = u;
                if let Some(p) = dest.parent() {
                    dest = p.join(&fname);
                }
            }
            Err(e) => {
                let mut map = downloads.write().await;
                if let Some(t) = map.get_mut(&item.id) {
                    t.status = "error".into();
                    t.error = Some(e);
                }
                return;
            }
        }
    } else if item.url.starts_with("fdroid:") {
        let pkg = item.url.trim_start_matches("fdroid:");
        match resolve_fdroid_live(&client, pkg).await {
            Ok(u) => final_url = u,
            Err(e) => {
                let mut map = downloads.write().await;
                if let Some(t) = map.get_mut(&item.id) {
                    t.status = "error".into();
                    t.error = Some(e);
                }
                return;
            }
        }
    } else if item.url.starts_with("github:") {
        match resolve_github_apk(&client, &item.url).await {
            Ok(u) => final_url = u,
            Err(e) => {
                let mut map = downloads.write().await;
                if let Some(t) = map.get_mut(&item.id) {
                    t.status = "error".into();
                    t.error = Some(e);
                }
                return;
            }
        }
    }

    let final_rel = dest.strip_prefix(&usb_root).unwrap_or(&dest).to_string_lossy().replace('\\', "/");
    let live_torrent_url = if final_url.starts_with("https://") && final_url.ends_with(".zim") {
        Some(format!("{final_url}.torrent"))
    } else {
        item.torrent_url.clone()
    };
    {
        let mut map = downloads.write().await;
        if let Some(t) = map.get_mut(&item.id) {
            t.url = final_url.clone();
            t.rel_path = final_rel.clone();
            if live_torrent_url.is_some() {
                t.torrent_url = live_torrent_url.clone();
            }
        }
    }

    if item.download_method == "torrent" {
        if let Some(tor_url) = live_torrent_url {
            let mut extra_http = vec![final_url.clone()];
            if is_kiwix_zim_url(&final_url) {
                let canon = canonical_kiwix_zim_url(&final_url).unwrap_or_else(|| final_url.clone());
                for m in expand_kiwix_known_mirrors(&canon) {
                    if !extra_http.contains(&m) {
                        extra_http.push(m);
                    }
                }
            }
            download_torrent_task(
                usb_root.clone(),
                item.id.clone(),
                final_rel.clone(),
                item.size_mb,
                client.clone(),
                extra_http,
                downloads.clone(),
                cancels.clone(),
                tor_url,
            )
            .await;
            return;
        }
    }

    match download_single_file(&client, &item.id, &final_url, &dest, item.size_mb, 0, &downloads, &cancels, &final_rel).await {
        Ok((dl, sha)) => {
            let mut map = downloads.write().await;
            if let Some(t) = map.get_mut(&item.id) {
                t.status = "done".into();
                t.downloaded_bytes = dl;
                t.total_bytes = dl;
                t.sha256 = Some(sha);
            }
        }
        Err(e) => {
            let mut map = downloads.write().await;
            if let Some(t) = map.get_mut(&item.id) {
                if e == "__PAUSED__" {
                    t.status = "paused".into();
                } else {
                    t.status = "error".into();
                    t.error = Some(e);
                }
            }
        }
    }
}

/// Verilen klasör ve alt klasörlerinde (en fazla 3 seviye) dosya adına göre arama yapar.
fn find_file_by_name(root: &Path, name: &str) -> Option<PathBuf> {
    fn walk(dir: &Path, name: &str, depth: u8) -> Option<PathBuf> {
        if depth == 0 {
            return None;
        }
        let rd = fs::read_dir(dir).ok()?;
        let mut subdirs = Vec::new();
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_file() {
                if p.file_name().and_then(|s| s.to_str()) == Some(name) {
                    return Some(p);
                }
            } else if p.is_dir() {
                subdirs.push(p);
            }
        }
        for sd in subdirs {
            if let Some(found) = walk(&sd, name, depth - 1) {
                return Some(found);
            }
        }
        None
    }
    walk(root, name, 4)
}

/// Yerleşik Saf Rust BitTorrent (BEP-3/BEP-15) + WebSeed (BEP-19) motoruyla .torrent indirir.
async fn download_torrent_task(
    dl_root: PathBuf,
    item_id: String,
    item_rel_path: String,
    _item_size_mb: u64,
    client: reqwest::Client,
    extra_http_urls: Vec<String>,
    downloads: DownloadMap,
    cancels: CancelFlags,
    torrent_url: String,
) {
    let target_path = dl_root.join(&item_rel_path);
    if let Some(parent) = target_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let part_path = PathBuf::from(format!("{}.part", target_path.display()));

    // Try primary .torrent URL plus mirror fallback .torrent URLs
    let mut tor_cands = vec![torrent_url.clone()];
    let raw_no_tor = torrent_url.trim_end_matches(".torrent");
    if is_kiwix_zim_url(raw_no_tor) {
        let canon = canonical_kiwix_zim_url(raw_no_tor).unwrap_or_else(|| raw_no_tor.to_string());
        for m in expand_kiwix_known_mirrors(&canon) {
            let tu = format!("{m}.torrent");
            if !tor_cands.contains(&tu) {
                tor_cands.push(tu);
            }
        }
    }

    let mut meta_opt = None;
    let mut fetch_err = String::from("Torrent dosyası indirilemedi");
    for tu in &tor_cands {
        if cancels.read().await.contains(&item_id) {
            if let Some(t) = downloads.write().await.get_mut(&item_id) {
                t.status = "paused".into();
            }
            return;
        }
        match client.get(tu).timeout(std::time::Duration::from_secs(20)).send().await {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(bytes) = resp.bytes().await {
                    match crate::torrent::parse_torrent_bytes(&bytes) {
                        Ok(meta) => {
                            meta_opt = Some(meta);
                            break;
                        }
                        Err(e) => {
                            fetch_err = format!("Geçersiz torrent metadatası ({tu}): {e}");
                        }
                    }
                }
            }
            Ok(resp) => {
                fetch_err = format!("Torrent HTTP {} ({tu})", resp.status());
            }
            Err(e) => {
                fetch_err = format!("Torrent bağlantı hatası ({tu}): {e}");
            }
        }
    }

    let Some(meta) = meta_opt else {
        // If .torrent metadata is temporarily unavailable on Kiwix mirrors, fallback seamlessly to multi-mirror HTTP download
        if let Some(direct_u) = extra_http_urls.first() {
            if direct_u.starts_with("https://") {
                match download_single_file(
                    &client,
                    &item_id,
                    direct_u,
                    &target_path,
                    _item_size_mb,
                    0,
                    &downloads,
                    &cancels,
                    &item_rel_path,
                )
                .await
                {
                    Ok((dl, sha)) => {
                        let mut map = downloads.write().await;
                        if let Some(t) = map.get_mut(&item_id) {
                            t.status = "done".into();
                            t.downloaded_bytes = dl;
                            t.total_bytes = dl;
                            t.sha256 = Some(sha);
                        }
                        return;
                    }
                    Err(e) => {
                        let mut map = downloads.write().await;
                        if let Some(t) = map.get_mut(&item_id) {
                            if e == "__PAUSED__" {
                                t.status = "paused".into();
                            } else {
                                t.status = "error".into();
                                t.error = Some(format!("{fetch_err} | HTTP yedek de başarısız: {e}"));
                            }
                        }
                        return;
                    }
                }
            }
        }
        let mut map = downloads.write().await;
        if let Some(t) = map.get_mut(&item_id) {
            t.status = "error".into();
            t.error = Some(fetch_err);
        }
        return;
    };

    match crate::torrent::download_with_native_torrent(
        &item_id,
        &meta,
        &extra_http_urls,
        &part_path,
        &target_path,
        &client,
        &downloads,
        &cancels,
    )
    .await
    {
        Ok(()) => {
            if let Some(t) = downloads.write().await.get_mut(&item_id) {
                t.status = "verifying".into();
            }
            let tp_c = target_path.clone();
            let sha = tokio::task::spawn_blocking(move || compute_sha256(&tp_c).ok())
                .await
                .ok()
                .flatten();
            let sz = fs::metadata(&target_path).map(|m| m.len()).unwrap_or(meta.total_length);
            if let Some(t) = downloads.write().await.get_mut(&item_id) {
                t.downloaded_bytes = sz;
                t.total_bytes = sz;
                t.sha256 = sha;
                t.status = "done".into();
                t.error = None;
            }
            let dl_c = dl_root.clone();
            let _ = tokio::task::spawn_blocking(move || {
                crate::supervisor::ensure_runtime_scripts(&dl_c);
            })
            .await;
        }
        Err(e) => {
            let mut map = downloads.write().await;
            if let Some(t) = map.get_mut(&item_id) {
                if e == "DURDURULDU" || e == "__PAUSED__" {
                    t.status = "paused".into();
                } else {
                    t.status = "error".into();
                    t.error = Some(e);
                }
            }
        }
    }
}

pub fn compute_sha256(path: &Path) -> std::io::Result<String> {
    let mut f = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 { break; }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn preset_solver_fills_every_tier_and_lang_accurately() {
        let items = build_catalog_for_root(Path::new("/nonexistent_usb_empty_test"));
        for (tier, min_gb, max_gb) in [
            ("16g", 11, 13),
            ("32g", 24, 26),
            ("64g", 48, 53),
            ("128g", 96, 105),
            ("256g", 195, 210),
            ("512g", 400, 420),
        ] {
            for lang in ["both", "tr", "en"] {
                let sol = solve_preset_detailed(&items, tier, lang);
                let gb = sol.total_mb / 1024;
                assert!(
                    gb >= min_gb && gb <= max_gb,
                    "tier={tier} lang={lang} unexpected size {gb} GB ({} MB)",
                    sol.total_mb
                );
                let wiki_en_count = sol.selected.iter().filter(|x| x.starts_with("zim_wiki_en_") && !x.contains("med")).count();
                assert!(wiki_en_count <= 1, "tier={tier} lang={lang} duplicate wiki EN editions");
            }
        }
        let s512 = solve_preset_detailed(&items, "512g", "both");
        assert!(s512.selected.contains(&"zim_survivorlibrary".to_string()));
        assert!(s512.selected.contains(&"zim_wiki_en_maxi".to_string()));
        assert!(s512.selected.contains(&"zim_wiki_tr".to_string()));
    }

    #[tokio::test]
    async fn parallel_range_downloader_reassembles_exact_sha256() {
        // 10 MiB payload >= PARALLEL_THRESHOLD with valid ZIM magic header
        let total_sz: usize = 10 * 1024 * 1024;
        let mut payload = vec![0xA5u8; total_sz];
        payload[..4].copy_from_slice(b"ZIM\x04");
        for (i, b) in payload.iter_mut().enumerate().skip(16) {
            *b = ((i * 31 + 7) & 0xFF) as u8;
        }
        let expected_sha = {
            let mut h = Sha256::new();
            h.update(&payload);
            hex::encode(h.finalize())
        };
        let payload = Arc::new(payload);

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let p_srv = payload.clone();
        let srv = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else { break; };
                let p_c = p_srv.clone();
                tokio::spawn(async move {
                    let mut req_buf = vec![0u8; 4096];
                    let n = sock.read(&mut req_buf).await.unwrap_or(0);
                    let req_s = String::from_utf8_lossy(&req_buf[..n]);
                    let first_line = req_s.lines().next().unwrap_or("");
                    let is_head = first_line.starts_with("HEAD ");
                    let range_line = req_s
                        .lines()
                        .find(|l| l.to_ascii_lowercase().starts_with("range:"))
                        .and_then(|l| l.split_once(':').map(|x| x.1.trim().to_string()));
                    if let Some(rl) = range_line.and_then(|r| r.strip_prefix("bytes=").map(|s| s.to_string())) {
                        let mut parts = rl.split('-');
                        let s: usize = parts.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                        let e: usize = parts.next().and_then(|x| if x.is_empty() { None } else { x.parse().ok() }).unwrap_or(p_c.len() - 1).min(p_c.len() - 1);
                        let slice = &p_c[s..=e];
                        let hdr = format!(
                            "HTTP/1.1 206 Partial Content\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {}-{}/{}\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n",
                            s, e, p_c.len(), slice.len()
                        );
                        let _ = sock.write_all(hdr.as_bytes()).await;
                        if !is_head {
                            let _ = sock.write_all(slice).await;
                        }
                    } else {
                        let hdr = format!(
                            "HTTP/1.1 200 OK\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n",
                            p_c.len()
                        );
                        let _ = sock.write_all(hdr.as_bytes()).await;
                        if !is_head {
                            let _ = sock.write_all(&p_c).await;
                        }
                    }
                });
            }
        });

        let tmp = std::env::temp_dir().join(format!("sig_dl_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp);
        let dest = tmp.join("sample.zim");
        let client = reqwest::Client::builder().pool_max_idle_per_host(12).build().unwrap();
        let downloads: DownloadMap = Arc::new(RwLock::new(HashMap::new()));
        downloads.write().await.insert("t1".into(), DownloadTask {
            id: "t1".into(),
            name: "sample".into(),
            rel_path: "sample.zim".into(),
            url: format!("http://{}/sample.zim", addr),
            torrent_url: None,
            downloaded_bytes: 0,
            total_bytes: total_sz as u64,
            status: "downloading".into(),
            speed_mbps: 0.0,
            sha256: None,
            error: None,
            mirror_note: None,
            download_method: "direct".into(),
        });
        let cancels: CancelFlags = Arc::new(RwLock::new(HashSet::new()));

        let res = download_single_file(
            &client,
            "t1",
            &format!("http://{}/sample.zim", addr),
            &dest,
            10,
            0,
            &downloads,
            &cancels,
            "sample.zim",
        )
        .await;

        srv.abort();
        let (got_bytes, got_sha) = res.expect("parallel download should succeed");
        assert_eq!(got_bytes, total_sz as u64);
        assert_eq!(got_sha, expected_sha);
        assert!(!PathBuf::from(format!("{}.part.segs", dest.display())).exists());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn parallel_range_downloader_resumes_from_partial_file() {
        let total_sz: usize = 9 * 1024 * 1024 + 12345;
        let mut payload = vec![0x5Au8; total_sz];
        payload[..4].copy_from_slice(b"ZIM\x04");
        for (i, b) in payload.iter_mut().enumerate().skip(16) {
            *b = ((i * 17 + 3) & 0xFF) as u8;
        }
        let expected_sha = {
            let mut h = Sha256::new();
            h.update(&payload);
            hex::encode(h.finalize())
        };
        let payload = Arc::new(payload);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let p_srv = payload.clone();
        let srv = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else { break; };
                let p_c = p_srv.clone();
                tokio::spawn(async move {
                    let mut req_buf = vec![0u8; 4096];
                    let n = sock.read(&mut req_buf).await.unwrap_or(0);
                    let req_s = String::from_utf8_lossy(&req_buf[..n]);
                    let first_line = req_s.lines().next().unwrap_or("");
                    let is_head = first_line.starts_with("HEAD ");
                    let range_line = req_s
                        .lines()
                        .find(|l| l.to_ascii_lowercase().starts_with("range:"))
                        .and_then(|l| l.split_once(':').map(|x| x.1.trim().to_string()));
                    if let Some(rl) = range_line.and_then(|r| r.strip_prefix("bytes=").map(|s| s.to_string())) {
                        let mut parts = rl.split('-');
                        let s: usize = parts.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                        let e: usize = parts.next().and_then(|x| if x.is_empty() { None } else { x.parse().ok() }).unwrap_or(p_c.len() - 1).min(p_c.len() - 1);
                        let slice = &p_c[s..=e];
                        let hdr = format!(
                            "HTTP/1.1 206 Partial Content\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {}-{}/{}\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n",
                            s, e, p_c.len(), slice.len()
                        );
                        let _ = sock.write_all(hdr.as_bytes()).await;
                        if !is_head {
                            let _ = sock.write_all(slice).await;
                        }
                    } else {
                        let hdr = format!(
                            "HTTP/1.1 200 OK\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n",
                            p_c.len()
                        );
                        let _ = sock.write_all(hdr.as_bytes()).await;
                        if !is_head {
                            let _ = sock.write_all(&p_c).await;
                        }
                    }
                });
            }
        });

        let tmp = std::env::temp_dir().join(format!("sig_dl_resume_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp);
        let dest = tmp.join("resumed.zim");
        let part = tmp.join("resumed.zim.part");
        let split_at = 3 * 1024 * 1024 + 555;
        fs::write(&part, &payload[..split_at]).unwrap();

        let client = reqwest::Client::builder().http1_only().pool_max_idle_per_host(16).build().unwrap();
        let downloads: DownloadMap = Arc::new(RwLock::new(HashMap::new()));
        downloads.write().await.insert("t2".into(), DownloadTask {
            id: "t2".into(),
            name: "resumed".into(),
            rel_path: "resumed.zim".into(),
            url: format!("http://{}/resumed.zim", addr),
            torrent_url: None,
            downloaded_bytes: split_at as u64,
            total_bytes: total_sz as u64,
            status: "downloading".into(),
            speed_mbps: 0.0,
            sha256: None,
            error: None,
            mirror_note: None,
            download_method: "direct".into(),
        });
        let cancels: CancelFlags = Arc::new(RwLock::new(HashSet::new()));

        let res = download_single_file(
            &client,
            "t2",
            &format!("http://{}/resumed.zim", addr),
            &dest,
            10,
            0,
            &downloads,
            &cancels,
            "resumed.zim",
        )
        .await;

        srv.abort();
        let (got_bytes, got_sha) = res.expect("resumed parallel download should succeed");
        assert_eq!(got_bytes, total_sz as u64);
        assert_eq!(got_sha, expected_sha);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn extract_urls_from_torrent_bytes_handles_binary_utf8_boundaries() {
        // Place invalid UTF-8 bytes across offset 1024 after an "https://" token in binary pieces
        // so lossy U+FFFD (3-byte) spans index 1024 and previously triggered a char_boundary panic.
        let mut raw = Vec::from(&b"d8:url-listl44:https://mirror.example/zim/phet_tr_all.zimel6:pieces2000:"[..]);
        raw.extend_from_slice(b"https://nozimhere/");
        raw.resize(raw.len() + 450, 0xFF);
        raw.extend_from_slice(b"end");
        let urls = extract_urls_from_torrent_bytes(&raw, "phet_tr_all.zim");
        assert!(urls.iter().any(|u| u == "https://mirror.example/zim/phet_tr_all.zim"));
    }

    #[test]
    fn all_18_presets_include_cross_platform_runtimes_and_fit_budget() {
        let tmp = std::env::temp_dir().join(format!("sig_preset_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let items = build_catalog_for_root(&tmp);
        let mandatory = [
            "runtime_kiwix",
            "runtime_koboldcpp",
            "runtime_python_ocr_argos",
            "tr_argos",
            "ocr_tessdata_pack",
            "map_tr_web_atlas",
            "ai_whisper_small_q5_1",
        ];
        for tier in ["16g", "32g", "64g", "128g", "256g", "512g"] {
            for lang in ["both", "tr", "en"] {
                let sol = solve_preset_detailed(&items, tier, lang);
                assert!(
                    sol.total_mb <= sol.budget_mb,
                    "{} {} exceeded budget: {} > {}",
                    tier, lang, sol.total_mb, sol.budget_mb
                );
                for req_id in mandatory {
                    assert!(
                        sol.selected.iter().any(|id| id == req_id),
                        "Missing mandatory runtime {} in preset {} {}",
                        req_id, tier, lang
                    );
                }
            }
        }
        let p16 = solve_preset_detailed(&items, "16g", "both");
        assert!(p16.selected.iter().any(|id| id == "ai_qwen4b"), "16g both must include ai_qwen4b");
        assert!(p16.selected.iter().any(|id| id == "ai_bgem3"), "16g both must include ai_bgem3");
        assert!(p16.selected.iter().any(|id| id == "zim_wiki_tr_nopic"), "16g both must include zim_wiki_tr_nopic");
        assert!(p16.selected.iter().any(|id| id == "zim_ifixit_tr"), "16g both must include zim_ifixit_tr");

        for tier in ["16g", "32g", "64g", "128g", "256g", "512g"] {
            for lang in ["both", "tr", "en"] {
                let sol = solve_preset_detailed(&items, tier, lang);
                assert!(sol.selected.iter().any(|id| id.starts_with("ai_qwen")), "{tier} {lang} must include a runnable chat LLM");
                assert!(sol.selected.iter().any(|id| id == "ai_bgem3"), "{tier} {lang} must include ai_bgem3 embeddings");
            }
        }
        let s512_tr = solve_preset_detailed(&items, "512g", "tr");
        let s512_both = solve_preset_detailed(&items, "512g", "both");
        assert_ne!(s512_tr.selected, s512_both.selected, "512g tr and 512g both must differ in prioritization");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn extract_zip_archive_blocks_slip_and_drive_prefixes() {
        assert!(sanitize_zip_rel("CyberChef_v11.6.0.html").is_some());
        assert!(sanitize_zip_rel("../evil.txt").is_none());
        assert!(sanitize_zip_rel("/etc/passwd").is_none());
        assert!(sanitize_zip_rel("C:\\Windows\\system32").is_none());
        assert!(sanitize_zip_rel("D:evil.dll").is_none());
    }

    #[test]
    fn runtime_installed_check_requires_both_linux_and_windows() {
        let tmp = std::env::temp_dir().join(format!("sig_rt_chk_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let k_lin = tmp.join("06_TASINABILIR_YAZILIMLAR/Kiwix/kiwix-tools-linux/kiwix-serve");
        fs::create_dir_all(k_lin.parent().unwrap()).unwrap();
        fs::write(&k_lin, vec![0x7Fu8; 150_000]).unwrap();
        let items_partial = build_catalog_for_root(&tmp);
        let rt_k_partial = items_partial.iter().find(|i| i.id == "runtime_kiwix").unwrap();
        assert!(!rt_k_partial.installed, "Only Linux kiwix-serve must still mark runtime_kiwix missing");

        let k_win = tmp.join("06_TASINABILIR_YAZILIMLAR/Kiwix/kiwix-tools-win/kiwix-serve.exe");
        fs::create_dir_all(k_win.parent().unwrap()).unwrap();
        fs::write(&k_win, vec![b'M'; 150_000]).unwrap();
        let items_both = build_catalog_for_root(&tmp);
        let rt_k_both = items_both.iter().find(|i| i.id == "runtime_kiwix").unwrap();
        assert!(rt_k_both.installed, "Both Linux+Windows kiwix-serve binaries present must mark installed");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn extract_tar_gz_handles_regular_and_symlinks_safely() {
        let tmp = std::env::temp_dir().join(format!("sig_tgz_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let tgz = tmp.join("sample.tar.gz");
        {
            let f = fs::File::create(&tgz).unwrap();
            let enc = flate2::write::GzEncoder::new(f, flate2::Compression::fast());
            let mut tb = tar::Builder::new(enc);
            let data = b"print('ok')\n";
            let mut hdr = tar::Header::new_gnu();
            hdr.set_path("python/bin/python3.12").unwrap();
            hdr.set_size(data.len() as u64);
            hdr.set_mode(0o755);
            hdr.set_cksum();
            tb.append(&hdr, &data[..]).unwrap();

            let mut link_hdr = tar::Header::new_gnu();
            link_hdr.set_entry_type(tar::EntryType::Symlink);
            link_hdr.set_size(0);
            link_hdr.set_mode(0o777);
            tb.append_link(&mut link_hdr, "python/bin/python3", "python3.12").unwrap();
            let enc_back = tb.into_inner().unwrap();
            enc_back.finish().unwrap();
        }
        let out_dir = tmp.join("extracted");
        extract_tar_gz_archive(&tgz, &out_dir).unwrap();
        let real = out_dir.join("python/bin/python3.12");
        let link = out_dir.join("python/bin/python3");
        assert!(real.is_file());
        assert_eq!(fs::read_to_string(&link).unwrap(), "print('ok')\n");
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn compute_runtime_health_detects_partial_legacy_disk_and_manifest_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("sig_health_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // Simulate a legacy v2.0.0 16G disk (data+argos+tess present, runtimes missing)
        fs::write(
            tmp.join("SIGINAK_DISK.json"),
            r#"{"magic":"SIGINAK_PORTAL_DISK_V2","version":"2.0.0","label":"LEGACY","created_at":123}"#,
        )
        .unwrap();
        let zim = tmp.join("01_KIWIX_ZIM_ARSIVI/01_TURKCE/wikipedia_tr_all_nopic_2026-09.zim");
        fs::create_dir_all(zim.parent().unwrap()).unwrap();
        fs::write(&zim, b"ZIM\x04").unwrap();
        let m1 = tmp.join("05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/models/translate-en_tr-1_5/model/model.bin");
        let m2 = tmp.join("05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/models/translate-tr_en-1_5/model/model.bin");
        fs::create_dir_all(m1.parent().unwrap()).unwrap();
        fs::create_dir_all(m2.parent().unwrap()).unwrap();
        fs::write(&m1, b"ct2").unwrap();
        fs::write(&m2, b"ct2").unwrap();
        let tess = tmp.join("05_TARAYICI_VE_CEVIRI/OCR_Tesseract/tessdata");
        fs::create_dir_all(&tess).unwrap();
        fs::write(tess.join("tur.traineddata"), vec![1u8; 120_000]).unwrap();
        fs::write(tess.join("eng.traineddata"), vec![1u8; 120_000]).unwrap();

        let h = compute_runtime_health(&tmp, None);
        assert!(h.has_argos_models);
        assert!(h.has_tessdata);
        assert!(!h.has_kiwix_bin);
        assert!(!h.has_kobold_bin);
        assert!(!h.has_python_bin);
        assert_eq!(
            h.missing_runtime_ids,
            vec![
                "runtime_kiwix",
                "runtime_koboldcpp",
                "runtime_python_ocr_argos",
                "map_tr_web_atlas",
                "ai_whisper_small_q5_1",
                "ai_piper_tr"
            ]
        );
        assert_eq!(h.missing_runtime_mb, 707);
        assert!(h.kit_inferred);
        assert!(!h.kit_completed);

        // Sealed 32g manifest parses directly via read_disk_marker
        let mut marker = crate::supervisor::read_disk_marker(&tmp).unwrap();
        marker.active_kit_tier = Some("32g".into());
        marker.active_kit_lang = Some("both".into());
        marker.kit_completed = true;
        marker.kit_completed_at = Some(999);
        crate::supervisor::write_disk_manifest(&tmp, &marker).unwrap();
        let loaded = crate::supervisor::read_disk_marker(&tmp).unwrap();
        assert_eq!(loaded.active_kit_tier.as_deref(), Some("32g"));
        assert_eq!(loaded.active_kit_lang.as_deref(), Some("both"));
        assert!(loaded.kit_completed);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ph0_t02_all_tools_downloadable_and_multi_root_discovery_works() {
        let tmp = std::env::temp_dir().join(format!("sig_ph0_t02_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let main_root = tmp.join("main_usb");
        let extra_root = tmp.join("overflow_nvme");
        fs::create_dir_all(&main_root).unwrap();
        let gguf_dir = extra_root.join("04_YAPAY_ZEKA_USB/Models_GGUF");
        fs::create_dir_all(&gguf_dir).unwrap();
        let mut fake_gguf = b"GGUF\x03".to_vec();
        fake_gguf.resize(4096, 0);
        fs::write(gguf_dir.join("medgemma-2-E4B-it-UD-Q4_K_XL.gguf"), &fake_gguf).unwrap();
        fs::write(gguf_dir.join("mmproj-F16.gguf"), &fake_gguf).unwrap();

        let main_only = build_catalog_for_root(&main_root);
        let mg_main = main_only.iter().find(|i| i.id == "ai_medgemma2_e4b").expect("medgemma2_e4b missing");
        assert!(!mg_main.installed);

        let multi = build_catalog_for_roots(&[main_root.clone(), extra_root.clone()]);
        for tool_id in [
            "tool_kiwix_desktop",
            "tool_keepassxc",
            "tool_veracrypt",
            "tool_satdump",
            "tool_firefox",
            "tool_ollama",
            "tool_nomad",
        ] {
            let item = multi.iter().find(|i| i.id == tool_id).unwrap_or_else(|| panic!("Missing {tool_id}"));
            assert!(item.downloadable, "{tool_id} must be downloadable");
        }
        for req_id in [
            "zim_lowtech_mag",
            "pdf_kuphaldt_circuits",
            "ai_medgemma2_e4b",
            "ai_translategemma_4b",
            "ai_phi4_mini",
            "ai_qwen25_coder_7b",
            "ai_txgemma_9b",
            "ai_medgemma2_26b",
        ] {
            assert!(multi.iter().any(|i| i.id == req_id), "Catalog missing {req_id}");
        }
        let mg_multi = multi.iter().find(|i| i.id == "ai_medgemma2_e4b").unwrap();
        assert!(mg_multi.installed, "Multi-root catalog should mark overflow GGUF as installed");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ph0_t02_tar_plain_zst_xz_extract_and_block_traversal() {
        let tmp = std::env::temp_dir().join(format!("sig_tar_variants_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let mut tar_bytes = Vec::new();
        {
            let mut tb = tar::Builder::new(&mut tar_bytes);
            let data = b"Circuit lesson OK\n";
            let mut hdr = tar::Header::new_gnu();
            hdr.set_path("liec/README.txt").unwrap();
            hdr.set_size(data.len() as u64);
            hdr.set_mode(0o644);
            hdr.set_cksum();
            tb.append(&hdr, &data[..]).unwrap();

            // Inject a manual Zip-Slip header bypassing tar::Builder path validation via raw bytes
            tb.finish().unwrap();
        }
        // Build a malicious tar containing `../escaped.txt` by modifying header bytes before final EOF blocks
        let mut evil_tar = Vec::new();
        {
            let mut tb = tar::Builder::new(&mut evil_tar);
            let msg = b"nope";
            let mut hdr = tar::Header::new_gnu();
            hdr.set_path("safe/keep.txt").unwrap();
            hdr.set_size(msg.len() as u64);
            hdr.set_mode(0o644);
            hdr.set_cksum();
            tb.append(&hdr, &msg[..]).unwrap();
            tb.finish().unwrap();
        }
        // Rewrite first entry name to `../evil.txt` and recompute checksum cleanly
        evil_tar[..100].fill(0);
        let evil_name = b"../evil.txt";
        evil_tar[..evil_name.len()].copy_from_slice(evil_name);
        evil_tar[148..156].copy_from_slice(b"        ");
        let cksum: u32 = evil_tar[..512].iter().map(|&b| b as u32).sum();
        let cksum_str = format!("{:06o}\0 ", cksum);
        evil_tar[148..156].copy_from_slice(cksum_str.as_bytes());
        let evil_tar_path = tmp.join("evil.tar");
        fs::write(&evil_tar_path, &evil_tar).unwrap();
        let evil_out = tmp.join("sub/evil_out");
        let _ = extract_tar_plain_archive(&evil_tar_path, &evil_out, false);
        assert!(!tmp.join("sub/evil.txt").exists(), "Traversal path ../evil.txt escaped!");

        // Valid stripped plain .tar
        let plain_tar = tmp.join("plain.tar");
        fs::write(&plain_tar, &tar_bytes).unwrap();
        let out_plain = tmp.join("out_plain");
        extract_tar_plain_archive(&plain_tar, &out_plain, true).unwrap();
        assert_eq!(fs::read_to_string(out_plain.join("README.txt")).unwrap(), "Circuit lesson OK\n");

        // Valid .tar.xz via lzma_rs
        let mut xz_bytes = Vec::new();
        {
            let mut cur = std::io::Cursor::new(&tar_bytes);
            lzma_rs::xz_compress(&mut cur, &mut xz_bytes).unwrap();
        }
        let xz_path = tmp.join("sample.tar.xz");
        fs::write(&xz_path, &xz_bytes).unwrap();
        let out_xz = tmp.join("out_xz");
        extract_tar_xz_archive(&xz_path, &out_xz).unwrap();
        assert_eq!(fs::read_to_string(out_xz.join("liec/README.txt")).unwrap(), "Circuit lesson OK\n");

        // Valid minimal raw-block .tar.zst verified via ruzstd (Single_Segment=0, Window=0, 1 raw last block)
        assert!(tar_bytes.len() < (1 << 20));
        let bh: u32 = 1 | ((tar_bytes.len() as u32) << 3); // last=1, type=0 (raw), size=len
        let mut zst_bytes = vec![0x28, 0xB5, 0x2F, 0xFD, 0x00, 0x00];
        zst_bytes.extend_from_slice(&bh.to_le_bytes()[..3]);
        zst_bytes.extend_from_slice(&tar_bytes);
        let zst_path = tmp.join("sample.tar.zst");
        fs::write(&zst_path, &zst_bytes).unwrap();
        let out_zst = tmp.join("out_zst");
        extract_tar_zst_archive(&zst_path, &out_zst).unwrap();
        assert_eq!(fs::read_to_string(out_zst.join("liec/README.txt")).unwrap(), "Circuit lesson OK\n");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ph0_t05_multi_lang_argos_catalog_and_detection() {
        let tmp = std::env::temp_dir().join(format!("sig_argos_multi_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let main_r = tmp.join("main");
        let extra_r = tmp.join("overflow");
        fs::create_dir_all(&main_r).unwrap();

        // Populate AR<->EN on overflow root and UK<->EN via metadata.json only
        for (dir_name, fc, tc) in [
            ("translate-en_ar-1_5", "en", "ar"),
            ("translate-ar_en-1_5", "ar", "en"),
            ("custom_uk_pack_a", "en", "uk"),
            ("custom_uk_pack_b", "uk", "en"),
        ] {
            let d = extra_r.join("05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/models").join(dir_name);
            fs::create_dir_all(d.join("model")).unwrap();
            fs::write(d.join("model/model.bin"), b"CT2").unwrap();
            fs::write(d.join("metadata.json"), format!(r#"{{"from_code":"{fc}","to_code":"{tc}"}}"#)).unwrap();
        }

        let catalog = build_catalog_for_roots(&[main_r.clone(), extra_r.clone()]);
        for id in ["argos_ar", "argos_fa", "argos_ru", "argos_uk", "argos_de", "argos_fr", "argos_es"] {
            let it = catalog.iter().find(|x| x.id == id).unwrap_or_else(|| panic!("Missing {id}"));
            assert!(it.downloadable, "{id} must be downloadable");
        }
        assert!(catalog.iter().find(|x| x.id == "argos_ar").unwrap().installed);
        assert!(catalog.iter().find(|x| x.id == "argos_uk").unwrap().installed);
        assert!(!catalog.iter().find(|x| x.id == "argos_de").unwrap().installed);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ph1_t06_electronics_and_disaster_archive_entries() {
        let tmp = std::env::temp_dir().join(format!("sig_ph1_t06_cat_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let catalog = build_catalog_for_root(&tmp);
        for req_id in [
            "zim_lowtech_mag",
            "zim_ready",
            "zim_electronics_se",
            "zim_ham_se",
            "zim_arduino_se",
            "pdf_kuphaldt_circuits",
            "pdf_kuphaldt_dc",
            "pdf_kuphaldt_ac",
            "pdf_kuphaldt_semi",
            "pdf_neets_01",
            "pdf_neets_10",
            "pdf_neets_17",
        ] {
            let item = catalog.iter().find(|i| i.id == req_id).unwrap_or_else(|| panic!("Missing {req_id}"));
            assert!(item.downloadable, "{req_id} must be downloadable");
            assert!(item.url.starts_with("http") || item.url.starts_with("kiwix:") || item.url.starts_with("tar:"));
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ph3_t01_pill_catalog_specs_and_install_detection() {
        let tmp = std::env::temp_dir().join(format!("sig_ph3_t01_cat_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let cat = build_catalog_for_root(&tmp);
        let db_item = cat.iter().find(|i| i.id == "bio_pill_catalog_db").expect("Missing bio_pill_catalog_db");
        assert!(db_item.downloadable);
        assert_eq!(db_item.url, "biomed:pill_catalog");
        assert!(!db_item.installed, "Empty root must mark pill_catalog missing");

        let img_item = cat.iter().find(|i| i.id == "bio_pill_images").expect("Missing bio_pill_images");
        assert!(img_item.downloadable);
        assert_eq!(img_item.url, "tool:pillbox_images");
        assert!(!img_item.installed);

        for lang in ["tr", "en", "both"] {
            let p16 = solve_preset_detailed(&cat, "16g", lang);
            assert!(p16.selected.iter().any(|x| x == "bio_pill_catalog_db"), "16g {lang} must include bio_pill_catalog_db");
            let p64 = solve_preset_detailed(&cat, "64g", lang);
            assert!(p64.selected.iter().any(|x| x == "bio_pill_catalog_db"), "64g {lang} must include bio_pill_catalog_db");
            assert!(p64.selected.iter().any(|x| x == "bio_pill_images"), "64g {lang} must include bio_pill_images");
        }

        // Seed-only (~110 KB) must keep full catalog downloadable; >5 MB full build marks installed
        let db_file = tmp.join("04_YAPAY_ZEKA_USB/BioMed_ONNX/pill_catalog.db");
        fs::create_dir_all(db_file.parent().unwrap()).unwrap();
        fs::write(&db_file, vec![0u8; 120_000]).unwrap();
        let cat_seed = build_catalog_for_root(&tmp);
        assert!(!cat_seed.iter().find(|i| i.id == "bio_pill_catalog_db").unwrap().installed);

        fs::write(&db_file, vec![0u8; 6_000_000]).unwrap();
        let cat_full = build_catalog_for_root(&tmp);
        assert!(cat_full.iter().find(|i| i.id == "bio_pill_catalog_db").unwrap().installed);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ph3_t04_flora_fungi_catalog_and_presets() {
        let tmp = std::env::temp_dir().join(format!("sig_ph3_t04_cat_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let cat = build_catalog_for_root(&tmp);
        let fdb = cat.iter().find(|i| i.id == "bio_flora_fungi_db").expect("Missing bio_flora_fungi_db");
        assert!(fdb.downloadable);
        assert_eq!(fdb.url, "biomed:flora_fungi");
        assert!(!fdb.installed);

        let fimg = cat.iter().find(|i| i.id == "bio_fungi_images").expect("Missing bio_fungi_images");
        assert!(fimg.downloadable);
        assert_eq!(fimg.url, "tool:df20_300px");

        for lang in ["tr", "en", "both"] {
            let p16 = solve_preset_detailed(&cat, "16g", lang);
            assert!(p16.selected.iter().any(|x| x == "bio_flora_fungi_db"), "16g {lang} must include bio_flora_fungi_db");
            let p256 = solve_preset_detailed(&cat, "256g", lang);
            assert!(p256.selected.iter().any(|x| x == "bio_fungi_images"), "256g {lang} must include bio_fungi_images");
        }

        let db_file = tmp.join("04_YAPAY_ZEKA_USB/BioMed_ONNX/flora_fungi.db");
        fs::create_dir_all(db_file.parent().unwrap()).unwrap();
        fs::write(&db_file, vec![0u8; 180_000]).unwrap();
        assert!(!build_catalog_for_root(&tmp).iter().find(|i| i.id == "bio_flora_fungi_db").unwrap().installed);
        fs::write(&db_file, vec![0u8; 500_000]).unwrap();
        assert!(build_catalog_for_root(&tmp).iter().find(|i| i.id == "bio_flora_fungi_db").unwrap().installed);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ph4_t01_srtm_dem_catalog_and_preset_selection() {
        let tmp = std::env::temp_dir().join(format!("sig_ph4_t01_cat_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let cat = build_catalog_for_root(&tmp);
        let dem = cat.iter().find(|i| i.id == "map_tr_srtm_dem").expect("Missing map_tr_srtm_dem");
        assert!(dem.downloadable);
        assert_eq!(dem.url, "dem:tr_srtm3");
        assert!(!dem.installed);

        for lang in ["tr", "en", "both"] {
            for tier in ["32g", "64g", "128g", "256g", "512g"] {
                let p = solve_preset_detailed(&cat, tier, lang);
                assert!(
                    p.selected.iter().any(|x| x == "map_tr_srtm_dem"),
                    "{tier} {lang} must include map_tr_srtm_dem"
                );
            }
        }

        let ddir = tmp.join("02_HARITALAR_VE_POI/Web_Harita/dem_srtm");
        fs::create_dir_all(&ddir).unwrap();
        for idx in 0..5 {
            fs::write(ddir.join(format!("N39E03{idx}.hgt.gz")), vec![0u8; 120_000]).unwrap();
        }
        assert!(build_catalog_for_root(&tmp).iter().find(|i| i.id == "map_tr_srtm_dem").unwrap().installed);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ph4_t06_world_map_composite_catalog_and_budgets() {
        let tmp = std::env::temp_dir().join(format!("sig_ph4_t06_cat_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let cat = build_catalog_for_root(&tmp);
        for id in ["map_geonames_global", "map_world_cities", "map_emea_street"] {
            let it = cat.iter().find(|i| i.id == id).unwrap_or_else(|| panic!("Missing {id}"));
            assert!(it.downloadable);
            assert!(!it.installed);
        }

        for lang in ["tr", "en", "both"] {
            let p32 = solve_preset_detailed(&cat, "32g", lang);
            assert!(p32.total_mb <= p32.budget_mb);
            assert!(p32.selected.iter().any(|x| x == "map_geonames_global"), "32g {lang} missing geonames");

            let p64 = solve_preset_detailed(&cat, "64g", lang);
            assert!(p64.total_mb <= p64.budget_mb);
            assert!(p64.selected.iter().any(|x| x == "map_world_cities"), "64g {lang} missing world_cities");

            for tier in ["256g", "512g"] {
                let p = solve_preset_detailed(&cat, tier, lang);
                assert!(p.total_mb <= p.budget_mb);
                assert!(p.selected.iter().any(|x| x == "map_world_cities"), "{tier} {lang} missing world_cities");
                assert!(p.selected.iter().any(|x| x == "map_emea_street"), "{tier} {lang} missing emea_street");
            }
            let p128 = solve_preset_detailed(&cat, "128g", lang);
            assert!(p128.total_mb <= p128.budget_mb);
            assert!(p128.selected.iter().any(|x| x == "map_world_cities"), "128g {lang} missing world_cities");
        }
        let emea_item = cat.iter().find(|i| i.id == "map_emea_street").unwrap();
        assert!(emea_item.tiers.iter().any(|t| t == "128g"));

        let gn = tmp.join("02_HARITALAR_VE_POI/Web_Harita/data/geonames_global.sqlite");
        fs::create_dir_all(gn.parent().unwrap()).unwrap();
        fs::write(&gn, vec![0u8; 2_100_000]).unwrap();
        assert!(build_catalog_for_root(&tmp).iter().find(|i| i.id == "map_geonames_global").unwrap().installed);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ph6_t01_arm64_runtime_asset_urls_and_detection() {
        let (k_arm, kb_arm, py_arm, ff_arm) = runtime_arch_profile("aarch64");
        assert!(k_arm.contains("aarch64"));
        assert!(kb_arm.contains("arm64"));
        assert!(py_arm.contains("aarch64"));
        assert!(ff_arm.contains("aarch64"));

        let (k_x64, kb_x64, py_x64, ff_x64) = runtime_arch_profile("x86_64");
        assert!(k_x64.contains("x86_64"));
        assert!(kb_x64.contains("x64"));
        assert!(py_x64.contains("x86_64"));
        assert!(!ff_x64.contains("aarch64"));
    }

    #[test]
    fn ph6_t03_all_tiers_10pct_margin_and_v3_matrix() {
        let tmp = std::env::temp_dir().join(format!("sig_ph6_t03_tiers_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let cat = build_catalog_for_root(&tmp);

        let disk_sizes_gb: [(&str, f64); 6] = [("16g", 14.375), ("32g", 28.75), ("64g", 57.5), ("128g", 115.0), ("256g", 230.0), ("512g", 460.0)];
        for (tier, real_gib) in disk_sizes_gb {
            let max_90pct_mb = (real_gib * 1024.0f64 * 0.90f64).floor() as u64;
            assert!(tier_budget_mb(tier) <= max_90pct_mb, "{tier} budget exceeds 90% real-USB ceiling");
            for lang in ["tr", "en", "both"] {
                let sol = solve_preset_detailed(&cat, tier, lang);
                assert_eq!(sol.real_usb_mb, real_usb_formatted_mb(tier));
                assert!(sol.total_mb <= sol.budget_mb, "{tier}/{lang} over budget: {} > {}", sol.total_mb, sol.budget_mb);
                assert!(sol.total_mb <= max_90pct_mb, "{tier}/{lang} violates 10% real-USB free rule: {} > {}", sol.total_mb, max_90pct_mb);
                assert!(sol.selected.iter().any(|x| x == "bio_pill_catalog_db"), "{tier}/{lang} missing pill db");
                assert!(sol.selected.iter().any(|x| x == "bio_flora_fungi_db"), "{tier}/{lang} missing flora db");
            }
        }
        // 32g includes DEM + Whisper + MMProj + NEETS + Low-Tech ZIM
        let p32 = solve_preset_detailed(&cat, "32g", "both");
        for id in ["map_tr_srtm_dem", "ai_qwen4b_mmproj", "ai_whisper_small_q5_1", "pdf_neets_10", "zim_lowtech_mag"] {
            assert!(p32.selected.iter().any(|x| x == id), "32g missing {id}");
        }
        // 64g includes Pillbox images + extra Argos
        let p64 = solve_preset_detailed(&cat, "64g", "both");
        assert!(p64.selected.iter().any(|x| x == "bio_pill_images"));
        assert!(p64.selected.iter().any(|x| x == "argos_ar"));
        assert!(p64.selected.iter().any(|x| x == "argos_de"));
        // 256g/512g includes Fungi images + MedGemma 2 + EMEA street
        let p256 = solve_preset_detailed(&cat, "256g", "both");
        for id in ["bio_fungi_images", "ai_medgemma2_e4b", "map_emea_street"] {
            assert!(p256.selected.iter().any(|x| x == id), "256g missing {id}");
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ph7_1tb_and_max_tiers_capacity_helpers() {
        assert_eq!(real_usb_formatted_mb("1024g"), 953_674);
        assert_eq!(real_usb_formatted_mb("max"), 0);
        assert_eq!(tier_budget_mb("1024g"), (953_674 * 90) / 100);
        assert_eq!(tier_budget_mb("max"), u64::MAX);

        // Etiket (ondalık GB) ve işletim sistemi (GiB) değerlerinden tier önerisi
        assert_eq!(capacity_tier_from_gb(16.0), "16g");
        assert_eq!(capacity_tier_from_gb(32.0), "32g");
        assert_eq!(capacity_tier_from_gb(128.0), "128g");
        assert_eq!(capacity_tier_from_gb(512.0), "512g");
        assert_eq!(capacity_tier_from_gb(1000.0), "1024g");
        assert_eq!(capacity_tier_from_gb(1024.0), "1024g");
        assert_eq!(capacity_tier_from_gb(2048.0), "max");
        assert_eq!(capacity_tier_from_gib(14.4), "16g");
        assert_eq!(capacity_tier_from_gib(115.0), "128g");
        assert_eq!(capacity_tier_from_gib(460.0), "512g");
        assert_eq!(capacity_tier_from_gib(931.3), "1024g");
        assert_eq!(capacity_tier_from_gib(1900.0), "max");

        let tmp = std::env::temp_dir().join(format!("sig_ph7_tiers_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let cat = build_catalog_for_root(&tmp);
        for lang in ["tr", "en", "both"] {
            let s512 = solve_preset_detailed(&cat, "512g", lang);
            let s1t = solve_preset_detailed(&cat, "1024g", lang);
            let smax = solve_preset_detailed(&cat, "max", lang);
            assert!(s1t.selected.len() >= s512.selected.len());
            assert!(smax.selected.len() >= s1t.selected.len());
            assert_eq!(smax.budget_mb, u64::MAX);
            assert_eq!(smax.total_mb, smax.installed_mb + smax.missing_mb);
            // Max = katalogdaki tüm indirilebilir içerikler (çakışan wiki sürümleri hariç en azından)
            let downloadable = cat.iter().filter(|i| i.downloadable).count();
            let overlap_list = [
                "zim_wiki_tr_nopic", "zim_wiki_tr_comp", "zim_wiki_tr_top",
                "zim_wiki_en_nopic", "zim_wiki_en_mini", "zim_wiki_en_top",
                "zim_wiki_en_top_nopic", "zim_wiki_en_med",
            ];
            let overlapping_missing_ids: Vec<&str> = overlap_list.iter().copied()
                .filter(|id| cat.iter().any(|i| i.id == *id && i.downloadable && !i.installed))
                .collect();
            let overlapping_missing = overlapping_missing_ids.len();
            let overlap_hit: Vec<_> = smax.selected.iter().filter(|id| overlapping_missing_ids.contains(&id.as_str())).collect();
            assert!(overlap_hit.is_empty(), "max picked overlapping wiki: {:?}", overlap_hit);
            assert_eq!(smax.selected.len(), downloadable - overlapping_missing, "max must include every non-overlapping downloadable item");
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn kiwix_meta4_torrent_mirror_parser_and_ipv4_resolver() {
        let meta4 = r#"<?xml version="1.0"?>
<metalink xmlns="urn:ietf:params:xml:ns:metalink">
  <url>https://kiwix.org</url>
  <file name="ifixit_tr_all_2026-03.zim">
    <url priority="1">https://mirrors.dotsrc.org/kiwix/zim/ifixit/ifixit_tr_all_2026-03.zim</url>
    <url priority="2">https://ftp.nluug.nl/pub/kiwix/zim/ifixit/ifixit_tr_all_2026-03.zim</url>
  </file>
</metalink>"#;
        let m4_urls = extract_urls_from_meta4(meta4, "ifixit_tr_all_2026-03.zim");
        assert_eq!(m4_urls.len(), 2);
        assert!(m4_urls[0].contains("mirrors.dotsrc.org"));

        let tor = b"d8:url-listl68:https://ftpmirror.your.org/pub/kiwix/zim/ifixit/ifixit_tr_all_2026-03.zim59:https://ftp.fau.de/kiwix/zim/ifixit/ifixit_tr_all_2026-03.zimee";
        let t_urls = extract_urls_from_torrent_bytes(tor, "ifixit_tr_all_2026-03.zim");
        assert_eq!(t_urls.len(), 2);
        assert!(t_urls[0].contains("ftpmirror.your.org"));

        let expanded = expand_kiwix_known_mirrors("https://download.kiwix.org/zim/wikipedia/wikipedia_tr_all_maxi_2026-09.zim");
        assert!(expanded.iter().any(|u| u.starts_with("https://ftp.fau.de/kiwix/zim/wikipedia/")));
        assert!(expanded.iter().any(|u| u.starts_with("https://ny.mirror.driftle.ss/kiwix/zim/wikipedia/")));

        use reqwest::dns::Resolve;
        let res = prefer_ipv4_resolver();
        let addrs: Vec<_> = res
            .resolve("127.0.0.1".parse().unwrap())
            .await
            .unwrap()
            .collect();
        assert_eq!(addrs.len(), 1);
        assert!(addrs[0].is_ipv4());
    }

    #[tokio::test]
    async fn multi_mirror_swarm_hedging_sidelines_broken_mirror_and_verifies_sha256() {
        let total_sz: usize = 10 * 1024 * 1024 + 4321;
        let mut payload = vec![0x3Cu8; total_sz];
        payload[..4].copy_from_slice(b"ZIM\x04");
        for (i, b) in payload.iter_mut().enumerate().skip(16) {
            *b = ((i * 19 + 11) & 0xFF) as u8;
        }
        let expected_sha = {
            let mut h = Sha256::new();
            h.update(&payload);
            hex::encode(h.finalize())
        };
        let payload = Arc::new(payload);

        // Mirror A: returns 503 Service Unavailable immediately (broken mirror)
        let bad_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let bad_addr = bad_listener.local_addr().unwrap();
        let bad_srv = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = bad_listener.accept().await else { break; };
                tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    let _ = sock.read(&mut buf).await;
                    let _ = sock.write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                });
            }
        });

        // Mirror B: healthy high-speed Range mirror
        let good_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let good_addr = good_listener.local_addr().unwrap();
        let p_srv = payload.clone();
        let good_srv = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = good_listener.accept().await else { break; };
                let p_c = p_srv.clone();
                tokio::spawn(async move {
                    let mut req_buf = vec![0u8; 4096];
                    let n = sock.read(&mut req_buf).await.unwrap_or(0);
                    let req_s = String::from_utf8_lossy(&req_buf[..n]);
                    if let Some(rl) = req_s
                        .lines()
                        .find(|l| l.to_ascii_lowercase().starts_with("range:"))
                        .and_then(|l| l.split_once(':').map(|x| x.1.trim().to_string()))
                        .and_then(|r| r.strip_prefix("bytes=").map(|s| s.to_string()))
                    {
                        let mut parts = rl.split('-');
                        let s: usize = parts.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                        let e: usize = parts.next().and_then(|x| x.parse().ok()).unwrap_or(p_c.len() - 1).min(p_c.len() - 1);
                        let slice = &p_c[s..=e];
                        let hdr = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            s, e, p_c.len(), slice.len()
                        );
                        let _ = sock.write_all(hdr.as_bytes()).await;
                        let _ = sock.write_all(slice).await;
                    }
                });
            }
        });

        let tmp = std::env::temp_dir().join(format!("sig_swarm_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let part = tmp.join("swarm.zim.part");
        let meta = tmp.join("swarm.zim.part.segs");
        let client = build_fast_dl_client();
        let downloads: DownloadMap = Arc::new(RwLock::new(HashMap::new()));
        downloads.write().await.insert("sw1".into(), DownloadTask {
            id: "sw1".into(),
            name: "swarm".into(),
            rel_path: "swarm.zim".into(),
            url: format!("http://{}/swarm.zim", bad_addr),
            torrent_url: None,
            downloaded_bytes: 0,
            total_bytes: total_sz as u64,
            status: "downloading".into(),
            speed_mbps: 0.0,
            sha256: None,
            error: None,
            mirror_note: None,
            download_method: "direct".into(),
        });
        let cancels: CancelFlags = Arc::new(RwLock::new(HashSet::new()));
        let mirrors = vec![
            MirrorSeed {
                url: format!("http://{}/swarm.zim", bad_addr),
                host: bad_addr.to_string(),
                mbps: 10.0, // Trick MirrorPool into trying bad mirror first!
            },
            MirrorSeed {
                url: format!("http://{}/swarm.zim", good_addr),
                host: good_addr.to_string(),
                mbps: 5.0,
            },
        ];

        let (got_bytes, sha_opt) = download_parallel_range(
            &client,
            "sw1",
            &format!("http://{}/swarm.zim", bad_addr),
            mirrors,
            &part,
            &meta,
            total_sz as u64,
            0,
            &downloads,
            &cancels,
            "swarm.zim",
        )
        .await
        .expect("swarm download should automatically sideline 503 mirror and finish");

        bad_srv.abort();
        good_srv.abort();
        assert_eq!(got_bytes, total_sz as u64);
        assert_eq!(sha_opt.as_deref(), Some(expected_sha.as_str()));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn turkey_local_maps_appear_in_presets_when_available() {
        let tmp = std::env::temp_dir().join(format!("sig_tr_maps_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let cat = build_catalog_for_root(&tmp);
        let vec_it = cat.iter().find(|i| i.id == "map_tr_vec").expect("Missing map_tr_vec");
        let sat_it = cat.iter().find(|i| i.id == "map_tr_sat").expect("Missing map_tr_sat");
        let rt_it = cat.iter().find(|i| i.id == "map_tr_routes").expect("Missing map_tr_routes");

        if vec_it.downloadable {
            assert_eq!(vec_it.url, "local_map:turkey_vector.pmtiles");
            let p32 = solve_preset_detailed(&cat, "32g", "both");
            assert!(p32.selected.iter().any(|x| x == "map_tr_vec"), "32g must include map_tr_vec when available");
        }
        if rt_it.downloadable {
            assert_eq!(rt_it.url, "local_map:turkey_routes.bin");
            let p32 = solve_preset_detailed(&cat, "32g", "both");
            assert!(p32.selected.iter().any(|x| x == "map_tr_routes"), "32g must include map_tr_routes when available");
        }
        if sat_it.downloadable {
            assert_eq!(sat_it.url, "local_map:turkey_satellite.pmtiles");
            for tier in ["64g", "128g", "256g"] {
                let p = solve_preset_detailed(&cat, tier, "both");
                assert!(p.selected.iter().any(|x| x == "map_tr_sat"), "{tier} must include map_tr_sat when available");
            }
        }
        let _ = fs::remove_dir_all(&tmp);
    }
}
