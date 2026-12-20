use ring::{
    aead::{Aad, LessSafeKey, Nonce, UnboundKey, CHACHA20_POLY1305},
    hkdf,
    rand::{SecureRandom, SystemRandom},
    signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::meshtastic::{decode_b64, encode_b64, now_unix};

pub const KISS_FEND: u8 = 0xC0;
pub const KISS_FESC: u8 = 0xDB;
pub const KISS_TFEND: u8 = 0xDC;
pub const KISS_TFESC: u8 = 0xDD;

// ============================================================================
// Constant-Time RFC 7748 Curve25519 (X25519 Static + Ephemeral ECDH)
// ============================================================================

type Fe = [i64; 16];

fn fe_zero() -> Fe {
    [0; 16]
}

fn fe_one() -> Fe {
    let mut o = [0; 16];
    o[0] = 1;
    o
}

fn fe_from_bytes(src: &[u8; 32]) -> Fe {
    let mut o = [0i64; 16];
    for i in 0..16 {
        o[i] = (src[2 * i] as i64) + ((src[2 * i + 1] as i64) << 8);
    }
    o[15] &= 0x7FFF;
    o
}

fn fe_carry(o: &mut Fe) {
    for i in 0..16 {
        o[i] += 1 << 16;
        let c = o[i] >> 16;
        if i < 15 {
            o[i + 1] += c - 1;
        } else {
            o[0] += 38 * (c - 1);
        }
        o[i] -= c << 16;
    }
}

fn fe_sel25519(p: &mut Fe, q: &mut Fe, b: i64) {
    let c = !(b - 1);
    for i in 0..16 {
        let t = c & (p[i] ^ q[i]);
        p[i] ^= t;
        q[i] ^= t;
    }
}

fn fe_to_bytes(h: &Fe) -> [u8; 32] {
    let mut t = *h;
    fe_carry(&mut t);
    fe_carry(&mut t);
    fe_carry(&mut t);
    let mut m = [0i64; 16];
    for _ in 0..2 {
        m[0] = t[0] - 0xFFED;
        for i in 1..15 {
            m[i] = t[i] - 0xFFFF - ((m[i - 1] >> 16) & 1);
            m[i - 1] &= 0xFFFF;
        }
        m[15] = t[15] - 0x7FFF - ((m[14] >> 16) & 1);
        let b = (m[15] >> 16) & 1;
        m[14] &= 0xFFFF;
        fe_sel25519(&mut t, &mut m, 1 - b);
    }
    let mut out = [0u8; 32];
    for i in 0..16 {
        out[2 * i] = (t[i] & 0xFF) as u8;
        out[2 * i + 1] = ((t[i] >> 8) & 0xFF) as u8;
    }
    out
}

fn fe_add(a: &Fe, b: &Fe) -> Fe {
    let mut o = [0i64; 16];
    for i in 0..16 {
        o[i] = a[i] + b[i];
    }
    o
}

fn fe_sub(a: &Fe, b: &Fe) -> Fe {
    let mut o = [0i64; 16];
    for i in 0..16 {
        o[i] = a[i] - b[i];
    }
    o
}

fn fe_mul(a: &Fe, b: &Fe) -> Fe {
    let mut t = [0i128; 31];
    for i in 0..16 {
        for j in 0..16 {
            t[i + j] += (a[i] as i128) * (b[j] as i128);
        }
    }
    for i in 0..15 {
        t[i] += 38 * t[i + 16];
    }
    let mut o = [0i64; 16];
    for i in 0..16 {
        o[i] = t[i] as i64;
    }
    fe_carry(&mut o);
    fe_carry(&mut o);
    o
}

fn fe_sq(a: &Fe) -> Fe {
    fe_mul(a, a)
}

fn fe_inv(inp: &Fe) -> Fe {
    let mut c = *inp;
    for a in (0..=253).rev() {
        c = fe_sq(&c);
        if a != 2 && a != 4 {
            c = fe_mul(&c, inp);
        }
    }
    c
}

pub fn x25519_scalarmult(scalar: &[u8; 32], point: &[u8; 32]) -> [u8; 32] {
    let mut z = *scalar;
    z[0] &= 248;
    z[31] &= 127;
    z[31] |= 64;

    let x = fe_from_bytes(point);
    let mut a = fe_one();
    let mut b = x;
    let mut c = fe_zero();
    let mut d = fe_one();
    let mut c121665 = fe_zero();
    c121665[0] = 0xDB41;
    c121665[1] = 1;

    for i in (0..=254).rev() {
        let r = ((z[i >> 3] >> (i & 7)) & 1) as i64;
        fe_sel25519(&mut a, &mut b, r);
        fe_sel25519(&mut c, &mut d, r);
        let e = fe_add(&a, &c);
        a = fe_sub(&a, &c);
        c = fe_add(&b, &d);
        b = fe_sub(&b, &d);
        d = fe_sq(&e);
        let f = fe_sq(&a);
        a = fe_mul(&c, &a);
        c = fe_mul(&b, &e);
        let e_re = fe_add(&a, &c);
        a = fe_sub(&a, &c);
        b = fe_sq(&a);
        c = fe_sub(&d, &f);
        a = fe_mul(&c, &c121665);
        a = fe_add(&a, &d);
        c = fe_mul(&c, &a);
        a = fe_mul(&d, &f);
        d = fe_mul(&b, &x);
        b = fe_sq(&e_re);
        fe_sel25519(&mut a, &mut b, r);
        fe_sel25519(&mut c, &mut d, r);
    }
    fe_to_bytes(&fe_mul(&a, &fe_inv(&c)))
}

pub fn x25519_public_key(scalar: &[u8; 32]) -> [u8; 32] {
    let mut base = [0u8; 32];
    base[0] = 9;
    x25519_scalarmult(scalar, &base)
}

// ============================================================================
// HDLC / KISS TNC Packet Framing (0xC0 / 0xDB)
// ============================================================================

pub fn kiss_encode(payload: &[u8], cmd: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 8);
    out.push(KISS_FEND);
    out.push(cmd);
    for &b in payload {
        if b == KISS_FEND {
            out.push(KISS_FESC);
            out.push(KISS_TFEND);
        } else if b == KISS_FESC {
            out.push(KISS_FESC);
            out.push(KISS_TFESC);
        } else {
            out.push(b);
        }
    }
    out.push(KISS_FEND);
    out
}

pub fn kiss_decode(stream: &[u8]) -> Vec<Vec<u8>> {
    let mut frames = Vec::new();
    let mut cur: Option<Vec<u8>> = None;
    let mut esc = false;
    for &b in stream {
        if b == KISS_FEND {
            if let Some(f) = cur.take() {
                if f.len() > 1 {
                    frames.push(f[1..].to_vec());
                }
            }
            cur = Some(Vec::new());
            esc = false;
            continue;
        }
        let Some(ref mut buf) = cur else {
            continue;
        };
        if esc {
            if b == KISS_TFEND {
                buf.push(KISS_FEND);
            } else if b == KISS_TFESC {
                buf.push(KISS_FESC);
            }
            esc = false;
        } else if b == KISS_FESC {
            esc = true;
        } else if buf.len() < 4096 {
            buf.push(b);
        }
    }
    frames
}

// ============================================================================
// 2400 bps Codec2-Class Ultra-Low-Bandwidth Speech Codec (LPC-10 + WAV)
// ============================================================================

const LPC_FRAME_SAMPLES: usize = 160; // 20 ms @ 8 kHz
const LPC_ORDER: usize = 8;           // Packed cleanly with gain+pitch into 6 bytes/frame (2400 bps!)
const LPC_FRAME_BYTES: usize = 6;
const CODEC2_MAGIC: &[u8; 4] = b"SC2A";

pub fn encode_wav_pcm16(sample_rate: u32, samples: &[i16]) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

pub fn decode_wav_to_8k_mono(wav: &[u8]) -> Result<Vec<i16>, String> {
    if wav.len() < 44 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return Err("Geçerli RIFF/WAVE ses verisi beklenir".into());
    }
    let mut pos = 12usize;
    let mut channels = 1u16;
    let mut sample_rate = 8000u32;
    let mut bits_per_sample = 16u16;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= wav.len() {
        let id = &wav[pos..pos + 4];
        let csz = u32::from_le_bytes(wav[pos + 4..pos + 8].try_into().unwrap()) as usize;
        pos += 8;
        let end = pos.saturating_add(csz).min(wav.len());
        if id == b"fmt " && end - pos >= 16 {
            let fmt_tag = u16::from_le_bytes(wav[pos..pos + 2].try_into().unwrap());
            if fmt_tag != 1 {
                return Err("Yalnızca sıkıştırılmamış PCM WAV desteklenir".into());
            }
            channels = u16::from_le_bytes(wav[pos + 2..pos + 4].try_into().unwrap()).max(1);
            sample_rate = u32::from_le_bytes(wav[pos + 4..pos + 8].try_into().unwrap()).max(4000);
            bits_per_sample = u16::from_le_bytes(wav[pos + 14..pos + 16].try_into().unwrap());
        } else if id == b"data" {
            data_slice = Some(&wav[pos..end]);
            break;
        }
        pos = end + (csz & 1);
    }

    let raw = data_slice.ok_or("WAV dosyasında 'data' bloğu bulunamadı")?;
    if bits_per_sample != 16 {
        return Err("Yalnızca 16-bit PCM WAV desteklenir".into());
    }
    let frame_stride = (channels as usize) * 2;
    let total_frames = raw.len() / frame_stride;
    let mut mono = Vec::with_capacity(total_frames);
    for idx in 0..total_frames {
        let base = idx * frame_stride;
        let mut sum = 0i32;
        for ch in 0..(channels as usize) {
            let o = base + ch * 2;
            sum += i16::from_le_bytes([raw[o], raw[o + 1]]) as i32;
        }
        mono.push((sum / channels as i32) as i16);
    }

    if sample_rate == 8000 {
        return Ok(mono);
    }
    // Linear resampling to 8000 Hz
    let out_len = ((mono.len() as u64) * 8000 / (sample_rate as u64)).max(1) as usize;
    let mut resampled = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let src_pos = (i as f64) * (sample_rate as f64) / 8000.0;
        let i0 = (src_pos.floor() as usize).min(mono.len().saturating_sub(1));
        let i1 = (i0 + 1).min(mono.len().saturating_sub(1));
        let frac = src_pos - (i0 as f64);
        let v = (mono[i0] as f64) * (1.0 - frac) + (mono[i1] as f64) * frac;
        resampled.push(v.round().clamp(-32767.0, 32767.0) as i16);
    }
    Ok(resampled)
}

pub fn encode_lpc2400(samples_8k: &[i16]) -> Vec<u8> {
    // Cap voice note at ~12 seconds cleanly for RF bandwidth budget
    let capped = &samples_8k[..samples_8k.len().min(8000 * 12)];
    let n_frames = (capped.len() + LPC_FRAME_SAMPLES - 1) / LPC_FRAME_SAMPLES;
    let n_frames = n_frames.min(u16::MAX as usize);
    let mut out = Vec::with_capacity(6 + n_frames * LPC_FRAME_BYTES);
    out.extend_from_slice(CODEC2_MAGIC);
    out.extend_from_slice(&(n_frames as u16).to_le_bytes());

    let mut prev_x = 0.0f64;
    for f_idx in 0..n_frames {
        let start = f_idx * LPC_FRAME_SAMPLES;
        let mut x = [0.0f64; LPC_FRAME_SAMPLES];
        let mut x_raw = [0.0f64; LPC_FRAME_SAMPLES];
        for i in 0..LPC_FRAME_SAMPLES {
            let s = capped.get(start + i).copied().unwrap_or(0) as f64 / 32768.0;
            x_raw[i] = s;
            let pre = s - 0.92 * prev_x;
            prev_x = s;
            let win = 0.54 - 0.46 * (2.0 * std::f64::consts::PI * (i as f64) / ((LPC_FRAME_SAMPLES - 1) as f64)).cos();
            x[i] = pre * win;
        }

        // Autocorrelation r[0..=LPC_ORDER]
        let mut r = [0.0f64; LPC_ORDER + 1];
        for lag in 0..=LPC_ORDER {
            let mut sum = 0.0f64;
            for i in 0..(LPC_FRAME_SAMPLES - lag) {
                sum += x[i] * x[i + lag];
            }
            r[lag] = sum;
        }
        let rms = (r[0] / (LPC_FRAME_SAMPLES as f64)).sqrt();

        // Levinson-Durbin recursion -> reflection coefficients k[0..LPC_ORDER]
        let mut refl = [0.0f64; LPC_ORDER];
        let mut err = r[0].max(1e-9);
        let mut a = [0.0f64; LPC_ORDER + 1];
        a[0] = 1.0;
        for m in 1..=LPC_ORDER {
            let mut acc = r[m];
            for j in 1..m {
                acc += a[j] * r[m - j];
            }
            let km = (-acc / err).clamp(-0.985, 0.985);
            refl[m - 1] = km;
            let mut next_a = a;
            next_a[m] = km;
            for j in 1..m {
                next_a[j] = a[j] + km * a[m - j];
            }
            a = next_a;
            err = (err * (1.0 - km * km)).max(1e-9);
        }

        // Voiced/unvoiced & pitch period search (20..=147 samples -> 400 Hz..54 Hz)
        let mut energy0 = 0.0f64;
        for v in x_raw {
            energy0 += v * v;
        }
        let mut best_corr = 0.0f64;
        let mut best_lag = 50usize;
        if energy0 > 1e-6 {
            for lag in 20..=140 {
                let mut num = 0.0f64;
                let mut e1 = 0.0f64;
                let mut e2 = 0.0f64;
                for i in 0..(LPC_FRAME_SAMPLES - lag) {
                    num += x_raw[i] * x_raw[i + lag];
                    e1 += x_raw[i] * x_raw[i];
                    e2 += x_raw[i + lag] * x_raw[i + lag];
                }
                let norm = num / (e1 * e2).sqrt().max(1e-9);
                if norm > best_corr {
                    best_corr = norm;
                    best_lag = lag;
                }
            }
        }
        let voiced = best_corr >= 0.36 && rms > 0.002;
        let pitch_q = ((best_lag.saturating_sub(20)).min(127)) as u8;

        // Quantize log-gain to 6 bits (0..63)
        let db = (20.0 * rms.max(1e-5).log10() + 80.0).clamp(0.0, 80.0);
        let gain_q = ((db / 80.0) * 63.0).round() as u8;

        let byte0 = ((gain_q & 0x3F) << 2) | (if voiced { 2 } else { 0 });
        let byte1 = pitch_q & 0x7F;
        // Pack 8 reflection coefficients (4 bits signed-biased 0..15 each -> 32 bits = 4 bytes)
        let mut kq = [0u8; LPC_ORDER];
        for i in 0..LPC_ORDER {
            let scaled = ((refl[i] + 1.0) * 7.5).round().clamp(0.0, 15.0) as u8;
            kq[i] = scaled & 0x0F;
        }
        out.push(byte0);
        out.push(byte1);
        out.push((kq[0] << 4) | kq[1]);
        out.push((kq[2] << 4) | kq[3]);
        out.push((kq[4] << 4) | kq[5]);
        out.push((kq[6] << 4) | kq[7]);
    }
    out
}

pub fn decode_lpc2400(bitstream: &[u8]) -> Result<Vec<i16>, String> {
    if bitstream.len() < 6 || &bitstream[0..4] != CODEC2_MAGIC {
        return Err("Geçersiz SC2A düşük-bant ses başlığı".into());
    }
    let n_frames = u16::from_le_bytes([bitstream[4], bitstream[5]]) as usize;
    if bitstream.len() < 6 + n_frames * LPC_FRAME_BYTES {
        return Err("Eksik düşük-bant ses çerçevesi".into());
    }
    let mut pcm = Vec::with_capacity(n_frames * LPC_FRAME_SAMPLES);
    let mut mem = [0.0f64; LPC_ORDER + 1];
    let mut deemph = 0.0f64;
    let mut pitch_phase = 0usize;
    let mut lfsr: u32 = 0xACE1;

    for f_idx in 0..n_frames {
        let b = &bitstream[6 + f_idx * LPC_FRAME_BYTES..6 + (f_idx + 1) * LPC_FRAME_BYTES];
        let gain_q = (b[0] >> 2) & 0x3F;
        let voiced = (b[0] & 0x02) != 0;
        let pitch_period = ((b[1] & 0x7F) as usize) + 20;

        let db = ((gain_q as f64) / 63.0) * 80.0 - 80.0;
        let rms = if gain_q == 0 { 0.0 } else { 10.0f64.powf(db / 20.0) };

        let mut refl = [0.0f64; LPC_ORDER];
        for i in 0..4 {
            let hi = (b[2 + i] >> 4) & 0x0F;
            let lo = b[2 + i] & 0x0F;
            refl[2 * i] = ((hi as f64) / 7.5 - 1.0).clamp(-0.96, 0.96);
            refl[2 * i + 1] = ((lo as f64) / 7.5 - 1.0).clamp(-0.96, 0.96);
        }

        // Convert reflection coefficients -> direct-form predictor a[1..=LPC_ORDER]
        let mut a = [0.0f64; LPC_ORDER + 1];
        a[0] = 1.0;
        for m in 1..=LPC_ORDER {
            let km = refl[m - 1];
            let mut next_a = a;
            next_a[m] = km;
            for j in 1..m {
                next_a[j] = a[j] + km * a[m - j];
            }
            a = next_a;
        }

        let exc_amp = if voiced {
            rms * (pitch_period as f64).sqrt() * 0.45
        } else {
            rms * 0.65
        };

        for _ in 0..LPC_FRAME_SAMPLES {
            let exc = if voiced {
                let is_pulse = pitch_phase == 0;
                pitch_phase = (pitch_phase + 1) % pitch_period;
                if is_pulse { exc_amp } else { 0.0 }
            } else {
                let bit = ((lfsr) ^ (lfsr >> 2) ^ (lfsr >> 3) ^ (lfsr >> 5)) & 1;
                lfsr = (lfsr >> 1) | (bit << 15);
                if (lfsr & 1) == 1 { exc_amp } else { -exc_amp }
            };

            let mut y = exc;
            for j in 1..=LPC_ORDER {
                y -= a[j] * mem[j];
            }
            if !y.is_finite() {
                y = 0.0;
            }
            y = y.clamp(-1.8, 1.8);
            for j in (2..=LPC_ORDER).rev() {
                mem[j] = mem[j - 1];
            }
            mem[1] = y;

            let out_s = y + 0.85 * deemph;
            deemph = out_s.clamp(-1.2, 1.2);
            let clamped = (deemph * 28000.0).round().clamp(-32767.0, 32767.0) as i16;
            pcm.push(clamped);
        }
    }
    Ok(pcm)
}

// ============================================================================
// Reticulum / LXMF-Compatible Encrypted Store-and-Forward Identity & Queue
// ============================================================================

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RnsIdentityDisk {
    pub display_name: String,
    pub dest_hash: String,
    pub x25519_priv_b64: String,
    pub x25519_pub_b64: String,
    pub ed25519_pkcs8_b64: String,
    pub ed25519_pub_b64: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RnsPeer {
    pub dest_hash: String,
    pub display_name: String,
    pub x25519_pub_b64: String,
    pub ed25519_pub_b64: String,
    #[serde(default)]
    pub endpoint_url: String,
    pub last_seen: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LxmfEnvelope {
    pub msg_id: String,
    pub version: u8,
    pub source_hash: String,
    pub source_name: String,
    pub source_ed25519_b64: String,
    pub dest_hash: String,
    pub eph_x25519_b64: String,
    pub nonce_b64: String,
    pub ciphertext_b64: String,
    pub sig_b64: String,
    pub timestamp: u64,
    #[serde(default)]
    pub hops: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LxmfClearBody {
    pub title: String,
    pub content: String,
    #[serde(default)]
    pub voice_c2_b64: String,
    #[serde(default)]
    pub voice_src_bytes: usize,
    #[serde(default)]
    pub voice_c2_bytes: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RnsOutboxItem {
    pub envelope: LxmfEnvelope,
    pub preview: String,
    pub target_url: String,
    pub status: String, // "queued" | "delivered"
    pub attempts: u32,
    pub created_at: u64,
    pub delivered_at: Option<u64>,
    pub has_voice: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RnsInboxItem {
    pub msg_id: String,
    pub source_hash: String,
    pub source_name: String,
    pub title: String,
    pub content: String,
    pub voice_c2_b64: String,
    pub voice_c2_bytes: usize,
    pub signature_valid: bool,
    pub timestamp: u64,
    pub received_at: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RnsStoreDisk {
    #[serde(default)]
    pub peers: Vec<RnsPeer>,
    #[serde(default)]
    pub outbox: Vec<RnsOutboxItem>,
    #[serde(default)]
    pub inbox: Vec<RnsInboxItem>,
}

fn identity_path(usb_root: &Path) -> PathBuf {
    usb_root.join("SIGINAK_DURUM/rns_identity.json")
}

fn store_path(usb_root: &Path) -> PathBuf {
    usb_root.join("SIGINAK_DURUM/rns_store.json")
}

pub fn compute_dest_hash(x_pub: &[u8; 32], ed_pub: &[u8]) -> String {
    let mut name_hash = Sha256::new();
    name_hash.update(b"lxmf.delivery");
    let nh = name_hash.finalize();

    let mut id_hash = Sha256::new();
    id_hash.update(&nh[..10]);
    id_hash.update(x_pub);
    id_hash.update(ed_pub);
    let dig = id_hash.finalize();
    hex::encode(&dig[..16])
}

pub fn load_or_create_identity(usb_root: &Path, name_opt: Option<&str>) -> Result<RnsIdentityDisk, String> {
    let p = identity_path(usb_root);
    if p.is_file() {
        if let Ok(raw) = fs::read_to_string(&p) {
            if let Ok(mut id) = serde_json::from_str::<RnsIdentityDisk>(&raw) {
                if let Some(n) = name_opt {
                    let t = n.trim();
                    if !t.is_empty() && id.display_name != t {
                        id.display_name = t.to_string();
                        let _ = fs::write(&p, serde_json::to_vec_pretty(&id).unwrap_or_default());
                    }
                }
                return Ok(id);
            }
        }
    }

    let rng = SystemRandom::new();
    let mut x_priv = [0u8; 32];
    rng.fill(&mut x_priv).map_err(|_| "CSPRNG hatası".to_string())?;
    let x_pub = x25519_public_key(&x_priv);

    let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).map_err(|_| "Ed25519 anahtar üretilemedi".to_string())?;
    let kp = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).map_err(|_| "Ed25519 ayrıştırılamadı".to_string())?;
    let ed_pub = kp.public_key().as_ref();

    let dest_hash = compute_dest_hash(&x_pub, ed_pub);
    let id = RnsIdentityDisk {
        display_name: name_opt
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("SIGINAK-RNS-Dugum")
            .to_string(),
        dest_hash,
        x25519_priv_b64: encode_b64(&x_priv),
        x25519_pub_b64: encode_b64(&x_pub),
        ed25519_pkcs8_b64: encode_b64(pkcs8.as_ref()),
        ed25519_pub_b64: encode_b64(ed_pub),
    };
    if let Some(par) = p.parent() {
        let _ = fs::create_dir_all(par);
    }
    fs::write(&p, serde_json::to_vec_pretty(&id).map_err(|e| e.to_string())?)
        .map_err(|e| format!("RNS kimlik kaydedilemedi: {e}"))?;
    Ok(id)
}

pub fn load_store(usb_root: &Path) -> RnsStoreDisk {
    let p = store_path(usb_root);
    if let Ok(raw) = fs::read_to_string(&p) {
        if let Ok(s) = serde_json::from_str::<RnsStoreDisk>(&raw) {
            return s;
        }
    }
    RnsStoreDisk::default()
}

pub fn save_store(usb_root: &Path, store: &RnsStoreDisk) -> Result<(), String> {
    let p = store_path(usb_root);
    if let Some(par) = p.parent() {
        let _ = fs::create_dir_all(par);
    }
    let tmp = p.with_extension("json.part");
    let data = serde_json::to_vec_pretty(store).map_err(|e| e.to_string())?;
    fs::write(&tmp, data).map_err(|e| format!("RNS store yazılamadı: {e}"))?;
    if p.is_file() {
        let _ = fs::remove_file(&p);
    }
    fs::rename(&tmp, &p).map_err(|e| format!("RNS store taşınamadı: {e}"))
}

fn derive_lxmf_aead_key(shared: &[u8; 32], dest_hash: &str) -> Result<LessSafeKey, String> {
    let salt = hkdf::Salt::new(hkdf::HKDF_SHA256, dest_hash.as_bytes());
    let prk = salt.extract(shared);
    let okm = prk
        .expand(&[b"SIGINAK-LXMF-V1"], &CHACHA20_POLY1305)
        .map_err(|_| "HKDF anahtar türetme hatası".to_string())?;
    let mut key_bytes = [0u8; 32];
    okm.fill(&mut key_bytes)
        .map_err(|_| "HKDF çıktısı alınamadı".to_string())?;
    let ub = UnboundKey::new(&CHACHA20_POLY1305, &key_bytes)
        .map_err(|_| "ChaCha20-Poly1305 anahtar hatası".to_string())?;
    Ok(LessSafeKey::new(ub))
}

fn signing_transcript(env: &LxmfEnvelope) -> Vec<u8> {
    format!(
        "LXMF1|{}|{}|{}|{}|{}|{}|{}",
        env.msg_id,
        env.source_hash,
        env.dest_hash,
        env.eph_x25519_b64,
        env.nonce_b64,
        env.ciphertext_b64,
        env.timestamp
    )
    .into_bytes()
}

pub fn seal_lxmf_message(
    sender_id: &RnsIdentityDisk,
    dest_hash: &str,
    dest_x25519_pub_b64: &str,
    body: &LxmfClearBody,
) -> Result<LxmfEnvelope, String> {
    let peer_pub_vec = decode_b64(dest_x25519_pub_b64)?;
    let peer_pub: [u8; 32] = peer_pub_vec
        .try_into()
        .map_err(|_| "Hedef X25519 açık anahtarı 32 bayt olmalıdır".to_string())?;

    let rng = SystemRandom::new();
    let mut eph_priv = [0u8; 32];
    let mut nonce_bytes = [0u8; 12];
    let mut msg_rnd = [0u8; 8];
    rng.fill(&mut eph_priv).map_err(|_| "CSPRNG hatası".to_string())?;
    rng.fill(&mut nonce_bytes).map_err(|_| "Nonce CSPRNG hatası".to_string())?;
    rng.fill(&mut msg_rnd).map_err(|_| "ID CSPRNG hatası".to_string())?;

    let eph_pub = x25519_public_key(&eph_priv);
    let shared = x25519_scalarmult(&eph_priv, &peer_pub);
    let aead_key = derive_lxmf_aead_key(&shared, dest_hash)?;

    let mut plain = serde_json::to_vec(body).map_err(|e| e.to_string())?;
    let nonce = Nonce::assume_unique_for_key(nonce_bytes);
    aead_key
        .seal_in_place_append_tag(nonce, Aad::from(dest_hash.as_bytes()), &mut plain)
        .map_err(|_| "LXMF şifreleme hatası".to_string())?;

    let pkcs8_bytes = decode_b64(&sender_id.ed25519_pkcs8_b64)?;
    let kp = Ed25519KeyPair::from_pkcs8(&pkcs8_bytes).map_err(|_| "Gönderen Ed25519 anahtarı bozuk".to_string())?;
    let ts = now_unix();

    let mut env = LxmfEnvelope {
        msg_id: format!("lx_{}_{}", ts, hex::encode(msg_rnd)),
        version: 1,
        source_hash: sender_id.dest_hash.clone(),
        source_name: sender_id.display_name.clone(),
        source_ed25519_b64: sender_id.ed25519_pub_b64.clone(),
        dest_hash: dest_hash.to_string(),
        eph_x25519_b64: encode_b64(&eph_pub),
        nonce_b64: encode_b64(&nonce_bytes),
        ciphertext_b64: encode_b64(&plain),
        sig_b64: String::new(),
        timestamp: ts,
        hops: 0,
    };
    let tr = signing_transcript(&env);
    let sig = kp.sign(&tr);
    env.sig_b64 = encode_b64(sig.as_ref());
    Ok(env)
}

pub fn open_lxmf_message(
    receiver_id: &RnsIdentityDisk,
    env: &LxmfEnvelope,
) -> Result<(LxmfClearBody, bool), String> {
    if env.dest_hash != receiver_id.dest_hash {
        return Err(format!(
            "Hedef hash uyumsuz (paket: {}, yerel: {})",
            env.dest_hash, receiver_id.dest_hash
        ));
    }

    let ed_pub_bytes = decode_b64(&env.source_ed25519_b64)?;
    let sig_bytes = decode_b64(&env.sig_b64)?;
    let verifier = UnparsedPublicKey::new(&ED25519, &ed_pub_bytes);
    let tr = signing_transcript(env);
    let sig_ok = verifier.verify(&tr, &sig_bytes).is_ok();
    if !sig_ok {
        return Err("LXMF Ed25519 imza doğrulaması başarısız (mesaj kurcalanmış)".into());
    }

    let my_x_priv: [u8; 32] = decode_b64(&receiver_id.x25519_priv_b64)?
        .try_into()
        .map_err(|_| "Yerel X25519 özel anahtarı geçersiz".to_string())?;
    let eph_pub: [u8; 32] = decode_b64(&env.eph_x25519_b64)?
        .try_into()
        .map_err(|_| "Geçici X25519 açık anahtarı 32 bayt olmalıdır".to_string())?;
    let nonce_arr: [u8; 12] = decode_b64(&env.nonce_b64)?
        .try_into()
        .map_err(|_| "Nonce 12 bayt olmalıdır".to_string())?;

    let shared = x25519_scalarmult(&my_x_priv, &eph_pub);
    let aead_key = derive_lxmf_aead_key(&shared, &receiver_id.dest_hash)?;
    let mut ct = decode_b64(&env.ciphertext_b64)?;
    let pt = aead_key
        .open_in_place(Nonce::assume_unique_for_key(nonce_arr), Aad::from(receiver_id.dest_hash.as_bytes()), &mut ct)
        .map_err(|_| "ChaCha20-Poly1305 şifre çözme hatası".to_string())?;
    let body: LxmfClearBody = serde_json::from_slice(pt).map_err(|e| format!("LXMF içerik JSON hatası: {e}"))?;
    Ok((body, sig_ok))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ph5_t02_rfc7748_x25519_lxmf_encrypt_and_kiss_roundtrip() {
        // 1. Official RFC 7748 Section 6.1 X25519 vector
        let alice_priv: [u8; 32] = hex::decode("77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a")
            .unwrap().try_into().unwrap();
        let alice_pub = x25519_public_key(&alice_priv);
        assert_eq!(
            hex::encode(alice_pub),
            "8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a"
        );
        let bob_priv: [u8; 32] = hex::decode("5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb")
            .unwrap().try_into().unwrap();
        let bob_pub = x25519_public_key(&bob_priv);
        assert_eq!(
            hex::encode(x25519_scalarmult(&alice_priv, &bob_pub)),
            "4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742"
        );

        // 2. Two independent offline RNS identities -> encrypted LXMF envelope + KISS framing
        let tmp_a = std::env::temp_dir().join(format!("rns_a_{}", std::process::id()));
        let tmp_b = std::env::temp_dir().join(format!("rns_b_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp_a);
        let _ = fs::remove_dir_all(&tmp_b);
        let id_a = load_or_create_identity(&tmp_a, Some("Dugum-A")).unwrap();
        let id_b = load_or_create_identity(&tmp_b, Some("Dugum-B")).unwrap();

        let body = LxmfClearBody {
            title: "Kuzey İstasyon Yoklama".into(),
            content: "Su tankı %78 dolu, jeneratör hazır.".into(),
            voice_c2_b64: String::new(),
            voice_src_bytes: 0,
            voice_c2_bytes: 0,
        };
        let env = seal_lxmf_message(&id_a, &id_b.dest_hash, &id_b.x25519_pub_b64, &body).unwrap();
        let wire = kiss_encode(&serde_json::to_vec(&env).unwrap(), 0x00);
        let decoded_frames = kiss_decode(&wire);
        assert_eq!(decoded_frames.len(), 1);
        let env_rx: LxmfEnvelope = serde_json::from_slice(&decoded_frames[0]).unwrap();
        let (opened, sig_ok) = open_lxmf_message(&id_b, &env_rx).unwrap();
        assert!(sig_ok);
        assert_eq!(opened.content, body.content);

        // Wrong recipient must fail decryption cleanly
        assert!(open_lxmf_message(&id_a, &env_rx).is_err());
        let _ = fs::remove_dir_all(&tmp_a);
        let _ = fs::remove_dir_all(&tmp_b);
    }

    #[test]
    fn ph5_t02_codec2_rate_lpc2400_voice_compression_and_wav() {
        // Generate 2.0 sec synthetic voiced 220 Hz + 660 Hz speech-like harmonic WAV @ 16 kHz -> downsample + LPC2400
        let n_16k = 32_000usize;
        let mut samples = Vec::with_capacity(n_16k);
        for i in 0..n_16k {
            let t = (i as f64) / 16000.0;
            let sig = 0.45 * (2.0 * std::f64::consts::PI * 220.0 * t).sin()
                + 0.25 * (2.0 * std::f64::consts::PI * 660.0 * t).sin();
            samples.push((sig * 28000.0) as i16);
        }
        let src_wav = encode_wav_pcm16(16000, &samples);
        assert!(src_wav.len() > 64_000);

        let mono_8k = decode_wav_to_8k_mono(&src_wav).unwrap();
        assert_eq!(mono_8k.len(), 16_000);
        let c2 = encode_lpc2400(&mono_8k);
        // 100 frames * 6 bytes + 6B header = 606 bytes (~2400 bps = >100x smaller than 16kHz WAV!)
        assert_eq!(c2.len(), 606);
        assert!(c2.len() * 50 < src_wav.len());

        let rec = decode_lpc2400(&c2).unwrap();
        assert_eq!(rec.len(), 16_000);
        let rms = (rec.iter().map(|&s| (s as f64).powi(2)).sum::<f64>() / rec.len() as f64).sqrt();
        assert!(rms > 800.0, "Synthesized speech too quiet: rms={rms}");
    }
}
