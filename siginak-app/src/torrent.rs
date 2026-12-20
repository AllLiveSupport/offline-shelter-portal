//! Native pure-Rust BitTorrent (BEP-3/BEP-15) + WebSeed (BEP-19) download & verification engine.
//!
//! Works identically on Linux and Windows without requiring external `aria2c` or root installs.
//! Every piece is verified against the `.torrent` SHA-1 piece table before being committed to the
//! persistent `.torrent.bitmap` resume ledger.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ring::digest::{digest, SHA1_FOR_LEGACY_USE_ONLY};
use ring::rand::SecureRandom;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::Mutex;

use crate::catalog::{CancelFlags, DownloadMap};

const BLOCK_SIZE: usize = 16 * 1024;
const BITMAP_MAGIC: &[u8; 8] = b"SG_TOR1\0";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BVal {
    Int(i64),
    Bytes(Vec<u8>),
    List(Vec<BVal>),
    Dict(BTreeMap<Vec<u8>, BVal>),
}

impl BVal {
    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            BVal::Bytes(b) => Some(b),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<String> {
        self.as_bytes()
            .map(|b| String::from_utf8_lossy(b).into_owned())
    }

    pub fn as_int(&self) -> Option<i64> {
        match self {
            BVal::Int(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&[BVal]> {
        match self {
            BVal::List(l) => Some(l),
            _ => None,
        }
    }

    pub fn as_dict(&self) -> Option<&BTreeMap<Vec<u8>, BVal>> {
        match self {
            BVal::Dict(d) => Some(d),
            _ => None,
        }
    }

    pub fn get(&self, key: &str) -> Option<&BVal> {
        self.as_dict()?.get(key.as_bytes())
    }
}

/// Parses bencoded bytes returning `(value, next_offset)` along with raw offset span of `top["info"]`.
pub fn parse_bencode_with_info_span(data: &[u8]) -> Result<(BVal, Option<(usize, usize)>), String> {
    let mut info_span: Option<(usize, usize)> = None;

    fn parse_at(
        data: &[u8],
        pos: usize,
        is_root: bool,
        info_span: &mut Option<(usize, usize)>,
    ) -> Result<(BVal, usize), String> {
        if pos >= data.len() {
            return Err("Beklenmeyen bencode dosya sonu".into());
        }
        match data[pos] {
            b'i' => {
                let end = data[pos + 1..]
                    .iter()
                    .position(|&b| b == b'e')
                    .map(|rel| pos + 1 + rel)
                    .ok_or_else(|| "Bencode tamsayı sonu 'e' eksik".to_string())?;
                let s = std::str::from_utf8(&data[pos + 1..end])
                    .map_err(|_| "Geçersiz bencode UTF-8 tamsayı".to_string())?;
                let val: i64 = s
                    .parse()
                    .map_err(|_| format!("Geçersiz bencode tamsayı: {s}"))?;
                Ok((BVal::Int(val), end + 1))
            }
            b'l' => {
                let mut cur = pos + 1;
                let mut list = Vec::new();
                while cur < data.len() && data[cur] != b'e' {
                    let (v, next) = parse_at(data, cur, false, info_span)?;
                    list.push(v);
                    cur = next;
                }
                if cur >= data.len() {
                    return Err("Bencode liste sonu 'e' eksik".into());
                }
                Ok((BVal::List(list), cur + 1))
            }
            b'd' => {
                let mut cur = pos + 1;
                let mut map = BTreeMap::new();
                while cur < data.len() && data[cur] != b'e' {
                    let (k_val, after_k) = parse_at(data, cur, false, info_span)?;
                    let BVal::Bytes(key) = k_val else {
                        return Err("Bencode sözlük anahtarı bayt dizesi olmalı".into());
                    };
                    let val_start = after_k;
                    let (v, after_v) = parse_at(data, val_start, false, info_span)?;
                    if is_root && key.as_slice() == b"info" {
                        *info_span = Some((val_start, after_v));
                    }
                    map.insert(key, v);
                    cur = after_v;
                }
                if cur >= data.len() {
                    return Err("Bencode sözlük sonu 'e' eksik".into());
                }
                Ok((BVal::Dict(map), cur + 1))
            }
            b'0'..=b'9' => {
                let colon = data[pos..]
                    .iter()
                    .position(|&b| b == b':')
                    .map(|rel| pos + rel)
                    .ok_or_else(|| "Bencode dize ':' ayırıcısı eksik".to_string())?;
                let len_s = std::str::from_utf8(&data[pos..colon])
                    .map_err(|_| "Geçersiz bencode uzunluk".to_string())?;
                let len: usize = len_s
                    .parse()
                    .map_err(|_| format!("Geçersiz bencode dize uzunluğu: {len_s}"))?;
                let start = colon + 1;
                let end = start
                    .checked_add(len)
                    .ok_or_else(|| "Bencode uzunluk taşması".to_string())?;
                if end > data.len() {
                    return Err("Bencode bayt dilimi dosya boyutunu aşıyor".into());
                }
                Ok((BVal::Bytes(data[start..end].to_vec()), end))
            }
            other => Err(format!("Bilinmeyen bencode belirteci: 0x{other:02x}")),
        }
    }

    let (root, _) = parse_at(data, 0, true, &mut info_span)?;
    Ok((root, info_span))
}

#[derive(Clone, Debug)]
pub struct TorrentFilePart {
    pub rel_path: String,
    pub offset: u64,
    pub length: u64,
}

#[derive(Clone, Debug)]
pub struct TorrentMeta {
    pub name: String,
    pub info_hash: [u8; 20],
    pub piece_length: u64,
    pub total_length: u64,
    pub piece_hashes: Vec<[u8; 20]>,
    pub trackers: Vec<String>,
    pub webseeds: Vec<String>,
    pub files: Vec<TorrentFilePart>,
}

pub fn sha1_20(data: &[u8]) -> [u8; 20] {
    let d = digest(&SHA1_FOR_LEGACY_USE_ONLY, data);
    let mut out = [0u8; 20];
    out.copy_from_slice(d.as_ref());
    out
}

pub fn parse_torrent_bytes(data: &[u8]) -> Result<TorrentMeta, String> {
    let (root, info_span) = parse_bencode_with_info_span(data)?;
    let (i0, i1) = info_span.ok_or_else(|| "Torrent 'info' bölümü bulunamadı".to_string())?;
    let info_hash = sha1_20(&data[i0..i1]);

    let info = root
        .get("info")
        .ok_or_else(|| "Torrent 'info' sözlüğü geçersiz".to_string())?;
    let name = info
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or_else(|| "download.bin".to_string());
    let piece_length = info
        .get("piece length")
        .and_then(|v| v.as_int())
        .filter(|&n| n > 0)
        .ok_or_else(|| "Geçersiz torrent parça boyutu".to_string())? as u64;
    let pieces_raw = info
        .get("pieces")
        .and_then(|v| v.as_bytes())
        .ok_or_else(|| "Torrent SHA-1 parça tablosu eksik".to_string())?;
    if pieces_raw.is_empty() || pieces_raw.len() % 20 != 0 {
        return Err("Bozuk torrent SHA-1 parça uzunluğu".into());
    }
    let mut piece_hashes = Vec::with_capacity(pieces_raw.len() / 20);
    for chunk in pieces_raw.chunks_exact(20) {
        let mut h = [0u8; 20];
        h.copy_from_slice(chunk);
        piece_hashes.push(h);
    }

    let mut files = Vec::new();
    let total_length: u64 = if let Some(len) = info.get("length").and_then(|v| v.as_int()) {
        if len <= 0 {
            return Err("Geçersiz tek-dosya torrent boyutu".into());
        }
        let ulen = len as u64;
        files.push(TorrentFilePart {
            rel_path: name.clone(),
            offset: 0,
            length: ulen,
        });
        ulen
    } else if let Some(flist) = info.get("files").and_then(|v| v.as_list()) {
        let mut off = 0u64;
        for f in flist {
            let flen = f
                .get("length")
                .and_then(|v| v.as_int())
                .filter(|&n| n >= 0)
                .ok_or_else(|| "Çoklu-dosya torrent uzunluğu geçersiz".to_string())?
                as u64;
            let p_segs = f
                .get("path")
                .and_then(|v| v.as_list())
                .ok_or_else(|| "Çoklu-dosya torrent yolu eksik".to_string())?;
            let segs: Vec<String> = p_segs
                .iter()
                .filter_map(|s| s.as_str())
                .filter(|s| !s.is_empty() && s != "." && s != ".." && !s.contains(':'))
                .collect();
            let rel_path = if segs.is_empty() {
                "file.bin".into()
            } else {
                segs.join("/")
            };
            files.push(TorrentFilePart {
                rel_path,
                offset: off,
                length: flen,
            });
            off = off.saturating_add(flen);
        }
        off
    } else {
        return Err("Torrent boyut bilgisi bulunamadı".into());
    };

    let expected_pieces = ((total_length + piece_length - 1) / piece_length) as usize;
    if expected_pieces != piece_hashes.len() {
        return Err(format!(
            "Torrent parça sayısı uyuşmuyor ({} != {})",
            expected_pieces,
            piece_hashes.len()
        ));
    }

    let mut trackers = Vec::new();
    let mut seen_tr = HashSet::new();
    if let Some(a) = root.get("announce").and_then(|v| v.as_str()) {
        let tr = a.trim().to_string();
        if !tr.is_empty() && seen_tr.insert(tr.clone()) {
            trackers.push(tr);
        }
    }
    if let Some(tiers) = root.get("announce-list").and_then(|v| v.as_list()) {
        for tier in tiers {
            if let Some(items) = tier.as_list() {
                for item in items {
                    if let Some(a) = item.as_str() {
                        let tr = a.trim().to_string();
                        if !tr.is_empty() && seen_tr.insert(tr.clone()) {
                            trackers.push(tr);
                        }
                    }
                }
            }
        }
    }

    let mut webseeds = Vec::new();
    let mut seen_ws = HashSet::new();
    if let Some(ul) = root.get("url-list") {
        match ul {
            BVal::Bytes(_) => {
                if let Some(u) = ul.as_str() {
                    let s = u.trim().to_string();
                    if (s.starts_with("http://") || s.starts_with("https://"))
                        && seen_ws.insert(s.clone())
                    {
                        webseeds.push(s);
                    }
                }
            }
            BVal::List(items) => {
                for it in items {
                    if let Some(u) = it.as_str() {
                        let s = u.trim().to_string();
                        if (s.starts_with("http://") || s.starts_with("https://"))
                            && seen_ws.insert(s.clone())
                        {
                            webseeds.push(s);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    Ok(TorrentMeta {
        name,
        info_hash,
        piece_length,
        total_length,
        piece_hashes,
        trackers,
        webseeds,
        files,
    })
}

fn percent_encode_bytes(raw: &[u8]) -> String {
    let mut out = String::with_capacity(raw.len() * 3);
    for &b in raw {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push_str(&format!("{b:02X}"));
        }
    }
    out
}

fn parse_compact_peers_v4(raw: &[u8]) -> Vec<SocketAddr> {
    let mut out = Vec::new();
    for ch in raw.chunks_exact(6) {
        let ip = Ipv4Addr::new(ch[0], ch[1], ch[2], ch[3]);
        let port = u16::from_be_bytes([ch[4], ch[5]]);
        if port > 0 && !ip.is_unspecified() && !ip.is_multicast() {
            out.push(SocketAddr::V4(SocketAddrV4::new(ip, port)));
        }
    }
    out
}

async fn query_http_tracker(
    client: &reqwest::Client,
    tracker_url: &str,
    info_hash: &[u8; 20],
    peer_id: &[u8; 20],
    left: u64,
) -> Vec<SocketAddr> {
    let sep = if tracker_url.contains('?') { '&' } else { '?' };
    let url = format!(
        "{tracker_url}{sep}info_hash={}&peer_id={}&port=6881&uploaded=0&downloaded=0&left={left}&compact=1&numwant=50&event=started",
        percent_encode_bytes(info_hash),
        percent_encode_bytes(peer_id),
    );
    let Ok(resp) = client
        .get(&url)
        .timeout(Duration::from_secs(6))
        .send()
        .await
    else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(bytes) = resp.bytes().await else {
        return Vec::new();
    };
    let Ok((val, _)) = parse_bencode_with_info_span(&bytes) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(peers_val) = val.get("peers") {
        match peers_val {
            BVal::Bytes(b) => out.extend(parse_compact_peers_v4(b)),
            BVal::List(list) => {
                for p in list {
                    if let (Some(ip_s), Some(port)) = (
                        p.get("ip").and_then(|v| v.as_str()),
                        p.get("port").and_then(|v| v.as_int()),
                    ) {
                        if let (Ok(ip), Ok(uport)) = (ip_s.parse::<IpAddr>(), u16::try_from(port)) {
                            if uport > 0 {
                                out.push(SocketAddr::new(ip, uport));
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}

async fn query_udp_tracker(
    tracker_url: &str,
    info_hash: &[u8; 20],
    peer_id: &[u8; 20],
    left: u64,
) -> Vec<SocketAddr> {
    let Some(rest) = tracker_url.strip_prefix("udp://") else {
        return Vec::new();
    };
    let host_port = rest.split('/').next().unwrap_or("").trim();
    if host_port.is_empty() {
        return Vec::new();
    }
    let Ok(mut addrs) = tokio::net::lookup_host(host_port).await else {
        return Vec::new();
    };
    let Some(target) = addrs.find(|a| a.is_ipv4()) else {
        return Vec::new();
    };
    let Ok(sock) = UdpSocket::bind("0.0.0.0:0").await else {
        return Vec::new();
    };
    if sock.connect(target).await.is_err() {
        return Vec::new();
    }

    let mut tx_bytes = [0u8; 4];
    let _ = ring::rand::SystemRandom::new().fill(&mut tx_bytes);
    let tx_id = u32::from_be_bytes(tx_bytes);

    let mut conn_req = [0u8; 16];
    conn_req[0..8].copy_from_slice(&0x417_2710_1980u64.to_be_bytes());
    conn_req[8..12].copy_from_slice(&0u32.to_be_bytes());
    conn_req[12..16].copy_from_slice(&tx_id.to_be_bytes());
    if sock.send(&conn_req).await.is_err() {
        return Vec::new();
    }
    let mut buf = [0u8; 2048];
    let Ok(Ok(n)) = tokio::time::timeout(Duration::from_secs(3), sock.recv(&mut buf)).await else {
        return Vec::new();
    };
    if n < 16 || u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]) != 0 {
        return Vec::new();
    }
    if u32::from_be_bytes([buf[4], buf[5], buf[6], buf[7]]) != tx_id {
        return Vec::new();
    }
    let conn_id = &buf[8..16];

    let _ = ring::rand::SystemRandom::new().fill(&mut tx_bytes);
    let tx2 = u32::from_be_bytes(tx_bytes);
    let mut ann = [0u8; 98];
    ann[0..8].copy_from_slice(conn_id);
    ann[8..12].copy_from_slice(&1u32.to_be_bytes()); // announce
    ann[12..16].copy_from_slice(&tx2.to_be_bytes());
    ann[16..36].copy_from_slice(info_hash);
    ann[36..56].copy_from_slice(peer_id);
    ann[64..72].copy_from_slice(&left.to_be_bytes());
    ann[80..84].copy_from_slice(&2u32.to_be_bytes()); // started
    ann[92..96].copy_from_slice(&50i32.to_be_bytes());
    ann[96..98].copy_from_slice(&6881u16.to_be_bytes());
    if sock.send(&ann).await.is_err() {
        return Vec::new();
    }
    let Ok(Ok(n2)) = tokio::time::timeout(Duration::from_secs(4), sock.recv(&mut buf)).await else {
        return Vec::new();
    };
    if n2 < 20 || u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]) != 1 {
        return Vec::new();
    }
    parse_compact_peers_v4(&buf[20..n2])
}

async fn discover_peers(
    client: &reqwest::Client,
    meta: &TorrentMeta,
    peer_id: &[u8; 20],
) -> Vec<SocketAddr> {
    let mut futs = Vec::new();
    for tr in meta.trackers.iter().take(6) {
        let cli = client.clone();
        let tr_s = tr.clone();
        let ih = meta.info_hash;
        let pid = *peer_id;
        let len = meta.total_length;
        futs.push(tokio::spawn(async move {
            if tr_s.starts_with("http://") || tr_s.starts_with("https://") {
                query_http_tracker(&cli, &tr_s, &ih, &pid, len).await
            } else if tr_s.starts_with("udp://") {
                query_udp_tracker(&tr_s, &ih, &pid, len).await
            } else {
                Vec::new()
            }
        }));
    }
    let mut seen = HashSet::new();
    let mut peers = Vec::new();
    for f in futs {
        if let Ok(list) = f.await {
            for addr in list {
                if seen.insert(addr) {
                    peers.push(addr);
                }
            }
        }
    }
    peers
}

fn load_or_init_bitmap(bitmap_path: &Path, num_pieces: usize, total_length: u64) -> Vec<bool> {
    if let Ok(raw) = fs::read(bitmap_path) {
        let need_bytes = (num_pieces + 7) / 8;
        if raw.len() == 16 + need_bytes && &raw[0..8] == BITMAP_MAGIC {
            let stored_len = u64::from_le_bytes(raw[8..16].try_into().unwrap_or([0; 8]));
            if stored_len == total_length {
                let mut done = vec![false; num_pieces];
                for i in 0..num_pieces {
                    done[i] = (raw[16 + (i / 8)] & (1 << (i % 8))) != 0;
                }
                return done;
            }
        }
    }
    vec![false; num_pieces]
}

fn save_bitmap(bitmap_path: &Path, done: &[bool], total_length: u64) {
    let need_bytes = (done.len() + 7) / 8;
    let mut out = Vec::with_capacity(16 + need_bytes);
    out.extend_from_slice(BITMAP_MAGIC);
    out.extend_from_slice(&total_length.to_le_bytes());
    out.resize(16 + need_bytes, 0);
    for (i, &bit) in done.iter().enumerate() {
        if bit {
            out[16 + (i / 8)] |= 1 << (i % 8);
        }
    }
    let _ = fs::write(bitmap_path, out);
}

fn piece_byte_range(meta: &TorrentMeta, idx: usize) -> (u64, usize) {
    let start = (idx as u64) * meta.piece_length;
    let end = (start + meta.piece_length).min(meta.total_length);
    (start, (end - start) as usize)
}

async fn read_msg(stream: &mut TcpStream) -> Result<Option<(u8, Vec<u8>)>, ()> {
    let mut len_buf = [0u8; 4];
    match tokio::time::timeout(Duration::from_secs(12), stream.read_exact(&mut len_buf)).await {
        Ok(Ok(_)) => {}
        _ => return Err(()),
    }
    let len = u32::from_be_bytes(len_buf) as usize;
    if len == 0 {
        return Ok(None); // keep-alive
    }
    if len > 256 * 1024 {
        return Err(());
    }
    let mut payload = vec![0u8; len];
    match tokio::time::timeout(Duration::from_secs(15), stream.read_exact(&mut payload)).await {
        Ok(Ok(_)) => {}
        _ => return Err(()),
    }
    let id = payload[0];
    Ok(Some((id, payload[1..].to_vec())))
}

async fn fetch_piece_from_webseed(
    client: &reqwest::Client,
    url: &str,
    start: u64,
    len: usize,
) -> Result<Vec<u8>, String> {
    let end = start + len as u64 - 1;
    let resp = client
        .get(url)
        .header(reqwest::header::RANGE, format!("bytes={start}-{end}"))
        .timeout(Duration::from_secs(35))
        .send()
        .await
        .map_err(|e| format!("WebSeed bağlantı hatası: {e}"))?;
    let status = resp.status();
    if status != reqwest::StatusCode::PARTIAL_CONTENT && status != reqwest::StatusCode::OK {
        return Err(format!("WebSeed HTTP {status}"));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("WebSeed akış hatası: {e}"))?;
    if bytes.len() < len {
        return Err(format!("WebSeed eksik veri ({}/{})", bytes.len(), len));
    }
    Ok(bytes[..len].to_vec())
}

struct PeerConn {
    stream: TcpStream,
    has_pieces: Vec<bool>,
    choked: bool,
}

impl PeerConn {
    async fn connect(
        addr: SocketAddr,
        info_hash: &[u8; 20],
        peer_id: &[u8; 20],
        num_pieces: usize,
    ) -> Option<Self> {
        let mut stream = tokio::time::timeout(Duration::from_secs(4), TcpStream::connect(addr))
            .await
            .ok()?
            .ok()?;
        let mut hs = Vec::with_capacity(68);
        hs.push(19);
        hs.extend_from_slice(b"BitTorrent protocol");
        hs.extend_from_slice(&[0u8; 8]);
        hs.extend_from_slice(info_hash);
        hs.extend_from_slice(peer_id);
        tokio::time::timeout(Duration::from_secs(4), stream.write_all(&hs))
            .await
            .ok()?
            .ok()?;
        let mut r_hs = [0u8; 68];
        tokio::time::timeout(Duration::from_secs(5), stream.read_exact(&mut r_hs))
            .await
            .ok()?
            .ok()?;
        if r_hs[0] != 19 || &r_hs[1..20] != b"BitTorrent protocol" || &r_hs[28..48] != info_hash {
            return None;
        }
        // Send Interested
        let interested = [0, 0, 0, 1, 2];
        let _ = stream.write_all(&interested).await;

        let mut pc = Self {
            stream,
            has_pieces: vec![false; num_pieces],
            choked: true,
        };

        // Drain initial bitfield / unchoke up to 2.5s
        let deadline = Instant::now() + Duration::from_millis(2500);
        while Instant::now() < deadline {
            let Ok(res) = tokio::time::timeout(Duration::from_millis(600), read_msg(&mut pc.stream)).await else {
                break;
            };
            match res {
                Ok(None) => {}
                Ok(Some((0, _))) => pc.choked = true,
                Ok(Some((1, _))) => {
                    pc.choked = false;
                    if pc.has_pieces.iter().any(|&b| b) {
                        break;
                    }
                }
                Ok(Some((4, payload))) if payload.len() >= 4 => {
                    let idx = u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]) as usize;
                    if idx < num_pieces {
                        pc.has_pieces[idx] = true;
                    }
                }
                Ok(Some((5, bf))) => {
                    for i in 0..num_pieces {
                        let byte_i = i / 8;
                        let bit_i = 7 - (i % 8);
                        if byte_i < bf.len() && ((bf[byte_i] >> bit_i) & 1) != 0 {
                            pc.has_pieces[i] = true;
                        }
                    }
                    if !pc.choked {
                        break;
                    }
                }
                Ok(Some(_)) => {}
                Err(_) => return None,
            }
        }
        Some(pc)
    }

    async fn fetch_piece(&mut self, piece_idx: usize, piece_len: usize) -> Result<Vec<u8>, ()> {
        let mut out = vec![0u8; piece_len];
        let mut received = vec![false; (piece_len + BLOCK_SIZE - 1) / BLOCK_SIZE];
        let mut offsets: Vec<(usize, usize)> = Vec::with_capacity(received.len());
        let mut off = 0usize;
        while off < piece_len {
            let bl = (piece_len - off).min(BLOCK_SIZE);
            offsets.push((off, bl));
            off += bl;
        }
        // Pipeline up to 8 block requests at a time
        let mut next_req = 0usize;
        let mut in_flight = 0usize;
        let mut done_blocks = 0usize;
        let total_blocks = offsets.len();
        let piece_deadline = Instant::now() + Duration::from_secs(45);

        while done_blocks < total_blocks {
            if Instant::now() > piece_deadline {
                return Err(());
            }
            while !self.choked && in_flight < 8 && next_req < total_blocks {
                let (boff, blen) = offsets[next_req];
                let mut pkt = [0u8; 17];
                pkt[0..4].copy_from_slice(&13u32.to_be_bytes());
                pkt[4] = 6; // request
                pkt[5..9].copy_from_slice(&(piece_idx as u32).to_be_bytes());
                pkt[9..13].copy_from_slice(&(boff as u32).to_be_bytes());
                pkt[13..17].copy_from_slice(&(blen as u32).to_be_bytes());
                if self.stream.write_all(&pkt).await.is_err() {
                    return Err(());
                }
                next_req += 1;
                in_flight += 1;
            }
            match read_msg(&mut self.stream).await? {
                None => {}
                Some((0, _)) => {
                    self.choked = true;
                }
                Some((1, _)) => {
                    self.choked = false;
                }
                Some((4, p)) if p.len() >= 4 => {
                    let i = u32::from_be_bytes([p[0], p[1], p[2], p[3]]) as usize;
                    if i < self.has_pieces.len() {
                        self.has_pieces[i] = true;
                    }
                }
                Some((7, payload)) if payload.len() > 8 => {
                    let p_idx = u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]) as usize;
                    let begin = u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]) as usize;
                    let block = &payload[8..];
                    if p_idx == piece_idx && begin + block.len() <= piece_len {
                        let slot = begin / BLOCK_SIZE;
                        if slot < received.len() && !received[slot] {
                            out[begin..begin + block.len()].copy_from_slice(block);
                            received[slot] = true;
                            done_blocks += 1;
                            in_flight = in_flight.saturating_sub(1);
                        }
                    }
                }
                Some(_) => {}
            }
        }
        Ok(out)
    }
}

/// Download a `.torrent` using both BitTorrent swarm peers (HTTP/UDP trackers + BEP-3 peer wire)
/// and HTTP/HTTPS WebSeeds (`url-list` + extra HTTP mirrors), verifying every piece's SHA-1 hash.
pub async fn download_with_native_torrent(
    id: &str,
    meta: &TorrentMeta,
    extra_http_urls: &[String],
    part_path: &Path,
    final_path: &Path,
    client: &reqwest::Client,
    downloads: &DownloadMap,
    cancels: &CancelFlags,
) -> Result<(), String> {
    if meta.files.len() > 1 {
        return Err("Çoklu dosyalı torrent şu an yalnızca tek ZIM/arşiv modunda destekleniyor".into());
    }
    let bitmap_path = PathBuf::from(format!("{}.torrent.bitmap", part_path.display()));
    if let Some(parent) = part_path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    // Prepare sparse / pre-sized `.part` file
    {
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .open(part_path)
            .map_err(|e| format!("Hedef parça dosyası açılamadı: {e}"))?;
        let cur_len = file.metadata().map(|m| m.len()).unwrap_or(0);
        if cur_len != meta.total_length {
            file.set_len(meta.total_length)
                .map_err(|e| format!("Hedef dosya boyutu ayrılamadı: {e}"))?;
        }
    }

    let num_pieces = meta.piece_hashes.len();
    let mut done_vec = load_or_init_bitmap(&bitmap_path, num_pieces, meta.total_length);

    // If `.part` was wiped or replaced externally, re-check piece count heuristic: verify piece 0 if marked
    if done_vec.iter().any(|&d| d) {
        if let Ok(mut f) = fs::File::open(part_path) {
            for (idx, done_flag) in done_vec.iter_mut().enumerate() {
                if !*done_flag {
                    continue;
                }
                let (off, plen) = piece_byte_range(meta, idx);
                let mut buf = vec![0u8; plen];
                if f.seek(SeekFrom::Start(off)).is_err()
                    || f.read_exact(&mut buf).is_err()
                    || sha1_20(&buf) != meta.piece_hashes[idx]
                {
                    *done_flag = false;
                }
            }
        }
    }
    save_bitmap(&bitmap_path, &done_vec, meta.total_length);

    let initial_done_bytes: u64 = done_vec
        .iter()
        .enumerate()
        .filter(|(_, d)| **d)
        .map(|(i, _)| piece_byte_range(meta, i).1 as u64)
        .sum();

    let mut queue = VecDeque::new();
    for (idx, &d) in done_vec.iter().enumerate() {
        if !d {
            queue.push_back(idx);
        }
    }

    {
        let mut map = downloads.write().await;
        if let Some(t) = map.get_mut(id) {
            t.total_bytes = meta.total_length;
            t.downloaded_bytes = initial_done_bytes;
            t.status = "downloading".into();
            t.error = None;
        }
    }

    if !queue.is_empty() {
        let mut peer_id = *b"-SG0300-000000000000";
        let _ = ring::rand::SystemRandom::new().fill(&mut peer_id[8..20]);

        // Discover swarm peers in background + build combined webseed list
        let mut ws_urls = meta.webseeds.clone();
        for u in extra_http_urls {
            if (u.starts_with("http://") || u.starts_with("https://")) && !ws_urls.contains(u) {
                ws_urls.push(u.clone());
            }
        }

        let swarm_addrs = discover_peers(client, meta, &peer_id).await;
        let ws_urls = Arc::new(ws_urls);
        let meta_arc = Arc::new(meta.clone());
        let done_arc = Arc::new(Mutex::new(done_vec));
        let queue_arc = Arc::new(Mutex::new(queue));
        let file_mutex = Arc::new(Mutex::new(()));
        let bytes_counter = Arc::new(AtomicU64::new(initial_done_bytes));
        let active_peers = Arc::new(AtomicU64::new(0));
        let active_ws = Arc::new(AtomicU64::new(0));
        let aborted = Arc::new(AtomicBool::new(false));
        let first_err: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));

        // Progress ticker task
        let dl_map_p = downloads.clone();
        let cancels_p = cancels.clone();
        let aborted_p = aborted.clone();
        let bytes_p = bytes_counter.clone();
        let peers_p = active_peers.clone();
        let ws_p = active_ws.clone();
        let task_id_p = id.to_string();
        let tot_len = meta.total_length;
        let ticker = tokio::spawn(async move {
            let mut last_b = initial_done_bytes;
            let mut last_t = Instant::now();
            let mut ewma_mbps = 0.0f64;
            loop {
                tokio::time::sleep(Duration::from_millis(350)).await;
                if cancels_p.read().await.contains(&task_id_p) {
                    aborted_p.store(true, Ordering::Relaxed);
                    break;
                }
                if aborted_p.load(Ordering::Relaxed) {
                    break;
                }
                let cur_b = bytes_p.load(Ordering::Relaxed).min(tot_len);
                let dt = last_t.elapsed().as_secs_f64().max(0.05);
                let inst_mbps = (cur_b.saturating_sub(last_b) as f64) / dt / (1024.0 * 1024.0);
                ewma_mbps = if ewma_mbps == 0.0 { inst_mbps } else { ewma_mbps * 0.65 + inst_mbps * 0.35 };
                last_b = cur_b;
                last_t = Instant::now();
                let np = peers_p.load(Ordering::Relaxed);
                let nw = ws_p.load(Ordering::Relaxed);
                let mut map = dl_map_p.write().await;
                if let Some(t) = map.get_mut(&task_id_p) {
                    t.downloaded_bytes = cur_b;
                    t.total_bytes = tot_len;
                    t.speed_mbps = (ewma_mbps * 10.0).round() / 10.0;
                    t.mirror_note = Some(format!(
                        "BitTorrent: {np} eş (swarm) + {nw} WebSeed ayna • SHA-1 doğrulamalı"
                    ));
                }
            }
        });

        let mut workers = Vec::new();
        let ws_cursor = Arc::new(AtomicU64::new(0));

        // WebSeed concurrent workers (capped at 4 to keep mirrors friendly & resilient)
        let ws_worker_count = if ws_urls.is_empty() { 0 } else { ws_urls.len().min(4) };
        for w_idx in 0..ws_worker_count {
            let cli = client.clone();
            let urls = ws_urls.clone();
            let meta_c = meta_arc.clone();
            let done_c = done_arc.clone();
            let q_c = queue_arc.clone();
            let f_lock = file_mutex.clone();
            let b_cnt = bytes_counter.clone();
            let ws_cnt = active_ws.clone();
            let abort_c = aborted.clone();
            let part_p = part_path.to_path_buf();
            let bmp_p = bitmap_path.clone();
            let cur_c = ws_cursor.clone();
            let err_c = first_err.clone();
            workers.push(tokio::spawn(async move {
                ws_cnt.fetch_add(1, Ordering::Relaxed);
                let mut ws_i = w_idx % urls.len();
                let mut consec_fail = 0usize;
                loop {
                    if abort_c.load(Ordering::Relaxed) {
                        break;
                    }
                    let piece_idx = {
                        let mut q = q_c.lock().await;
                        q.pop_front()
                    };
                    let Some(idx) = piece_idx else {
                        break;
                    };
                    let (off, plen) = piece_byte_range(&meta_c, idx);
                    let mut ok_data: Option<Vec<u8>> = None;
                    for attempt in 0..urls.len().min(5) {
                        let mirror_idx = (ws_i + attempt) % urls.len();
                        let u = &urls[mirror_idx];
                        match fetch_piece_from_webseed(&cli, u, off, plen).await {
                            Ok(bytes) if sha1_20(&bytes) == meta_c.piece_hashes[idx] => {
                                ws_i = mirror_idx;
                                ok_data = Some(bytes);
                                break;
                            }
                            Ok(_) | Err(_) => {
                                tokio::time::sleep(Duration::from_millis(120)).await;
                            }
                        }
                    }
                    if let Some(bytes) = ok_data {
                        consec_fail = 0;
                        let write_res = {
                            let _g = f_lock.lock().await;
                            OpenOptions::new()
                                .write(true)
                                .open(&part_p)
                                .and_then(|mut f| {
                                    f.seek(SeekFrom::Start(off))?;
                                    f.write_all(&bytes)
                                })
                        };
                        if let Err(e) = write_res {
                            let mut fe = err_c.lock().await;
                            if fe.is_none() {
                                *fe = Some(format!("Disk yazma hatası: {e}"));
                            }
                            abort_c.store(true, Ordering::Relaxed);
                            break;
                        }
                        {
                            let mut d = done_c.lock().await;
                            d[idx] = true;
                            save_bitmap(&bmp_p, &d, meta_c.total_length);
                        }
                        b_cnt.fetch_add(plen as u64, Ordering::Relaxed);
                    } else {
                        q_c.lock().await.push_back(idx);
                        consec_fail += 1;
                        let _ = cur_c.fetch_add(1, Ordering::Relaxed);
                        if consec_fail >= 4 {
                            // Rotate to pause or finish if swarm peers carry remaining pieces
                            tokio::time::sleep(Duration::from_millis(800)).await;
                            if consec_fail >= 8 {
                                break;
                            }
                        }
                    }
                }
                ws_cnt.fetch_sub(1, Ordering::Relaxed);
            }));
        }

        // BitTorrent Swarm Peer Wire workers (up to 6 peers)
        for addr in swarm_addrs.into_iter().take(6) {
            let ih = meta_arc.info_hash;
            let pid = peer_id;
            let meta_c = meta_arc.clone();
            let done_c = done_arc.clone();
            let q_c = queue_arc.clone();
            let f_lock = file_mutex.clone();
            let b_cnt = bytes_counter.clone();
            let p_cnt = active_peers.clone();
            let abort_c = aborted.clone();
            let part_p = part_path.to_path_buf();
            let bmp_p = bitmap_path.clone();
            workers.push(tokio::spawn(async move {
                let Some(mut pc) = PeerConn::connect(addr, &ih, &pid, num_pieces).await else {
                    return;
                };
                if !pc.has_pieces.iter().any(|&h| h) {
                    return;
                }
                p_cnt.fetch_add(1, Ordering::Relaxed);
                let mut fails = 0usize;
                loop {
                    if abort_c.load(Ordering::Relaxed) {
                        break;
                    }
                    let chosen = {
                        let mut q = q_c.lock().await;
                        if let Some(pos) = q.iter().position(|&idx| pc.has_pieces.get(idx).copied().unwrap_or(false)) {
                            q.remove(pos)
                        } else {
                            None
                        }
                    };
                    let Some(idx) = chosen else {
                        // Either queue is empty or peer lacks remaining pieces
                        if q_c.lock().await.is_empty() {
                            break;
                        }
                        tokio::time::sleep(Duration::from_millis(300)).await;
                        fails += 1;
                        if fails >= 10 {
                            break;
                        }
                        continue;
                    };
                    let (off, plen) = piece_byte_range(&meta_c, idx);
                    match pc.fetch_piece(idx, plen).await {
                        Ok(bytes) if sha1_20(&bytes) == meta_c.piece_hashes[idx] => {
                            fails = 0;
                            let write_res = {
                                let _g = f_lock.lock().await;
                                OpenOptions::new()
                                    .write(true)
                                    .open(&part_p)
                                    .and_then(|mut f| {
                                        f.seek(SeekFrom::Start(off))?;
                                        f.write_all(&bytes)
                                    })
                            };
                            if write_res.is_err() {
                                q_c.lock().await.push_back(idx);
                                break;
                            }
                            {
                                let mut d = done_c.lock().await;
                                d[idx] = true;
                                save_bitmap(&bmp_p, &d, meta_c.total_length);
                            }
                            b_cnt.fetch_add(plen as u64, Ordering::Relaxed);
                        }
                        _ => {
                            q_c.lock().await.push_back(idx);
                            fails += 1;
                            if fails >= 3 {
                                break;
                            }
                        }
                    }
                }
                p_cnt.fetch_sub(1, Ordering::Relaxed);
            }));
        }

        for w in workers {
            let _ = w.await;
        }
        aborted.store(true, Ordering::Relaxed);
        let _ = ticker.await;

        if cancels.read().await.contains(id) {
            return Err("DURDURULDU".into());
        }
        if let Some(err) = first_err.lock().await.clone() {
            return Err(err);
        }
        let d_guard = done_arc.lock().await;
        let missing = d_guard.iter().filter(|&&b| !b).count();
        if missing > 0 {
            return Err(format!(
                "Torrent indirilemedi: {missing}/{num_pieces} parça tamamlanamadı (WebSeed ve eşler yanıt vermedi)"
            ));
        }
    }

    // Rename completed `.part` cleanly into final destination
    if let Some(parent) = final_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if final_path.exists() {
        let _ = fs::remove_file(final_path);
    }
    fs::rename(part_path, final_path).or_else(|_| {
        fs::copy(part_path, final_path)?;
        let _ = fs::remove_file(part_path);
        Ok::<(), std::io::Error>(())
    }).map_err(|e| format!("Tamamlanan torrent dosyası taşınamadı: {e}"))?;
    let _ = fs::remove_file(&bitmap_path);
    Ok(())
}

/// Generates a portable `.torrent`-bundle manifest & aria2c/qBittorrent link pack for downloading
/// selected Kiwix ZIM packs on an external internet-connected PC and carrying them back via USB.
pub fn build_portable_torrent_bundle_script(entries: &[(String, String, Option<String>, u64)]) -> String {
    let mut out = String::from(
        "# SIĞINAK PORTAL — Başka Bilgisayarda İndirme Listesi (.torrent + Doğrudan URL)\n\
         # Bu dosyayı internet erişimi olan bir bilgisayarda kullanın:\n\
         #   • Seçenek A (qBittorrent / Transmission): .torrent bağlantılarını açın veya\n\
         #     indirilen *.zim.torrent dosyalarını torrent istemcinize sürükleyin.\n\
         #   • Seçenek B (aria2c komutu): aria2c -i siginak_indirme_listesi.txt -x 4 -s 4 -c\n\n",
    );
    for (name, direct_url, tor_url, size_mb) in entries {
        out.push_str(&format!("# {} ({} MiB)\n", name, size_mb));
        if let Some(tu) = tor_url {
            out.push_str(&format!("{tu}\n"));
        }
        out.push_str(&format!("{direct_url}\n\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ben_str(s: &[u8]) -> Vec<u8> {
        let mut v = format!("{}:", s.len()).into_bytes();
        v.extend_from_slice(s);
        v
    }

    fn make_synthetic_torrent(payload: &[u8], piece_len: usize, ws_url: &str) -> Vec<u8> {
        let mut pieces = Vec::new();
        for ch in payload.chunks(piece_len) {
            pieces.extend_from_slice(&sha1_20(ch));
        }
        let mut info = Vec::new();
        info.push(b'd');
        info.extend_from_slice(&ben_str(b"length"));
        info.extend_from_slice(format!("i{}e", payload.len()).as_bytes());
        info.extend_from_slice(&ben_str(b"name"));
        info.extend_from_slice(&ben_str(b"sample.zim"));
        info.extend_from_slice(&ben_str(b"piece length"));
        info.extend_from_slice(format!("i{piece_len}e").as_bytes());
        info.extend_from_slice(&ben_str(b"pieces"));
        info.extend_from_slice(&ben_str(&pieces));
        info.push(b'e');

        let mut root = Vec::new();
        root.push(b'd');
        root.extend_from_slice(&ben_str(b"announce"));
        root.extend_from_slice(&ben_str(b"http://127.0.0.1:9/announce"));
        root.extend_from_slice(&ben_str(b"info"));
        root.extend_from_slice(&info);
        root.extend_from_slice(&ben_str(b"url-list"));
        root.push(b'l');
        root.extend_from_slice(&ben_str(ws_url.as_bytes()));
        root.push(b'e');
        root.push(b'e');
        root
    }

    #[test]
    fn bencode_parser_extracts_info_hash_and_webseeds() {
        let payload = b"ZIM\x04test-payload-0123456789ABCDEF";
        let tor = make_synthetic_torrent(payload, 16, "http://127.0.0.1:18089/sample.zim");
        let meta = parse_torrent_bytes(&tor).expect("valid torrent");
        assert_eq!(meta.name, "sample.zim");
        assert_eq!(meta.total_length, payload.len() as u64);
        assert_eq!(meta.piece_length, 16);
        assert_eq!(meta.piece_hashes.len(), 3);
        assert_eq!(meta.webseeds, vec!["http://127.0.0.1:18089/sample.zim"]);
        assert_eq!(meta.trackers, vec!["http://127.0.0.1:9/announce"]);
    }

    #[tokio::test]
    async fn native_torrent_engine_downloads_and_verifies_webseed_ranges() {
        use axum::{extract::State, http::{header, HeaderMap, StatusCode}, response::IntoResponse, routing::get, Router};

        let mut payload = Vec::with_capacity(90_000);
        for i in 0..90_000u32 {
            payload.push(((i * 31 + 7) & 0xff) as u8);
        }
        let shared = Arc::new(payload.clone());
        let app = Router::new().route(
            "/test.zim",
            get(|State(buf): State<Arc<Vec<u8>>>, hdrs: HeaderMap| async move {
                if let Some(rng) = hdrs.get(header::RANGE).and_then(|v| v.to_str().ok()) {
                    if let Some(spec) = rng.strip_prefix("bytes=") {
                        let (s, e) = spec.split_once('-').unwrap_or(("0", "0"));
                        let a: usize = s.parse().unwrap_or(0);
                        let b: usize = e.parse::<usize>().unwrap_or(buf.len() - 1).min(buf.len() - 1);
                        return (
                            StatusCode::PARTIAL_CONTENT,
                            [(header::CONTENT_RANGE, format!("bytes {a}-{b}/{}", buf.len()))],
                            buf[a..=b].to_vec(),
                        )
                            .into_response();
                    }
                }
                (StatusCode::OK, buf.as_ref().clone()).into_response()
            }),
        ).with_state(shared);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let url = format!("http://127.0.0.1:{}/test.zim", addr.port());
        let tor_bytes = make_synthetic_torrent(&payload, 16 * 1024, &url);
        let meta = parse_torrent_bytes(&tor_bytes).unwrap();

        let dir = std::env::temp_dir().join(format!("sg_tor_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let part_p = dir.join("test.zim.part");
        let fin_p = dir.join("test.zim");

        let cli = reqwest::Client::builder().no_proxy().build().unwrap();
        let downloads: DownloadMap = Arc::new(tokio::sync::RwLock::new(std::collections::HashMap::new()));
        let cancels: CancelFlags = Arc::new(tokio::sync::RwLock::new(HashSet::new()));
        download_with_native_torrent("t1", &meta, &[], &part_p, &fin_p, &cli, &downloads, &cancels)
            .await
            .expect("native torrent download should pass");

        let got = fs::read(&fin_p).unwrap();
        assert_eq!(got, payload);
        assert!(!part_p.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}

