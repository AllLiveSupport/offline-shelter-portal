use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    extract::{Path as AxumPath, Query, State},
    http::{header, StatusCode},
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};

use crate::routes::{AppState, sanitize_rel_path};

#[derive(Clone, Debug, Serialize)]
pub struct OpdsItem {
    pub id: String,
    pub title: String,
    pub rel_path: String,
    pub kind: String,
    pub category: String,
    pub mime: String,
    pub href: String,
    pub alternate_href: Option<String>,
    pub size_bytes: u64,
    pub updated_rfc3339: String,
    pub summary: String,
}

pub fn xml_escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() && !matches!(c, '\n' | '\r' | '\t') => {}
            c => out.push(c),
        }
    }
    out
}

fn url_encode_rel(rel: &str) -> String {
    rel.split('/')
        .map(|seg| {
            let mut s = String::new();
            for b in seg.as_bytes() {
                match b {
                    b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => s.push(*b as char),
                    _ => s.push_str(&format!("%{:02X}", b)),
                }
            }
            s
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Howard Hinnant's civil-from-days algorithm in pure Rust (zero extra deps).
pub fn format_rfc3339(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let ss = rem % 60;
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let yr = y + if m <= 2 { 1 } else { 0 };
    format!("{yr:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

fn now_rfc3339() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(1767225600);
    format_rfc3339(secs)
}

fn infer_category(rel_lower: &str, name_lower: &str) -> &'static str {
    if name_lower.contains("ted")
        || name_lower.contains("phet")
        || name_lower.contains("khan")
        || name_lower.contains("wikibooks")
        || name_lower.contains("wikiversity")
        || rel_lower.contains("egitim")
        || rel_lower.contains("eğitim")
        || rel_lower.contains("ders")
        || rel_lower.contains("course")
        || rel_lower.contains("education")
        || rel_lower.contains("videolar")
    {
        "education"
    } else if rel_lower.contains("saglik")
        || rel_lower.contains("sağlık")
        || rel_lower.contains("tip")
        || rel_lower.contains("hesperian")
        || rel_lower.contains("medical")
    {
        "medical"
    } else if rel_lower.contains("radyo")
        || rel_lower.contains("elektronik")
        || rel_lower.contains("arduino")
        || rel_lower.contains("ham")
        || rel_lower.contains("neets")
        || rel_lower.contains("kuphaldt")
    {
        "electronics"
    } else if name_lower.ends_with(".epub") {
        "epub"
    } else {
        "library"
    }
}

pub fn collect_opds_items(roots: &[PathBuf], kiwix_books: &[HashMap<String, String>]) -> Vec<OpdsItem> {
    let mut out = Vec::new();
    let mut seen_rel = HashSet::new();
    let skip_dirs = [
        "_HATALI",
        "_ISLENENLER",
        "__pycache__",
        "python_linux",
        "python_windows",
        "wheels_linux_cp312",
        "wheels_win_cp312",
        "Firefox_Linux",
        "Firefox_Windows",
        "kiwix-tools-linux",
        "kiwix-tools-win",
        "models",
    ];

    fn walk_dir(
        base: &Path,
        cur: &Path,
        depth: usize,
        skip: &[&str],
        seen_rel: &mut HashSet<String>,
        out: &mut Vec<OpdsItem>,
    ) {
        if depth > 5 || out.len() >= 800 {
            return;
        }
        let Ok(rd) = fs::read_dir(cur) else {
            return;
        };
        let mut ents: Vec<_> = rd.flatten().collect();
        ents.sort_by_key(|e| e.file_name());
        for ent in ents {
            let p = ent.path();
            let name = ent.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if p.is_dir() {
                if skip.contains(&name.as_str()) {
                    continue;
                }
                walk_dir(base, &p, depth + 1, skip, seen_rel, out);
                continue;
            }
            if !p.is_file() {
                continue;
            }
            let lower = name.to_ascii_lowercase();
            let (kind, mime) = if lower.ends_with(".epub") {
                ("epub", "application/epub+zip")
            } else if lower.ends_with(".pdf") {
                ("pdf", "application/pdf")
            } else if lower.ends_with(".mp4") || lower.ends_with(".webm") {
                ("video", "video/mp4")
            } else {
                continue;
            };
            let Ok(rel) = p.strip_prefix(base) else {
                continue;
            };
            let rel_s = rel.to_string_lossy().replace('\\', "/");
            if sanitize_rel_path(&rel_s).is_none() || !seen_rel.insert(rel_s.clone()) {
                continue;
            }
            let meta = fs::metadata(&p).ok();
            let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let mtime = meta
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(1767225600);
            let rel_low = rel_s.to_lowercase();
            // Include videos only if inside education/archive folders
            if kind == "video" && !rel_low.starts_with("09_ozel_arsiv") {
                continue;
            }
            let category = infer_category(&rel_low, &lower).to_string();
            let stem = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(&name)
                .replace('_', " ");
            let enc = url_encode_rel(&rel_s);
            let alternate_href = if kind == "pdf" {
                Some(format!("/api/pdf?file={enc}"))
            } else {
                None
            };
            out.push(OpdsItem {
                id: format!("urn:siginak:file:{}", enc),
                title: stem,
                rel_path: rel_s.clone(),
                kind: kind.to_string(),
                category: category.clone(),
                mime: mime.to_string(),
                href: format!("/local-media/{enc}"),
                alternate_href,
                size_bytes,
                updated_rfc3339: format_rfc3339(mtime),
                summary: format!("{} • {:.2} MB • {}", rel_s, (size_bytes as f64) / 1_048_576.0, category),
            });
        }
    }

    for base in roots {
        for sub in ["09_OZEL_ARSIV", "03_PDF_KITAP_KUTUPHANESI", "00_REHBER_VE_BELGELER"] {
            let dir = base.join(sub);
            if dir.is_dir() {
                walk_dir(base, &dir, 0, &skip_dirs, &mut seen_rel, &mut out);
            }
        }
    }

    // Add Kiwix ZIM education & knowledge modules (TED, PhET, Khan Academy, Wikibooks, etc.)
    let fallback_ts = now_rfc3339();
    for b in kiwix_books {
        let filename = b.get("filename").map(|s| s.as_str()).unwrap_or("");
        if filename.is_empty() {
            continue;
        }
        let b_title = b.get("title").map(|s| s.as_str()).unwrap_or("");
        let b_desc = b.get("description").map(|s| s.as_str()).unwrap_or("");
        let b_url = b.get("url").map(|s| s.as_str()).unwrap_or("");
        let b_size = b.get("size").map(|s| s.as_str()).unwrap_or("0");
        let b_date = b.get("date").map(|s| s.as_str()).unwrap_or("");
        let b_lang = b.get("language").map(|s| s.as_str()).unwrap_or("und");

        let slug = filename.strip_suffix(".zim").unwrap_or(filename);
        let low = format!("{} {} {}", filename, b_title, b_desc).to_lowercase();
        let is_edu = low.contains("ted")
            || low.contains("phet")
            || low.contains("khan")
            || low.contains("wikibooks")
            || low.contains("wikiversity")
            || low.contains("freecodecamp")
            || low.contains("mit")
            || low.contains("scratch")
            || low.contains("electronics")
            || low.contains("arduino")
            || low.contains("ham");
        let category = if is_edu { "education" } else { "kiwix" };
        let kiwix_href = if !b_url.is_empty() {
            if b_url.starts_with("/kiwix") {
                b_url.to_string()
            } else {
                format!("/kiwix/{}", b_url.trim_start_matches('/'))
            }
        } else {
            format!("/kiwix/content/{}", url_encode_rel(slug))
        };
        let title = if b_title.trim().is_empty() {
            slug.replace('_', " ")
        } else {
            b_title.to_string()
        };
        out.push(OpdsItem {
            id: format!("urn:siginak:kiwix:{}", url_encode_rel(filename)),
            title,
            rel_path: format!("01_KIWIX_ZIM_ARSIVI/{}", filename),
            kind: "kiwix".into(),
            category: category.into(),
            mime: "text/html".into(),
            href: kiwix_href,
            alternate_href: None,
            size_bytes: b_size.parse::<u64>().unwrap_or(0) * 1024,
            updated_rfc3339: if b_date.len() >= 10 {
                format!("{}T00:00:00Z", &b_date[..10])
            } else {
                fallback_ts.clone()
            },
            summary: if b_desc.is_empty() {
                format!("Kiwix ZIM ({}) • {}", b_lang, filename)
            } else {
                b_desc.to_string()
            },
        });
    }

    out
}

pub fn render_root_catalog(items: &[OpdsItem]) -> String {
    let ts = now_rfc3339();
    let total = items.len();
    let epub_n = items.iter().filter(|i| i.kind == "epub").count();
    let pdf_n = items.iter().filter(|i| i.kind == "pdf").count();
    let edu_n = items.iter().filter(|i| i.category == "education").count();

    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xmlns:opds="http://opds-spec.org/2010/catalog" xmlns:dc="http://purl.org/dc/terms/">
  <id>urn:siginak:opds:root</id>
  <title>SIĞINAK PORTAL — Çevrimdışı Kütüphane ve Eğitim OPDS Beslemesi</title>
  <updated>{ts}</updated>
  <author>
    <name>SIĞINAK PORTAL</name>
  </author>
  <link rel="self" href="/opds" type="application/atom+xml;profile=opds-catalog;kind=navigation"/>
  <link rel="start" href="/opds" type="application/atom+xml;profile=opds-catalog;kind=navigation"/>
  <link rel="search" href="/opds/opensearch.xml" type="application/opensearchdescription+xml"/>
  <entry>
    <id>urn:siginak:opds:all</id>
    <title>Tüm Kaynaklar ve Kitaplar ({total})</title>
    <updated>{ts}</updated>
    <content type="text">Diskteki tüm EPUB, PDF, eğitim videoları ve Kiwix ZIM modülleri</content>
    <link rel="subsection" href="/opds/all" type="application/atom+xml;profile=opds-catalog;kind=acquisition"/>
  </entry>
  <entry>
    <id>urn:siginak:opds:epub</id>
    <title>EPUB E-Kitap Kütüphanesi ({epub_n})</title>
    <updated>{ts}</updated>
    <content type="text">KOReader / Moon+ / Calibre uyumlu EPUB kitapları</content>
    <link rel="subsection" href="/opds/epub" type="application/atom+xml;profile=opds-catalog;kind=acquisition"/>
  </entry>
  <entry>
    <id>urn:siginak:opds:pdf</id>
    <title>PDF El Kitapları ve Kılavuzlar ({pdf_n})</title>
    <updated>{ts}</updated>
    <content type="text">Sağlık, afet, elektronik ve otomatik OCR PDF arşivi</content>
    <link rel="subsection" href="/opds/pdf" type="application/atom+xml;profile=opds-catalog;kind=acquisition"/>
  </entry>
  <entry>
    <id>urn:siginak:opds:education</id>
    <title>Eğitim Akışı — TED, PhET, Khan, Dersler ({edu_n})</title>
    <updated>{ts}</updated>
    <content type="text">Kolibri tarzı yapılandırılmış eğitim paketleri, simülasyonlar ve video dersler</content>
    <link rel="subsection" href="/opds/education" type="application/atom+xml;profile=opds-catalog;kind=acquisition"/>
  </entry>
</feed>
"#
    )
}

pub fn render_acquisition_feed(title: &str, self_href: &str, items: &[&OpdsItem]) -> String {
    let ts = now_rfc3339();
    let mut xml = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xmlns:opds="http://opds-spec.org/2010/catalog" xmlns:dc="http://purl.org/dc/terms/">
  <id>urn:siginak:opds:{id}</id>
  <title>{title}</title>
  <updated>{ts}</updated>
  <author>
    <name>SIĞINAK PORTAL</name>
  </author>
  <link rel="self" href="{self_href}" type="application/atom+xml;profile=opds-catalog;kind=acquisition"/>
  <link rel="start" href="/opds" type="application/atom+xml;profile=opds-catalog;kind=navigation"/>
  <link rel="up" href="/opds" type="application/atom+xml;profile=opds-catalog;kind=navigation"/>
  <link rel="search" href="/opds/opensearch.xml" type="application/opensearchdescription+xml"/>
"#,
        id = xml_escape(self_href.trim_start_matches('/').replace('/', ":").as_str()),
        title = xml_escape(title),
        self_href = xml_escape(self_href),
    );

    for it in items {
        let len_attr = if it.size_bytes > 0 {
            format!(r#" length="{}""#, it.size_bytes)
        } else {
            String::new()
        };
        let alt_link = if let Some(ref alt) = it.alternate_href {
            format!(
                "\n    <link rel=\"alternate\" href=\"{}\" type=\"text/html\"/>",
                xml_escape(alt)
            )
        } else {
            String::new()
        };
        let rel_type = if it.kind == "kiwix" {
            "alternate"
        } else {
            "http://opds-spec.org/acquisition"
        };
        xml.push_str(&format!(
            r#"  <entry>
    <id>{id}</id>
    <title>{title}</title>
    <updated>{upd}</updated>
    <category term="{cat}" label="{cat}"/>
    <summary type="text">{sum}</summary>
    <link rel="{rel_type}" href="{href}" type="{mime}"{len_attr}/>{alt_link}
  </entry>
"#,
            id = xml_escape(&it.id),
            title = xml_escape(&it.title),
            upd = xml_escape(&it.updated_rfc3339),
            cat = xml_escape(&it.category),
            sum = xml_escape(&it.summary),
            rel_type = rel_type,
            href = xml_escape(&it.href),
            mime = xml_escape(&it.mime),
            len_attr = len_attr,
            alt_link = alt_link,
        ));
    }
    xml.push_str("</feed>\n");
    xml
}

pub fn render_opensearch_xml() -> &'static str {
    r#"<?xml version="1.0" encoding="utf-8"?>
<OpenSearchDescription xmlns="http://a9.com/-/spec/opensearch/1.1/">
  <ShortName>SIĞINAK OPDS</ShortName>
  <Description>SIĞINAK PORTAL Çevrimdışı EPUB / PDF / Eğitim Arama</Description>
  <InputEncoding>UTF-8</InputEncoding>
  <OutputEncoding>UTF-8</OutputEncoding>
  <Url type="application/atom+xml;profile=opds-catalog;kind=acquisition" template="/opds/search?q={searchTerms}"/>
</OpenSearchDescription>
"#
}

async fn load_items(st: &Arc<AppState>) -> Vec<OpdsItem> {
    let (roots, books) = {
        let sup = st.sup.lock().await;
        (sup.collect_search_roots(), sup.list_kiwix_books())
    };
    tokio::task::spawn_blocking(move || collect_opds_items(&roots, &books))
        .await
        .unwrap_or_default()
}

pub async fn api_opds_root(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let items = load_items(&st).await;
    let body = render_root_catalog(&items);
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/atom+xml;profile=opds-catalog;kind=navigation;charset=utf-8")],
        body,
    )
}

pub async fn api_opds_sub(
    State(st): State<Arc<AppState>>,
    AxumPath(feed): AxumPath<String>,
) -> impl IntoResponse {
    let items = load_items(&st).await;
    let key = feed.to_ascii_lowercase();
    let (title, filtered): (&str, Vec<&OpdsItem>) = match key.as_str() {
        "all" => ("SIĞINAK — Tüm Kitaplar ve Kaynaklar", items.iter().collect()),
        "epub" => (
            "SIĞINAK — EPUB Kitaplığı",
            items.iter().filter(|i| i.kind == "epub").collect(),
        ),
        "pdf" => (
            "SIĞINAK — PDF El Kitapları",
            items.iter().filter(|i| i.kind == "pdf").collect(),
        ),
        "education" => (
            "SIĞINAK — Eğitim Modülleri (TED / PhET / Khan / Dersler)",
            items.iter().filter(|i| i.category == "education").collect(),
        ),
        _ => return (StatusCode::NOT_FOUND, "OPDS feed bulunamadı").into_response(),
    };
    let body = render_acquisition_feed(title, &format!("/opds/{key}"), &filtered);
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/atom+xml;profile=opds-catalog;kind=acquisition;charset=utf-8")],
        body,
    )
        .into_response()
}

#[derive(Deserialize)]
pub struct OpdsSearchQ {
    pub q: Option<String>,
}

pub async fn api_opds_search(
    State(st): State<Arc<AppState>>,
    Query(q): Query<OpdsSearchQ>,
) -> impl IntoResponse {
    let items = load_items(&st).await;
    let term = q.q.unwrap_or_default().trim().to_lowercase();
    let filtered: Vec<&OpdsItem> = items
        .iter()
        .filter(|i| {
            term.is_empty()
                || i.title.to_lowercase().contains(&term)
                || i.rel_path.to_lowercase().contains(&term)
                || i.summary.to_lowercase().contains(&term)
                || i.category.to_lowercase().contains(&term)
        })
        .collect();
    let body = render_acquisition_feed(
        &format!("SIĞINAK OPDS Arama: {}", if term.is_empty() { "*" } else { &term }),
        &format!("/opds/search?q={}", url_encode_rel(&term)),
        &filtered,
    );
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/atom+xml;profile=opds-catalog;kind=acquisition;charset=utf-8")],
        body,
    )
}

pub async fn api_opds_opensearch() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/opensearchdescription+xml;charset=utf-8")],
        render_opensearch_xml(),
    )
}

pub async fn api_education_courses(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let items = load_items(&st).await;
    let epubs: Vec<OpdsItem> = items.iter().filter(|i| i.kind == "epub").cloned().collect();
    let education: Vec<OpdsItem> = items.iter().filter(|i| i.category == "education").cloned().collect();
    let electronics: Vec<OpdsItem> = items.iter().filter(|i| i.category == "electronics").cloned().collect();
    let medical: Vec<OpdsItem> = items.iter().filter(|i| i.category == "medical").cloned().collect();
    let pdf_count = items.iter().filter(|i| i.kind == "pdf").count();
    let lan_ip = st.lan_ip.clone();
    let http_port = st.http_port;
    Json(serde_json::json!({
        "ok": true,
        "opds_url": "/opds",
        "opds_lan_url": format!("http://{}:{}/opds", lan_ip, http_port),
        "totals": {
            "all": items.len(),
            "epub": epubs.len(),
            "pdf": pdf_count,
            "education": education.len(),
            "electronics": electronics.len(),
            "medical": medical.len(),
        },
        "tracks": [
            {
                "id": "education",
                "title_tr": "Eğitim & Bilim Modülleri (TED, PhET, Khan, Videolar)",
                "title_en": "Education & STEM (TED, PhET, Khan, Video Lessons)",
                "opds_href": "/opds/education",
                "items": education.iter().take(60).collect::<Vec<_>>(),
            },
            {
                "id": "epub",
                "title_tr": "EPUB Kitaplık & KOReader / OPDS Akışı",
                "title_en": "EPUB Library & KOReader OPDS Feed",
                "opds_href": "/opds/epub",
                "items": epubs.iter().take(60).collect::<Vec<_>>(),
            },
            {
                "id": "electronics",
                "title_tr": "Radyo, Elektronik & Mühendislik Dersleri",
                "title_en": "Radio, Electronics & Engineering",
                "opds_href": "/opds/all",
                "items": electronics.iter().take(40).collect::<Vec<_>>(),
            },
            {
                "id": "medical",
                "title_tr": "Sağlık, İlk Yardım & Sahra Tıbbı",
                "title_en": "Medical & Field First Aid",
                "opds_href": "/opds/pdf",
                "items": medical.iter().take(40).collect::<Vec<_>>(),
            }
        ]
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ph1_t04_opds_atom_xml_and_course_collection() {
        let tmp = std::env::temp_dir().join(format!("sig_opds_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("09_OZEL_ARSIV/Kitaplar")).unwrap();
        fs::create_dir_all(tmp.join("09_OZEL_ARSIV/Videolar")).unwrap();
        fs::create_dir_all(tmp.join("03_PDF_KITAP_KUTUPHANESI/Saglik")).unwrap();
        fs::write(tmp.join("09_OZEL_ARSIV/Kitaplar/Temel_Elektronik & Fizik.epub"), b"PK\x03\x04").unwrap();
        fs::write(tmp.join("09_OZEL_ARSIV/Videolar/ilkyardim_ders1.mp4"), b"MP4").unwrap();
        fs::write(tmp.join("03_PDF_KITAP_KUTUPHANESI/Saglik/triage.pdf"), b"%PDF-1.4").unwrap();

        let mut book1 = HashMap::new();
        book1.insert("id".into(), "ted".into());
        book1.insert("filename".into(), "ted_en_science.zim".into());
        book1.insert("title".into(), "TED Talks & Science".into());
        book1.insert("description".into(), "Offline lectures".into());
        book1.insert("language".into(), "eng".into());
        book1.insert("date".into(), "2026-01-01".into());
        book1.insert("size".into(), "500000".into());
        book1.insert("url".into(), "/kiwix/content/ted_en_science".into());

        let mut book2 = HashMap::new();
        book2.insert("id".into(), "phet".into());
        book2.insert("filename".into(), "phet_tr_2026.zim".into());
        book2.insert("title".into(), "PhET Simülasyonları".into());
        book2.insert("description".into(), "Fizik & Kimya laboratuvarları".into());
        book2.insert("language".into(), "tur".into());
        book2.insert("date".into(), "2026-02-01".into());
        book2.insert("size".into(), "120000".into());
        book2.insert("url".into(), "/kiwix/content/phet_tr_2026".into());

        let books = vec![book1, book2];

        let items = collect_opds_items(&[tmp.clone()], &books);
        assert!(items.iter().any(|i| i.kind == "epub" && i.mime == "application/epub+zip"));
        assert!(items.iter().any(|i| i.kind == "pdf" && i.category == "medical"));
        assert!(items.iter().filter(|i| i.category == "education").count() >= 3);

        let root_xml = render_root_catalog(&items);
        assert!(root_xml.contains("<feed xmlns=\"http://www.w3.org/2005/Atom\""));
        assert!(root_xml.contains("href=\"/opds/epub\""));
        assert!(root_xml.contains("href=\"/opds/education\""));

        let refs: Vec<&OpdsItem> = items.iter().collect();
        let acq_xml = render_acquisition_feed("Test Feed & <Library>", "/opds/all", &refs);
        assert!(acq_xml.contains("Test Feed &amp; &lt;Library&gt;"));
        assert!(acq_xml.contains("Temel Elektronik &amp; Fizik"));
        assert!(acq_xml.contains("type=\"application/epub+zip\""));

        let _ = fs::remove_dir_all(&tmp);
    }
}
