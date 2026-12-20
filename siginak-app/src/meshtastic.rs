use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc,
    },
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{broadcast, mpsc, Mutex, RwLock};

use crate::routes::LanChatMsg;

pub const BROADCAST_NUM: u32 = 0xFFFF_FFFF;
pub const STREAM_START1: u8 = 0x94;
pub const STREAM_START2: u8 = 0xC3;
pub const MAX_FRAME_LEN: usize = 512;

pub mod portnum {
    pub const UNKNOWN_APP: u32 = 0;
    pub const TEXT_MESSAGE_APP: u32 = 1;
    pub const POSITION_APP: u32 = 3;
    pub const NODEINFO_APP: u32 = 4;
    pub const TELEMETRY_APP: u32 = 67;
    pub const ATAK_PLUGIN: u32 = 72;
    pub const RETICULUM_TUNNEL_APP: u32 = 76;
    pub const ATAK_PLUGIN_V2: u32 = 78;
    pub const ATAK_FORWARDER: u32 = 257;
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SerialPortInfo {
    pub path: String,
    pub label: String,
    pub vendor_id: Option<String>,
    pub product_id: Option<String>,
    pub known_lora_board: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HardwareProfile {
    pub model_id: u32,
    pub model_code: &'static str,
    pub name: &'static str,
    pub mcu: &'static str,
    pub radio: &'static str,
    pub flash_method: &'static str,
    pub usb_vid_pids: &'static str,
    pub band_note: &'static str,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MeshNode {
    pub num: u32,
    pub node_id: String,
    pub short_name: String,
    pub long_name: String,
    pub hw_model: String,
    pub battery_level: Option<u32>,
    pub voltage: Option<f32>,
    pub snr: Option<f32>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub alt_m: Option<i32>,
    pub hops_away: Option<u32>,
    pub last_heard: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CasevacPin {
    pub id: String,
    pub callsign: String,
    pub team: String,
    pub role: String,
    pub triage: String,
    pub lat: f64,
    pub lon: f64,
    pub alt_m: i32,
    pub message: String,
    pub cot_type: String,
    pub from_node: String,
    pub battery: Option<u32>,
    pub ts: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MeshPacketLog {
    pub id: u32,
    pub from_node: String,
    pub to_node: String,
    pub portnum: u32,
    pub port_name: String,
    pub summary: String,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub is_casevac: bool,
    pub rx_snr: f32,
    pub ts: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TakCasevacPayload {
    pub callsign: String,
    pub device_callsign: String,
    pub team: u32,
    pub role: u32,
    pub battery: u32,
    pub lat: f64,
    pub lon: f64,
    pub alt_m: i32,
    pub speed_ms: u32,
    pub course_deg: u32,
    pub message: String,
    pub cot_type: String,
    pub triage: String,
    pub is_casevac: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DecodedPacketBody {
    Text(String),
    Position { lat: f64, lon: f64, alt_m: i32 },
    User { id: String, long_name: String, short_name: String, hw_model: u32 },
    Telemetry { battery_level: Option<u32>, voltage: Option<f32> },
    Tak(TakDecoded),
    Raw { portnum: u32, len: usize },
}

#[derive(Clone, Debug, PartialEq)]
pub struct TakDecoded {
    pub callsign: String,
    pub device_callsign: String,
    pub role: u32,
    pub team: u32,
    pub battery: Option<u32>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub alt_m: i32,
    pub message: String,
    pub detail_xml: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FromRadioEvent {
    MyInfo {
        my_node_num: u32,
        pio_env: String,
    },
    NodeInfo {
        num: u32,
        short_name: String,
        long_name: String,
        hw_model: u32,
        snr: Option<f32>,
        lat: Option<f64>,
        lon: Option<f64>,
        alt_m: Option<i32>,
        battery_level: Option<u32>,
        voltage: Option<f32>,
        hops_away: Option<u32>,
        last_heard: u64,
    },
    ConfigComplete(u32),
    Packet {
        id: u32,
        from: u32,
        to: u32,
        channel: u32,
        rx_snr: f32,
        hop_limit: u32,
        portnum: u32,
        body: DecodedPacketBody,
    },
}

// ============================================================================
// Minimal Zero-Dependency Protobuf Wire Primitives
// ============================================================================

pub fn encode_varint(mut v: u64, out: &mut Vec<u8>) {
    loop {
        let b = (v & 0x7F) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            break;
        }
        out.push(b | 0x80);
    }
}

#[inline]
fn encode_tag(field_num: u32, wire_type: u8, out: &mut Vec<u8>) {
    encode_varint(((field_num as u64) << 3) | (wire_type as u64), out);
}

fn push_varint_field(field_num: u32, val: u64, out: &mut Vec<u8>) {
    encode_tag(field_num, 0, out);
    encode_varint(val, out);
}

fn push_fixed32_field(field_num: u32, val: u32, out: &mut Vec<u8>) {
    encode_tag(field_num, 5, out);
    out.extend_from_slice(&val.to_le_bytes());
}

fn push_sfixed32_field(field_num: u32, val: i32, out: &mut Vec<u8>) {
    encode_tag(field_num, 5, out);
    out.extend_from_slice(&val.to_le_bytes());
}

fn push_bytes_field(field_num: u32, bytes: &[u8], out: &mut Vec<u8>) {
    encode_tag(field_num, 2, out);
    encode_varint(bytes.len() as u64, out);
    out.extend_from_slice(bytes);
}

fn decode_varint(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let mut val = 0u64;
    let mut shift = 0u32;
    while *pos < buf.len() && shift < 64 {
        let byte = buf[*pos];
        *pos += 1;
        val |= ((byte & 0x7F) as u64) << shift;
        if (byte & 0x80) == 0 {
            return Some(val);
        }
        shift += 7;
    }
    None
}

#[derive(Clone, Copy)]
enum PbFieldVal<'a> {
    Varint(u64),
    Fixed32([u8; 4]),
    Fixed64([u8; 8]),
    Bytes(&'a [u8]),
}

fn decode_pb_fields(buf: &[u8]) -> Vec<(u32, PbFieldVal<'_>)> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < buf.len() {
        let Some(tag) = decode_varint(buf, &mut pos) else {
            break;
        };
        let field_num = (tag >> 3) as u32;
        let wire_type = (tag & 7) as u8;
        if field_num == 0 {
            break;
        }
        match wire_type {
            0 => {
                let Some(v) = decode_varint(buf, &mut pos) else {
                    break;
                };
                out.push((field_num, PbFieldVal::Varint(v)));
            }
            1 => {
                if pos + 8 > buf.len() {
                    break;
                }
                let mut arr = [0u8; 8];
                arr.copy_from_slice(&buf[pos..pos + 8]);
                pos += 8;
                out.push((field_num, PbFieldVal::Fixed64(arr)));
            }
            2 => {
                let Some(len) = decode_varint(buf, &mut pos) else {
                    break;
                };
                let Ok(len_us) = usize::try_from(len) else {
                    break;
                };
                if pos.saturating_add(len_us) > buf.len() {
                    break;
                }
                let slice = &buf[pos..pos + len_us];
                pos += len_us;
                out.push((field_num, PbFieldVal::Bytes(slice)));
            }
            5 => {
                if pos + 4 > buf.len() {
                    break;
                }
                let mut arr = [0u8; 4];
                arr.copy_from_slice(&buf[pos..pos + 4]);
                pos += 4;
                out.push((field_num, PbFieldVal::Fixed32(arr)));
            }
            _ => break,
        }
    }
    out
}

fn pb_u32(v: PbFieldVal<'_>) -> Option<u32> {
    match v {
        PbFieldVal::Varint(n) => Some(n as u32),
        PbFieldVal::Fixed32(a) => Some(u32::from_le_bytes(a)),
        _ => None,
    }
}

fn pb_sfixed32(v: PbFieldVal<'_>) -> Option<i32> {
    match v {
        PbFieldVal::Fixed32(a) => Some(i32::from_le_bytes(a)),
        PbFieldVal::Varint(n) => Some(n as i32),
        _ => None,
    }
}

fn pb_f32(v: PbFieldVal<'_>) -> Option<f32> {
    match v {
        PbFieldVal::Fixed32(a) => Some(f32::from_le_bytes(a)),
        _ => None,
    }
}

fn pb_str(v: PbFieldVal<'_>) -> Option<String> {
    match v {
        PbFieldVal::Bytes(b) => Some(String::from_utf8_lossy(b).into_owned()),
        _ => None,
    }
}

// ============================================================================
// Meshtastic 0x94 0xC3 Serial / TCP Framing
// ============================================================================

pub fn frame_packet(pb_payload: &[u8]) -> Result<Vec<u8>, String> {
    if pb_payload.is_empty() || pb_payload.len() > MAX_FRAME_LEN {
        return Err(format!(
            "Geçersiz Meshtastic çerçeve boyutu: {} bayt (1..={})",
            pb_payload.len(),
            MAX_FRAME_LEN
        ));
    }
    let mut framed = Vec::with_capacity(4 + pb_payload.len());
    framed.push(STREAM_START1);
    framed.push(STREAM_START2);
    framed.push(((pb_payload.len() >> 8) & 0xFF) as u8);
    framed.push((pb_payload.len() & 0xFF) as u8);
    framed.extend_from_slice(pb_payload);
    Ok(framed)
}

#[derive(Default)]
pub struct FrameParser {
    buf: Vec<u8>,
}

impl FrameParser {
    pub fn push(&mut self, incoming: &[u8]) -> Vec<Vec<u8>> {
        self.buf.extend_from_slice(incoming);
        if self.buf.len() > 16_384 {
            let drop_n = self.buf.len() - 4096;
            self.buf.drain(0..drop_n);
        }
        let mut frames = Vec::new();
        loop {
            let Some(start) = self
                .buf
                .windows(2)
                .position(|w| w[0] == STREAM_START1 && w[1] == STREAM_START2)
            else {
                // Retain trailing 0x94 byte in case frame header spans chunks
                if self.buf.last() == Some(&STREAM_START1) {
                    self.buf = vec![STREAM_START1];
                } else {
                    self.buf.clear();
                }
                break;
            };
            if start > 0 {
                self.buf.drain(0..start);
            }
            if self.buf.len() < 4 {
                break;
            }
            let pkt_len = ((self.buf[2] as usize) << 8) | (self.buf[3] as usize);
            if pkt_len == 0 || pkt_len > MAX_FRAME_LEN {
                // Corrupt header; advance past false magic bytes
                self.buf.drain(0..2);
                continue;
            }
            if self.buf.len() < 4 + pkt_len {
                break;
            }
            let payload = self.buf[4..4 + pkt_len].to_vec();
            self.buf.drain(0..4 + pkt_len);
            frames.push(payload);
        }
        frames
    }
}

// ============================================================================
// Encoders: ToRadio / MeshPacket / Position / TAKPacket (ATAK_PLUGIN = 72)
// ============================================================================

pub fn encode_want_config(config_id: u32) -> Vec<u8> {
    let mut pb = Vec::with_capacity(8);
    push_varint_field(3, config_id as u64, &mut pb);
    frame_packet(&pb).unwrap_or(pb)
}

fn wrap_to_radio_data(
    to: u32,
    channel: u32,
    msg_id: u32,
    port: u32,
    payload: &[u8],
    want_ack: bool,
    priority: Option<u32>,
) -> Result<Vec<u8>, String> {
    let mut data_pb = Vec::with_capacity(16 + payload.len());
    push_varint_field(1, port as u64, &mut data_pb);
    push_bytes_field(2, payload, &mut data_pb);

    let mut mp_pb = Vec::with_capacity(32 + data_pb.len());
    push_fixed32_field(2, to, &mut mp_pb);
    if channel > 0 {
        push_varint_field(3, channel as u64, &mut mp_pb);
    }
    push_bytes_field(4, &data_pb, &mut mp_pb);
    push_fixed32_field(6, msg_id, &mut mp_pb);
    push_varint_field(9, 3, &mut mp_pb); // hop_limit = 3
    if want_ack {
        push_varint_field(10, 1, &mut mp_pb);
    }
    if let Some(prio) = priority {
        push_varint_field(11, prio as u64, &mut mp_pb);
    }

    let mut to_radio = Vec::with_capacity(4 + mp_pb.len());
    push_bytes_field(1, &mp_pb, &mut to_radio);
    frame_packet(&to_radio)
}

pub fn encode_text_to_radio(
    to: u32,
    channel: u32,
    msg_id: u32,
    text: &str,
) -> Result<Vec<u8>, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("Boş LoRa mesajı gönderilemez".into());
    }
    let truncated: String = trimmed.chars().take(200).collect();
    wrap_to_radio_data(
        to,
        channel,
        msg_id,
        portnum::TEXT_MESSAGE_APP,
        truncated.as_bytes(),
        true,
        None,
    )
}

pub fn encode_position_to_radio(
    to: u32,
    channel: u32,
    msg_id: u32,
    lat: f64,
    lon: f64,
    alt_m: i32,
) -> Result<Vec<u8>, String> {
    if !lat.is_finite() || !lon.is_finite() || !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return Err("Geçersiz GPS enlem/boylam koordinatı".into());
    }
    let lat_i = (lat * 1e7).round() as i32;
    let lon_i = (lon * 1e7).round() as i32;
    let mut pos_pb = Vec::with_capacity(24);
    push_sfixed32_field(1, lat_i, &mut pos_pb);
    push_sfixed32_field(2, lon_i, &mut pos_pb);
    if alt_m != 0 {
        push_varint_field(3, alt_m as i64 as u64, &mut pos_pb);
    }
    push_varint_field(5, 2, &mut pos_pb); // LOC_INTERNAL
    wrap_to_radio_data(
        to,
        channel,
        msg_id,
        portnum::POSITION_APP,
        &pos_pb,
        false,
        None,
    )
}

pub fn encode_tak_packet_raw(tak: &TakCasevacPayload) -> Vec<u8> {
    let mut contact_pb = Vec::new();
    push_bytes_field(1, tak.callsign.as_bytes(), &mut contact_pb);
    if !tak.device_callsign.is_empty() {
        push_bytes_field(2, tak.device_callsign.as_bytes(), &mut contact_pb);
    }

    let mut group_pb = Vec::new();
    push_varint_field(1, tak.role as u64, &mut group_pb);
    push_varint_field(2, tak.team as u64, &mut group_pb);

    let mut status_pb = Vec::new();
    push_varint_field(1, tak.battery.min(100) as u64, &mut status_pb);

    let mut pli_pb = Vec::new();
    push_sfixed32_field(1, (tak.lat * 1e7).round() as i32, &mut pli_pb);
    push_sfixed32_field(2, (tak.lon * 1e7).round() as i32, &mut pli_pb);
    if tak.alt_m != 0 {
        push_varint_field(3, tak.alt_m as i64 as u64, &mut pli_pb);
    }
    if tak.speed_ms > 0 {
        push_varint_field(4, tak.speed_ms as u64, &mut pli_pb);
    }
    if tak.course_deg > 0 {
        push_varint_field(5, tak.course_deg as u64, &mut pli_pb);
    }

    let mut chat_pb = Vec::new();
    let short_msg: String = tak.message.chars().take(120).collect();
    if !short_msg.is_empty() {
        push_bytes_field(1, short_msg.as_bytes(), &mut chat_pb);
        push_bytes_field(2, b"All Chat Rooms", &mut chat_pb);
        push_bytes_field(3, b"All Chat Rooms", &mut chat_pb);
    }

    let mut out = Vec::with_capacity(192);
    push_bytes_field(2, &contact_pb, &mut out);
    push_bytes_field(3, &group_pb, &mut out);
    push_bytes_field(4, &status_pb, &mut out);
    push_bytes_field(5, &pli_pb, &mut out);
    if !chat_pb.is_empty() {
        push_bytes_field(6, &chat_pb, &mut out);
    }
    if tak.is_casevac || !tak.cot_type.is_empty() {
        let detail = format!(
            "<takv os=\"SIGINAK\"/><casevac triage=\"{}\" type=\"{}\"/>",
            escape_xml(&tak.triage),
            escape_xml(if tak.cot_type.is_empty() { "b-r-f-h-c" } else { &tak.cot_type })
        );
        if out.len() + detail.len() + 4 <= 225 {
            push_bytes_field(7, detail.as_bytes(), &mut out);
        }
    }
    out
}

pub fn encode_tak_to_radio(
    to: u32,
    channel: u32,
    msg_id: u32,
    tak: &TakCasevacPayload,
) -> Result<Vec<u8>, String> {
    if !tak.lat.is_finite()
        || !tak.lon.is_finite()
        || !(-90.0..=90.0).contains(&tak.lat)
        || !(-180.0..=180.0).contains(&tak.lon)
    {
        return Err("TAKPacket için geçersiz enlem/boylam".into());
    }
    let raw = encode_tak_packet_raw(tak);
    let prio = if tak.is_casevac { Some(110) } else { Some(100) }; // ALERT = 110
    wrap_to_radio_data(to, channel, msg_id, portnum::ATAK_PLUGIN, &raw, true, prio)
}

// ============================================================================
// Decoders: FromRadio / MeshPacket / Position / TAKPacket
// ============================================================================

pub fn decode_position(buf: &[u8]) -> Option<(f64, f64, i32)> {
    let mut lat_i = None;
    let mut lon_i = None;
    let mut alt = 0i32;
    for (fn_id, val) in decode_pb_fields(buf) {
        match fn_id {
            1 => lat_i = pb_sfixed32(val),
            2 => lon_i = pb_sfixed32(val),
            3 => alt = pb_u32(val).unwrap_or(0) as i32,
            _ => {}
        }
    }
    let la = (lat_i? as f64) * 1e-7;
    let lo = (lon_i? as f64) * 1e-7;
    if (-90.0..=90.0).contains(&la) && (-180.0..=180.0).contains(&lo) && (la != 0.0 || lo != 0.0) {
        Some((la, lo, alt))
    } else {
        None
    }
}

fn decode_user(buf: &[u8]) -> (String, String, String, u32) {
    let mut id = String::new();
    let mut long_name = String::new();
    let mut short_name = String::new();
    let mut hw = 0u32;
    for (fn_id, val) in decode_pb_fields(buf) {
        match fn_id {
            1 => id = pb_str(val).unwrap_or_default(),
            2 => long_name = pb_str(val).unwrap_or_default(),
            3 => short_name = pb_str(val).unwrap_or_default(),
            5 => hw = pb_u32(val).unwrap_or(0),
            _ => {}
        }
    }
    (id, long_name, short_name, hw)
}

fn decode_device_metrics(buf: &[u8]) -> (Option<u32>, Option<f32>) {
    let mut batt = None;
    let mut volt = None;
    for (fn_id, val) in decode_pb_fields(buf) {
        match fn_id {
            1 => batt = pb_u32(val),
            2 => volt = pb_f32(val),
            _ => {}
        }
    }
    (batt, volt)
}

pub fn decode_tak_packet(buf: &[u8]) -> TakDecoded {
    let mut out = TakDecoded {
        callsign: String::new(),
        device_callsign: String::new(),
        role: 0,
        team: 0,
        battery: None,
        lat: None,
        lon: None,
        alt_m: 0,
        message: String::new(),
        detail_xml: String::new(),
    };
    for (fn_id, val) in decode_pb_fields(buf) {
        match fn_id {
            2 => {
                if let PbFieldVal::Bytes(sub) = val {
                    for (cf, cv) in decode_pb_fields(sub) {
                        match cf {
                            1 => out.callsign = pb_str(cv).unwrap_or_default(),
                            2 => out.device_callsign = pb_str(cv).unwrap_or_default(),
                            _ => {}
                        }
                    }
                }
            }
            3 => {
                if let PbFieldVal::Bytes(sub) = val {
                    for (gf, gv) in decode_pb_fields(sub) {
                        match gf {
                            1 => out.role = pb_u32(gv).unwrap_or(0),
                            2 => out.team = pb_u32(gv).unwrap_or(0),
                            _ => {}
                        }
                    }
                }
            }
            4 => {
                if let PbFieldVal::Bytes(sub) = val {
                    for (sf, sv) in decode_pb_fields(sub) {
                        if sf == 1 {
                            out.battery = pb_u32(sv);
                        }
                    }
                }
            }
            5 => {
                if let PbFieldVal::Bytes(sub) = val {
                    if let Some((la, lo, alt)) = decode_position(sub) {
                        out.lat = Some(la);
                        out.lon = Some(lo);
                        out.alt_m = alt;
                    }
                }
            }
            6 => {
                if let PbFieldVal::Bytes(sub) = val {
                    for (chf, chv) in decode_pb_fields(sub) {
                        if chf == 1 {
                            out.message = pb_str(chv).unwrap_or_default();
                        }
                    }
                }
            }
            7 => out.detail_xml = pb_str(val).unwrap_or_default(),
            _ => {}
        }
    }
    out
}

pub fn decode_from_radio(buf: &[u8]) -> Option<FromRadioEvent> {
    for (fn_id, val) in decode_pb_fields(buf) {
        match fn_id {
            2 => {
                if let PbFieldVal::Bytes(mp) = val {
                    return decode_mesh_packet(mp);
                }
            }
            3 => {
                if let PbFieldVal::Bytes(mi) = val {
                    let mut my_num = 0u32;
                    let mut pio = String::new();
                    for (mf, mv) in decode_pb_fields(mi) {
                        match mf {
                            1 => my_num = pb_u32(mv).unwrap_or(0),
                            13 => pio = pb_str(mv).unwrap_or_default(),
                            _ => {}
                        }
                    }
                    if my_num > 0 {
                        return Some(FromRadioEvent::MyInfo { my_node_num: my_num, pio_env: pio });
                    }
                }
            }
            4 => {
                if let PbFieldVal::Bytes(ni) = val {
                    let mut num = 0u32;
                    let mut short_name = String::new();
                    let mut long_name = String::new();
                    let mut hw = 0u32;
                    let mut snr = None;
                    let mut lat = None;
                    let mut lon = None;
                    let mut alt_m = None;
                    let mut battery_level = None;
                    let mut voltage = None;
                    let mut hops_away = None;
                    let mut last_heard = 0u64;
                    for (nf, nv) in decode_pb_fields(ni) {
                        match nf {
                            1 => num = pb_u32(nv).unwrap_or(0),
                            2 => {
                                if let PbFieldVal::Bytes(u) = nv {
                                    let (_, ln, sn, hm) = decode_user(u);
                                    long_name = ln;
                                    short_name = sn;
                                    hw = hm;
                                }
                            }
                            3 => {
                                if let PbFieldVal::Bytes(p) = nv {
                                    if let Some((la, lo, a)) = decode_position(p) {
                                        lat = Some(la);
                                        lon = Some(lo);
                                        alt_m = Some(a);
                                    }
                                }
                            }
                            4 => snr = pb_f32(nv),
                            5 => last_heard = pb_u32(nv).unwrap_or(0) as u64,
                            6 => {
                                if let PbFieldVal::Bytes(dm) = nv {
                                    let (b, v) = decode_device_metrics(dm);
                                    battery_level = b;
                                    voltage = v;
                                }
                            }
                            9 => hops_away = pb_u32(nv),
                            _ => {}
                        }
                    }
                    if num > 0 {
                        return Some(FromRadioEvent::NodeInfo {
                            num,
                            short_name,
                            long_name,
                            hw_model: hw,
                            snr,
                            lat,
                            lon,
                            alt_m,
                            battery_level,
                            voltage,
                            hops_away,
                            last_heard,
                        });
                    }
                }
            }
            7 => {
                if let Some(cid) = pb_u32(val) {
                    return Some(FromRadioEvent::ConfigComplete(cid));
                }
            }
            _ => {}
        }
    }
    None
}

fn decode_mesh_packet(mp: &[u8]) -> Option<FromRadioEvent> {
    let mut from = 0u32;
    let mut to = BROADCAST_NUM;
    let mut channel = 0u32;
    let mut id = 0u32;
    let mut rx_snr = 0.0f32;
    let mut hop_limit = 0u32;
    let mut decoded_bytes: Option<&[u8]> = None;

    for (mf, mv) in decode_pb_fields(mp) {
        match mf {
            1 => from = pb_u32(mv).unwrap_or(0),
            2 => to = pb_u32(mv).unwrap_or(BROADCAST_NUM),
            3 => channel = pb_u32(mv).unwrap_or(0),
            4 => {
                if let PbFieldVal::Bytes(d) = mv {
                    decoded_bytes = Some(d);
                }
            }
            6 => id = pb_u32(mv).unwrap_or(0),
            8 => rx_snr = pb_f32(mv).unwrap_or(0.0),
            9 => hop_limit = pb_u32(mv).unwrap_or(0),
            _ => {}
        }
    }

    let d = decoded_bytes?;
    let mut portnum = portnum::UNKNOWN_APP;
    let mut payload: &[u8] = &[];
    for (df, dv) in decode_pb_fields(d) {
        match df {
            1 => portnum = pb_u32(dv).unwrap_or(0),
            2 => {
                if let PbFieldVal::Bytes(p) = dv {
                    payload = p;
                }
            }
            _ => {}
        }
    }

    let body = match portnum {
        portnum::TEXT_MESSAGE_APP => {
            DecodedPacketBody::Text(String::from_utf8_lossy(payload).into_owned())
        }
        portnum::POSITION_APP => match decode_position(payload) {
            Some((lat, lon, alt_m)) => DecodedPacketBody::Position { lat, lon, alt_m },
            None => DecodedPacketBody::Raw { portnum, len: payload.len() },
        },
        portnum::NODEINFO_APP => {
            let (uid, long_name, short_name, hw_model) = decode_user(payload);
            DecodedPacketBody::User { id: uid, long_name, short_name, hw_model }
        }
        portnum::TELEMETRY_APP => {
            let mut batt = None;
            let mut volt = None;
            for (tf, tv) in decode_pb_fields(payload) {
                if tf == 2 {
                    if let PbFieldVal::Bytes(dm) = tv {
                        let (b, v) = decode_device_metrics(dm);
                        batt = b;
                        volt = v;
                    }
                }
            }
            DecodedPacketBody::Telemetry { battery_level: batt, voltage: volt }
        }
        portnum::ATAK_PLUGIN | portnum::ATAK_PLUGIN_V2 => {
            DecodedPacketBody::Tak(decode_tak_packet(payload))
        }
        _ => DecodedPacketBody::Raw { portnum, len: payload.len() },
    };

    Some(FromRadioEvent::Packet {
        id,
        from,
        to,
        channel,
        rx_snr,
        hop_limit,
        portnum,
        body,
    })
}

// ============================================================================
// Hardware Profiles & Serial Port Discovery (Linux + Windows Parity)
// ============================================================================

pub fn hw_model_name(code: u32) -> &'static str {
    match code {
        4 => "TBEAM",
        7 => "T_ECHO",
        9 => "RAK4631",
        12 => "LILYGO_TBEAM_S3_CORE",
        16 => "TLORA_T3_S3",
        18 => "NANO_G2_ULTRA",
        30 => "RP2040_LORA",
        31 => "STATION_G2",
        33 => "T_ECHO_PLUS",
        43 => "HELTEC_V3",
        44 => "HELTEC_WSL_V3",
        48 => "HELTEC_WIRELESS_TRACKER",
        50 => "T_DECK",
        68 => "HELTEC_VISION_MASTER_E290",
        69 => "HELTEC_MESH_NODE_T114",
        71 => "TRACKER_T1000_E",
        95 => "SEEED_SOLAR_NODE",
        99 => "SEEED_WIO_TRACKER_L1",
        102 => "T_DECK_PRO",
        110 => "HELTEC_V4",
        _ => "GENERIC_MESHTASTIC",
    }
}

pub fn hardware_catalog() -> Vec<HardwareProfile> {
    vec![
        HardwareProfile {
            model_id: 43,
            model_code: "HELTEC_V3",
            name: "Heltec WiFi LoRa 32 V3 (ESP32-S3 + SX1262)",
            mcu: "ESP32-S3FN8",
            radio: "Semtech SX1262",
            flash_method: "USB CDC / CP210x 115200 (esptool WebSerial)",
            usb_vid_pids: "10c4:ea60 / 303a:1001",
            band_note: "EU_868 (Türkiye uyumlu 868 MHz) • 0.96 OLED",
        },
        HardwareProfile {
            model_id: 4,
            model_code: "TBEAM",
            name: "LilyGO T-Beam (ESP32 + SX1262/SX1276 + GPS)",
            mcu: "ESP32",
            radio: "SX1262 / SX1276 + NEO-6M GPS",
            flash_method: "USB UART CP210x/CH9102 115200",
            usb_vid_pids: "10c4:ea60 / 1a86:55d4",
            band_note: "EU_868 / 433 MHz + 18650 pil yuvası",
        },
        HardwareProfile {
            model_id: 7,
            model_code: "T_ECHO",
            name: "LilyGO T-Echo (nRF52840 + E-Ink + GPS)",
            mcu: "nRF52840",
            radio: "Semtech SX1262",
            flash_method: "UF2 Sürükle-Bırak (Çift Tık Reset -> TECHOBOOT)",
            usb_vid_pids: "239a:8029 / 1915:520f",
            band_note: "EU_868 • Ultra düşük güç (günlerce pil ömrü)",
        },
        HardwareProfile {
            model_id: 9,
            model_code: "RAK4631",
            name: "RAKwireless WisBlock RAK4631 (nRF52840)",
            mcu: "nRF52840",
            radio: "Semtech SX1262",
            flash_method: "UF2 Sürükle-Bırak (RAK4631 BOOT)",
            usb_vid_pids: "239a:8029 / 1915:521f",
            band_note: "EU_868 • Güneş paneli / baz istasyonu rölesi için ideal",
        },
        HardwareProfile {
            model_id: 71,
            model_code: "TRACKER_T1000_E",
            name: "Seeed SenseCAP Card Tracker T1000-E (IP65)",
            mcu: "nRF52840",
            radio: "Semtech LR1110 + Mediatek AG3335 GPS",
            flash_method: "UF2 Manyetik Kablo (T1000-E)",
            usb_vid_pids: "2886:0057",
            band_note: "EU_868 • Kredi kartı boyutunda su geçirmez acil durum takipçisi",
        },
        HardwareProfile {
            model_id: 50,
            model_code: "T_DECK",
            name: "LilyGO T-Deck / T-Deck Plus (Klavye + Ekran)",
            mcu: "ESP32-S3",
            radio: "Semtech SX1262",
            flash_method: "USB-C CDC 115200 (BOOT basılı tutarak)",
            usb_vid_pids: "303a:1001",
            band_note: "EU_868 • Telefonsuz tek başına klavyeli LoRa telsiz terminali",
        },
        HardwareProfile {
            model_id: 69,
            model_code: "HELTEC_MESH_NODE_T114",
            name: "Heltec Mesh Node T114 (nRF52840 + Renkli TFT)",
            mcu: "nRF52840",
            radio: "Semtech SX1262",
            flash_method: "UF2 Sürükle-Bırak",
            usb_vid_pids: "239a:4405",
            band_note: "EU_868 • Düşük güç tüketimli renkli ekran",
        },
        HardwareProfile {
            model_id: 31,
            model_code: "STATION_G2",
            name: "B&Q Consulting Station G2 (Yüksek Güç Baz İstasyonu)",
            mcu: "ESP32-S3",
            radio: "SX1262 + LNA + PA",
            flash_method: "USB CDC 115200",
            usb_vid_pids: "303a:1001",
            band_note: "EU_868 (maksimum yasal ERP/duty-cycle sınırlarına uyun)",
        },
    ]
}

fn identify_lora_vid_pid(vid: Option<&str>, pid: Option<&str>, prod: &str) -> Option<String> {
    let v = vid.unwrap_or("").to_ascii_lowercase();
    let p = pid.unwrap_or("").to_ascii_lowercase();
    let pl = prod.to_ascii_lowercase();
    if pl.contains("meshtastic") {
        return Some("Meshtastic USB CDC".into());
    }
    if pl.contains("t-echo") || (v == "239a" && p == "8029") {
        return Some("nRF52840 LoRa / RAK4631 / T-Echo".into());
    }
    if v == "2886" && p == "0057" {
        return Some("Seeed SenseCAP T1000-E".into());
    }
    if v == "303a" {
        return Some("ESP32-S3 LoRa USB-JTAG/Serial".into());
    }
    if v == "10c4" {
        return Some("Silicon Labs CP210x (Heltec/T-Beam)".into());
    }
    if v == "1a86" {
        return Some("WCH CH340/CH9102 USB-UART".into());
    }
    if v == "2e8a" {
        return Some("RP2040 LoRa CDC".into());
    }
    None
}

pub fn discover_ports() -> Vec<SerialPortInfo> {
    let mut ports = Vec::new();
    #[cfg(unix)]
    {
        if let Ok(rd) = fs::read_dir("/sys/class/tty") {
            let mut names: Vec<String> = rd
                .flatten()
                .filter_map(|e| {
                    let s = e.file_name().to_string_lossy().to_string();
                    if s.starts_with("ttyUSB") || s.starts_with("ttyACM") {
                        Some(s)
                    } else {
                        None
                    }
                })
                .collect();
            names.sort();
            for name in names {
                let dev_path = format!("/dev/{name}");
                if !Path::new(&dev_path).exists() {
                    continue;
                }
                let sys_dev = Path::new("/sys/class/tty").join(&name).join("device");
                let canon = fs::canonicalize(&sys_dev).unwrap_or(sys_dev);
                let mut vid = None;
                let mut pid = None;
                let mut prod = String::new();
                for anc in canon.ancestors().take(4) {
                    if vid.is_none() {
                        vid = fs::read_to_string(anc.join("idVendor")).ok().map(|s| s.trim().to_string());
                        pid = fs::read_to_string(anc.join("idProduct")).ok().map(|s| s.trim().to_string());
                    }
                    if prod.is_empty() {
                        prod = fs::read_to_string(anc.join("product")).unwrap_or_default().trim().to_string();
                    }
                }
                let known = identify_lora_vid_pid(vid.as_deref(), pid.as_deref(), &prod);
                let label = if let Some(ref k) = known {
                    format!("{dev_path} — {k}{}", if prod.is_empty() { String::new() } else { format!(" ({prod})") })
                } else {
                    format!("{dev_path}{}", if prod.is_empty() { String::new() } else { format!(" — {prod}") })
                };
                ports.push(SerialPortInfo {
                    path: dev_path,
                    label,
                    vendor_id: vid,
                    product_id: pid,
                    known_lora_board: known,
                });
            }
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("reg");
        cmd.args(["query", r"HKLM\HARDWARE\DEVICEMAP\SERIALCOMM"]);
        cmd.creation_flags(0x0800_0000);
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                let txt = String::from_utf8_lossy(&out.stdout);
                for line in txt.lines() {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if let Some(com) = parts.last() {
                        if com.to_ascii_uppercase().starts_with("COM") {
                            let hint = parts.first().copied().unwrap_or("");
                            let known = if hint.to_ascii_lowercase().contains("usbser") {
                                Some("USB CDC Serial (ESP32-S3/nRF52)".into())
                            } else if hint.to_ascii_lowercase().contains("silabser") {
                                Some("CP210x UART (Heltec/T-Beam)".into())
                            } else {
                                None
                            };
                            ports.push(SerialPortInfo {
                                path: com.to_string(),
                                label: format!("{com} ({hint})"),
                                vendor_id: None,
                                product_id: None,
                                known_lora_board: known,
                            });
                        }
                    }
                }
            }
        }
    }
    ports
}

fn validate_serial_target(target: &str) -> Result<String, String> {
    let t = target.trim();
    if t.contains("..") {
        return Err("Geçersiz seri port yolu".into());
    }
    #[cfg(unix)]
    {
        if (t.starts_with("/dev/ttyUSB") || t.starts_with("/dev/ttyACM") || t.starts_with("/dev/serial/by-id/"))
            && t.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.'))
        {
            return Ok(t.to_string());
        }
        return Err("Linux'ta seri port /dev/ttyUSB*, /dev/ttyACM* veya /dev/serial/by-id/* olmalıdır".into());
    }
    #[cfg(windows)]
    {
        let up = t.trim_start_matches(r"\\.\").to_ascii_uppercase();
        if let Some(rest) = up.strip_prefix("COM") {
            if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                return Ok(format!(r"\\.\{up}"));
            }
        }
        return Err("Windows seri port adı COM1..COM256 biçiminde olmalıdır".into());
    }
}

// ============================================================================
// MeshGateway Live State & Bridge (Serial / TCP :4403 / Sim / BLE Ingest)
// ============================================================================

pub struct MeshGateway {
    pub mode: RwLock<String>,        // "disconnected" | "sim" | "tcp" | "serial"
    pub target: RwLock<Option<String>>,
    pub last_error: RwLock<Option<String>>,
    pub my_node_num: AtomicU32,
    pub msg_seq: AtomicU32,
    pub connected: AtomicBool,
    pub nodes: RwLock<HashMap<u32, MeshNode>>,
    pub casevac_pins: RwLock<Vec<CasevacPin>>,
    pub packet_log: RwLock<Vec<MeshPacketLog>>,
    tx_writer: Mutex<Option<mpsc::Sender<Vec<u8>>>>,
    reader_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl Default for MeshGateway {
    fn default() -> Self {
        Self::new()
    }
}

impl MeshGateway {
    pub fn new() -> Self {
        Self {
            mode: RwLock::new("disconnected".into()),
            target: RwLock::new(None),
            last_error: RwLock::new(None),
            my_node_num: AtomicU32::new(0x5349_4701),
            msg_seq: AtomicU32::new(100),
            connected: AtomicBool::new(false),
            nodes: RwLock::new(HashMap::new()),
            casevac_pins: RwLock::new(Vec::new()),
            packet_log: RwLock::new(Vec::new()),
            tx_writer: Mutex::new(None),
            reader_task: Mutex::new(None),
        }
    }

    pub fn next_msg_id(&self) -> u32 {
        self.msg_seq.fetch_add(1, Ordering::Relaxed)
    }

    pub async fn disconnect(&self) {
        self.connected.store(false, Ordering::SeqCst);
        *self.tx_writer.lock().await = None;
        if let Some(h) = self.reader_task.lock().await.take() {
            h.abort();
        }
        *self.mode.write().await = "disconnected".into();
        *self.target.write().await = None;
    }

    pub async fn connect_sim(&self) {
        self.disconnect().await;
        let now = now_unix();
        let my_num = self.my_node_num.load(Ordering::Relaxed);
        let mut nodes = self.nodes.write().await;
        nodes.insert(
            my_num,
            MeshNode {
                num: my_num,
                node_id: fmt_node_id(my_num),
                short_name: "SGNK".into(),
                long_name: "SIĞINAK-Merkez (Simüle)".into(),
                hw_model: "HELTEC_V3".into(),
                battery_level: Some(98),
                voltage: Some(4.14),
                snr: Some(9.5),
                lat: Some(39.92077),
                lon: Some(32.85411),
                alt_m: Some(855),
                hops_away: Some(0),
                last_heard: now,
            },
        );
        nodes.insert(
            0xA1B2_C3D4,
            MeshNode {
                num: 0xA1B2_C3D4,
                node_id: fmt_node_id(0xA1B2_C3D4),
                short_name: "AKUT".into(),
                long_name: "Sahra-Ekip-01 (T-Echo Sim)".into(),
                hw_model: "T_ECHO".into(),
                battery_level: Some(84),
                voltage: Some(4.02),
                snr: Some(6.25),
                lat: Some(39.93550),
                lon: Some(32.83920),
                alt_m: Some(910),
                hops_away: Some(1),
                last_heard: now,
            },
        );
        *self.mode.write().await = "sim".into();
        *self.target.write().await = Some("sim://local-loopback".into());
        *self.last_error.write().await = None;
        self.connected.store(true, Ordering::SeqCst);
    }

    pub async fn connect_target(
        self: &Arc<Self>,
        raw_target: &str,
        app_weak: std::sync::Weak<crate::routes::AppState>,
    ) -> Result<(), String> {
        let t = raw_target.trim();
        if t.eq_ignore_ascii_case("disconnect") || t.is_empty() {
            self.disconnect().await;
            return Ok(());
        }
        if t.eq_ignore_ascii_case("sim") || t == "sim://local-loopback" {
            self.connect_sim().await;
            return Ok(());
        }

        // Check TCP endpoint (host:port, default Meshtastic TCP API port 4403)
        if !t.starts_with('/') && !t.to_ascii_uppercase().starts_with("COM") && !t.starts_with(r"\\.\") {
            let addr = if t.contains(':') { t.to_string() } else { format!("{t}:4403") };
            return self.connect_tcp(&addr, app_weak).await;
        }

        self.connect_serial(t, app_weak).await
    }

    async fn connect_tcp(
        self: &Arc<Self>,
        addr: &str,
        app_weak: std::sync::Weak<crate::routes::AppState>,
    ) -> Result<(), String> {
        self.disconnect().await;
        let stream = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            tokio::net::TcpStream::connect(addr),
        )
        .await
        .map_err(|_| format!("Meshtastic TCP zaman aşımı: {addr}"))?
        .map_err(|e| format!("Meshtastic TCP bağlanamadı ({addr}): {e}"))?;

        let (mut rd, mut wr) = stream.into_split();
        let (tx_send, mut tx_recv) = mpsc::channel::<Vec<u8>>(32);

        // Send Meshtastic stream wake sequence + want_config_id handshake
        let wake = vec![STREAM_START2; 32];
        let _ = wr.write_all(&wake).await;
        let _ = wr.write_all(&encode_want_config(self.next_msg_id())).await;

        let gw_cl = Arc::clone(self);
        let handle = tokio::spawn(async move {
            let mut parser = FrameParser::default();
            let mut rbuf = [0u8; 1024];
            loop {
                tokio::select! {
                    biased;
                    maybe_out = tx_recv.recv() => {
                        match maybe_out {
                            Some(bytes) => {
                                if wr.write_all(&bytes).await.is_err() {
                                    break;
                                }
                            }
                            None => break,
                        }
                    }
                    r = rd.read(&mut rbuf) => {
                        match r {
                            Ok(0) | Err(_) => break,
                            Ok(n) => {
                                for frame in parser.push(&rbuf[..n]) {
                                    if let Some(app) = app_weak.upgrade() {
                                        let _ = gw_cl.ingest_protobuf_frame(&frame, &app.chat_tx, &app.chat_history).await;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            gw_cl.connected.store(false, Ordering::SeqCst);
            *gw_cl.mode.write().await = "disconnected".into();
        });

        *self.tx_writer.lock().await = Some(tx_send);
        *self.reader_task.lock().await = Some(handle);
        *self.mode.write().await = "tcp".into();
        *self.target.write().await = Some(addr.to_string());
        *self.last_error.write().await = None;
        self.connected.store(true, Ordering::SeqCst);
        Ok(())
    }

    async fn connect_serial(
        self: &Arc<Self>,
        raw_port: &str,
        app_weak: std::sync::Weak<crate::routes::AppState>,
    ) -> Result<(), String> {
        let port_path = validate_serial_target(raw_port)?;
        self.disconnect().await;

        let file_res = open_configured_serial(&port_path)?;
        let mut read_file = file_res.try_clone().map_err(|e| format!("Seri port klonlanamadı: {e}"))?;
        let mut write_file = file_res;

        let (tx_send, mut tx_recv) = mpsc::channel::<Vec<u8>>(32);
        let (rx_in, mut rx_out) = mpsc::channel::<Vec<u8>>(64);
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_r = Arc::clone(&stop_flag);

        // Blocking serial writer + handshake wake
        let init_cfg = encode_want_config(self.next_msg_id());
        std::thread::spawn(move || {
            let _ = write_file.write_all(&[STREAM_START2; 32]);
            let _ = write_file.flush();
            std::thread::sleep(std::time::Duration::from_millis(80));
            let _ = write_file.write_all(&init_cfg);
            let _ = write_file.flush();
            while let Some(bytes) = tx_recv.blocking_recv() {
                if write_file.write_all(&bytes).is_err() || write_file.flush().is_err() {
                    break;
                }
            }
        });

        // Blocking serial reader loop
        std::thread::spawn(move || {
            let mut tmp = [0u8; 512];
            while !stop_r.load(Ordering::Relaxed) {
                match read_file.read(&mut tmp) {
                    Ok(0) => std::thread::sleep(std::time::Duration::from_millis(25)),
                    Ok(n) => {
                        if rx_in.blocking_send(tmp[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::TimedOut || e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(20));
                    }
                    Err(_) => break,
                }
            }
        });

        let gw_cl = Arc::clone(self);
        let handle = tokio::spawn(async move {
            let _guard = DropFlag(stop_flag);
            let mut parser = FrameParser::default();
            while let Some(chunk) = rx_out.recv().await {
                for frame in parser.push(&chunk) {
                    if let Some(app) = app_weak.upgrade() {
                        let _ = gw_cl.ingest_protobuf_frame(&frame, &app.chat_tx, &app.chat_history).await;
                    }
                }
            }
            gw_cl.connected.store(false, Ordering::SeqCst);
            *gw_cl.mode.write().await = "disconnected".into();
        });

        *self.tx_writer.lock().await = Some(tx_send);
        *self.reader_task.lock().await = Some(handle);
        *self.mode.write().await = "serial".into();
        *self.target.write().await = Some(port_path);
        *self.last_error.write().await = None;
        self.connected.store(true, Ordering::SeqCst);
        Ok(())
    }

    pub async fn send_framed_bytes(&self, framed: Vec<u8>) -> Result<(), String> {
        let mode = self.mode.read().await.clone();
        if mode == "sim" {
            return Ok(());
        }
        let writer_opt = self.tx_writer.lock().await.clone();
        let Some(tx) = writer_opt else {
            return Err("Aktif Meshtastic USB/TCP bağlantısı yok (Simülasyon modunu veya portu seçin)".into());
        };
        tx.send(framed)
            .await
            .map_err(|_| "Meshtastic yazma kanalı kapandı".into())
    }

    /// Accepts either a raw `0x94 0xC3 ...` stream chunk OR a single bare `FromRadio` protobuf payload.
    pub async fn ingest_any_bytes(
        &self,
        raw: &[u8],
        chat_tx: &broadcast::Sender<LanChatMsg>,
        chat_history: &Mutex<Vec<LanChatMsg>>,
    ) -> Result<usize, String> {
        if raw.len() >= 4 && raw[0] == STREAM_START1 && raw[1] == STREAM_START2 {
            let mut fp = FrameParser::default();
            let frames = fp.push(raw);
            let mut applied = 0usize;
            for f in frames {
                if self.ingest_protobuf_frame(&f, chat_tx, chat_history).await.is_some() {
                    applied += 1;
                }
            }
            if applied == 0 {
                return Err("Geçerli Meshtastic FromRadio çerçevesi çözülemedi".into());
            }
            Ok(applied)
        } else if self.ingest_protobuf_frame(raw, chat_tx, chat_history).await.is_some() {
            Ok(1)
        } else {
            Err("FromRadio protobuf çözümlenemedi".into())
        }
    }

    pub async fn ingest_protobuf_frame(
        &self,
        pb: &[u8],
        chat_tx: &broadcast::Sender<LanChatMsg>,
        chat_history: &Mutex<Vec<LanChatMsg>>,
    ) -> Option<String> {
        let ev = decode_from_radio(pb)?;
        let now = now_unix();
        match ev {
            FromRadioEvent::MyInfo { my_node_num, pio_env } => {
                self.my_node_num.store(my_node_num, Ordering::Relaxed);
                return Some(format!("MY_INFO {} ({})", fmt_node_id(my_node_num), pio_env));
            }
            FromRadioEvent::ConfigComplete(cid) => {
                return Some(format!("CONFIG_COMPLETE #{cid}"));
            }
            FromRadioEvent::NodeInfo {
                num,
                short_name,
                long_name,
                hw_model,
                snr,
                lat,
                lon,
                alt_m,
                battery_level,
                voltage,
                hops_away,
                last_heard,
            } => {
                let mut map = self.nodes.write().await;
                let entry = map.entry(num).or_insert_with(|| MeshNode {
                    num,
                    node_id: fmt_node_id(num),
                    short_name: short_name.clone(),
                    long_name: long_name.clone(),
                    hw_model: hw_model_name(hw_model).to_string(),
                    battery_level,
                    voltage,
                    snr,
                    lat,
                    lon,
                    alt_m,
                    hops_away,
                    last_heard: if last_heard > 0 { last_heard } else { now },
                });
                if !short_name.is_empty() {
                    entry.short_name = short_name;
                }
                if !long_name.is_empty() {
                    entry.long_name = long_name;
                }
                if hw_model > 0 {
                    entry.hw_model = hw_model_name(hw_model).to_string();
                }
                if snr.is_some() {
                    entry.snr = snr;
                }
                if lat.is_some() && lon.is_some() {
                    entry.lat = lat;
                    entry.lon = lon;
                    entry.alt_m = alt_m;
                }
                if battery_level.is_some() {
                    entry.battery_level = battery_level;
                }
                if voltage.is_some() {
                    entry.voltage = voltage;
                }
                if hops_away.is_some() {
                    entry.hops_away = hops_away;
                }
                entry.last_heard = if last_heard > 0 { last_heard } else { now };
                return Some(format!("NODE {}", fmt_node_id(num)));
            }
            FromRadioEvent::Packet {
                id,
                from,
                to,
                channel: _,
                rx_snr,
                hop_limit: _,
                portnum,
                body,
            } => {
                let from_id = fmt_node_id(from);
                let to_id = if to == BROADCAST_NUM { "ALL".into() } else { fmt_node_id(to) };
                let sender_label = {
                    let nodes = self.nodes.read().await;
                    nodes
                        .get(&from)
                        .map(|n| {
                            if !n.short_name.is_empty() {
                                format!("{} ({})", n.short_name, n.node_id)
                            } else {
                                n.node_id.clone()
                            }
                        })
                        .unwrap_or_else(|| from_id.clone())
                };

                let mut lat_out = None;
                let mut lon_out = None;
                let mut is_casevac = false;
                let mut chat_push: Option<LanChatMsg> = None;

                let summary = match body {
                    DecodedPacketBody::Text(ref txt) => {
                        chat_push = Some(LanChatMsg {
                            id: now.saturating_mul(1000).saturating_add((id as u64) % 1000),
                            sender: format!("LoRa {sender_label}"),
                            text: txt.clone(),
                            kind: if txt.to_ascii_uppercase().contains("SOS") || txt.to_ascii_uppercase().contains("CASEVAC") {
                                "alert".into()
                            } else {
                                "msg".into()
                            },
                            lat: None,
                            lon: None,
                            ts: fmt_hhmm(now),
                        });
                        txt.clone()
                    }
                    DecodedPacketBody::Position { lat, lon, alt_m } => {
                        lat_out = Some(lat);
                        lon_out = Some(lon);
                        let mut nodes = self.nodes.write().await;
                        let n = nodes.entry(from).or_insert_with(|| MeshNode {
                            num: from,
                            node_id: from_id.clone(),
                            short_name: from_id.clone(),
                            long_name: String::new(),
                            hw_model: "UNKNOWN".into(),
                            battery_level: None,
                            voltage: None,
                            snr: Some(rx_snr),
                            lat: Some(lat),
                            lon: Some(lon),
                            alt_m: Some(alt_m),
                            hops_away: None,
                            last_heard: now,
                        });
                        n.lat = Some(lat);
                        n.lon = Some(lon);
                        n.alt_m = Some(alt_m);
                        n.last_heard = now;
                        chat_push = Some(LanChatMsg {
                            id: now.saturating_mul(1000).saturating_add((id as u64) % 1000),
                            sender: format!("LoRa GPS {sender_label}"),
                            text: format!("Konum Güncellemesi ({alt_m}m)"),
                            kind: "pin".into(),
                            lat: Some(lat),
                            lon: Some(lon),
                            ts: fmt_hhmm(now),
                        });
                        format!("{lat:.5}, {lon:.5} ({alt_m}m)")
                    }
                    DecodedPacketBody::User { ref id, ref long_name, ref short_name, hw_model } => {
                        let mut nodes = self.nodes.write().await;
                        let n = nodes.entry(from).or_insert_with(|| MeshNode {
                            num: from,
                            node_id: if id.is_empty() { from_id.clone() } else { id.clone() },
                            short_name: short_name.clone(),
                            long_name: long_name.clone(),
                            hw_model: hw_model_name(hw_model).to_string(),
                            battery_level: None,
                            voltage: None,
                            snr: Some(rx_snr),
                            lat: None,
                            lon: None,
                            alt_m: None,
                            hops_away: None,
                            last_heard: now,
                        });
                        if !short_name.is_empty() {
                            n.short_name = short_name.clone();
                        }
                        if !long_name.is_empty() {
                            n.long_name = long_name.clone();
                        }
                        if hw_model > 0 {
                            n.hw_model = hw_model_name(hw_model).to_string();
                        }
                        n.last_heard = now;
                        format!("{short_name} / {long_name} ({})", hw_model_name(hw_model))
                    }
                    DecodedPacketBody::Telemetry { battery_level, voltage } => {
                        let mut nodes = self.nodes.write().await;
                        if let Some(n) = nodes.get_mut(&from) {
                            if battery_level.is_some() {
                                n.battery_level = battery_level;
                            }
                            if voltage.is_some() {
                                n.voltage = voltage;
                            }
                            n.last_heard = now;
                        }
                        format!("Pil %{} / {:.2}V", battery_level.unwrap_or(0), voltage.unwrap_or(0.0))
                    }
                    DecodedPacketBody::Tak(ref tak) => {
                        let cs = if !tak.callsign.is_empty() {
                            tak.callsign.clone()
                        } else {
                            sender_label.clone()
                        };
                        let detail_low = tak.detail_xml.to_ascii_lowercase();
                        let msg_low = tak.message.to_ascii_lowercase();
                        is_casevac = detail_low.contains("casevac")
                            || detail_low.contains("b-r-f-h-c")
                            || tak.role == 5
                            || tak.team == 5
                            || msg_low.contains("casevac")
                            || msg_low.contains("medevac")
                            || msg_low.contains("tahliye")
                            || msg_low.contains("yaralı");
                        lat_out = tak.lat;
                        lon_out = tak.lon;
                        if let (Some(la), Some(lo)) = (tak.lat, tak.lon) {
                            let pin = CasevacPin {
                                id: format!("tak_{from:08x}_{id}"),
                                callsign: cs.clone(),
                                team: team_name(tak.team).to_string(),
                                role: role_name(tak.role).to_string(),
                                triage: if detail_low.contains("t1") || tak.team == 5 {
                                    "KIRMIZI (T1)".into()
                                } else if detail_low.contains("t2") || tak.team == 2 {
                                    "SARI (T2)".into()
                                } else {
                                    "TAK PLI".into()
                                },
                                lat: la,
                                lon: lo,
                                alt_m: tak.alt_m,
                                message: tak.message.clone(),
                                cot_type: if is_casevac { "b-r-f-h-c".into() } else { "a-f-G-U-C".into() },
                                from_node: from_id.clone(),
                                battery: tak.battery,
                                ts: now,
                            };
                            let mut pins = self.casevac_pins.write().await;
                            pins.retain(|p| p.id != pin.id);
                            pins.insert(0, pin);
                            if pins.len() > 100 {
                                pins.truncate(100);
                            }
                            let mut nodes = self.nodes.write().await;
                            if let Some(n) = nodes.get_mut(&from) {
                                n.lat = Some(la);
                                n.lon = Some(lo);
                                n.last_heard = now;
                            }
                        }
                        chat_push = Some(LanChatMsg {
                            id: now.saturating_mul(1000).saturating_add((id as u64) % 1000),
                            sender: format!("TAKPacket {cs}"),
                            text: if tak.message.is_empty() {
                                if is_casevac { "CASEVAC / Acil Konum Bildirimi".into() } else { "ATAK PLI Güncellemesi".into() }
                            } else {
                                format!("{}{}", if is_casevac { "[CASEVAC] " } else { "" }, tak.message)
                            },
                            kind: if is_casevac { "alert".into() } else { "pin".into() },
                            lat: tak.lat,
                            lon: tak.lon,
                            ts: fmt_hhmm(now),
                        });
                        format!(
                            "{} {} ({})",
                            if is_casevac { "[CASEVAC]" } else { "[TAK]" },
                            cs,
                            tak.message
                        )
                    }
                    DecodedPacketBody::Raw { portnum: pn, len } => format!("Port {pn} ({len} bayt)"),
                };

                if let Some(msg) = chat_push {
                    {
                        let mut hist = chat_history.lock().await;
                        hist.push(msg.clone());
                        if hist.len() > 250 {
                            let drop_n = hist.len() - 250;
                            hist.drain(0..drop_n);
                        }
                    }
                    let _ = chat_tx.send(msg);
                }

                let mut logs = self.packet_log.write().await;
                logs.insert(
                    0,
                    MeshPacketLog {
                        id,
                        from_node: from_id,
                        to_node: to_id,
                        portnum,
                        port_name: port_name(portnum).to_string(),
                        summary: summary.clone(),
                        lat: lat_out,
                        lon: lon_out,
                        is_casevac,
                        rx_snr,
                        ts: now,
                    },
                );
                if logs.len() > 120 {
                    logs.truncate(120);
                }
                Some(summary)
            }
        }
    }

    pub async fn status_json(&self, usb_root: &Path) -> serde_json::Value {
        let mode = self.mode.read().await.clone();
        let target = self.target.read().await.clone();
        let err = self.last_error.read().await.clone();
        let ports = tokio::task::spawn_blocking(discover_ports).await.unwrap_or_default();
        let mut nodes: Vec<MeshNode> = self.nodes.read().await.values().cloned().collect();
        nodes.sort_by(|a, b| b.last_heard.cmp(&a.last_heard));
        let pins = self.casevac_pins.read().await.clone();
        let logs = self.packet_log.read().await.clone();
        let apk_present = usb_root.join("06_TASINABILIR_YAZILIMLAR/Android_APKs/Meshtastic-release.apk").is_file()
            || usb_root.join("08_KURULUM_PAKETLERI/Meshtastic-release.apk").is_file();

        serde_json::json!({
            "ok": true,
            "connected": self.connected.load(Ordering::SeqCst),
            "mode": mode,
            "target": target,
            "last_error": err,
            "my_node_id": fmt_node_id(self.my_node_num.load(Ordering::Relaxed)),
            "ports": ports,
            "nodes": nodes,
            "casevac_pins": pins,
            "packets": logs,
            "apk_present": apk_present,
            "ble_service_uuid": "6ba1b218-15a8-461f-9fa8-5dcae273eafd",
        })
    }

    pub async fn export_cot_xml(&self) -> String {
        let nodes = self.nodes.read().await.clone();
        let pins = self.casevac_pins.read().await.clone();
        let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<events>\n");
        let now_str = "2026-12-14T12:00:00Z";
        let stale_str = "2026-12-14T13:00:00Z";
        for p in &pins {
            xml.push_str(&format!(
                "  <event version=\"2.0\" uid=\"{}\" type=\"{}\" time=\"{}\" start=\"{}\" stale=\"{}\" how=\"m-g\">\n    <point lat=\"{:.6}\" lon=\"{:.6}\" hae=\"{}\" ce=\"10\" le=\"10\"/>\n    <detail><contact callsign=\"{}\"/><remarks>{}</remarks></detail>\n  </event>\n",
                escape_xml(&p.id),
                escape_xml(&p.cot_type),
                now_str, now_str, stale_str,
                p.lat, p.lon, p.alt_m,
                escape_xml(&p.callsign),
                escape_xml(&p.message),
            ));
        }
        for n in nodes.values() {
            if let (Some(la), Some(lo)) = (n.lat, n.lon) {
                xml.push_str(&format!(
                    "  <event version=\"2.0\" uid=\"MESH-{}\" type=\"a-f-G-U-C\" time=\"{}\" start=\"{}\" stale=\"{}\" how=\"m-g\">\n    <point lat=\"{:.6}\" lon=\"{:.6}\" hae=\"{}\" ce=\"20\" le=\"20\"/>\n    <detail><contact callsign=\"{}\"/><remarks>{} | {} | Pil %{} | SNR {}</remarks></detail>\n  </event>\n",
                    escape_xml(&n.node_id),
                    now_str, now_str, stale_str,
                    la, lo, n.alt_m.unwrap_or(0),
                    escape_xml(if n.short_name.is_empty() { &n.node_id } else { &n.short_name }),
                    escape_xml(&n.long_name),
                    escape_xml(&n.hw_model),
                    n.battery_level.unwrap_or(0),
                    n.snr.unwrap_or(0.0),
                ));
            }
        }
        xml.push_str("</events>\n");
        xml
    }
}

struct DropFlag(Arc<AtomicBool>);
impl Drop for DropFlag {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

fn open_configured_serial(path: &str) -> Result<fs::File, String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        use std::os::unix::io::AsRawFd;
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOCTTY | libc::O_NONBLOCK)
            .open(path)
            .map_err(|e| format!("Seri port açılamadı ({path}): {e}"))?;
        let fd = file.as_raw_fd();
        unsafe {
            let mut tio: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(fd, &mut tio) == 0 {
                libc::cfmakeraw(&mut tio);
                libc::cfsetispeed(&mut tio, libc::B115200);
                libc::cfsetospeed(&mut tio, libc::B115200);
                tio.c_cflag &= !(libc::HUPCL | libc::CSIZE | libc::PARENB | libc::CSTOPB);
                tio.c_cflag |= libc::CS8 | libc::CREAD | libc::CLOCAL;
                tio.c_cc[libc::VMIN] = 0;
                tio.c_cc[libc::VTIME] = 2; // 200ms read timeout
                let _ = libc::tcsetattr(fd, libc::TCSAFLUSH, &tio);
            }
            // Restore blocking mode with VTIME timeout
            let fl = libc::fcntl(fd, libc::F_GETFL);
            if fl >= 0 {
                let _ = libc::fcntl(fd, libc::F_SETFL, fl & !libc::O_NONBLOCK);
            }
        }
        Ok(file)
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let com_short = path.trim_start_matches(r"\\.\");
        let mut cmd = std::process::Command::new("cmd");
        cmd.args(["/C", &format!("mode {com_short} BAUD=115200 PARITY=N DATA=8 STOP=1")]);
        cmd.creation_flags(0x0800_0000);
        let _ = cmd.output();
        fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|e| format!("Windows COM port açılamadı ({path}): {e}"))
    }
}

pub fn encode_b64(input: &[u8]) -> String {
    const TBL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
    for ch in input.chunks(3) {
        let b0 = ch[0] as u32;
        let b1 = ch.get(1).copied().unwrap_or(0) as u32;
        let b2 = ch.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TBL[((n >> 18) & 63) as usize] as char);
        out.push(TBL[((n >> 12) & 63) as usize] as char);
        out.push(if ch.len() > 1 { TBL[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if ch.len() > 2 { TBL[(n & 63) as usize] as char } else { '=' });
    }
    out
}

pub fn decode_b64(input: &str) -> Result<Vec<u8>, String> {
    let clean: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if clean.len() % 4 != 0 {
        return Err("Base64 uzunluğu 4'ün katı olmalıdır".into());
    }
    let val = |c: u8| -> Option<u8> {
        match c {
            b'A'..=b'Z' => Some(c - b'A'),
            b'a'..=b'z' => Some(c - b'a' + 26),
            b'0'..=b'9' => Some(c - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for ch in clean.chunks_exact(4) {
        let a = val(ch[0]).ok_or("Geçersiz base64 karakteri")?;
        let b = val(ch[1]).ok_or("Geçersiz base64 karakteri")?;
        let c = if ch[2] == b'=' { 0 } else { val(ch[2]).ok_or("Geçersiz base64 karakteri")? };
        let d = if ch[3] == b'=' { 0 } else { val(ch[3]).ok_or("Geçersiz base64 karakteri")? };
        out.push((a << 2) | (b >> 4));
        if ch[2] != b'=' {
            out.push((b << 4) | (c >> 2));
        }
        if ch[3] != b'=' {
            out.push((c << 6) | d);
        }
    }
    Ok(out)
}

pub fn fmt_node_id(num: u32) -> String {
    format!("!{:08x}", num)
}

pub fn team_name(team: u32) -> &'static str {
    match team {
        1 => "White",
        2 => "Yellow",
        3 => "Orange",
        4 => "Magenta",
        5 => "Red",
        9 => "Blue",
        10 => "Cyan",
        12 => "Green",
        _ => "Cyan",
    }
}

pub fn role_name(role: u32) -> &'static str {
    match role {
        1 => "TeamMember",
        2 => "TeamLead",
        3 => "HQ",
        4 => "Sniper",
        5 => "Medic",
        6 => "ForwardObserver",
        7 => "RTO",
        8 => "K9",
        _ => "TeamMember",
    }
}

pub fn port_name(p: u32) -> &'static str {
    match p {
        portnum::TEXT_MESSAGE_APP => "TEXT_MESSAGE",
        portnum::POSITION_APP => "POSITION",
        portnum::NODEINFO_APP => "NODEINFO",
        portnum::TELEMETRY_APP => "TELEMETRY",
        portnum::ATAK_PLUGIN => "ATAK_PLUGIN",
        portnum::RETICULUM_TUNNEL_APP => "RETICULUM_TUNNEL",
        portnum::ATAK_PLUGIN_V2 => "ATAK_V2",
        portnum::ATAK_FORWARDER => "ATAK_FORWARDER",
        _ => "OTHER",
    }
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn fmt_hhmm(unix_s: u64) -> String {
    let mins = (unix_s / 60) % 1440;
    format!("{:02}:{:02}", mins / 60, mins % 60)
}

/// Helper converting an inbound `ToRadio` framed packet (such as transmitted by client) into a `FromRadio` framed packet
/// for unit tests and local loopback simulation.
pub fn to_radio_bytes_into_from_radio_packet(to_radio_pb: &[u8], from_num: u32) -> Option<Vec<u8>> {
    for (tf, tv) in decode_pb_fields(to_radio_pb) {
        if tf == 1 {
            if let PbFieldVal::Bytes(mp) = tv {
                let mut patched_mp = Vec::with_capacity(mp.len() + 8);
                push_fixed32_field(1, from_num, &mut patched_mp);
                for (mf, mv) in decode_pb_fields(mp) {
                    if mf == 1 {
                        continue;
                    }
                    match mv {
                        PbFieldVal::Varint(v) => push_varint_field(mf, v, &mut patched_mp),
                        PbFieldVal::Fixed32(a) => push_fixed32_field(mf, u32::from_le_bytes(a), &mut patched_mp),
                        PbFieldVal::Bytes(b) => push_bytes_field(mf, b, &mut patched_mp),
                        PbFieldVal::Fixed64(_) => {}
                    }
                }
                let mut from_pb = Vec::with_capacity(4 + patched_mp.len());
                push_bytes_field(2, &patched_mp, &mut from_pb);
                return Some(from_pb);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ph5_t01_protobuf_frame_tak_casevac_and_position_roundtrip() {
        let pos_framed = encode_position_to_radio(BROADCAST_NUM, 0, 11, 39.92077, 32.85411, 860).unwrap();
        assert_eq!(&pos_framed[0..2], &[STREAM_START1, STREAM_START2]);
        let mut parser = FrameParser::default();
        // Prepend noise wake bytes + split packet across two chunks to verify stream resync
        let mut noisy = vec![0x00, 0x94, 0x00, 0xC3, 0xC3];
        noisy.extend_from_slice(&pos_framed);
        let split = noisy.len() - 4;
        assert!(parser.push(&noisy[..split]).is_empty());
        let extracted = parser.push(&noisy[split..]);
        assert_eq!(extracted.len(), 1);
        let from_pos = to_radio_bytes_into_from_radio_packet(&extracted[0], 0x1122_3344).unwrap();
        match decode_from_radio(&from_pos).unwrap() {
            FromRadioEvent::Packet { from, body: DecodedPacketBody::Position { lat, lon, alt_m }, .. } => {
                assert_eq!(from, 0x1122_3344);
                assert!((lat - 39.92077).abs() < 1e-6);
                assert!((lon - 32.85411).abs() < 1e-6);
                assert_eq!(alt_m, 860);
            }
            other => panic!("Unexpected decode: {other:?}"),
        }

        // TAKPacket CASEVAC roundtrip (PortNum 72)
        let tak = TakCasevacPayload {
            callsign: "ANK-SAR-1".into(),
            device_callsign: "T-ECHO-01".into(),
            team: 5, // Red
            role: 5, // Medic
            battery: 76,
            lat: 37.0662,
            lon: 37.3833,
            alt_m: 840,
            speed_ms: 0,
            course_deg: 0,
            message: "2 ağır yaralı CASEVAC acil tahliye".into(),
            cot_type: "b-r-f-h-c".into(),
            triage: "KIRMIZI (T1)".into(),
            is_casevac: true,
        };
        let framed_tak = encode_tak_to_radio(BROADCAST_NUM, 0, 22, &tak).unwrap();
        let mut p2 = FrameParser::default();
        let ex_tak = p2.push(&framed_tak);
        assert_eq!(ex_tak.len(), 1);
        let from_tak = to_radio_bytes_into_from_radio_packet(&ex_tak[0], 0xAABB_CCDD).unwrap();
        match decode_from_radio(&from_tak).unwrap() {
            FromRadioEvent::Packet { portnum, body: DecodedPacketBody::Tak(dec), .. } => {
                assert_eq!(portnum, portnum::ATAK_PLUGIN);
                assert_eq!(dec.callsign, "ANK-SAR-1");
                assert_eq!(dec.team, 5);
                assert_eq!(dec.role, 5);
                assert_eq!(dec.battery, Some(76));
                assert!((dec.lat.unwrap() - 37.0662).abs() < 1e-6);
                assert!((dec.lon.unwrap() - 37.3833).abs() < 1e-6);
                assert!(dec.detail_xml.contains("b-r-f-h-c"));
                assert!(dec.message.contains("CASEVAC"));
            }
            other => panic!("Unexpected TAK decode: {other:?}"),
        }
    }
}
