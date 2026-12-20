#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

use std::{
    collections::HashMap,
    env, fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex as StdMutex, OnceLock, RwLock},
};
use pmtiles::{AsyncPmTilesReader, FileBackend, MokaCache, TileCoord};
use tao::{
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    window::WindowBuilder,
};
use wry::{
    http::{
        header::{ACCESS_CONTROL_ALLOW_ORIGIN, CONTENT_TYPE},
        Request, Response,
    },
    WebViewBuilder,
};
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
use tao::platform::unix::WindowExtUnix;
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
use wry::WebViewBuilderExtUnix;

#[path = "../../siginak-app/src/router_graph.rs"]
mod router_graph;
#[path = "../../siginak-app/src/dem.rs"]
mod dem;
use dem::DemEngine;
use router_graph::RoadGraph;

type Reader = AsyncPmTilesReader<FileBackend, MokaCache>;

struct AppState {
    web_root: Option<PathBuf>,
    vector: Option<Arc<Reader>>,
    satellite: Option<Arc<Reader>>,
    world: Option<Arc<Reader>>,
    emea: Option<Arc<Reader>>,
    dem: Arc<DemEngine>,
    road_graph: RwLock<Option<Arc<RoadGraph>>>,
    road_load_lock: StdMutex<()>,
}

const EMBEDDED_GEONAMES_PY: &str = include_str!("../../siginak-app/scripts/geonames_builder.py");

fn tile_intersects_bbox(z: u8, x: u32, y: u32, lon_w: f64, lat_s: f64, lon_e: f64, lat_n: f64) -> bool {
    let n = (1u64 << z.min(24)) as f64;
    let tw = (x as f64) / n * 360.0 - 180.0;
    let te = ((x + 1) as f64) / n * 360.0 - 180.0;
    let to_lat = |fy: f64| -> f64 {
        let k = std::f64::consts::PI - 2.0 * std::f64::consts::PI * fy;
        (0.5 * (k.exp() - (-k).exp())).atan().to_degrees()
    };
    let tn = to_lat((y as f64) / n);
    let ts = to_lat(((y + 1) as f64) / n);
    !(te < lon_w || tw > lon_e || tn < lat_s || ts > lat_n)
}

async fn read_pm_vector_tile(reader: &Option<Arc<Reader>>, z: u8, x: u32, y: u32) -> Option<Result<Vec<u8>, u16>> {
    let rd = reader.as_ref()?;
    let Ok(coord) = TileCoord::new(z, x, y) else {
        return Some(Err(400));
    };
    match rd.get_tile_decompressed(coord).await {
        Ok(Some(bytes)) => Some(Ok(bytes.to_vec())),
        Ok(None) => Some(Err(204)),
        Err(_) => Some(Err(404)),
    }
}

fn pbf_resp(res: Option<Result<Vec<u8>, u16>>) -> Response<Vec<u8>> {
    match res {
        Some(Ok(bytes)) => resp_bytes(200, "application/x-protobuf", bytes),
        Some(Err(code)) => resp_bytes(code, "application/x-protobuf", Vec::new()),
        None => resp_bytes(404, "text/plain", Vec::new()),
    }
}

fn find_geonames_db(web_root: &Option<PathBuf>) -> Option<PathBuf> {
    let wr = web_root.as_ref()?;
    let p = wr.join("data/geonames_global.sqlite");
    let ok = fs::metadata(&p).map(|m| m.is_file() && m.len() > 8192).unwrap_or(false);
    if ok { Some(p) } else { None }
}

fn find_portable_python(web_root: &Option<PathBuf>) -> Vec<String> {
    let mut bins = Vec::new();
    if let Some(wr) = web_root {
        for anc in wr.ancestors().take(4) {
            for rel in [
                "06_TASINABILIR_YAZILIMLAR/Python/python.exe",
                "06_TASINABILIR_YAZILIMLAR/Python/bin/python3",
                "06_TASINABILIR_YAZILIMLAR/Python/bin/python",
            ] {
                let p = anc.join(rel);
                if p.is_file() {
                    bins.push(p.to_string_lossy().into_owned());
                }
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        bins.push("python.exe".into());
        bins.push("python".into());
    }
    #[cfg(not(target_os = "windows"))]
    {
        bins.push("python3".into());
        bins.push("python".into());
    }
    bins
}

fn find_or_stage_geonames_script(web_root: &Option<PathBuf>) -> Option<PathBuf> {
    if let Some(wr) = web_root {
        for anc in wr.ancestors().take(4) {
            let candidate = anc.join("04_YAPAY_ZEKA_USB/BioMed_ONNX/geonames_builder.py");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let staged = env::temp_dir().join("siginak_acil_harita_geonames.py");
    let _ = fs::write(&staged, EMBEDDED_GEONAMES_PY);
    if staged.is_file() { Some(staged) } else { None }
}

fn exec_geonames_query(web_root: Option<PathBuf>, search: Option<String>, country: String) -> Option<Vec<u8>> {
    let db = find_geonames_db(&web_root)?;
    let script = find_or_stage_geonames_script(&web_root)?;
    for py in find_portable_python(&web_root) {
        let mut cmd = std::process::Command::new(&py);
        cmd.env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONUTF8", "1")
            .arg(&script)
            .arg("--db")
            .arg(&db);
        if let Some(ref q) = search {
            cmd.arg("--search").arg(q);
            if !country.trim().is_empty() {
                cmd.arg("--country").arg(country.trim());
            }
        }
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        if let Ok(out) = cmd.output() {
            if out.status.success() && !out.stdout.is_empty() {
                return Some(out.stdout);
            }
        }
    }
    None
}

fn find_web_root() -> Option<PathBuf> {
    if let Ok(arg) = env::var("ACIL_HARITA_ROOT") {
        let p = PathBuf::from(arg);
        if p.join("ACIL_HARITA_TR.html").is_file() || p.join("data").is_dir() {
            return Some(p);
        }
    }
    if let Ok(exe) = env::current_exe() {
        for ancestor in exe.ancestors() {
            let direct = ancestor.join("ACIL_HARITA_TR.html");
            if direct.is_file() {
                return Some(ancestor.to_path_buf());
            }
            let usb_sub = ancestor.join("02_HARITALAR_VE_POI/Web_Harita");
            if usb_sub.join("ACIL_HARITA_TR.html").is_file() || usb_sub.join("data").is_dir() {
                return Some(usb_sub);
            }
        }
    }
    if let Ok(cwd) = env::current_dir() {
        let usb_cwd = cwd.join("02_HARITALAR_VE_POI/Web_Harita");
        if usb_cwd.join("ACIL_HARITA_TR.html").is_file() || usb_cwd.join("data").is_dir() {
            return Some(usb_cwd);
        }
        if cwd.join("ACIL_HARITA_TR.html").is_file() {
            return Some(cwd);
        }
    }
    None
}

fn mime_for(path: &str) -> &'static str {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".html") { "text/html; charset=utf-8" }
    else if lower.ends_with(".js") { "application/javascript; charset=utf-8" }
    else if lower.ends_with(".css") { "text/css; charset=utf-8" }
    else if lower.ends_with(".json") { "application/json; charset=utf-8" }
    else if lower.ends_with(".svg") { "image/svg+xml" }
    else if lower.ends_with(".png") { "image/png" }
    else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") { "image/jpeg" }
    else if lower.ends_with(".webp") { "image/webp" }
    else if lower.ends_with(".pbf") { "application/x-protobuf" }
    else if lower.ends_with(".woff2") { "font/woff2" }
    else { "application/octet-stream" }
}

fn resp_bytes(status: u16, mime: &str, body: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(CONTENT_TYPE, mime)
        .header(ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(body)
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

fn parse_query_params(q: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for kv in q.split('&') {
        if let Some((k, v)) = kv.split_once('=') {
            out.insert(percent_decode(k), percent_decode(v));
        }
    }
    out
}

fn sanitize_map_rel(raw: &str) -> Option<PathBuf> {
    let mut rel = PathBuf::new();
    for comp in Path::new(&raw.replace('\\', "/")).components() {
        match comp {
            Component::Normal(s) => {
                if s.to_string_lossy().contains(':') {
                    return None;
                }
                rel.push(s);
            }
            Component::CurDir => {}
            _ => return None,
        }
    }
    if rel.as_os_str().is_empty() { None } else { Some(rel) }
}

fn parse_zxy(tail: &str) -> Option<(u8, u32, u32)> {
    let clean = tail.split('.').next()?;
    let mut parts = clean.split('/');
    let z: u8 = parts.next()?.parse().ok()?;
    let x: u32 = parts.next()?.parse().ok()?;
    let y: u32 = parts.next()?.parse().ok()?;
    Some((z, x, y))
}

async fn handle_request(state: Arc<AppState>, req: Request<Vec<u8>>) -> Response<Vec<u8>> {
    let raw_path = req.uri().path();
    let decoded = percent_decode(raw_path);
    let rel = decoded.trim_start_matches('/');
    let rel = if rel.is_empty() { "ACIL_HARITA_TR.html" } else { rel };
    if env::var_os("ACIL_HARITA_DEBUG").is_some() {
        eprintln!("[DBG] uri={} -> rel={} web_root={:?}", req.uri(), rel, state.web_root);
    }

    // Handle direct PMTiles vector tiles: map://localhost/pm/vector/{z}/{x}/{y}.pbf
    if let Some(tail) = rel.strip_prefix("pm/vector/") {
        if let Some((z, x, y)) = parse_zxy(tail) {
            return pbf_resp(read_pm_vector_tile(&state.vector, z, x, y).await);
        }
        return resp_bytes(404, "text/plain", Vec::new());
    }

    if let Some(tail) = rel.strip_prefix("pm/world/") {
        if let Some((z, x, y)) = parse_zxy(tail) {
            return pbf_resp(read_pm_vector_tile(&state.world, z, x, y).await);
        }
        return resp_bytes(404, "text/plain", Vec::new());
    }

    if let Some(tail) = rel.strip_prefix("pm/emea/") {
        if let Some((z, x, y)) = parse_zxy(tail) {
            return pbf_resp(read_pm_vector_tile(&state.emea, z, x, y).await);
        }
        return resp_bytes(404, "text/plain", Vec::new());
    }

    if let Some(tail) = rel.strip_prefix("pm/composite/") {
        if let Some((z, x, y)) = parse_zxy(tail) {
            if tile_intersects_bbox(z, x, y, 25.4, 35.5, 45.2, 42.4) {
                if let Some(Ok(bytes)) = read_pm_vector_tile(&state.vector, z, x, y).await {
                    return resp_bytes(200, "application/x-protobuf", bytes);
                }
            }
            if tile_intersects_bbox(z, x, y, -26.0, 12.0, 65.0, 72.5) && z <= 14 {
                if let Some(Ok(bytes)) = read_pm_vector_tile(&state.emea, z, x, y).await {
                    return resp_bytes(200, "application/x-protobuf", bytes);
                }
            }
            if z <= 8 {
                if let Some(Ok(bytes)) = read_pm_vector_tile(&state.world, z, x, y).await {
                    return resp_bytes(200, "application/x-protobuf", bytes);
                }
            }
            return resp_bytes(204, "application/x-protobuf", Vec::new());
        }
        return resp_bytes(404, "text/plain", Vec::new());
    }

    // Handle direct PMTiles satellite tiles: map://localhost/pm/satellite/{z}/{x}/{y}.jpg
    if let Some(tail) = rel.strip_prefix("pm/satellite/") {
        if let (Some(reader), Some((z, x, y))) = (&state.satellite, parse_zxy(tail)) {
            if env::var_os("ACIL_HARITA_DEBUG").is_some() {
                eprintln!("[DBG] sat z={z} x={x} y={y}");
            }
            if let Ok(coord) = TileCoord::new(z, x, y) {
                match reader.get_tile(coord).await {
                    Ok(Some(bytes)) => return resp_bytes(200, "image/jpeg", bytes.to_vec()),
                    Ok(None) => return resp_bytes(404, "text/plain", Vec::new()),
                    Err(_) => return resp_bytes(404, "text/plain", Vec::new()),
                }
            }
        }
        return resp_bytes(404, "text/plain", Vec::new());
    }

    if rel == "pm/status.json" {
        let has_rg = state
            .web_root
            .as_ref()
            .map(|r| r.join("data/turkey_routes.bin").is_file())
            .unwrap_or(false);
        let has_dem = state.dem.status().installed;
        let has_gn = find_geonames_db(&state.web_root).is_some();
        let json = format!(
            r#"{{"native":true,"vector":{},"satellite":{},"world":{},"emea":{},"route":{},"dem":{},"geonames":{}}}"#,
            state.vector.is_some(),
            state.satellite.is_some(),
            state.world.is_some(),
            state.emea.is_some(),
            has_rg,
            has_dem,
            has_gn
        );
        return resp_bytes(200, "application/json", json.into_bytes());
    }

    if rel == "pm/places/status" {
        if find_geonames_db(&state.web_root).is_none() {
            return resp_bytes(200, "application/json", br#"{"ok":false,"installed":false,"total_places":0}"#.to_vec());
        }
        let wr = state.web_root.clone();
        if let Ok(Some(bytes)) = tokio::task::spawn_blocking(move || exec_geonames_query(wr, None, String::new())).await {
            return resp_bytes(200, "application/json", bytes);
        }
        return resp_bytes(503, "application/json", br#"{"ok":false,"installed":false,"total_places":0}"#.to_vec());
    }

    if rel == "pm/places/search" {
        let params = parse_query_params(req.uri().query().unwrap_or(""));
        let q = params.get("q").cloned().unwrap_or_default();
        let country = params.get("country").cloned().unwrap_or_default();
        if find_geonames_db(&state.web_root).is_none() {
            return resp_bytes(200, "application/json", br#"{"ok":false,"installed":false,"results":[]}"#.to_vec());
        }
        if q.trim().is_empty() {
            return resp_bytes(200, "application/json", br#"{"ok":true,"results":[],"elapsed_ms":0.0}"#.to_vec());
        }
        let wr = state.web_root.clone();
        if let Ok(Some(bytes)) = tokio::task::spawn_blocking(move || exec_geonames_query(wr, Some(q), country)).await {
            return resp_bytes(200, "application/json", bytes);
        }
        return resp_bytes(503, "application/json", br#"{"ok":false,"results":[]}"#.to_vec());
    }

    if let Some(tail) = rel.strip_prefix("pm/dem/hillshade/") {
        if let Some((z, x, y)) = parse_zxy(tail) {
            let dem_arc = state.dem.clone();
            if let Ok(Some(png)) = tokio::task::spawn_blocking(move || dem_arc.render_hillshade_tile(z, x, y)).await {
                return resp_bytes(200, "image/png", png);
            }
        }
        return resp_bytes(204, "text/plain", Vec::new());
    }

    if rel == "pm/dem/status" {
        let dem_arc = state.dem.clone();
        let js = tokio::task::spawn_blocking(move || dem_arc.status().to_json())
            .await
            .unwrap_or_else(|_| r#"{"installed":false,"tile_count":0,"total_bytes":0,"total_mb":0.0,"sample_tiles":[]}"#.into());
        return resp_bytes(200, "application/json", js.into_bytes());
    }

    if rel == "pm/dem/point" {
        let params = parse_query_params(req.uri().query().unwrap_or(""));
        let la = params.get("lat").and_then(|s| s.parse::<f64>().ok());
        let lo = params.get("lon").and_then(|s| s.parse::<f64>().ok());
        let (Some(lat), Some(lon)) = (la, lo) else {
            return resp_bytes(400, "application/json", br#"{"error":"bad coords"}"#.to_vec());
        };
        let dem_arc = state.dem.clone();
        return match tokio::task::spawn_blocking(move || dem_arc.point_info(lat, lon)).await {
            Ok(Some(info)) => resp_bytes(200, "application/json", info.to_json().into_bytes()),
            _ => resp_bytes(404, "application/json", br#"{"error":"no dem tile"}"#.to_vec()),
        };
    }

    if rel == "pm/dem/los" {
        let params = parse_query_params(req.uri().query().unwrap_or(""));
        let p = |k: &str| params.get(k).and_then(|s| s.parse::<f64>().ok());
        let (Some(la1), Some(lo1), Some(la2), Some(lo2)) = (p("lat1"), p("lon1"), p("lat2"), p("lon2")) else {
            return resp_bytes(400, "application/json", br#"{"error":"bad coords"}"#.to_vec());
        };
        let h1 = params.get("h1").and_then(|s| s.parse::<f32>().ok()).unwrap_or(3.0);
        let h2 = params.get("h2").and_then(|s| s.parse::<f32>().ok()).unwrap_or(3.0);
        let freq = params.get("freq_mhz").and_then(|s| s.parse::<f64>().ok()).unwrap_or(433.0);
        let dem_arc = state.dem.clone();
        return match tokio::task::spawn_blocking(move || dem_arc.check_los(la1, lo1, h1, la2, lo2, h2, freq, 72)).await {
            Ok(Some(res)) => resp_bytes(200, "application/json", res.to_json().into_bytes()),
            _ => resp_bytes(404, "application/json", br#"{"error":"no dem tile"}"#.to_vec()),
        };
    }

    if rel == "pm/dem/profile" {
        let params = parse_query_params(req.uri().query().unwrap_or(""));
        let mut pts: Vec<(f64, f64)> = Vec::new();
        let parse_ll = |s: &str| -> Option<(f64, f64)> {
            let mut it = s.split(',');
            Some((it.next()?.trim().parse().ok()?, it.next()?.trim().parse().ok()?))
        };
        if let (Some(f), Some(t)) = (params.get("from").and_then(|s| parse_ll(s)), params.get("to").and_then(|s| parse_ll(s))) {
            pts.push(f);
            pts.push(t);
        } else {
            let body_str = String::from_utf8_lossy(req.body());
            let mut nums = Vec::new();
            let mut cur = String::new();
            for ch in body_str.chars() {
                if ch.is_ascii_digit() || ch == '-' || ch == '.' {
                    cur.push(ch);
                } else if !cur.is_empty() {
                    if let Ok(v) = cur.parse::<f64>() {
                        nums.push(v);
                    }
                    cur.clear();
                }
            }
            if !cur.is_empty() {
                if let Ok(v) = cur.parse::<f64>() {
                    nums.push(v);
                }
            }
            for pair in nums.chunks_exact(2).take(512) {
                if pair[0].is_finite() && pair[1].is_finite() {
                    pts.push((pair[0], pair[1]));
                }
            }
        }
        if pts.len() < 2 {
            return resp_bytes(400, "application/json", br#"{"error":"need >= 2 points"}"#.to_vec());
        }
        let n = params.get("samples").and_then(|s| s.parse::<usize>().ok()).unwrap_or(64);
        let dem_arc = state.dem.clone();
        return match tokio::task::spawn_blocking(move || dem_arc.sample_profile(&pts, n)).await {
            Ok(Some(prof)) => resp_bytes(200, "application/json", prof.to_json().into_bytes()),
            _ => resp_bytes(404, "application/json", br#"{"error":"no dem tile"}"#.to_vec()),
        };
    }

    if rel == "pm/route" || rel == "pm/isochrone" {
        let params = parse_query_params(req.uri().query().unwrap_or(""));
        let rg = match load_road_graph_native(&state).await {
            Ok(g) => g,
            Err(code) => return resp_bytes(code, "application/json", br#"{"error":"route load failed"}"#.to_vec()),
        };
        let avoid_list = parse_avoid_native(params.get("avoid").map(|s| s.as_str()));
        let drive = params.get("mode").map(|m| m == "drive").unwrap_or(false);

        if rel == "pm/isochrone" {
            let (Some(la), Some(lo)) = (
                params.get("lat").and_then(|s| s.parse::<f64>().ok()),
                params.get("lon").and_then(|s| s.parse::<f64>().ok()),
            ) else {
                return resp_bytes(400, "application/json", br#"{"error":"bad coords"}"#.to_vec());
            };
            let mins: Vec<u32> = params
                .get("mins")
                .map(|s| s.as_str())
                .unwrap_or("15,30,60")
                .split(',')
                .filter_map(|s| s.trim().parse::<u32>().ok())
                .take(5)
                .collect();
            return match tokio::task::spawn_blocking(move || rg.compute_isochrones_geojson(la, lo, drive, &mins, &avoid_list)).await {
                Ok(Some(gj)) => resp_bytes(200, "application/geo+json", gj.into_bytes()),
                _ => resp_bytes(404, "application/json", br#"{"error":"not found"}"#.to_vec()),
            };
        }

        let parse_ll = |s: &str| -> Option<(f64, f64)> {
            let mut it = s.split(',');
            Some((it.next()?.trim().parse().ok()?, it.next()?.trim().parse().ok()?))
        };
        let (Some((la1, lo1)), Some((la2, lo2))) = (
            params.get("from").and_then(|s| parse_ll(s)),
            params.get("to").and_then(|s| parse_ll(s)),
        ) else {
            return resp_bytes(400, "application/json", br#"{"error":"bad coords"}"#.to_vec());
        };
        let dem_arc = state.dem.clone();
        return match tokio::task::spawn_blocking(move || {
            rg.route_with_avoid(la1, lo1, la2, lo2, drive, &avoid_list).map(|(coords, dist_km)| {
                let pts: Vec<(f64, f64)> = coords.iter().map(|c| (c[1], c[0])).collect();
                let elev_json = dem_arc
                    .sample_profile(&pts, 48)
                    .map(|p| p.to_json())
                    .unwrap_or_else(|| "null".into());
                (coords, dist_km, elev_json)
            })
        }).await {
            Ok(Some((coords, dist_km, elev_json))) => {
                let walk_min = ((dist_km / 4.2) * 60.0).round() as u32;
                let drive_min = ((dist_km / 38.0) * 60.0).round().max(1.0) as u32;
                let pts_s = coords
                    .iter()
                    .map(|c| format!("[{:.6},{:.6}]", c[0], c[1]))
                    .collect::<Vec<_>>()
                    .join(",");
                let body = format!(
                    r#"{{"coords":[{}],"distance_km":{:.2},"walk_min":{},"drive_min":{},"elevation":{}}}"#,
                    pts_s, dist_km, walk_min, drive_min, elev_json
                );
                resp_bytes(200, "application/json", body.into_bytes())
            }
            _ => resp_bytes(404, "application/json", br#"{"error":"not found"}"#.to_vec()),
        };
    }

static EMBEDDED_HARITA_HTML: &[u8] = include_bytes!("../assets/ACIL_HARITA_TR.html");
static EMBEDDED_HARITA_TAR_GZ: &[u8] = include_bytes!("../assets/web_harita_core.tar.gz");

fn embedded_core_map() -> &'static HashMap<String, Vec<u8>> {
    static MAP: OnceLock<HashMap<String, Vec<u8>>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut out = HashMap::new();
        let gz = flate2::read::GzDecoder::new(EMBEDDED_HARITA_TAR_GZ);
        let mut ar = tar::Archive::new(gz);
        if let Ok(entries) = ar.entries() {
            for ent in entries.flatten() {
                if let (Ok(path), true) = (ent.path(), ent.header().entry_type().is_file()) {
                    let key = path
                        .to_string_lossy()
                        .trim_start_matches("./")
                        .replace('\\', "/");
                    let mut buf = Vec::new();
                    let mut ent = ent;
                    if ent.read_to_end(&mut buf).is_ok() {
                        out.insert(key, buf);
                    }
                }
            }
        }
        out
    })
}

    // Static file serve safely under web_root, with embedded atlas/POI/relief fallback
    if rel == "ACIL_HARITA_TR.html" {
        if let Some(ref wr) = state.web_root {
            if let Ok(raw) = tokio::fs::read_to_string(wr.join("ACIL_HARITA_TR.html")).await {
                if raw.contains("\"use strict\";") && raw.contains("document.getElementById(") {
                    return resp_bytes(200, "text/html; charset=utf-8", raw.into_bytes());
                }
            }
        }
        return resp_bytes(200, "text/html; charset=utf-8", EMBEDDED_HARITA_HTML.to_vec());
    }
    if let (Some(ref wr), Some(rel_pb)) = (&state.web_root, sanitize_map_rel(rel)) {
        let candidate = wr.join(&rel_pb);
        if let (Ok(canon_root), Ok(canon_file)) = (fs::canonicalize(wr), fs::canonicalize(&candidate)) {
            if canon_file.starts_with(&canon_root) && canon_file.is_file() {
                if let Ok(data) = tokio::fs::read(&canon_file).await {
                    return resp_bytes(200, mime_for(rel), data);
                }
            }
        }
    }
    if let Some(bytes) = embedded_core_map().get(rel) {
        return resp_bytes(200, mime_for(rel), bytes.clone());
    }
    resp_bytes(404, "text/plain; charset=utf-8", b"Not Found".to_vec())
}

fn percent_decode(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(a), Some(b)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((a << 4) | b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

async fn load_road_graph_native(state: &Arc<AppState>) -> Result<Arc<RoadGraph>, u16> {
    if let Some(g) = state.road_graph.read().ok().and_then(|g| g.clone()) {
        return Ok(g);
    }
    let st_c = state.clone();
    tokio::task::spawn_blocking(move || -> Result<Arc<RoadGraph>, u16> {
        let _g = st_c.road_load_lock.lock().map_err(|_| 500u16)?;
        if let Some(again) = st_c.road_graph.read().ok().and_then(|g| g.clone()) {
            return Ok(again);
        }
        let wr = st_c.web_root.as_ref().ok_or(503u16)?;
        let bin = wr.join("data/turkey_routes.bin");
        if !bin.is_file() {
            return Err(503);
        }
        let loaded = RoadGraph::load(&bin).map_err(|_| 500u16)?;
        let arc = Arc::new(loaded);
        if let Ok(mut w) = st_c.road_graph.write() {
            *w = Some(arc.clone());
        }
        Ok(arc)
    })
    .await
    .map_err(|_| 500u16)?
}

fn parse_avoid_native(raw: Option<&str>) -> Vec<(f64, f64, f64)> {
    let mut avoid_list = Vec::new();
    let Some(av) = raw else { return avoid_list };
    for item in av.split(';').take(24) {
        let mut it = item.split(',');
        if let (Some(la), Some(lo)) = (
            it.next().and_then(|s| s.trim().parse::<f64>().ok()),
            it.next().and_then(|s| s.trim().parse::<f64>().ok()),
        ) {
            let rad = it.next().and_then(|s| s.trim().parse::<f64>().ok()).unwrap_or(120.0);
            if la.is_finite() && lo.is_finite() && rad.is_finite() {
                avoid_list.push((la, lo, rad));
            }
        }
    }
    avoid_list
}

async fn open_pmtiles(path: &Path) -> Option<Arc<Reader>> {
    if !path.is_file() {
        return None;
    }
    let backend = FileBackend::try_from(path).await.ok()?;
    let cache = MokaCache::new(4096);
    let reader = AsyncPmTilesReader::try_from_source_and_cache(backend, cache).await.map_err(|e| eprintln!("PM ERR {}: {:?}", path.display(), e)).ok()?;
    Some(Arc::new(reader))
}

fn append_map_boot_log(msg: &str) {
    let base_dir = env::var_os("LOCALAPPDATA")
        .or_else(|| env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(env::temp_dir)
        .join("SIGINAK_PORTAL");
    let _ = fs::create_dir_all(&base_dir);
    let log_path = base_dir.join("acil_harita_boot.log");
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(meta) = fs::metadata(&log_path) {
        if meta.len() > 262_144 {
            let _ = fs::write(&log_path, b"");
        }
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&log_path) {
        let _ = writeln!(f, "[{ts}] {msg}");
    }
}

#[cfg(target_os = "windows")]
mod win_ui {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(hwnd: *mut core::ffi::c_void, text: *const u16, caption: *const u16, utype: u32) -> i32;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut core::ffi::c_void,
            op: *const u16,
            file: *const u16,
            params: *const u16,
            dir: *const u16,
            show: i32,
        ) -> isize;
    }

    pub const MB_OK: u32 = 0x0000_0000;
    pub const MB_ICONERROR: u32 = 0x0000_0010;
    pub const MB_ICONWARNING: u32 = 0x0000_0030;

    fn to_wide(s: &str) -> Vec<u16> {
        let mut v: Vec<u16> = OsStr::new(s).encode_wide().collect();
        v.push(0);
        v
    }

    pub fn msg_box(title: &str, body: &str, flags: u32) {
        let t = to_wide(title);
        let b = to_wide(body);
        unsafe {
            MessageBoxW(core::ptr::null_mut(), b.as_ptr(), t.as_ptr(), flags);
        }
    }

    pub fn open_browser(url: &str) {
        let op = to_wide("open");
        let u = to_wide(url);
        let r = unsafe { ShellExecuteW(core::ptr::null_mut(), op.as_ptr(), u.as_ptr(), core::ptr::null(), core::ptr::null(), 1) };
        if r <= 32 {
            if std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn().is_err() {
                let _ = std::process::Command::new("explorer.exe").arg(url).spawn();
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn install_windows_crash_hook() {
    std::panic::set_hook(Box::new(|info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "bilinmeyen konum".into());
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "Beklenmeyen hata".into()
        };
        let msg = format!("PANIC at {loc}: {payload}");
        append_map_boot_log(&msg);
        win_ui::msg_box(
            "Acil Harita — Başlatma Hatası",
            &format!("Acil Harita beklenmeyen bir hatayla karşılaştı:\n\n{payload}\n({loc})"),
            win_ui::MB_OK | win_ui::MB_ICONERROR,
        );
    }));
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn map_http_path_to_custom_uri(raw_target: &str) -> String {
    let (path, query) = match raw_target.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (raw_target, None),
    };
    let rewritten = match path {
        "/" | "" | "/harita" | "/harita/" => "/ACIL_HARITA_TR.html".to_string(),
        p if p.starts_with("/api/dem/") => format!("/pm/dem/{}", &p["/api/dem/".len()..]),
        "/api/isochrone" => "/pm/isochrone".to_string(),
        "/api/route" => "/pm/route".to_string(),
        p if p.starts_with("/api/map/places/") => format!("/pm/places/{}", &p["/api/map/places/".len()..]),
        p => p.to_string(),
    };
    match query {
        Some(q) => format!("map://localhost{rewritten}?{q}"),
        None => format!("map://localhost{rewritten}"),
    }
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn spawn_http_fallback_server(state: Arc<AppState>, rt: Arc<tokio::runtime::Runtime>) -> Result<u16, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    std::thread::spawn(move || {
        for stream_res in listener.incoming() {
            let Ok(mut stream) = stream_res else { break };
            let st = state.clone();
            let rt_c = rt.clone();
            std::thread::spawn(move || {
                let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
                let mut reader = BufReader::new(&stream);
                let mut first_line = String::new();
                if reader.read_line(&mut first_line).is_err() || first_line.is_empty() {
                    return;
                }
                loop {
                    let mut h = String::new();
                    if reader.read_line(&mut h).is_err() || h == "\r\n" || h == "\n" || h.is_empty() {
                        break;
                    }
                }
                let mut parts = first_line.split_whitespace();
                let method = parts.next().unwrap_or("GET");
                let target = parts.next().unwrap_or("/");
                if method != "GET" && method != "HEAD" {
                    let _ = stream.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    return;
                }
                let uri = map_http_path_to_custom_uri(target);
                let Ok(req) = Request::builder().uri(&uri).body(Vec::new()) else {
                    let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    return;
                };
                let resp = rt_c.block_on(handle_request(st, req));
                let status = resp.status().as_u16();
                let reason = resp.status().canonical_reason().unwrap_or("OK");
                let mime = resp
                    .headers()
                    .get(CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("application/octet-stream");
                let body = resp.body();
                let hdr = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: {mime}\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(hdr.as_bytes());
                if method != "HEAD" {
                    let _ = stream.write_all(body);
                }
            });
        }
    });
    Ok(port)
}

fn open_system_browser(url: &str) {
    #[cfg(target_os = "windows")]
    {
        win_ui::open_browser(url);
    }
    #[cfg(target_os = "macos")]
    {
        use std::process::Stdio;
        let _ = std::process::Command::new("open")
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use std::process::Stdio;
        for bin in ["xdg-open", "sensible-browser", "x-www-browser", "firefox", "chromium", "google-chrome"] {
            if std::process::Command::new(bin)
                .arg(url)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .is_ok()
            {
                break;
            }
        }
    }
}

fn main() -> wry::Result<()> {
    #[cfg(target_os = "windows")]
    install_windows_crash_hook();
    let web_mode = env::args().any(|a| a == "--web" || a == "--browser")
        || env::var_os("ACIL_HARITA_WEB_MODE").is_some();
    append_map_boot_log(&format!("acil-harita boot start (web_mode={web_mode})"));

    let rt = Arc::new(
        match tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .build()
        {
            Ok(r) => r,
            Err(e) => {
                append_map_boot_log(&format!("tokio runtime error: {e}"));
                #[cfg(target_os = "windows")]
                win_ui::msg_box("Acil Harita — Hata", &format!("Çalışma zamanı başlatılamadı: {e}"), win_ui::MB_OK | win_ui::MB_ICONERROR);
                return Ok(());
            }
        },
    );

    let web_root = find_web_root();
    append_map_boot_log(&format!("web_root={web_root:?}"));
    let (vector, satellite, world, emea) = if let Some(ref wr) = web_root {
        let data_dir = wr.join("data");
        rt.block_on(async {
            let v = open_pmtiles(&data_dir.join("turkey_vector.pmtiles")).await;
            let s = open_pmtiles(&data_dir.join("turkey_satellite.pmtiles")).await;
            let w = open_pmtiles(&data_dir.join("world_cities_z0_z8.pmtiles")).await;
            let e = open_pmtiles(&data_dir.join("emea_street_z0_z14.pmtiles")).await;
            (v, s, w, e)
        })
    } else {
        (None, None, None, None)
    };

    let dem_roots = web_root
        .as_ref()
        .map(|wr| vec![wr.join("dem_srtm")])
        .unwrap_or_default();
    let state = Arc::new(AppState {
        web_root,
        vector,
        satellite,
        world,
        emea,
        dem: Arc::new(DemEngine::new(dem_roots)),
        road_graph: RwLock::new(None),
        road_load_lock: StdMutex::new(()),
    });

    let event_loop = EventLoop::new();
    if web_mode {
        match spawn_http_fallback_server(state.clone(), rt.clone()) {
            Ok(port) => {
                let url = format!("http://127.0.0.1:{port}/harita");
                append_map_boot_log(&format!("--web browser mode ready: {url}"));
                if env::var_os("SIGINAK_NO_BROWSER_SPAWN").is_none() {
                    open_system_browser(&url);
                }
                if let Ok(win) = WindowBuilder::new()
                    .with_title(&format!("Acil Harita — Web Tarayıcı Modu ({url}) — Çıkış için kapatın"))
                    .with_inner_size(tao::dpi::LogicalSize::new(560.0, 120.0))
                    .with_theme(Some(tao::window::Theme::Dark))
                    .build(&event_loop)
                {
                    let _keep_rt = rt.clone();
                    let _keep_st = state.clone();
                    event_loop.run(move |event, _, control_flow| {
                        *control_flow = ControlFlow::Wait;
                        if matches!(event, Event::WindowEvent { event: WindowEvent::CloseRequested, .. }) {
                            win.set_visible(false);
                            *control_flow = ControlFlow::Exit;
                        }
                    });
                }
                return Ok(());
            }
            Err(e) => {
                append_map_boot_log(&format!("--web HTTP server failed: {e}"));
            }
        }
    }
    let window = match WindowBuilder::new()
        .with_title("Türkiye Çevrimdışı Acil Durum Haritası (Sunucusuz)")
        .with_inner_size(tao::dpi::LogicalSize::new(1440.0, 900.0))
        .with_theme(Some(tao::window::Theme::Dark))
        .build(&event_loop)
    {
        Ok(w) => w,
        Err(e) => {
            append_map_boot_log(&format!("window error: {e}"));
            #[cfg(target_os = "windows")]
            {
                if let Ok(port) = spawn_http_fallback_server(state.clone(), rt.clone()) {
                    let url = format!("http://127.0.0.1:{port}/harita");
                    win_ui::open_browser(&url);
                    win_ui::msg_box(
                        "Acil Harita — Tarayıcı Modu",
                        &format!("Pencere açılamadı ({e}).\n\nHarita tarayıcınızda açıldı:\n{url}\n\nTarayıcıda haritayı kapatana kadar bu uyarıyı açık tutun."),
                        win_ui::MB_OK | win_ui::MB_ICONWARNING,
                    );
                } else {
                    win_ui::msg_box("Acil Harita — Hata", &format!("Pencere oluşturulamadı: {e}"), win_ui::MB_OK | win_ui::MB_ICONERROR);
                }
            }
            return Ok(());
        }
    };

    if env::var_os("ACIL_HARITA_DEBUG").is_some() {
        eprintln!("BOOT vector={} sat={}", state.vector.is_some(), state.satellite.is_some());
    }

    let build_map_wv = |base_dir: PathBuf| -> wry::Result<(wry::WebContext, wry::WebView)> {
        let _ = fs::create_dir_all(&base_dir);
        let mut web_ctx = wry::WebContext::new(Some(base_dir));
        let st_clone = state.clone();
        let rt_clone = rt.clone();
        let builder = WebViewBuilder::new_with_web_context(&mut web_ctx)
            .with_background_color((8, 14, 29, 255))
            .with_download_started_handler(|uri, dst| {
                let existing_name = dst
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && !s.contains(".."))
                    .map(|s| s.to_string());
                let fallback = uri
                    .split(['?', '#'])
                    .next()
                    .and_then(|s| s.rsplit('/').next())
                    .filter(|s| !s.is_empty() && !s.contains("..") && !uri.starts_with("blob:"))
                    .unwrap_or("siginak_saha_pinleri.gpx")
                    .to_string();
                let fname = existing_name.unwrap_or(fallback);
                if dst.as_os_str().is_empty() || dst.is_relative() {
                    let dl_dir = env::var_os("USERPROFILE")
                        .or_else(|| env::var_os("HOME"))
                        .map(|h| PathBuf::from(h).join("Downloads"))
                        .unwrap_or_else(env::temp_dir);
                    let _ = fs::create_dir_all(&dl_dir);
                    *dst = dl_dir.join(fname);
                } else if let Some(p) = dst.parent() {
                    let _ = fs::create_dir_all(p);
                }
                true
            })
            .with_asynchronous_custom_protocol("map".into(), move |_id, req, responder| {
                let st = st_clone.clone();
                rt_clone.spawn(async move {
                    let resp = handle_request(st, req).await;
                    responder.respond(resp);
                });
            })
            .with_url("map://localhost/ACIL_HARITA_TR.html");

        #[cfg(any(target_os = "windows", target_os = "macos"))]
        let wv = builder.build(&window)?;
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        let wv = {
            let vbox = window.default_vbox().expect("gtk vbox");
            builder.build_gtk(vbox)?
        };
        Ok((web_ctx, wv))
    };

    let primary_wv_dir = env::var_os("LOCALAPPDATA")
        .or_else(|| env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(env::temp_dir)
        .join("SIGINAK_PORTAL")
        .join("WebView_Map");

    #[cfg(target_os = "windows")]
    let _webview_hold: Option<(wry::WebContext, wry::WebView)> = match build_map_wv(primary_wv_dir) {
        Ok(res) => {
            append_map_boot_log("WebView2 map initialized cleanly");
            Some(res)
        }
        Err(first_err) => {
            append_map_boot_log(&format!("WebView2 map primary failed: {first_err}"));
            let s = format!("{first_err}");
            let missing = s.contains("0x80070002") || s.to_ascii_lowercase().contains("not found");
            let retry_res = if !missing {
                build_map_wv(env::temp_dir().join(format!("SIGINAK_MAP_WV2_{}", std::process::id())))
            } else {
                Err(first_err)
            };
            match retry_res {
                Ok(res) => Some(res),
                Err(e) => {
                    append_map_boot_log(&format!("WebView2 map unavailable, launching HTTP browser fallback: {e}"));
                    match spawn_http_fallback_server(state.clone(), rt.clone()) {
                        Ok(port) => {
                            let url = format!("http://127.0.0.1:{port}/harita");
                            win_ui::open_browser(&url);
                            window.set_inner_size(tao::dpi::LogicalSize::new(560.0, 140.0));
                            window.set_title(&format!("Acil Harita — Tarayıcı Modu ({url}) — Çıkış için kapatın"));
                            win_ui::msg_box(
                                "Acil Harita — Tarayıcı Modu",
                                &format!("Microsoft Edge WebView2 başlatılamadı ({e}).\n\nÇevrimdışı Türkiye Haritası tarayıcınızda açıldı:\n{url}\n\nİşiniz bitince arka plandaki bu küçük 'Acil Harita' penceresini kapatın."),
                                win_ui::MB_OK | win_ui::MB_ICONWARNING,
                            );
                        }
                        Err(se) => {
                            win_ui::msg_box(
                                "Acil Harita — Hata",
                                &format!("WebView2 başlatılamadı ({e}) ve yedek sunucu açılamadı ({se})."),
                                win_ui::MB_OK | win_ui::MB_ICONERROR,
                            );
                            return Ok(());
                        }
                    }
                    None
                }
            }
        }
    };
    #[cfg(not(target_os = "windows"))]
    let _webview_hold: Option<(wry::WebContext, wry::WebView)> = Some(build_map_wv(primary_wv_dir)?);

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        let _keep = &_webview_hold;
        if let Event::WindowEvent { event: WindowEvent::CloseRequested, .. } = event {
            *control_flow = ControlFlow::Exit;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{handle_request, parse_query_params, parse_zxy, sanitize_map_rel, AppState};
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex as StdMutex, RwLock};
    use wry::http::Request;

    #[test]
    fn sanitize_and_zxy_parsers_block_traversal() {
        assert_eq!(super::map_http_path_to_custom_uri("/harita"), "map://localhost/ACIL_HARITA_TR.html");
        assert_eq!(super::map_http_path_to_custom_uri("/api/dem/point?lat=39&lon=32"), "map://localhost/pm/dem/point?lat=39&lon=32");
        assert_eq!(super::map_http_path_to_custom_uri("/api/map/places/search?q=Van"), "map://localhost/pm/places/search?q=Van");
        assert_eq!(sanitize_map_rel("poi_data/ADANA.js"), Some(PathBuf::from("poi_data/ADANA.js")));
        assert_eq!(sanitize_map_rel("poi_data\\ADANA.js"), Some(PathBuf::from("poi_data/ADANA.js")));
        assert_eq!(sanitize_map_rel("../etc/passwd"), None);
        assert_eq!(sanitize_map_rel("/etc/passwd"), None);
        assert_eq!(sanitize_map_rel("C:\\Windows\\win.ini"), None);
        assert_eq!(sanitize_map_rel(""), None);

        assert_eq!(parse_zxy("12/2345/1567.mvt"), Some((12, 2345, 1567)));
        assert_eq!(parse_zxy("bad/1/2"), None);
        let q = parse_query_params("from=39.9%2C32.8&mode=walk");
        assert_eq!(q.get("from").map(|s| s.as_str()), Some("39.9,32.8"));
        assert_eq!(q.get("mode").map(|s| s.as_str()), Some("walk"));
    }

    #[test]
    fn handle_request_serves_embedded_map_and_status() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let st = Arc::new(AppState {
            web_root: None,
            vector: None,
            satellite: None,
            world: None,
            emea: None,
            dem: Arc::new(super::DemEngine::new(Vec::new())),
            road_graph: RwLock::new(None),
            road_load_lock: StdMutex::new(()),
        });
        rt.block_on(async move {
            let r_html = handle_request(st.clone(), Request::builder().uri("map://localhost/ACIL_HARITA_TR.html").body(Vec::new()).unwrap()).await;
            assert_eq!(r_html.status(), 200);
            assert!(String::from_utf8_lossy(r_html.body()).contains("ACIL_HARITA"));

            let r_status = handle_request(st.clone(), Request::builder().uri("map://localhost/pm/status.json").body(Vec::new()).unwrap()).await;
            assert_eq!(r_status.status(), 200);
            assert_eq!(
                String::from_utf8_lossy(r_status.body()),
                r#"{"native":true,"vector":false,"satellite":false,"world":false,"emea":false,"route":false,"dem":false,"geonames":false}"#
            );

            let r_poi = handle_request(st.clone(), Request::builder().uri("map://localhost/poi_data/provinces.js").body(Vec::new()).unwrap()).await;
            assert_eq!(r_poi.status(), 200);

            let r_route = handle_request(st.clone(), Request::builder().uri("map://localhost/pm/route?from=39.9,32.8&to=39.91,32.81").body(Vec::new()).unwrap()).await;
            assert_eq!(r_route.status(), 503);

            let r_trav = handle_request(st.clone(), Request::builder().uri("map://localhost/../../Cargo.toml").body(Vec::new()).unwrap()).await;
            assert_eq!(r_trav.status(), 404);
        });
    }

    #[test]
    fn ph4_t01_custom_protocol_dem_endpoints() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let dir = std::env::temp_dir().join(format!("acil_dem_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let side = 1201usize;
        let mut raw = Vec::with_capacity(side * side * 2);
        for _r in 0..side {
            for c in 0..side {
                let z = (300.0 + (c as f64 / 1200.0) * 500.0).round() as i16;
                raw.extend_from_slice(&z.to_be_bytes());
            }
        }
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::Write::write_all(&mut gz, &raw).unwrap();
        std::fs::write(dir.join("N39E032.hgt.gz"), gz.finish().unwrap()).unwrap();

        let st = Arc::new(AppState {
            web_root: None,
            vector: None,
            satellite: None,
            world: None,
            emea: None,
            dem: Arc::new(super::DemEngine::new(vec![dir.clone()])),
            road_graph: RwLock::new(None),
            road_load_lock: StdMutex::new(()),
        });
        let dir_c = dir.clone();
        rt.block_on(async move {
            let r_pt = handle_request(st.clone(), Request::builder().uri("map://localhost/pm/dem/point?lat=39.5&lon=32.5").body(Vec::new()).unwrap()).await;
            assert_eq!(r_pt.status(), 200);
            let b_pt = String::from_utf8_lossy(r_pt.body());
            assert!(b_pt.contains("\"elevation_m\":550.") || b_pt.contains("\"elevation_m\":549."), "got {b_pt}");

            let r_pr = handle_request(st.clone(), Request::builder().uri("map://localhost/pm/dem/profile?from=39.5,32.1&to=39.5,32.9").body(Vec::new()).unwrap()).await;
            assert_eq!(r_pr.status(), 200);
            assert!(String::from_utf8_lossy(r_pr.body()).contains("\"total_climb_m\":"));

            let r_los = handle_request(st.clone(), Request::builder().uri("map://localhost/pm/dem/los?lat1=39.5&lon1=32.45&lat2=39.5&lon2=32.55&h1=5&h2=5").body(Vec::new()).unwrap()).await;
            assert_eq!(r_los.status(), 200);
            assert!(String::from_utf8_lossy(r_los.body()).contains("\"clear\":true"));

            let tr_dir = dir_c.join("data");
            std::fs::create_dir_all(&tr_dir).unwrap();
            let mut tr_buf = Vec::new();
            tr_buf.extend_from_slice(b"TRR1");
            tr_buf.extend_from_slice(&3u32.to_le_bytes());
            tr_buf.extend_from_slice(&4u32.to_le_bytes());
            for (la, lo) in [(39_900_000i32, 32_800_000i32), (39_905_000, 32_800_000), (39_900_000, 32_807_000)] {
                tr_buf.extend_from_slice(&la.to_le_bytes());
                tr_buf.extend_from_slice(&lo.to_le_bytes());
            }
            for off in [0u32, 2, 3, 4] { tr_buf.extend_from_slice(&off.to_le_bytes()); }
            for (to, d, fl) in [(1u32, 550u16, 3u8), (2, 600, 3), (0, 550, 3), (0, 600, 3)] {
                tr_buf.extend_from_slice(&to.to_le_bytes());
                tr_buf.extend_from_slice(&d.to_le_bytes());
                tr_buf.push(fl);
            }
            std::fs::write(tr_dir.join("turkey_routes.bin"), tr_buf).unwrap();
            let st_tr = Arc::new(AppState {
                web_root: Some(dir_c.clone()),
                vector: None,
                satellite: None,
                world: None,
                emea: None,
                dem: Arc::new(super::DemEngine::new(vec![dir_c.clone()])),
                road_graph: RwLock::new(None),
                road_load_lock: StdMutex::new(()),
            });
            let r_iso = handle_request(st_tr, Request::builder().uri("map://localhost/pm/isochrone?lat=39.9&lon=32.8&mode=walk&mins=15,30").body(Vec::new()).unwrap()).await;
            assert_eq!(r_iso.status(), 200);
            assert!(String::from_utf8_lossy(r_iso.body()).contains("\"FeatureCollection\""));
        });
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ph4_t06_composite_and_places_routes() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let dir = std::env::temp_dir().join(format!("acil_t06_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let data_dir = dir.join("data");
        std::fs::create_dir_all(&data_dir).unwrap();

        let py_bin = super::find_portable_python(&Some(dir.clone())).into_iter().next().unwrap_or_else(|| "python3".into());
        if let Ok(st_out) = std::process::Command::new(&py_bin).arg("-V").output() {
            if st_out.status.success() {
                let zip_path = dir.join("cities.zip");
                let script = super::find_or_stage_geonames_script(&None).unwrap();
                let mk_zip = format!(
                    "import zipfile; z=zipfile.ZipFile(r'{}','w'); z.writestr('cities500.txt','1850147\\tTokyo\\tTokyo\\tTokio\\t35.6895\\t139.69171\\tP\\tPPLC\\tJP\\t\\t40\\t\\t\\t\\t8336599\\t40\\n'); z.close()",
                    zip_path.display()
                );
                let zres = std::process::Command::new(&py_bin).arg("-c").arg(mk_zip).output().unwrap();
                assert!(zres.status.success());
                let db_path = data_dir.join("geonames_global.sqlite");
                let bres = std::process::Command::new(&py_bin)
                    .arg(&script)
                    .arg("--db")
                    .arg(&db_path)
                    .arg("--cities-zip")
                    .arg(&zip_path)
                    .arg("--rebuild")
                    .output()
                    .unwrap();
                assert!(bres.status.success());
                let meta_len = std::fs::metadata(&db_path).unwrap().len();
                assert!(meta_len > 8192, "expected geonames db > 8KB, got {meta_len}");
            }
        }

        let st = Arc::new(AppState {
            web_root: Some(dir.clone()),
            vector: None,
            satellite: None,
            world: None,
            emea: None,
            dem: Arc::new(super::DemEngine::new(Vec::new())),
            road_graph: RwLock::new(None),
            road_load_lock: StdMutex::new(()),
        });
        rt.block_on(async move {
            let r_comp = handle_request(st.clone(), Request::builder().uri("map://localhost/pm/composite/2/2/1.pbf").body(Vec::new()).unwrap()).await;
            assert_eq!(r_comp.status(), 204);

            let r_w = handle_request(st.clone(), Request::builder().uri("map://localhost/pm/world/2/2/1.pbf").body(Vec::new()).unwrap()).await;
            assert_eq!(r_w.status(), 404);

            if data_dir.join("geonames_global.sqlite").is_file() {
                let r_st = handle_request(st.clone(), Request::builder().uri("map://localhost/pm/places/status").body(Vec::new()).unwrap()).await;
                assert_eq!(r_st.status(), 200);
                let st_body = String::from_utf8_lossy(r_st.body());
                assert!(
                    st_body.contains("\"total_places\": 1") || st_body.contains("\"total_places\":1"),
                    "got {st_body}"
                );

                let r_q = handle_request(st.clone(), Request::builder().uri("map://localhost/pm/places/search?q=Tokio").body(Vec::new()).unwrap()).await;
                assert_eq!(r_q.status(), 200);
                let body = String::from_utf8_lossy(r_q.body());
                assert!(body.contains("\"Tokyo\"") && body.contains("139.69"), "got {body}");
            }
        });
        let _ = std::fs::remove_dir_all(&dir);
    }
}
