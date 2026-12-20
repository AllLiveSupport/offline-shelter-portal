use flate2::{read::GzDecoder, write::GzEncoder, write::ZlibEncoder, Compression};
use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, RwLock},
};

const SRTM1_SIDE: usize = 3601;
const SRTM3_SIDE: usize = 1201;
const SRTM1_BYTES: usize = SRTM1_SIDE * SRTM1_SIDE * 2;
const SRTM3_BYTES: usize = SRTM3_SIDE * SRTM3_SIDE * 2;
const VOID_SAMPLE: i16 = -32768;
const MAX_CACHE_BYTES: usize = 96 * 1024 * 1024;
const EARTH_RADIUS_M: f64 = 6_371_000.0;
const EARTH_RADIUS_EFF_RF_M: f64 = EARTH_RADIUS_M * (4.0 / 3.0);

#[derive(Clone)]
struct LoadedTile {
    side: usize,
    samples: Vec<i16>,
}

impl LoadedTile {
    fn from_raw_hgt(raw: &[u8]) -> Option<Self> {
        let side = match raw.len() {
            SRTM1_BYTES => SRTM1_SIDE,
            SRTM3_BYTES => SRTM3_SIDE,
            _ => return None,
        };
        let mut samples = Vec::with_capacity(side * side);
        for chunk in raw.chunks_exact(2) {
            samples.push(i16::from_be_bytes([chunk[0], chunk[1]]));
        }
        Some(Self { side, samples })
    }

    fn byte_size(&self) -> usize {
        self.samples.len() * 2
    }

    fn sample_bilinear(&self, lat_floor: i32, lon_floor: i32, lat: f64, lon: f64) -> Option<f32> {
        let s_max = (self.side - 1) as f64;
        let fx = ((lon - lon_floor as f64) * s_max).clamp(0.0, s_max);
        let fy = ((1.0 - (lat - lat_floor as f64)) * s_max).clamp(0.0, s_max);
        let x0 = (fx.floor() as usize).min(self.side - 2);
        let y0 = (fy.floor() as usize).min(self.side - 2);
        let dx = fx - x0 as f64;
        let dy = fy - y0 as f64;

        let idx = |r: usize, c: usize| -> i16 { self.samples[r * self.side + c] };
        let corners = [
            (idx(y0, x0), (1.0 - dx) * (1.0 - dy)),
            (idx(y0, x0 + 1), dx * (1.0 - dy)),
            (idx(y0 + 1, x0), (1.0 - dx) * dy),
            (idx(y0 + 1, x0 + 1), dx * dy),
        ];
        let mut w_sum = 0.0f64;
        let mut v_sum = 0.0f64;
        for (val, w) in corners {
            if val != VOID_SAMPLE && val > -1200 {
                v_sum += (val as f64) * w;
                w_sum += w;
            }
        }
        if w_sum <= 1e-6 {
            None
        } else {
            Some((v_sum / w_sum) as f32)
        }
    }
}

struct DemCache {
    seq: u64,
    total_bytes: usize,
    entries: HashMap<String, (u64, Arc<LoadedTile>)>,
}

impl DemCache {
    fn new() -> Self {
        Self {
            seq: 0,
            total_bytes: 0,
            entries: HashMap::new(),
        }
    }

    fn get(&mut self, key: &str) -> Option<Arc<LoadedTile>> {
        self.seq = self.seq.wrapping_add(1);
        let s = self.seq;
        if let Some((last_s, tile)) = self.entries.get_mut(key) {
            *last_s = s;
            return Some(tile.clone());
        }
        None
    }

    fn insert(&mut self, key: String, tile: Arc<LoadedTile>) {
        let add_bytes = tile.byte_size();
        if let Some((_, old)) = self.entries.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(old.byte_size());
        }
        while self.total_bytes + add_bytes > MAX_CACHE_BYTES || self.entries.len() >= 24 {
            let oldest = self
                .entries
                .iter()
                .min_by_key(|(_, (s, _))| *s)
                .map(|(k, _)| k.clone());
            let Some(ok) = oldest else { break };
            if let Some((_, rem)) = self.entries.remove(&ok) {
                self.total_bytes = self.total_bytes.saturating_sub(rem.byte_size());
            }
        }
        self.seq = self.seq.wrapping_add(1);
        self.total_bytes += add_bytes;
        self.entries.insert(key, (self.seq, tile));
    }

    #[allow(dead_code)]
    fn clear(&mut self) {
        self.entries.clear();
        self.total_bytes = 0;
    }
}

#[derive(Clone, Debug)]
pub struct DemStatus {
    pub installed: bool,
    pub tile_count: usize,
    pub total_bytes: u64,
    pub sample_tiles: Vec<String>,
}

impl DemStatus {
    pub fn to_json(&self) -> String {
        let samples = self
            .sample_tiles
            .iter()
            .map(|t| format!("\"{}\"", escape_json(t)))
            .collect::<Vec<_>>()
            .join(",");
        format!(
            r#"{{"installed":{},"tile_count":{},"total_bytes":{},"total_mb":{:.1},"sample_tiles":[{}]}}"#,
            self.installed,
            self.tile_count,
            self.total_bytes,
            self.total_bytes as f64 / (1024.0 * 1024.0),
            samples
        )
    }
}

#[derive(Clone, Debug)]
pub struct PointElevation {
    pub lat: f64,
    pub lon: f64,
    pub elevation_m: f32,
    pub slope_deg: f32,
    pub slope_pct: f32,
    pub aspect_deg: f32,
    pub local_min_m: f32,
    pub height_above_drainage_m: f32,
    pub flood_risk: &'static str,
    pub landslide_risk: &'static str,
    pub tile: String,
}

impl PointElevation {
    pub fn to_json(&self) -> String {
        format!(
            r#"{{"lat":{:.6},"lon":{:.6},"elevation_m":{:.1},"slope_deg":{:.1},"slope_pct":{:.1},"aspect_deg":{:.0},"local_min_m":{:.1},"height_above_drainage_m":{:.1},"flood_risk":"{}","landslide_risk":"{}","tile":"{}"}}"#,
            self.lat,
            self.lon,
            self.elevation_m,
            self.slope_deg,
            self.slope_pct,
            self.aspect_deg,
            self.local_min_m,
            self.height_above_drainage_m,
            self.flood_risk,
            self.landslide_risk,
            escape_json(&self.tile)
        )
    }
}

#[derive(Clone, Debug)]
pub struct ProfileSample {
    pub dist_km: f64,
    pub lat: f64,
    pub lon: f64,
    pub elev_m: f32,
    pub grade_pct: f32,
}

#[derive(Clone, Debug)]
pub struct ProfileSummary {
    pub total_dist_km: f64,
    pub total_climb_m: f32,
    pub total_descent_m: f32,
    pub min_elev_m: f32,
    pub max_elev_m: f32,
    pub max_grade_pct: f32,
    pub steep_segments: usize,
    pub flood_low_count: usize,
    pub samples: Vec<ProfileSample>,
}

impl ProfileSummary {
    pub fn to_json(&self) -> String {
        let pts = self
            .samples
            .iter()
            .map(|s| {
                format!(
                    r#"{{"d":{:.3},"lat":{:.5},"lon":{:.5},"z":{:.1},"g":{:.1}}}"#,
                    s.dist_km, s.lat, s.lon, s.elev_m, s.grade_pct
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        format!(
            r#"{{"total_dist_km":{:.2},"total_climb_m":{:.0},"total_descent_m":{:.0},"min_elev_m":{:.0},"max_elev_m":{:.0},"max_grade_pct":{:.1},"steep_segments":{},"flood_low_count":{},"samples":[{}]}}"#,
            self.total_dist_km,
            self.total_climb_m,
            self.total_descent_m,
            self.min_elev_m,
            self.max_elev_m,
            self.max_grade_pct,
            self.steep_segments,
            self.flood_low_count,
            pts
        )
    }
}

#[derive(Clone, Debug)]
pub struct LosSample {
    pub dist_km: f64,
    pub terrain_m: f32,
    pub bulge_m: f32,
    pub los_m: f32,
    pub fresnel_bottom_m: f32,
}

#[derive(Clone, Debug)]
pub struct LosResult {
    pub distance_km: f64,
    pub freq_mhz: f64,
    pub h1_m: f32,
    pub h2_m: f32,
    pub clear: bool,
    pub fresnel_60pct_clear: bool,
    pub min_clearance_m: f32,
    pub min_fresnel_pct: f32,
    pub max_obstruction_m: f32,
    pub obstruction_lat: Option<f64>,
    pub obstruction_lon: Option<f64>,
    pub samples: Vec<LosSample>,
}

impl LosResult {
    pub fn to_json(&self) -> String {
        let pts = self
            .samples
            .iter()
            .map(|s| {
                format!(
                    r#"{{"d":{:.3},"z":{:.1},"b":{:.2},"los":{:.1},"f1":{:.1}}}"#,
                    s.dist_km, s.terrain_m, s.bulge_m, s.los_m, s.fresnel_bottom_m
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let obs_la = self
            .obstruction_lat
            .map(|v| format!("{v:.5}"))
            .unwrap_or_else(|| "null".into());
        let obs_lo = self
            .obstruction_lon
            .map(|v| format!("{v:.5}"))
            .unwrap_or_else(|| "null".into());
        format!(
            r#"{{"distance_km":{:.2},"freq_mhz":{:.1},"h1_m":{:.1},"h2_m":{:.1},"clear":{},"fresnel_60pct_clear":{},"min_clearance_m":{:.1},"min_fresnel_pct":{:.0},"max_obstruction_m":{:.1},"obstruction_lat":{},"obstruction_lon":{},"samples":[{}]}}"#,
            self.distance_km,
            self.freq_mhz,
            self.h1_m,
            self.h2_m,
            self.clear,
            self.fresnel_60pct_clear,
            self.min_clearance_m,
            self.min_fresnel_pct,
            self.max_obstruction_m,
            obs_la,
            obs_lo,
            pts
        )
    }
}

pub struct DemEngine {
    roots: RwLock<Vec<PathBuf>>,
    cache: Mutex<DemCache>,
    missing: Mutex<HashMap<String, ()>>,
}

impl DemEngine {
    pub fn new(roots: Vec<PathBuf>) -> Self {
        Self {
            roots: RwLock::new(roots),
            cache: Mutex::new(DemCache::new()),
            missing: Mutex::new(HashMap::new()),
        }
    }

    #[allow(dead_code)]
    pub fn set_roots(&self, roots: Vec<PathBuf>) {
        if let Ok(mut w) = self.roots.write() {
            *w = roots;
        }
        if let Ok(mut c) = self.cache.lock() {
            c.clear();
        }
        if let Ok(mut m) = self.missing.lock() {
            m.clear();
        }
    }

    pub fn status(&self) -> DemStatus {
        let dirs = self.roots.read().map(|g| g.clone()).unwrap_or_default();
        let mut count = 0usize;
        let mut total_bytes = 0u64;
        let mut samples = Vec::new();
        for d in dirs {
            scan_hgt_dir(&d, 0, &mut count, &mut total_bytes, &mut samples);
        }
        DemStatus {
            installed: count > 0,
            tile_count: count,
            total_bytes,
            sample_tiles: samples,
        }
    }

    pub fn tile_name_for(lat: f64, lon: f64) -> String {
        let la_f = lat.floor() as i32;
        let lo_f = lon.floor() as i32;
        let ns = if la_f >= 0 {
            format!("N{:02}", la_f.abs())
        } else {
            format!("S{:02}", la_f.abs())
        };
        let ew = if lo_f >= 0 {
            format!("E{:03}", lo_f.abs())
        } else {
            format!("W{:03}", lo_f.abs())
        };
        format!("{ns}{ew}")
    }

    fn load_tile(&self, tile_name: &str) -> Option<Arc<LoadedTile>> {
        if let Ok(mut c) = self.cache.lock() {
            if let Some(hit) = c.get(tile_name) {
                return Some(hit);
            }
        }
        if let Ok(m) = self.missing.lock() {
            if m.contains_key(tile_name) {
                return None;
            }
        }

        let dirs = self.roots.read().map(|g| g.clone()).unwrap_or_default();
        let ns_prefix = &tile_name[..3.min(tile_name.len())];
        let mut found: Option<LoadedTile> = None;

        'outer: for dir in &dirs {
            let candidates = [
                dir.join(format!("{tile_name}.hgt.gz")),
                dir.join(format!("{tile_name}.hgt")),
                dir.join(ns_prefix).join(format!("{tile_name}.hgt.gz")),
                dir.join(ns_prefix).join(format!("{tile_name}.hgt")),
            ];
            for cand in candidates {
                if !cand.is_file() {
                    continue;
                }
                if cand
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map_or(false, |s| s.ends_with(".gz"))
                {
                    if let Ok(file) = fs::File::open(&cand) {
                        let mut gz = GzDecoder::new(file);
                        let mut raw = Vec::new();
                        if gz.read_to_end(&mut raw).is_ok() {
                            if let Some(t) = LoadedTile::from_raw_hgt(&raw) {
                                found = Some(t);
                                break 'outer;
                            }
                        }
                    }
                } else if let Ok(raw) = fs::read(&cand) {
                    if let Some(t) = LoadedTile::from_raw_hgt(&raw) {
                        found = Some(t);
                        break 'outer;
                    }
                }
            }
        }

        let Some(tile) = found else {
            if let Ok(mut m) = self.missing.lock() {
                if m.len() < 1024 {
                    m.insert(tile_name.to_string(), ());
                }
            }
            return None;
        };
        let arc = Arc::new(tile);
        if let Ok(mut c) = self.cache.lock() {
            c.insert(tile_name.to_string(), arc.clone());
        }
        Some(arc)
    }

    pub fn elevation_at(&self, lat: f64, lon: f64) -> Option<f32> {
        if !lat.is_finite() || !lon.is_finite() || lat < -89.99 || lat >= 89.99 || lon < -180.0 || lon >= 180.0 {
            return None;
        }
        let key = Self::tile_name_for(lat, lon);
        let tile = self.load_tile(&key)?;
        tile.sample_bilinear(lat.floor() as i32, lon.floor() as i32, lat, lon)
    }

    pub fn point_info(&self, lat: f64, lon: f64) -> Option<PointElevation> {
        let elev = self.elevation_at(lat, lon)?;
        let cos_lat = lat.to_radians().cos().abs().max(0.2);
        let dlat = 0.000833333; // ~92 m
        let dlon = dlat / cos_lat;
        let dx_m = dlat * 111_320.0;
        let dy_m = dlat * 111_320.0;

        let z_e = self.elevation_at(lat, lon + dlon).unwrap_or(elev);
        let z_w = self.elevation_at(lat, lon - dlon).unwrap_or(elev);
        let z_n = self.elevation_at(lat + dlat, lon).unwrap_or(elev);
        let z_s = self.elevation_at(lat - dlat, lon).unwrap_or(elev);

        let dz_dx = ((z_e - z_w) as f64) / (2.0 * dx_m);
        let dz_dy = ((z_n - z_s) as f64) / (2.0 * dy_m);
        let slope_rad = (dz_dx * dz_dx + dz_dy * dz_dy).sqrt().atan();
        let slope_deg = slope_rad.to_degrees() as f32;
        let slope_pct = (slope_rad.tan() * 100.0) as f32;

        let mut aspect_deg = (-dz_dx).atan2(-dz_dy).to_degrees();
        if aspect_deg < 0.0 {
            aspect_deg += 360.0;
        }

        // Drainage floor & surrounding crest check at ~450m and ~1200m
        let mut local_min = elev;
        let mut local_max = elev;
        for &r_m in &[450.0f64, 1200.0f64] {
            let rl = r_m / 111_320.0;
            let rlo = rl / cos_lat;
            for k in 0..8 {
                let ang = (k as f64) * std::f64::consts::FRAC_PI_4;
                if let Some(z) = self.elevation_at(lat + rl * ang.sin(), lon + rlo * ang.cos()) {
                    if z < local_min {
                        local_min = z;
                    }
                    if z > local_max {
                        local_max = z;
                    }
                }
            }
        }
        let had = (elev - local_min).max(0.0);
        let flood_risk = if (elev <= 15.0 && had <= 4.0 && slope_pct < 6.0)
            || (had <= 2.5 && (local_max - elev) >= 25.0 && slope_pct < 4.5)
        {
            "high"
        } else if (elev <= 30.0 && had <= 8.0 && slope_pct < 8.0)
            || (had <= 6.0 && (local_max - elev) >= 20.0 && slope_pct < 6.0)
        {
            "moderate"
        } else {
            "low"
        };
        let landslide_risk = if slope_pct >= 35.0 {
            "high"
        } else if slope_pct >= 20.0 {
            "moderate"
        } else {
            "low"
        };

        Some(PointElevation {
            lat,
            lon,
            elevation_m: elev,
            slope_deg,
            slope_pct,
            aspect_deg: aspect_deg as f32,
            local_min_m: local_min,
            height_above_drainage_m: had,
            flood_risk,
            landslide_risk,
            tile: Self::tile_name_for(lat, lon),
        })
    }

    pub fn sample_profile(&self, points: &[(f64, f64)], max_samples: usize) -> Option<ProfileSummary> {
        if points.len() < 2 {
            return None;
        }
        let mut cum = Vec::with_capacity(points.len());
        cum.push(0.0f64);
        let mut total_m = 0.0f64;
        for w in points.windows(2) {
            total_m += haversine_m(w[0].0, w[0].1, w[1].0, w[1].1);
            cum.push(total_m);
        }
        let sample_n = max_samples.clamp(8, 120);
        let mut raw_pts = Vec::with_capacity(sample_n);
        if total_m < 1.0 {
            let z = self.elevation_at(points[0].0, points[0].1)?;
            raw_pts.push((0.0, points[0].0, points[0].1, z));
            raw_pts.push((0.0, points[1].0, points[1].1, self.elevation_at(points[1].0, points[1].1).unwrap_or(z)));
        } else {
            let mut seg = 0usize;
            for i in 0..sample_n {
                let target = total_m * (i as f64) / ((sample_n - 1) as f64);
                while seg + 1 < cum.len() - 1 && cum[seg + 1] < target {
                    seg += 1;
                }
                let seg_len = cum[seg + 1] - cum[seg];
                let t = if seg_len > 1e-6 {
                    ((target - cum[seg]) / seg_len).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let la = points[seg].0 + (points[seg + 1].0 - points[seg].0) * t;
                let lo = points[seg].1 + (points[seg + 1].1 - points[seg].1) * t;
                if let Some(z) = self.elevation_at(la, lo) {
                    raw_pts.push((target, la, lo, z));
                }
            }
        }
        if raw_pts.len() < 2 {
            return None;
        }

        let mut samples = Vec::with_capacity(raw_pts.len());
        let mut min_e = raw_pts[0].3;
        let mut max_e = raw_pts[0].3;
        let mut climb = 0.0f32;
        let mut descent = 0.0f32;
        let mut max_grade = 0.0f32;
        let mut steep_segments = 0usize;
        let mut flood_low_count = 0usize;
        let mut ref_z = raw_pts[0].3;
        const HYST_M: f32 = 1.5;

        for (i, &(d_m, la, lo, z)) in raw_pts.iter().enumerate() {
            if z < min_e {
                min_e = z;
            }
            if z > max_e {
                max_e = z;
            }
            if z <= 15.0 {
                flood_low_count += 1;
            }
            let grade_pct = if i == 0 {
                0.0
            } else {
                let ds = (d_m - raw_pts[i - 1].0).max(1.0) as f32;
                let g = ((z - raw_pts[i - 1].3) / ds) * 100.0;
                if g.abs() > max_grade {
                    max_grade = g.abs();
                }
                if g.abs() >= 12.0 {
                    steep_segments += 1;
                }
                g
            };
            let dz = z - ref_z;
            if dz >= HYST_M {
                climb += dz;
                ref_z = z;
            } else if dz <= -HYST_M {
                descent += -dz;
                ref_z = z;
            }
            samples.push(ProfileSample {
                dist_km: d_m / 1000.0,
                lat: la,
                lon: lo,
                elev_m: z,
                grade_pct,
            });
        }
        let last_z = raw_pts.last().unwrap().3;
        let tail_dz = last_z - ref_z;
        if tail_dz > 0.0 {
            climb += tail_dz;
        } else if tail_dz < 0.0 {
            descent += -tail_dz;
        }

        Some(ProfileSummary {
            total_dist_km: total_m / 1000.0,
            total_climb_m: climb,
            total_descent_m: descent,
            min_elev_m: min_e,
            max_elev_m: max_e,
            max_grade_pct: max_grade,
            steep_segments,
            flood_low_count,
            samples,
        })
    }

    pub fn check_los(
        &self,
        lat1: f64,
        lon1: f64,
        h1_m: f32,
        lat2: f64,
        lon2: f64,
        h2_m: f32,
        freq_mhz: f64,
        samples: usize,
    ) -> Option<LosResult> {
        let z1 = self.elevation_at(lat1, lon1)?;
        let z2 = self.elevation_at(lat2, lon2)?;
        let total_m = haversine_m(lat1, lon1, lat2, lon2);
        let n = samples.clamp(16, 128);
        let lambda = 299.792_458 / freq_mhz.max(1.0);
        let ant1 = z1 + h1_m.max(0.5);
        let ant2 = z2 + h2_m.max(0.5);

        let mut out_samples = Vec::with_capacity(n);
        let mut min_clearance = f32::MAX;
        let mut min_fresnel_pct = f32::MAX;
        let mut max_obs = 0.0f32;
        let mut obs_lat = None;
        let mut obs_lon = None;

        for i in 0..n {
            let t = (i as f64) / ((n - 1) as f64);
            let la = lat1 + (lat2 - lat1) * t;
            let lo = lon1 + (lon2 - lon1) * t;
            let terrain_m = self.elevation_at(la, lo)?;
            let d1 = total_m * t;
            let d2 = total_m - d1;
            let bulge_m = ((d1 * d2) / (2.0 * EARTH_RADIUS_EFF_RF_M)) as f32;
            let los_m = ant1 + (ant2 - ant1) * (t as f32);
            let f1_r = if total_m > 1.0 && i > 0 && i + 1 < n {
                ((lambda * d1 * d2) / total_m).sqrt() as f32
            } else {
                0.0
            };
            let clearance = los_m - (terrain_m + bulge_m);
            if i > 0 && i + 1 < n {
                if clearance < min_clearance {
                    min_clearance = clearance;
                }
                if clearance < 0.0 && -clearance > max_obs {
                    max_obs = -clearance;
                    obs_lat = Some(la);
                    obs_lon = Some(lo);
                }
                if f1_r > 0.1 {
                    let pct = (clearance / f1_r) * 100.0;
                    if pct < min_fresnel_pct {
                        min_fresnel_pct = pct;
                    }
                }
            }
            out_samples.push(LosSample {
                dist_km: d1 / 1000.0,
                terrain_m,
                bulge_m,
                los_m,
                fresnel_bottom_m: los_m - f1_r,
            });
        }
        if min_clearance == f32::MAX {
            min_clearance = h1_m.min(h2_m);
        }
        if min_fresnel_pct == f32::MAX {
            min_fresnel_pct = 100.0;
        }

        Some(LosResult {
            distance_km: total_m / 1000.0,
            freq_mhz: freq_mhz.max(1.0),
            h1_m: h1_m.max(0.5),
            h2_m: h2_m.max(0.5),
            clear: min_clearance >= 0.0,
            fresnel_60pct_clear: min_fresnel_pct >= 60.0,
            min_clearance_m: min_clearance,
            min_fresnel_pct,
            max_obstruction_m: max_obs,
            obstruction_lat: obs_lat,
            obstruction_lon: obs_lon,
            samples: out_samples,
        })
    }

    pub fn render_hillshade_tile(&self, z: u8, x: u32, y: u32) -> Option<Vec<u8>> {
        if !(6..=15).contains(&z) {
            return None;
        }
        let n = (1u64 << z) as f64;
        let x_f = x as f64;
        let y_f = y as f64;
        let lon_w = x_f / n * 360.0 - 180.0;
        let lon_e = (x_f + 1.0) / n * 360.0 - 180.0;
        let lat_n = merc_y_to_lat(y_f / n);
        let lat_s = merc_y_to_lat((y_f + 1.0) / n);
        // Fast geographic bounds gate around Turkey/East Med region + generic support
        let margin = 0.008;
        let mut tiles: Vec<(i32, i32, Arc<LoadedTile>)> = Vec::new();
        let la_min = (lat_s - margin).floor() as i32;
        let la_max = (lat_n + margin).floor() as i32;
        let lo_min = (lon_w - margin).floor() as i32;
        let lo_max = (lon_e + margin).floor() as i32;
        if la_max - la_min > 8 || lo_max - lo_min > 8 {
            return None;
        }
        for la_i in la_min..=la_max {
            for lo_i in lo_min..=lo_max {
                let k = Self::tile_name_for(la_i as f64 + 0.1, lo_i as f64 + 0.1);
                if let Some(t) = self.load_tile(&k) {
                    tiles.push((la_i, lo_i, t));
                }
            }
        }
        if tiles.is_empty() {
            return None;
        }

        let sample_local = |la: f64, lo: f64| -> Option<f32> {
            let la_f = la.floor() as i32;
            let lo_f = lo.floor() as i32;
            for (tla, tlo, tile) in &tiles {
                if *tla == la_f && *tlo == lo_f {
                    return tile.sample_bilinear(la_f, lo_f, la, lo);
                }
            }
            None
        };

        // 258x258 elevation grid so interior 256x256 has right/bottom/gradient neighbors
        let g = 258usize;
        let mut grid = vec![f32::NAN; g * g];
        let mut any_valid = false;
        let mut row_lats = vec![0.0f64; g];
        let mut col_lons = vec![0.0f64; g];
        for r in 0..g {
            let fy = ((y_f + ((r as f64 - 0.5) / 256.0)) / n).clamp(0.0, 1.0);
            row_lats[r] = merc_y_to_lat(fy);
        }
        for c in 0..g {
            let fx = (x_f + ((c as f64 - 0.5) / 256.0)) / n;
            col_lons[c] = fx * 360.0 - 180.0;
        }
        for r in 0..g {
            let la = row_lats[r];
            for c in 0..g {
                if let Some(z_m) = sample_local(la, col_lons[c]) {
                    grid[r * g + c] = z_m;
                    any_valid = true;
                }
            }
        }
        if !any_valid {
            return None;
        }

        let mid_lat = 0.5 * (lat_n + lat_s);
        let pix_w_m = ((lon_e - lon_w) / 256.0) * 111_320.0 * mid_lat.to_radians().cos().abs().max(0.2);
        let pix_h_m = (((lat_n - lat_s) / 256.0) * 111_320.0).max(5.0);
        // Sun azimuth 315 deg (NW), altitude 45 deg
        let alt_rad = 45.0f64.to_radians();
        let az_rad = (360.0f64 - 315.0 + 90.0).to_radians();
        let minor_step = if z >= 12 { 50.0f32 } else { 100.0f32 };
        let major_step = 250.0f32;
        let mut rgba = vec![0u8; 256 * 256 * 4];

        for py in 0..256usize {
            let r = py + 1;
            for px in 0..256usize {
                let c = px + 1;
                let z0 = grid[r * g + c];
                if !z0.is_finite() {
                    continue;
                }
                let zl = grid[r * g + (c - 1)];
                let zr = grid[r * g + (c + 1)];
                let zu = grid[(r - 1) * g + c];
                let zd = grid[(r + 1) * g + c];
                let dz_dx = if zl.is_finite() && zr.is_finite() {
                    ((zr - zl) as f64) / (2.0 * pix_w_m)
                } else {
                    0.0
                };
                let dz_dy = if zu.is_finite() && zd.is_finite() {
                    ((zd - zu) as f64) / (2.0 * pix_h_m)
                } else {
                    0.0
                };
                let slope = (dz_dx * dz_dx + dz_dy * dz_dy).sqrt().atan();
                let aspect = if dz_dx != 0.0 {
                    let mut a = dz_dy.atan2(-dz_dx);
                    if a < 0.0 {
                        a += 2.0 * std::f64::consts::PI;
                    }
                    a
                } else if dz_dy > 0.0 {
                    std::f64::consts::FRAC_PI_2
                } else {
                    1.5 * std::f64::consts::PI
                };
                let hs = ((alt_rad.sin() * slope.cos())
                    + (alt_rad.cos() * slope.sin() * (az_rad - aspect).cos()))
                .clamp(0.0, 1.0);

                // Transparent neutral hillshade centered around flat illumination (~0.707)
                let neutral = alt_rad.sin();
                let (mut r_col, mut g_col, mut b_col, mut a_col) = if hs < neutral {
                    let shadow = ((neutral - hs) / neutral).clamp(0.0, 1.0);
                    (15u8, 23u8, 42u8, (shadow * 135.0) as u8)
                } else {
                    let lit = ((hs - neutral) / (1.0 - neutral)).clamp(0.0, 1.0);
                    (255u8, 250u8, 235u8, (lit * 68.0) as u8)
                };

                // Crisp iso-elevation contour lines comparing right & down neighbor
                let band_maj_0 = (z0 / major_step).floor();
                let is_maj = (zr.is_finite() && (zr / major_step).floor() != band_maj_0)
                    || (zd.is_finite() && (zd / major_step).floor() != band_maj_0);
                let band_min_0 = (z0 / minor_step).floor();
                let is_min = (zr.is_finite() && (zr / minor_step).floor() != band_min_0)
                    || (zd.is_finite() && (zd / minor_step).floor() != band_min_0);

                if is_maj && z0 > 1.0 {
                    r_col = 217;
                    g_col = 119;
                    b_col = 6;
                    a_col = a_col.max(205);
                } else if is_min && z0 > 1.0 {
                    r_col = 146;
                    g_col = 64;
                    b_col = 14;
                    a_col = a_col.max(115);
                }

                let off = (py * 256 + px) * 4;
                rgba[off] = r_col;
                rgba[off + 1] = g_col;
                rgba[off + 2] = b_col;
                rgba[off + 3] = a_col;
            }
        }
        encode_png_rgba(256, 256, &rgba)
    }
}

pub fn downsample_srtm1_to_srtm3_gz(input_bytes: &[u8]) -> Result<Vec<u8>, String> {
    let raw = if input_bytes.len() >= 2 && input_bytes[0] == 0x1f && input_bytes[1] == 0x8b {
        let mut dec = GzDecoder::new(input_bytes);
        let mut out = Vec::new();
        dec.read_to_end(&mut out)
            .map_err(|e| format!("HGT gzip açılamadı: {e}"))?;
        out
    } else {
        input_bytes.to_vec()
    };

    let out_raw = if raw.len() == SRTM1_BYTES {
        let mut ds = Vec::with_capacity(SRTM3_BYTES);
        for r in 0..SRTM3_SIDE {
            let src_row = (r * 3) * SRTM1_SIDE;
            for c in 0..SRTM3_SIDE {
                let idx = (src_row + c * 3) * 2;
                ds.push(raw[idx]);
                ds.push(raw[idx + 1]);
            }
        }
        ds
    } else if raw.len() == SRTM3_BYTES {
        raw
    } else {
        return Err(format!("Geçersiz HGT boyutu: {} B", raw.len()));
    };

    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(&out_raw)
        .map_err(|e| format!("HGT gzip yazılamadı: {e}"))?;
    enc.finish()
        .map_err(|e| format!("HGT gzip bitirilemedi: {e}"))
}

fn scan_hgt_dir(
    dir: &Path,
    depth: u8,
    count: &mut usize,
    total_bytes: &mut u64,
    samples: &mut Vec<String>,
) {
    if depth > 2 || !dir.is_dir() {
        return;
    }
    if let Ok(rd) = fs::read_dir(dir) {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_file() {
                let name = ent.file_name().to_string_lossy().to_string();
                let low = name.to_ascii_lowercase();
                if low.ends_with(".hgt") || low.ends_with(".hgt.gz") {
                    let min_sz = if low.ends_with(".gz") { 4_096 } else { 100_000 };
                    if let Ok(meta) = ent.metadata() {
                        if meta.len() >= min_sz {
                            *count += 1;
                            *total_bytes += meta.len();
                            if samples.len() < 12 {
                                samples.push(name);
                            }
                        }
                    }
                }
            } else if p.is_dir() && depth < 1 {
                scan_hgt_dir(&p, depth + 1, count, total_bytes, samples);
            }
        }
    }
}

pub fn haversine_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let dlat = (lat2 - lat1).to_radians();
    let dlon = (lon2 - lon1).to_radians();
    let la1 = lat1.to_radians();
    let la2 = lat2.to_radians();
    let a = (dlat * 0.5).sin().powi(2) + la1.cos() * la2.cos() * (dlon * 0.5).sin().powi(2);
    2.0 * EARTH_RADIUS_M * a.sqrt().min(1.0).asin()
}

fn merc_y_to_lat(frac_y: f64) -> f64 {
    let k = std::f64::consts::PI - 2.0 * std::f64::consts::PI * frac_y;
    (0.5 * (k.exp() - (-k).exp())).atan().to_degrees()
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(c),
        }
    }
    out
}

fn encode_png_rgba(w: u32, h: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    if rgba.len() != (w as usize) * (h as usize) * 4 {
        return None;
    }
    let mut raw = Vec::with_capacity((w as usize * 4 + 1) * h as usize);
    for row in rgba.chunks_exact(w as usize * 4) {
        raw.push(0); // filter type 0 (None)
        raw.extend_from_slice(row);
    }
    let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
    z.write_all(&raw).ok()?;
    let idat = z.finish().ok()?;

    let mut png = Vec::with_capacity(64 + idat.len());
    png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
    write_png_chunk(&mut png, b"IHDR", &ihdr);
    write_png_chunk(&mut png, b"IDAT", &idat);
    write_png_chunk(&mut png, b"IEND", &[]);
    Some(png)
}

fn write_png_chunk(dst: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
    dst.extend_from_slice(&(data.len() as u32).to_be_bytes());
    dst.extend_from_slice(tag);
    dst.extend_from_slice(data);
    let mut crc = 0xffff_ffffu32;
    for &b in tag.iter().chain(data.iter()) {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if (crc & 1) != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    dst.extend_from_slice(&(!crc).to_be_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_synthetic_srtm3_gz<F>(dir: &Path, tile: &str, f: F)
    where
        F: Fn(usize, usize) -> i16,
    {
        fs::create_dir_all(dir).unwrap();
        let mut raw = Vec::with_capacity(SRTM3_BYTES);
        for r in 0..SRTM3_SIDE {
            for c in 0..SRTM3_SIDE {
                raw.extend_from_slice(&f(r, c).to_be_bytes());
            }
        }
        let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
        enc.write_all(&raw).unwrap();
        let gz = enc.finish().unwrap();
        fs::write(dir.join(format!("{tile}.hgt.gz")), gz).unwrap();
    }

    #[test]
    fn ph4_t01_srtm_dem_profile_los_and_hillshade_png() {
        let dir = std::env::temp_dir().join(format!("sig_dem_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        // Synthetic N39E032 tile: gentle West->East slope from 500m to 1100m + narrow ridge at lon=32.5
        write_synthetic_srtm3_gz(&dir, "N39E032", |_r, c| {
            let base = 500.0 + (c as f64 / 1200.0) * 600.0;
            let dist_mid = (c as f64 - 600.0).abs();
            let ridge = if dist_mid < 60.0 {
                450.0 * (1.0 - dist_mid / 60.0)
            } else {
                0.0
            };
            (base + ridge).round() as i16
        });

        let eng = DemEngine::new(vec![dir.clone()]);
        let st = eng.status();
        assert!(st.installed);
        assert_eq!(st.tile_count, 1);

        let pt_west = eng.point_info(39.5, 32.1).expect("point_info west");
        let pt_east = eng.point_info(39.5, 32.9).expect("point_info east");
        assert!((555.0..=565.0).contains(&pt_west.elevation_m), "got {}", pt_west.elevation_m);
        assert!((1035.0..=1045.0).contains(&pt_east.elevation_m), "got {}", pt_east.elevation_m);

        // Route profile across the valley + central ridge
        let prof = eng
            .sample_profile(&[(39.5, 32.1), (39.5, 32.9)], 41)
            .expect("profile");
        assert!(prof.total_dist_km > 65.0 && prof.total_dist_km < 75.0);
        assert!(prof.total_climb_m > 750.0, "climb was {}", prof.total_climb_m);
        assert!(prof.total_descent_m > 250.0, "descent was {}", prof.total_descent_m);
        assert!(prof.max_grade_pct > 2.0);

        // Radio LoS across central 450m ridge must report blocked unless antennas clear it
        let los = eng
            .check_los(39.5, 32.1, 3.0, 39.5, 32.9, 3.0, 433.0, 41)
            .expect("los");
        assert!(!los.clear, "Ridge at midpoint must block 3m antenna LoS");
        assert!(los.max_obstruction_m > 100.0);

        // Render hillshade + iso-contour tile covering (39.5, 32.5) at zoom 10
        let n = 1024.0f64;
        let tx = (((32.5 + 180.0) / 360.0) * n).floor() as u32;
        let lat_r = 39.5f64.to_radians();
        let ty = ((1.0 - (lat_r.tan() + 1.0 / lat_r.cos()).ln() / std::f64::consts::PI) / 2.0 * n).floor() as u32;
        let png = eng.render_hillshade_tile(10, tx, ty).expect("png tile");
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(png.len() > 200);

        // Test SRTM1 (3601x3601) -> SRTM3 (1201x1201) downsampler
        let mut s1 = Vec::with_capacity(SRTM1_BYTES);
        for r in 0..SRTM1_SIDE {
            for c in 0..SRTM1_SIDE {
                s1.extend_from_slice(&(((r + c) % 1000) as i16).to_be_bytes());
            }
        }
        let s3_gz = downsample_srtm1_to_srtm3_gz(&s1).unwrap();
        let mut dec = GzDecoder::new(&s3_gz[..]);
        let mut s3_raw = Vec::new();
        dec.read_to_end(&mut s3_raw).unwrap();
        assert_eq!(s3_raw.len(), SRTM3_BYTES);

        let _ = fs::remove_dir_all(&dir);
    }
}
