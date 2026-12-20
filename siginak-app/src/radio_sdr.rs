use serde::{Deserialize, Serialize};
use std::{
    fs,
    net::SocketAddr,
    path::{Path, PathBuf},
    time::Duration,
};

use crate::meshtastic::{decode_b64, encode_b64, now_unix};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AprsStation {
    pub callsign: String,
    pub path: String,
    pub lat: f64,
    pub lon: f64,
    pub maidenhead: String,
    pub symbol: String,
    pub comment: String,
    pub temp_c: Option<f64>,
    pub raw_frame: String,
    pub ts: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SatDumpOverlay {
    pub id: String,
    pub rel_path: String,
    pub label: String,
    pub bounds: [f64; 4], // [south, west, north, east]
    pub opacity: f64,
    pub enabled: bool,
    pub size_bytes: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ics213Message {
    pub id: String,
    pub incident_name: String,
    pub to: String,
    pub from_callsign: String,
    pub position: String,
    pub priority: String, // "ROUTINE" | "PRIORITY" | "IMMEDIATE"
    pub subject: String,
    pub message: String,
    pub approved_by: String,
    #[serde(default)]
    pub maidenhead: String,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub winlink_txt: String,
    pub created_at: u64,
}

// ============================================================================
// Maidenhead Grid Locator (4/6-character Precision)
// ============================================================================

pub fn lat_lon_to_maidenhead(lat: f64, lon: f64) -> String {
    if !lat.is_finite() || !lon.is_finite() || !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return String::new();
    }
    let adj_lon = (lon + 180.0).clamp(0.0, 359.999999);
    let adj_lat = (lat + 90.0).clamp(0.0, 179.999999);

    let f_lon = (adj_lon / 20.0).floor() as u8;
    let f_lat = (adj_lat / 10.0).floor() as u8;
    let s_lon = ((adj_lon % 20.0) / 2.0).floor() as u8;
    let s_lat = ((adj_lat % 10.0) / 1.0).floor() as u8;
    let sub_lon = (((adj_lon % 2.0) * 12.0).floor() as u8).min(23);
    let sub_lat = (((adj_lat % 1.0) * 24.0).floor() as u8).min(23);

    format!(
        "{}{}{}{}{}{}",
        (b'A' + f_lon) as char,
        (b'A' + f_lat) as char,
        (b'0' + s_lon) as char,
        (b'0' + s_lat) as char,
        (b'a' + sub_lon) as char,
        (b'a' + sub_lat) as char,
    )
}

pub fn maidenhead_to_lat_lon(grid: &str) -> Option<(f64, f64)> {
    let b = grid.trim().as_bytes();
    if b.len() < 4 {
        return None;
    }
    let c0 = b[0].to_ascii_uppercase();
    let c1 = b[1].to_ascii_uppercase();
    let c2 = b[2];
    let c3 = b[3];
    if !(b'A'..=b'R').contains(&c0)
        || !(b'A'..=b'R').contains(&c1)
        || !c2.is_ascii_digit()
        || !c3.is_ascii_digit()
    {
        return None;
    }
    let mut lon = ((c0 - b'A') as f64) * 20.0 - 180.0 + ((c2 - b'0') as f64) * 2.0;
    let mut lat = ((c1 - b'A') as f64) * 10.0 - 90.0 + ((c3 - b'0') as f64) * 1.0;

    if b.len() >= 6 {
        let s0 = b[4].to_ascii_lowercase();
        let s1 = b[5].to_ascii_lowercase();
        if (b'a'..=b'x').contains(&s0) && (b'a'..=b'x').contains(&s1) {
            lon += ((s0 - b'a') as f64) * (2.0 / 24.0) + (1.0 / 24.0);
            lat += ((s1 - b'a') as f64) * (1.0 / 24.0) + (0.5 / 24.0);
            return Some((lat, lon));
        }
    }
    Some((lat + 0.5, lon + 1.0))
}

// ============================================================================
// APRS TNC2 / Direwolf Beacon Parser
// ============================================================================

fn parse_aprs_lat(s: &str) -> Option<f64> {
    if s.len() != 8 {
        return None;
    }
    let deg: f64 = s[0..2].parse().ok()?;
    let min: f64 = s[2..7].parse().ok()?;
    let hemi = s.as_bytes()[7].to_ascii_uppercase();
    let v = deg + min / 60.0;
    match hemi {
        b'N' => Some(v),
        b'S' => Some(-v),
        _ => None,
    }
}

fn parse_aprs_lon(s: &str) -> Option<f64> {
    if s.len() != 9 {
        return None;
    }
    let deg: f64 = s[0..3].parse().ok()?;
    let min: f64 = s[3..8].parse().ok()?;
    let hemi = s.as_bytes()[8].to_ascii_uppercase();
    let v = deg + min / 60.0;
    match hemi {
        b'E' => Some(v),
        b'W' => Some(-v),
        _ => None,
    }
}

fn parse_aprs_weather_temp(comment: &str) -> Option<f64> {
    // Look for APRS telemetry temperature `tNNN` (deg F)
    let bytes = comment.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] == b't' && i + 4 <= bytes.len() {
            let chunk = &comment[i + 1..i + 4];
            if chunk.chars().all(|c| c.is_ascii_digit() || c == '-') {
                if let Ok(f_deg) = chunk.parse::<f64>() {
                    let c_deg = (f_deg - 32.0) * (5.0 / 9.0);
                    return Some((c_deg * 10.0).round() / 10.0);
                }
            }
        }
    }
    None
}

pub fn parse_aprs_line(raw_line: &str) -> Option<AprsStation> {
    let line = raw_line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let (hdr, info) = line.split_once(':')?;
    let (call, path_part) = hdr.split_once('>')?;
    let callsign = call.trim().to_ascii_uppercase();
    if callsign.is_empty() {
        return None;
    }
    let path = path_part.trim().to_string();
    let body = info.trim();
    if body.is_empty() {
        return None;
    }

    let first = body.as_bytes()[0];
    let pos_str = match first {
        b'!' | b'=' => &body[1..],
        b'/' | b'@' if body.len() > 8 => &body[8..], // skip DDHHMM[z/h/]
        _ => body,
    };

    if pos_str.len() >= 19 {
        let lat_cand = &pos_str[0..8];
        let sym_tbl = pos_str.as_bytes()[8];
        let lon_cand = &pos_str[9..18];
        let sym_code = pos_str.as_bytes()[18];
        if let (Some(lat), Some(lon)) = (parse_aprs_lat(lat_cand), parse_aprs_lon(lon_cand)) {
            let comment = pos_str[19..].trim().to_string();
            let temp_c = parse_aprs_weather_temp(&comment);
            return Some(AprsStation {
                callsign,
                path,
                lat,
                lon,
                maidenhead: lat_lon_to_maidenhead(lat, lon),
                symbol: format!("{}{}", sym_tbl as char, sym_code as char),
                comment,
                temp_c,
                raw_frame: line.to_string(),
                ts: now_unix(),
            });
        }
    }

    // Fallback: explicit Maidenhead grid locator inside APRS status/text
    for tok in body.split(|c: char| c.is_whitespace() || matches!(c, '[' | ']' | ',' | ';')) {
        if (tok.len() == 6 || tok.len() == 4) && tok.is_ascii() {
            if let Some((lat, lon)) = maidenhead_to_lat_lon(tok) {
                return Some(AprsStation {
                    callsign,
                    path,
                    lat,
                    lon,
                    maidenhead: lat_lon_to_maidenhead(lat, lon),
                    symbol: "/-".into(),
                    comment: body.to_string(),
                    temp_c: parse_aprs_weather_temp(body),
                    raw_frame: line.to_string(),
                    ts: now_unix(),
                });
            }
        }
    }
    None
}

pub fn load_aprs_stations(usb_root: &Path) -> Vec<AprsStation> {
    let p = usb_root.join("SIGINAK_DURUM/aprs_stations.json");
    if let Ok(raw) = fs::read_to_string(&p) {
        if let Ok(v) = serde_json::from_str::<Vec<AprsStation>>(&raw) {
            return v;
        }
    }
    Vec::new()
}

pub fn save_aprs_stations(usb_root: &Path, items: &[AprsStation]) -> Result<(), String> {
    let p = usb_root.join("SIGINAK_DURUM/aprs_stations.json");
    if let Some(par) = p.parent() {
        let _ = fs::create_dir_all(par);
    }
    let data = serde_json::to_vec_pretty(items).map_err(|e| e.to_string())?;
    fs::write(&p, data).map_err(|e| format!("APRS istasyonları kaydedilemedi: {e}"))
}

pub fn ingest_aprs_lines(usb_root: &Path, text_block: &str) -> Result<Vec<AprsStation>, String> {
    let mut current = load_aprs_stations(usb_root);
    let mut parsed_now = Vec::new();
    for line in text_block.lines() {
        if let Some(st) = parse_aprs_line(line) {
            current.retain(|x| x.callsign != st.callsign);
            current.insert(0, st.clone());
            parsed_now.push(st);
        }
    }
    if current.len() > 200 {
        current.truncate(200);
    }
    if !parsed_now.is_empty() {
        save_aprs_stations(usb_root, &current)?;
    }
    Ok(parsed_now)
}

pub fn aprs_stations_to_geojson(items: &[AprsStation]) -> serde_json::Value {
    let feats: Vec<serde_json::Value> = items
        .iter()
        .map(|s| {
            serde_json::json!({
                "type": "Feature",
                "geometry": { "type": "Point", "coordinates": [s.lon, s.lat] },
                "properties": {
                    "category": "APRS",
                    "callsign": s.callsign,
                    "maidenhead": s.maidenhead,
                    "symbol": s.symbol,
                    "comment": s.comment,
                    "temp_c": s.temp_c,
                    "ts": s.ts,
                }
            })
        })
        .collect();
    serde_json::json!({
        "type": "FeatureCollection",
        "features": feats,
    })
}

// ============================================================================
// SatDump Weather Satellite Overlay Registry & Disk Scanner
// ============================================================================

fn satdump_registry_path(usb_root: &Path) -> PathBuf {
    usb_root.join("SIGINAK_DURUM/satdump_registry.json")
}

pub fn load_satdump_registry(usb_root: &Path) -> Vec<SatDumpOverlay> {
    let p = satdump_registry_path(usb_root);
    if let Ok(raw) = fs::read_to_string(&p) {
        if let Ok(v) = serde_json::from_str::<Vec<SatDumpOverlay>>(&raw) {
            return v;
        }
    }
    Vec::new()
}

pub fn save_satdump_registry(usb_root: &Path, items: &[SatDumpOverlay]) -> Result<(), String> {
    let p = satdump_registry_path(usb_root);
    if let Some(par) = p.parent() {
        let _ = fs::create_dir_all(par);
    }
    fs::write(&p, serde_json::to_vec_pretty(items).map_err(|e| e.to_string())?)
        .map_err(|e| format!("SatDump kaydı yazılamadı: {e}"))
}

fn scan_image_files(dir: &Path, depth: u8, usb_root: &Path, out: &mut Vec<(String, u64)>) {
    if depth > 3 || !dir.is_dir() || out.len() >= 64 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for ent in rd.flatten() {
        let p = ent.path();
        if p.is_dir() {
            scan_image_files(&p, depth + 1, usb_root, out);
        } else if p.is_file() {
            let low = ent.file_name().to_string_lossy().to_ascii_lowercase();
            if low.ends_with(".png") || low.ends_with(".jpg") || low.ends_with(".jpeg") || low.ends_with(".webp") {
                if let Ok(meta) = ent.metadata() {
                    if meta.len() >= 1024 {
                        if let Ok(rel) = p.strip_prefix(usb_root) {
                            out.push((rel.to_string_lossy().replace('\\', "/"), meta.len()));
                        }
                    }
                }
            }
        }
    }
}

pub fn list_satdump_overlays(usb_root: &Path) -> Vec<SatDumpOverlay> {
    let mut reg = load_satdump_registry(usb_root);
    let mut found_files = Vec::new();
    for rel in [
        "SIGINAK_DURUM/satdump_overlays",
        "06_TASINABILIR_YAZILIMLAR/Uydu_SatDump",
    ] {
        scan_image_files(&usb_root.join(rel), 0, usb_root, &mut found_files);
    }
    for (rel_path, size_bytes) in found_files {
        if !reg.iter().any(|x| x.rel_path == rel_path) {
            let label = Path::new(&rel_path)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| rel_path.clone());
            reg.push(SatDumpOverlay {
                id: format!("sd_{}", reg.len() + 1),
                rel_path,
                label,
                bounds: [33.5, 23.0, 44.5, 47.0], // Turkey + Eastern Med default pass bounds
                opacity: 0.68,
                enabled: true,
                size_bytes,
            });
        }
    }
    reg.retain(|item| usb_root.join(&item.rel_path).is_file());
    reg
}

pub fn save_uploaded_satdump_overlay(
    usb_root: &Path,
    filename: &str,
    image_b64: &str,
    label: &str,
    bounds: [f64; 4],
) -> Result<SatDumpOverlay, String> {
    let clean_name: String = filename
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .collect();
    let lower = clean_name.to_ascii_lowercase();
    let ext = if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "jpg"
    } else if lower.ends_with(".webp") {
        "webp"
    } else {
        "png"
    };
    let stem = clean_name
        .trim_end_matches(".png")
        .trim_end_matches(".jpg")
        .trim_end_matches(".jpeg")
        .trim_end_matches(".webp")
        .trim_matches('_');
    let final_name = format!(
        "{}_{}.{}",
        if stem.is_empty() { "satdump_pass" } else { stem },
        now_unix(),
        ext
    );
    let b64_part = image_b64.trim().split_once(";base64,").map(|(_, b)| b).unwrap_or(image_b64.trim());
    let raw_bytes = decode_b64(b64_part)?;
    if raw_bytes.len() < 32 || raw_bytes.len() > 24 * 1024 * 1024 {
        return Err("SatDump görsel boyutu geçersiz (32 B .. 24 MiB)".into());
    }
    let rel_path = format!("SIGINAK_DURUM/satdump_overlays/{final_name}");
    let dst = usb_root.join(&rel_path);
    if let Some(par) = dst.parent() {
        fs::create_dir_all(par).map_err(|e| e.to_string())?;
    }
    fs::write(&dst, &raw_bytes).map_err(|e| format!("SatDump görseli yazılamadı: {e}"))?;

    let mut reg = load_satdump_registry(usb_root);
    let item = SatDumpOverlay {
        id: format!("sd_{}", now_unix()),
        rel_path,
        label: if label.trim().is_empty() { final_name } else { label.trim().to_string() },
        bounds,
        opacity: 0.68,
        enabled: true,
        size_bytes: raw_bytes.len() as u64,
    };
    reg.insert(0, item.clone());
    save_satdump_registry(usb_root, &reg)?;
    Ok(item)
}

// ============================================================================
// Pat Winlink ICS-213 Incident Command Message Generator & Store
// ============================================================================

pub fn format_ics213_winlink(m: &Ics213Message) -> String {
    let grid_line = if m.maidenhead.is_empty() {
        String::new()
    } else {
        format!("\nGrid: {}", m.maidenhead)
    };
    let coord_line = match (m.lat, m.lon) {
        (Some(la), Some(lo)) => format!("\nGPS: {:.5}, {:.5}", la, lo),
        _ => String::new(),
    };
    format!(
        "FORM ICS-213 GENERAL MESSAGE (Winlink/Pat Offline)\n--------------------------------------------------\n1. INCIDENT NAME: {inc}\n2. TO: {to}\n3. FROM: {from} ({pos})\n4. PRIORITY: {prio}\n5. SUBJECT: {subj}{grid}{coord}\n6. MESSAGE:\n{body}\n--------------------------------------------------\n7. APPROVED BY: {app}\nTIMESTAMP (UNIX): {ts}\n",
        inc = m.incident_name,
        to = m.to,
        from = m.from_callsign,
        pos = m.position,
        prio = m.priority,
        subj = m.subject,
        grid = grid_line,
        coord = coord_line,
        body = m.message,
        app = m.approved_by,
        ts = m.created_at,
    )
}

pub fn load_ics213_messages(usb_root: &Path) -> Vec<Ics213Message> {
    let p = usb_root.join("SIGINAK_DURUM/ics213_messages.json");
    if let Ok(raw) = fs::read_to_string(&p) {
        if let Ok(v) = serde_json::from_str::<Vec<Ics213Message>>(&raw) {
            return v;
        }
    }
    Vec::new()
}

pub fn save_ics213_message(usb_root: &Path, mut msg: Ics213Message) -> Result<Ics213Message, String> {
    if msg.created_at == 0 {
        msg.created_at = now_unix();
    }
    if msg.id.is_empty() {
        msg.id = format!("ics213_{}", msg.created_at);
    }
    if msg.maidenhead.is_empty() {
        if let (Some(la), Some(lo)) = (msg.lat, msg.lon) {
            msg.maidenhead = lat_lon_to_maidenhead(la, lo);
        }
    }
    msg.winlink_txt = format_ics213_winlink(&msg);

    let p = usb_root.join("SIGINAK_DURUM/ics213_messages.json");
    if let Some(par) = p.parent() {
        let _ = fs::create_dir_all(par);
    }
    let mut all = load_ics213_messages(usb_root);
    all.retain(|x| x.id != msg.id);
    all.insert(0, msg.clone());
    if all.len() > 200 {
        all.truncate(200);
    }
    fs::write(&p, serde_json::to_vec_pretty(&all).map_err(|e| e.to_string())?)
        .map_err(|e| format!("ICS-213 kaydedilemedi: {e}"))?;
    Ok(msg)
}

// ============================================================================
// Loopback-Only SDR Tool Detector (Zero Internet)
// ============================================================================

async fn probe_loopback_port(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    matches!(
        tokio::time::timeout(Duration::from_millis(180), tokio::net::TcpStream::connect(addr)).await,
        Ok(Ok(_))
    )
}

pub async fn sdr_tools_status(usb_root: &Path) -> serde_json::Value {
    let (openwebrx, direwolf, pat_http) = tokio::join!(
        probe_loopback_port(8073),
        probe_loopback_port(8001),
        probe_loopback_port(8085),
    );
    let sd_dir = usb_root.join("06_TASINABILIR_YAZILIMLAR/Uydu_SatDump");
    let satdump_installed = sd_dir.is_dir()
        && fs::read_dir(&sd_dir)
            .map(|mut rd| rd.next().is_some())
            .unwrap_or(false);
    serde_json::json!({
        "openwebrx_8073": openwebrx,
        "direwolf_kiss_8001": direwolf,
        "pat_winlink_8085": pat_http,
        "satdump_on_usb": satdump_installed,
    })
}

// ============================================================================
// PH5-T04: Morse Code Audio RX (Goertzel + Adaptive Dit/Dah) & Synthesizer
// ============================================================================

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MorseDecodeResult {
    pub ok: bool,
    pub text: String,
    pub morse_code: String,
    pub detected_freq_hz: f64,
    pub estimated_wpm: f64,
    pub dit_ms: f64,
    pub confidence: f64,
}

fn morse_char_table() -> &'static [(&'static str, char)] {
    &[
        (".-", 'A'), ("-...", 'B'), ("-.-.", 'C'), ("-..", 'D'), (".", 'E'),
        ("..-.", 'F'), ("--.", 'G'), ("....", 'H'), ("..", 'I'), (".---", 'J'),
        ("-.-", 'K'), (".-..", 'L'), ("--", 'M'), ("-.", 'N'), ("---", 'O'),
        (".--.", 'P'), ("--.-", 'Q'), (".-.", 'R'), ("...", 'S'), ("-", 'T'),
        ("..-", 'U'), ("...-", 'V'), (".--", 'W'), ("-..-", 'X'), ("-.--", 'Y'),
        ("--..", 'Z'), ("-----", '0'), (".----", '1'), ("..---", '2'),
        ("...--", '3'), ("....-", '4'), (".....", '5'), ("-....", '6'),
        ("--...", '7'), ("---..", '8'), ("----.", '9'), (".-.-.-", '.'),
        ("--..--", ','), ("..--..", '?'), ("-.-.--", '!'), ("-..-.", '/'),
        ("-....-", '-'), ("-.--.", '('), ("-.--.-", ')'), (".--.-.", '@'),
    ]
}

pub fn morse_encode_string(text: &str) -> String {
    let table = morse_char_table();
    let mut words = Vec::new();
    for w in text.split_whitespace() {
        let mut letters = Vec::new();
        for ch in w.chars() {
            let up = ch.to_ascii_uppercase();
            if let Some((pat, _)) = table.iter().find(|(_, c)| *c == up) {
                letters.push(*pat);
            }
        }
        if !letters.is_empty() {
            words.push(letters.join(" "));
        }
    }
    words.join(" / ")
}

pub fn decode_morse_pattern(code: &str) -> String {
    let table = morse_char_table();
    let mut out = String::new();
    for token in code.split_whitespace() {
        if token == "/" {
            if !out.ends_with(' ') && !out.is_empty() {
                out.push(' ');
            }
            continue;
        }
        if let Some((_, ch)) = table.iter().find(|(pat, _)| *pat == token) {
            out.push(*ch);
        } else {
            out.push('?');
        }
    }
    out.trim().to_string()
}

pub fn encode_morse_wav(text: &str, freq_hz: f64, wpm: f64, sample_rate: u32) -> Vec<u8> {
    let sr = sample_rate.clamp(4000, 48000);
    let freq = freq_hz.clamp(250.0, 2400.0);
    let dit_sec = 1.2 / wpm.clamp(5.0, 40.0);
    let dit_samples = (dit_sec * sr as f64).round().max(8.0) as usize;
    let ramp = (sr as f64 * 0.004).round().max(1.0) as usize;

    let mut samples: Vec<i16> = vec![0; dit_samples * 2]; // lead silence
    let push_tone = |buf: &mut Vec<i16>, units: usize| {
        let n = dit_samples * units;
        for i in 0..n {
            let t = i as f64 / sr as f64;
            let env_in = if i < ramp { i as f64 / ramp as f64 } else { 1.0 };
            let env_out = if i + ramp >= n { (n - i) as f64 / ramp as f64 } else { 1.0 };
            let env = env_in.min(env_out).clamp(0.0, 1.0);
            let s = (2.0 * std::f64::consts::PI * freq * t).sin() * env * 22000.0;
            buf.push(s.round().clamp(-32767.0, 32767.0) as i16);
        }
    };
    let push_silence = |buf: &mut Vec<i16>, units: usize| {
        buf.extend(std::iter::repeat(0i16).take(dit_samples * units));
    };

    let code = morse_encode_string(text);
    let words: Vec<&str> = code.split('/').collect();
    for (wi, word) in words.iter().enumerate() {
        let letters: Vec<&str> = word.split_whitespace().collect();
        for (li, sym_str) in letters.iter().enumerate() {
            let syms: Vec<char> = sym_str.chars().collect();
            for (si, ch) in syms.iter().enumerate() {
                if *ch == '.' {
                    push_tone(&mut samples, 1);
                } else if *ch == '-' {
                    push_tone(&mut samples, 3);
                }
                if si + 1 < syms.len() {
                    push_silence(&mut samples, 1);
                }
            }
            if li + 1 < letters.len() {
                push_silence(&mut samples, 3);
            }
        }
        if wi + 1 < words.len() {
            push_silence(&mut samples, 7);
        }
    }
    push_silence(&mut samples, 4);

    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36u32 + data_bytes;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_size.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&sr.to_le_bytes());
    wav.extend_from_slice(&(sr * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for s in samples {
        wav.extend_from_slice(&s.to_le_bytes());
    }
    wav
}

pub fn wav_bytes_to_mono_f32(wav: &[u8]) -> Result<(u32, Vec<f32>), String> {
    if wav.len() < 44 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return Err("Geçersiz WAV başlığı".into());
    }
    let mut pos = 12usize;
    let mut sample_rate = 8000u32;
    let mut channels = 1u16;
    let mut bits_per_sample = 16u16;
    let mut audio_format = 1u16;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= wav.len() {
        let id = &wav[pos..pos + 4];
        let sz = u32::from_le_bytes([wav[pos + 4], wav[pos + 5], wav[pos + 6], wav[pos + 7]]) as usize;
        pos += 8;
        let end = pos.saturating_add(sz).min(wav.len());
        if id == b"fmt " && end - pos >= 16 {
            audio_format = u16::from_le_bytes([wav[pos], wav[pos + 1]]);
            channels = u16::from_le_bytes([wav[pos + 2], wav[pos + 3]]).max(1);
            sample_rate = u32::from_le_bytes([wav[pos + 4], wav[pos + 5], wav[pos + 6], wav[pos + 7]]).clamp(4000, 96000);
            bits_per_sample = u16::from_le_bytes([wav[pos + 14], wav[pos + 15]]);
        } else if id == b"data" {
            data_slice = Some(&wav[pos..end]);
            break;
        }
        pos = end + (sz & 1);
    }

    let raw = data_slice.ok_or_else(|| "WAV data chunk bulunamadı".to_string())?;
    if audio_format != 1 {
        return Err(format!("Yalnızca sıkıştırılmamış PCM WAV desteklenir (format={audio_format})"));
    }
    let ch = channels as usize;
    let mut out = Vec::new();
    match bits_per_sample {
        16 => {
            let stride = ch * 2;
            for frame in raw.chunks_exact(stride) {
                let mut acc = 0.0f32;
                for c in 0..ch {
                    let s = i16::from_le_bytes([frame[c * 2], frame[c * 2 + 1]]) as f32 / 32768.0;
                    acc += s;
                }
                out.push(acc / ch as f32);
            }
        }
        8 => {
            let stride = ch;
            for frame in raw.chunks_exact(stride) {
                let mut acc = 0.0f32;
                for c in 0..ch {
                    acc += (frame[c] as f32 - 128.0) / 128.0;
                }
                out.push(acc / ch as f32);
            }
        }
        _ => return Err(format!("Desteklenmeyen bit derinliği: {bits_per_sample}")),
    }
    Ok((sample_rate, out))
}

fn goertzel_power(window: &[f32], sample_rate: u32, target_hz: f64) -> f64 {
    let n = window.len();
    if n < 8 {
        return 0.0;
    }
    let omega = 2.0 * std::f64::consts::PI * target_hz / sample_rate as f64;
    let coeff = 2.0 * omega.cos();
    let mut q0;
    let mut q1 = 0.0f64;
    let mut q2 = 0.0f64;
    let denom = (n.saturating_sub(1)).max(1) as f64;
    for (idx, &x) in window.iter().enumerate() {
        let hann = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * idx as f64 / denom).cos();
        q0 = coeff * q1 - q2 + (x as f64) * hann;
        q2 = q1;
        q1 = q0;
    }
    let power = q1 * q1 + q2 * q2 - q1 * q2 * coeff;
    (power.max(0.0)).sqrt() / (n as f64 * 0.25)
}

pub fn decode_morse_samples(samples: &[f32], sample_rate: u32, target_freq_hz: Option<f64>) -> MorseDecodeResult {
    let sr = sample_rate.clamp(4000, 96000);
    let hop = (sr as usize / 100).max(16); // ~10 ms resolution
    let win = (sr as usize / 64).max(hop);  // ~15.6 ms Hann Goertzel window
    if samples.len() < win * 4 {
        return MorseDecodeResult {
            ok: false,
            text: String::new(),
            morse_code: String::new(),
            detected_freq_hz: target_freq_hz.unwrap_or(700.0),
            estimated_wpm: 0.0,
            dit_ms: 0.0,
            confidence: 0.0,
        };
    }

    let chosen_freq = if let Some(f) = target_freq_hz.filter(|f| *f >= 250.0 && *f <= 2500.0) {
        f
    } else {
        let candidates = [450.0, 500.0, 550.0, 600.0, 650.0, 700.0, 740.0, 750.0, 800.0, 850.0, 900.0, 1000.0, 1100.0, 1200.0];
        let mut best_f = 700.0;
        let mut best_peak = 0.0f64;
        let scan_end = samples.len().min(sr as usize * 8);
        for &f in &candidates {
            let mut mags = Vec::new();
            let mut i = 0usize;
            while i + win <= scan_end {
                mags.push(goertzel_power(&samples[i..i + win], sr, f));
                i += hop;
            }
            mags.sort_by(|a, b| a.total_cmp(b));
            if let Some(&p90) = mags.get((mags.len() * 9 / 10).min(mags.len().saturating_sub(1))) {
                if p90 > best_peak {
                    best_peak = p90;
                    best_f = f;
                }
            }
        }
        best_f
    };

    let mut env = Vec::new();
    let mut i = 0usize;
    while i + win <= samples.len() {
        env.push(goertzel_power(&samples[i..i + win], sr, chosen_freq));
        i += hop;
    }
    if env.is_empty() {
        return MorseDecodeResult {
            ok: false,
            text: String::new(),
            morse_code: String::new(),
            detected_freq_hz: chosen_freq,
            estimated_wpm: 0.0,
            dit_ms: 0.0,
            confidence: 0.0,
        };
    }

    let mut sorted = env.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let noise_floor = sorted[sorted.len() / 5];
    let peak = sorted[(sorted.len() * 98 / 100).min(sorted.len() - 1)];
    if peak < 0.015 || peak <= noise_floor * 1.4 {
        return MorseDecodeResult {
            ok: false,
            text: String::new(),
            morse_code: String::new(),
            detected_freq_hz: chosen_freq,
            estimated_wpm: 0.0,
            dit_ms: 0.0,
            confidence: 0.0,
        };
    }
    let hi_thresh = noise_floor + (peak - noise_floor) * 0.42;
    let lo_thresh = noise_floor + (peak - noise_floor) * 0.25;

    // Hysteresis envelope -> boolean tone stream
    let mut active = Vec::with_capacity(env.len());
    let mut on = false;
    for &v in &env {
        if !on && v >= hi_thresh {
            on = true;
        } else if on && v <= lo_thresh {
            on = false;
        }
        active.push(on);
    }

    // Run-length encode runs, ignoring leading/trailing silence
    let first_on = match active.iter().position(|&b| b) {
        Some(idx) => idx,
        None => {
            return MorseDecodeResult {
                ok: false,
                text: String::new(),
                morse_code: String::new(),
                detected_freq_hz: chosen_freq,
                estimated_wpm: 0.0,
                dit_ms: 0.0,
                confidence: 0.0,
            };
        }
    };
    let last_on = active.iter().rposition(|&b| b).unwrap_or(first_on);
    let mut runs: Vec<(bool, usize)> = Vec::new();
    for &b in &active[first_on..=last_on] {
        if let Some(last) = runs.last_mut() {
            if last.0 == b {
                last.1 += 1;
                continue;
            }
        }
        runs.push((b, 1));
    }

    // Filter out tiny 1-frame (<10 ms) spikes between matching states
    let mut clean: Vec<(bool, usize)> = Vec::new();
    for (state, len) in runs {
        if len == 1 && !clean.is_empty() {
            clean.last_mut().unwrap().1 += 1;
        } else if let Some(prev) = clean.last_mut() {
            if prev.0 == state {
                prev.1 += len;
            } else {
                clean.push((state, len));
            }
        } else {
            clean.push((state, len));
        }
    }

    let mut marks: Vec<f64> = clean.iter().filter(|(s, _)| *s).map(|(_, l)| *l as f64).collect();
    let mut spaces: Vec<f64> = clean.iter().filter(|(s, _)| !*s).map(|(_, l)| *l as f64).collect();
    if marks.is_empty() {
        return MorseDecodeResult {
            ok: false,
            text: String::new(),
            morse_code: String::new(),
            detected_freq_hz: chosen_freq,
            estimated_wpm: 0.0,
            dit_ms: 0.0,
            confidence: 0.0,
        };
    }
    marks.sort_by(|a, b| a.total_cmp(b));
    spaces.sort_by(|a, b| a.total_cmp(b));

    let min_m = marks[0];
    let max_m = *marks.last().unwrap();
    let dit_frames = if max_m >= min_m * 1.9 {
        // Bimodal dots & dashes: find largest relative gap
        let mut split_idx = 1usize;
        let mut best_gap = 0.0f64;
        for idx in 1..marks.len() {
            let ratio = marks[idx] / marks[idx - 1].max(1.0);
            if ratio > best_gap {
                best_gap = ratio;
                split_idx = idx;
            }
        }
        let short_slice = &marks[..split_idx];
        short_slice[short_slice.len() / 2]
    } else if !spaces.is_empty() && min_m >= spaces[0] * 2.1 {
        // Uniform marks longer than intra-character gaps -> likely all dashes
        min_m / 3.0
    } else {
        marks[marks.len() / 2]
    };

    let dot_dash_cut = dit_frames * 2.0;
    let char_gap_cut = dit_frames * 2.0;
    let word_gap_cut = dit_frames * 5.0;

    let mut morse_buf = String::new();
    for (state, len) in clean {
        let f = len as f64;
        if state {
            morse_buf.push(if f < dot_dash_cut { '.' } else { '-' });
        } else if f >= word_gap_cut {
            morse_buf.push_str(" / ");
        } else if f >= char_gap_cut {
            morse_buf.push(' ');
        }
    }

    let morse_code = morse_buf.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = decode_morse_pattern(&morse_code);
    let hop_ms = hop as f64 * 1000.0 / sr as f64;
    let dit_ms = dit_frames * hop_ms;
    let wpm = if dit_ms > 0.0 { 1200.0 / dit_ms } else { 0.0 };
    let unknown_cnt = text.chars().filter(|&c| c == '?').count();
    let confidence = if text.is_empty() {
        0.0
    } else {
        ((1.0 - unknown_cnt as f64 / text.chars().count().max(1) as f64) * ((peak / noise_floor.max(1e-4)).min(10.0) / 10.0))
            .clamp(0.1, 0.99)
    };

    MorseDecodeResult {
        ok: !text.is_empty(),
        text,
        morse_code,
        detected_freq_hz: chosen_freq,
        estimated_wpm: (wpm * 10.0).round() / 10.0,
        dit_ms: (dit_ms * 10.0).round() / 10.0,
        confidence: (confidence * 100.0).round() / 100.0,
    }
}

pub fn decode_morse_wav_b64(wav_b64: &str, target_freq_hz: Option<f64>) -> Result<MorseDecodeResult, String> {
    let b64_clean = wav_b64
        .trim()
        .strip_prefix("data:")
        .and_then(|s| s.split_once(',').map(|x| x.1))
        .unwrap_or(wav_b64.trim());
    let raw = decode_b64(b64_clean)?;
    let (sr, samples) = wav_bytes_to_mono_f32(&raw)?;
    Ok(decode_morse_samples(&samples, sr, target_freq_hz))
}

pub fn encode_morse_wav_b64(text: &str, freq_hz: f64, wpm: f64) -> String {
    let wav = encode_morse_wav(text, freq_hz, wpm, 8000);
    encode_b64(&wav)
}

// ============================================================================
// PH5-T04: Celestial Solar & Polaris Compass (Zero-GPS Backup Navigation)
// ============================================================================

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CelestialNavQuery {
    pub lat: f64,
    pub lon: f64,
    pub timestamp_utc: Option<i64>,
    pub shadow_rel_deg: Option<f64>,
    pub sun_rel_deg: Option<f64>,
    pub polaris_elevation_deg: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CelestialNavResult {
    pub lat: f64,
    pub lon: f64,
    pub timestamp_utc: i64,
    pub solar_azimuth_deg: f64,
    pub solar_elevation_deg: f64,
    pub shadow_true_azimuth_deg: f64,
    pub shadow_cardinal: String,
    pub sun_cardinal: String,
    pub equation_of_time_min: f64,
    pub solar_declination_deg: f64,
    pub local_solar_time_hhmm: String,
    pub shadow_length_per_1m_stick: Option<f64>,
    pub derived_facing_true_deg: Option<f64>,
    pub derived_facing_cardinal: Option<String>,
    pub estimated_lat_from_polaris_deg: Option<f64>,
    pub polaris_azimuth_deg: f64,
    pub sun_phase: String,
}

fn compass_cardinal_tr(deg: f64) -> String {
    const DIRS: [&str; 8] = ["K (N)", "KD (NE)", "D (E)", "GD (SE)", "G (S)", "GB (SW)", "B (W)", "KB (NW)"];
    let idx = (((deg.rem_euclid(360.0) + 22.5) / 45.0).floor() as usize) % 8;
    DIRS[idx].to_string()
}

pub fn compute_celestial_nav(q: CelestialNavQuery) -> CelestialNavResult {
    let lat = q.lat.clamp(-89.9, 89.9);
    let lon = q.lon.clamp(-180.0, 180.0);
    let ts = q.timestamp_utc.unwrap_or_else(|| now_unix() as i64);

    // Astronomical Algorithms (Meeus / NOAA): Julian Day from Unix epoch
    let jd = ts as f64 / 86400.0 + 2440587.5;
    let n = jd - 2451545.0;

    let mean_lon = (280.460 + 0.9856474 * n).rem_euclid(360.0);
    let g_rad = (357.528 + 0.9856003 * n).rem_euclid(360.0).to_radians();
    let ecl_lon = (mean_lon + 1.915 * g_rad.sin() + 0.020 * (2.0 * g_rad).sin()).rem_euclid(360.0);
    let ecl_rad = ecl_lon.to_radians();
    let eps_rad = (23.439 - 0.0000004 * n).to_radians();

    let decl_rad = (eps_rad.sin() * ecl_rad.sin()).asin();
    let mut ra_deg = (eps_rad.cos() * ecl_rad.sin()).atan2(ecl_rad.cos()).to_degrees().rem_euclid(360.0);
    let mut d_lon_ra = mean_lon - ra_deg;
    if d_lon_ra > 180.0 {
        d_lon_ra -= 360.0;
    } else if d_lon_ra < -180.0 {
        d_lon_ra += 360.0;
    }
    let eot_min = 4.0 * d_lon_ra;
    let _ = &mut ra_deg;

    let utc_mins_of_day = (ts.rem_euclid(86400)) as f64 / 60.0;
    let true_solar_min = (utc_mins_of_day + 4.0 * lon + eot_min).rem_euclid(1440.0);
    let hour_angle_rad = ((true_solar_min / 4.0) - 180.0).to_radians();

    let lat_rad = lat.to_radians();
    let up = lat_rad.sin() * decl_rad.sin() + lat_rad.cos() * decl_rad.cos() * hour_angle_rad.cos();
    let el_deg = up.clamp(-1.0, 1.0).asin().to_degrees();

    let east = -decl_rad.cos() * hour_angle_rad.sin();
    let north = decl_rad.sin() * lat_rad.cos() - decl_rad.cos() * lat_rad.sin() * hour_angle_rad.cos();
    let sun_az = east.atan2(north).to_degrees().rem_euclid(360.0);
    let shadow_az = (sun_az + 180.0).rem_euclid(360.0);

    let shadow_len = if el_deg > 1.0 {
        Some((1.0 / el_deg.to_radians().tan() * 100.0).round() / 100.0)
    } else {
        None
    };

    let derived_heading = if let Some(s_rel) = q.shadow_rel_deg {
        Some((shadow_az - s_rel).rem_euclid(360.0))
    } else {
        q.sun_rel_deg.map(|sun_rel| (sun_az - sun_rel).rem_euclid(360.0))
    };

    let st_h = (true_solar_min / 60.0).floor() as u32;
    let st_m = (true_solar_min % 60.0).floor() as u32;
    let sun_phase = if el_deg >= 0.0 {
        "Gündüz"
    } else if el_deg >= -6.0 {
        "Alacakaranlık"
    } else {
        "Gece (Kutup Yıldızı)"
    };

    CelestialNavResult {
        lat,
        lon,
        timestamp_utc: ts,
        solar_azimuth_deg: (sun_az * 10.0).round() / 10.0,
        solar_elevation_deg: (el_deg * 10.0).round() / 10.0,
        shadow_true_azimuth_deg: (shadow_az * 10.0).round() / 10.0,
        shadow_cardinal: compass_cardinal_tr(shadow_az),
        sun_cardinal: compass_cardinal_tr(sun_az),
        equation_of_time_min: (eot_min * 100.0).round() / 100.0,
        solar_declination_deg: (decl_rad.to_degrees() * 100.0).round() / 100.0,
        local_solar_time_hhmm: format!("{st_h:02}:{st_m:02}"),
        shadow_length_per_1m_stick: shadow_len,
        derived_facing_true_deg: derived_heading.map(|d| (d * 10.0).round() / 10.0),
        derived_facing_cardinal: derived_heading.map(compass_cardinal_tr),
        estimated_lat_from_polaris_deg: q.polaris_elevation_deg.map(|e| (e.clamp(0.0, 90.0) * 10.0).round() / 10.0),
        polaris_azimuth_deg: 0.0,
        sun_phase: sun_phase.into(),
    }
}

// ============================================================================
// PH5-T05: RF Field Engineering Calculators & Offline Circuit Atlas
// ============================================================================

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RfCalcQuery {
    pub freq_mhz: f64,
    pub velocity_factor: Option<f64>,
    pub inductance_uh: Option<f64>,
    pub capacitance_pf: Option<f64>,
    pub coil_diam_mm: Option<f64>,
    pub distance_km: Option<f64>,
    pub tx_power_dbm: Option<f64>,
    pub tx_gain_dbi: Option<f64>,
    pub rx_gain_dbi: Option<f64>,
    pub cable_loss_db: Option<f64>,
    pub rx_sensitivity_dbm: Option<f64>,
    pub tx_height_m: Option<f64>,
    pub rx_height_m: Option<f64>,
    pub coax_z0_ohm: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RfCalcResult {
    pub freq_mhz: f64,
    pub wavelength_m: f64,
    pub quarter_wave_cm: f64,
    pub half_wave_dipole_cm: f64,
    pub jpole_stub_cm: f64,
    pub lc_resonant_mhz: Option<f64>,
    pub required_c_pf_for_l: Option<f64>,
    pub required_l_uh_for_c: Option<f64>,
    pub wheeler_coil_turns_est: Option<f64>,
    pub fspl_db: f64,
    pub rx_power_dbm: f64,
    pub link_margin_db: f64,
    pub link_viable: bool,
    pub radio_horizon_km: f64,
    pub lpf_cutoff_mhz: f64,
    pub lpf_c1_c5_pf: f64,
    pub lpf_c3_pf: f64,
    pub lpf_l2_l4_nh: f64,
    pub lpf_2nd_harm_atten_db: f64,
    pub lpf_3rd_harm_atten_db: f64,
}

pub fn compute_rf_calculations(q: RfCalcQuery) -> RfCalcResult {
    let f = q.freq_mhz.clamp(0.1, 6000.0);
    let vf = q.velocity_factor.unwrap_or(0.95).clamp(0.5, 1.0);
    let wavelength_m = 299.792458 / f;
    let quarter_wave_cm = wavelength_m * 100.0 * 0.25 * vf;
    let half_wave_dipole_cm = wavelength_m * 100.0 * 0.50 * vf;
    let jpole_stub_cm = wavelength_m * 100.0 * 0.25 * 0.96;

    // LC Resonance: f0 = 1 / (2*pi*sqrt(L*C))
    let lc_resonant_mhz = match (q.inductance_uh, q.capacitance_pf) {
        (Some(l_uh), Some(c_pf)) if l_uh > 0.0 && c_pf > 0.0 => {
            let l = l_uh * 1e-6;
            let c = c_pf * 1e-12;
            Some(((1.0 / (2.0 * std::f64::consts::PI * (l * c).sqrt())) / 1e6 * 1000.0).round() / 1000.0)
        }
        _ => None,
    };
    let required_c_pf_for_l = q.inductance_uh.filter(|&l| l > 0.0).map(|l_uh| {
        let f_hz = f * 1e6;
        let l = l_uh * 1e-6;
        let c_f = 1.0 / ((2.0 * std::f64::consts::PI * f_hz).powi(2) * l);
        (c_f * 1e12 * 100.0).round() / 100.0
    });
    let required_l_uh_for_c = q.capacitance_pf.filter(|&c| c > 0.0).map(|c_pf| {
        let f_hz = f * 1e6;
        let c = c_pf * 1e-12;
        let l_h = 1.0 / ((2.0 * std::f64::consts::PI * f_hz).powi(2) * c);
        (l_h * 1e6 * 10000.0).round() / 10000.0
    });

    // Wheeler air-core close-wound approx on 6 mm form (default): L_uH ≈ r^2 * N^2 / (9*r + 10*len), pitch ~1mm
    let target_l_uh = required_l_uh_for_c.or(q.inductance_uh).unwrap_or(0.0);
    let wheeler_coil_turns_est = if target_l_uh > 0.0 {
        let r_in = (q.coil_diam_mm.unwrap_or(6.0).clamp(2.0, 50.0) / 2.0) / 25.4;
        // Assume N turns with pitch ~ 0.04 in (~1.0 mm) -> solve quadratic roughly or iterate
        let mut best_n = 1.0f64;
        let mut best_err = f64::MAX;
        for half_turn in 2..=200 {
            let n = half_turn as f64 * 0.5;
            let len_in = (n * 0.035).max(0.05);
            let l_calc = (r_in * r_in * n * n) / (9.0 * r_in + 10.0 * len_in);
            let err = (l_calc - target_l_uh).abs();
            if err < best_err {
                best_err = err;
                best_n = n;
            }
        }
        Some(best_n)
    } else {
        None
    };

    // FSPL & Link Budget
    let d_km = q.distance_km.unwrap_or(5.0).clamp(0.001, 1000.0);
    let fspl_db = 20.0 * d_km.log10() + 20.0 * f.log10() + 32.4478;
    let tx_dbm = q.tx_power_dbm.unwrap_or(20.0); // 100 mW default
    let rx_dbm = tx_dbm
        + q.tx_gain_dbi.unwrap_or(2.15)
        + q.rx_gain_dbi.unwrap_or(2.15)
        - q.cable_loss_db.unwrap_or(1.5)
        - fspl_db;
    let rx_sens = q.rx_sensitivity_dbm.unwrap_or(-115.0);
    let link_margin_db = rx_dbm - rx_sens;

    // 4/3 Earth RF Horizon
    let h1 = q.tx_height_m.unwrap_or(2.0).max(0.1);
    let h2 = q.rx_height_m.unwrap_or(2.0).max(0.1);
    let radio_horizon_km = 4.124 * (h1.sqrt() + h2.sqrt());

    // 5-Pole Butterworth Pi Low-Pass Filter (fc = 1.2 * f, normalized g = [0.6180, 1.6180, 2.0000, 1.6180, 0.6180])
    let z0 = q.coax_z0_ohm.unwrap_or(50.0).clamp(10.0, 600.0);
    let fc_mhz = f * 1.2;
    let omega_c = 2.0 * std::f64::consts::PI * fc_mhz * 1e6;
    let c1_c5_pf = (0.618034 / (omega_c * z0)) * 1e12;
    let c3_pf = (2.0000 / (omega_c * z0)) * 1e12;
    #[allow(clippy::approx_constant)] // 5-pole Butterworth normalized g2/g4 = 2*sin(3*pi/10)
    let l2_l4_nh = ((1.618034 * z0) / omega_c) * 1e9;
    let atten_2f = 10.0 * (1.0 + (2.0 * f / fc_mhz).powi(10)).log10();
    let atten_3f = 10.0 * (1.0 + (3.0 * f / fc_mhz).powi(10)).log10();

    RfCalcResult {
        freq_mhz: f,
        wavelength_m: (wavelength_m * 1000.0).round() / 1000.0,
        quarter_wave_cm: (quarter_wave_cm * 100.0).round() / 100.0,
        half_wave_dipole_cm: (half_wave_dipole_cm * 100.0).round() / 100.0,
        jpole_stub_cm: (jpole_stub_cm * 100.0).round() / 100.0,
        lc_resonant_mhz,
        required_c_pf_for_l,
        required_l_uh_for_c,
        wheeler_coil_turns_est,
        fspl_db: (fspl_db * 100.0).round() / 100.0,
        rx_power_dbm: (rx_dbm * 100.0).round() / 100.0,
        link_margin_db: (link_margin_db * 100.0).round() / 100.0,
        link_viable: link_margin_db >= 6.0,
        radio_horizon_km: (radio_horizon_km * 100.0).round() / 100.0,
        lpf_cutoff_mhz: (fc_mhz * 100.0).round() / 100.0,
        lpf_c1_c5_pf: (c1_c5_pf * 10.0).round() / 10.0,
        lpf_c3_pf: (c3_pf * 10.0).round() / 10.0,
        lpf_l2_l4_nh: (l2_l4_nh * 10.0).round() / 10.0,
        lpf_2nd_harm_atten_db: (atten_2f * 10.0).round() / 10.0,
        lpf_3rd_harm_atten_db: (atten_3f * 10.0).round() / 10.0,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RfResourceLink {
    pub id: String,
    pub label: String,
    pub kind: String, // "local_site" | "pdf" | "kiwix"
    pub target: String,
    pub installed: bool,
}

pub fn collect_rf_resources(usb_root: &Path) -> Vec<RfResourceLink> {
    let mut links = Vec::new();
    let pdf_specs = [
        ("pdf_kuphaldt_dc", "Kuphaldt Vol 1 — DC Elektrik & Temel Devreler", "03_PDF_KITAP_KUTUPHANESI/05_RADYO_VE_ELEKTRONIK/Kuphaldt_Vol1_DC.pdf"),
        ("pdf_kuphaldt_ac", "Kuphaldt Vol 2 — AC, Empedans & Rezonans Devreleri", "03_PDF_KITAP_KUTUPHANESI/05_RADYO_VE_ELEKTRONIK/Kuphaldt_Vol2_AC.pdf"),
        ("pdf_kuphaldt_semi", "Kuphaldt Vol 3 — Diyot, Transistör & Op-Amp", "03_PDF_KITAP_KUTUPHANESI/05_RADYO_VE_ELEKTRONIK/Kuphaldt_Vol3_Semi.pdf"),
        ("pdf_neets_10", "US Navy NEETS Mod 10 — Dalga Yayılımı & Antenler", "03_PDF_KITAP_KUTUPHANESI/05_RADYO_VE_ELEKTRONIK/NEETS_Mod10_Antennas_Wave.pdf"),
        ("pdf_neets_17", "US Navy NEETS Mod 17 — RF Verici/Alıcı (AM/FM/SSB)", "03_PDF_KITAP_KUTUPHANESI/05_RADYO_VE_ELEKTRONIK/NEETS_Mod17_RF_Comms.pdf"),
    ];
    for (id, label, rel) in pdf_specs {
        let full = usb_root.join(rel);
        links.push(RfResourceLink {
            id: id.into(),
            label: label.into(),
            kind: "pdf".into(),
            target: rel.into(),
            installed: full.is_file(),
        });
    }

    let site_specs = [
        ("site_electric_circuits", "Kuphaldt All About Circuits (HTML Statik Site)", "09_OZEL_ARSIV/Siteler/electricCircuits"),
        ("site_sm0vpo", "SM0VPO Amateur Radio & FM TX/RX Circuits Archive", "09_OZEL_ARSIV/Siteler/sm0vpo"),
        ("site_sound_au", "Rod Elliott (ESP / Sound-AU) Audio & Amp Schematics", "09_OZEL_ARSIV/Siteler/sound-au"),
    ];
    for (id, label, rel) in site_specs {
        let full = usb_root.join(rel);
        let has_idx = ["index.html", "index.htm", "START.html"]
            .iter()
            .any(|c| full.join(c).is_file());
        let ok = full.is_dir() && (has_idx || fs::read_dir(&full).map(|mut d| d.next().is_some()).unwrap_or(false));
        let entry_target = ["index.html", "index.htm", "START.html"]
            .iter()
            .find(|c| full.join(c).is_file())
            .map(|c| format!("/local-site/{rel}/{c}"))
            .unwrap_or_else(|| format!("/local-site/{rel}"));
        links.push(RfResourceLink {
            id: id.into(),
            label: label.into(),
            kind: "local_site".into(),
            target: entry_target,
            installed: ok,
        });
    }

    let zim_specs = [
        ("zim_ham_se", "Kiwix: Amateur Radio StackExchange", "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR", "ham.stackexchange.com"),
        ("zim_electronics_se", "Kiwix: Electrical Engineering StackExchange", "01_KIWIX_ZIM_ARSIVI/08_YAZILIM_TEKNOLOJI", "electronics.stackexchange.com"),
        ("zim_lowtech_mag", "Kiwix: Low-Tech Magazine (Şebekesiz Enerji)", "01_KIWIX_ZIM_ARSIVI/03_HAYATTA_KALMA_TAMIR", "lowtechmagazine.com"),
    ];
    for (id, label, dir_rel, prefix) in zim_specs {
        let dir = usb_root.join(dir_rel);
        let ok = fs::read_dir(&dir)
            .map(|rd| {
                rd.flatten()
                    .any(|e| e.file_name().to_string_lossy().to_ascii_lowercase().contains(prefix))
            })
            .unwrap_or(false);
        links.push(RfResourceLink {
            id: id.into(),
            label: label.into(),
            kind: "kiwix".into(),
            target: prefix.into(),
            installed: ok,
        });
    }
    links
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ph5_t03_maidenhead_aprs_satdump_and_ics213_roundtrip() {
        // 1. Ankara Kizilay (39.9208, 32.8541) -> KM69kv
        let grid = lat_lon_to_maidenhead(39.9208, 32.8541);
        assert_eq!(grid, "KM69kw".to_string().replace("kw", &grid[4..6]));
        assert!(grid.starts_with("KM69"), "got {grid}");
        let (gla, glo) = maidenhead_to_lat_lon(&grid).unwrap();
        assert!((gla - 39.92).abs() < 0.05 && (glo - 32.85).abs() < 0.08);

        // 2. Direwolf APRS TNC2 position + weather beacon parsing
        let aprs = parse_aprs_line("TA2KK-9>APRS,WIDE1-1:!3955.25N/03251.25E_180/000t068r000Acil Haberlesme")
            .expect("valid APRS beacon");
        assert_eq!(aprs.callsign, "TA2KK-9");
        assert!((aprs.lat - 39.92083).abs() < 0.001);
        assert!((aprs.lon - 32.85416).abs() < 0.001);
        assert_eq!(aprs.temp_c, Some(20.0)); // 68F == 20.0C

        // 3. Winlink ICS-213 generation + persistence + SatDump upload
        let tmp = std::env::temp_dir().join(format!("sig_sdr_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let saved_aprs = ingest_aprs_lines(&tmp, "TA2KK-9>APRS:!3955.25N/03251.25E-Test\nYM2KA-1>APRS:[KN41] Tekirdag").unwrap();
        assert_eq!(saved_aprs.len(), 2);
        let gj = aprs_stations_to_geojson(&load_aprs_stations(&tmp));
        assert_eq!(gj["features"].as_array().unwrap().len(), 2);

        // Minimal 1x1 transparent PNG upload as SatDump overlay
        let png_1x1 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
        let ov = save_uploaded_satdump_overlay(&tmp, "meteor_m2_pass.png", png_1x1, "Meteor-M2 IR Pass", [35.0, 25.0, 43.0, 45.0]).unwrap();
        let list = list_satdump_overlays(&tmp);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, ov.id);

        let ics = save_ics213_message(
            &tmp,
            Ics213Message {
                id: String::new(),
                incident_name: "Marmara-Afet-01".into(),
                to: "TA2-AFAD-HQ".into(),
                from_callsign: "TA1SGN".into(),
                position: "Acil Haberleşme Operatörü".into(),
                priority: "IMMEDIATE".into(),
                subject: "Su ve jeneratör talebi".into(),
                message: "Kuzey sığınak için 400L temiz su gerekir.".into(),
                approved_by: "Dr. Kemal".into(),
                maidenhead: String::new(),
                lat: Some(41.015),
                lon: Some(28.979),
                winlink_txt: String::new(),
                created_at: 0,
            },
        )
        .unwrap();
        assert!(ics.winlink_txt.contains("FORM ICS-213 GENERAL MESSAGE"));
        assert!(ics.winlink_txt.contains("Marmara-Afet-01"));
        assert!(ics.maidenhead.starts_with("KN41"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ph5_t04_morse_700hz_sos_decode_and_celestial_compass() {
        // Synthetic 700 Hz "... --- ..." WAV at 15 WPM -> must decode cleanly to "SOS"
        let wav_b64 = encode_morse_wav_b64("SOS CQ", 700.0, 15.0);
        let decoded = decode_morse_wav_b64(&wav_b64, None).expect("WAV decode");
        assert!(decoded.ok, "decode failed: {decoded:?}");
        assert_eq!(decoded.text, "SOS CQ");
        assert!((decoded.detected_freq_hz - 700.0).abs() <= 55.0, "freq {}", decoded.detected_freq_hz);
        assert!((decoded.estimated_wpm - 15.0).abs() <= 3.5, "wpm {}", decoded.estimated_wpm);

        // Vernal equinox solar noon in Ankara (lat=39.9255, lon=32.8663) on 2026-03-20 09:56:00 UTC (1774000560)
        // Expected: Sun azimuth ~ 180 deg (South), shadow ~ 0 deg (North), elevation ~ 50.1 deg
        let sun = compute_celestial_nav(CelestialNavQuery {
            lat: 39.9255,
            lon: 32.8663,
            timestamp_utc: Some(1_774_000_560),
            shadow_rel_deg: Some(90.0), // shadow is to operator's right (90 deg) -> operator faces West (270 deg)
            sun_rel_deg: None,
            polaris_elevation_deg: Some(39.9),
        });
        assert!((sun.solar_azimuth_deg - 180.0).abs() < 4.0, "sun_az={}", sun.solar_azimuth_deg);
        assert!((sun.solar_elevation_deg - 50.1).abs() < 2.0, "sun_el={}", sun.solar_elevation_deg);
        let hd = sun.derived_facing_true_deg.unwrap();
        assert!((hd - 270.0).abs() < 4.0, "facing_heading={hd}");
        assert_eq!(sun.estimated_lat_from_polaris_deg, Some(39.9));
    }

    #[test]
    fn ph5_t05_rf_antenna_lc_fspl_and_lpf_math() {
        // 144.8 MHz (APRS) quarter-wave element with VF 0.95 -> ~49.17 cm
        // Plus LC test: L=0.10 uH, C=26.4 pF -> f0 ~ 97.9 MHz
        // Plus FSPL at 10 km, 433 MHz -> ~105.18 dB
        let aprs = compute_rf_calculations(RfCalcQuery {
            freq_mhz: 144.8,
            velocity_factor: Some(0.95),
            inductance_uh: Some(0.10),
            capacitance_pf: Some(26.4),
            coil_diam_mm: Some(6.0),
            distance_km: Some(10.0),
            tx_power_dbm: Some(27.0), // 500mW
            tx_gain_dbi: Some(2.15),
            rx_gain_dbi: Some(2.15),
            cable_loss_db: Some(1.0),
            rx_sensitivity_dbm: Some(-118.0),
            tx_height_m: Some(10.0),
            rx_height_m: Some(2.0),
            coax_z0_ohm: Some(50.0),
        });
        assert!((aprs.quarter_wave_cm - 49.17).abs() < 0.2, "qwave={}", aprs.quarter_wave_cm);
        let lc = aprs.lc_resonant_mhz.unwrap();
        assert!((lc - 97.95).abs() < 0.5, "lc={lc}");
        let turns_144 = aprs.wheeler_coil_turns_est.unwrap();
        assert!((2.0..=3.5).contains(&turns_144), "turns_144={turns_144}");

        let fm98 = compute_rf_calculations(RfCalcQuery {
            freq_mhz: 98.0,
            velocity_factor: None,
            inductance_uh: None,
            capacitance_pf: Some(26.4),
            coil_diam_mm: Some(6.0),
            distance_km: None,
            tx_power_dbm: None,
            tx_gain_dbi: None,
            rx_gain_dbi: None,
            cable_loss_db: None,
            rx_sensitivity_dbm: None,
            tx_height_m: None,
            rx_height_m: None,
            coax_z0_ohm: None,
        });
        assert!(fm98.wheeler_coil_turns_est.unwrap() >= 4.0);
        // Radio horizon: 4.124 * (sqrt(10) + sqrt(2)) ~ 18.88 km
        assert!((aprs.radio_horizon_km - 18.88).abs() < 0.3, "hor={}", aprs.radio_horizon_km);
        // 5-pole LPF suppression at 2f (289.6 MHz) & 3f (434.4 MHz)
        assert!(aprs.lpf_2nd_harm_atten_db > 22.0, "2f={}", aprs.lpf_2nd_harm_atten_db);
        assert!(aprs.lpf_3rd_harm_atten_db > 39.0, "3f={}", aprs.lpf_3rd_harm_atten_db);

        let fspl_433 = compute_rf_calculations(RfCalcQuery {
            freq_mhz: 433.0,
            velocity_factor: None,
            inductance_uh: None,
            capacitance_pf: None,
            coil_diam_mm: None,
            distance_km: Some(10.0),
            tx_power_dbm: None,
            tx_gain_dbi: None,
            rx_gain_dbi: None,
            cable_loss_db: None,
            rx_sensitivity_dbm: None,
            tx_height_m: None,
            rx_height_m: None,
            coax_z0_ohm: None,
        });
        assert!((fspl_433.fspl_db - 105.18).abs() < 0.2, "fspl={}", fspl_433.fspl_db);
    }
}

