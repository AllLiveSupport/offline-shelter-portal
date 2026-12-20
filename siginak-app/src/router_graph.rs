use std::{
    cmp::Ordering,
    collections::{BinaryHeap, HashMap},
    fs::File,
    io::{BufReader, Read},
    path::Path,
};

#[derive(Clone, Copy)]
struct Edge {
    to: u32,
    dist_m: u16,
    flags: u8,
}

pub struct RoadGraph {
    nodes: Vec<(i32, i32)>,
    offsets: Vec<u32>,
    edges: Vec<Edge>,
    grid_cells: Vec<(i32, i32, u32, u32)>, // (gla, glo, start_idx, len) sorted
    grid_nodes: Vec<u32>,
}

#[derive(Copy, Clone, PartialEq)]
struct State {
    f: f32,
    g: f32,
    node: u32,
}

impl Eq for State {}
impl Ord for State {
    fn cmp(&self, other: &Self) -> Ordering {
        other.f.partial_cmp(&self.f).unwrap_or(Ordering::Equal)
    }
}
impl PartialOrd for State {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn haversine_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let r = 6371000.0_f64;
    let dlat = (lat2 - lat1).to_radians();
    let dlon = (lon2 - lon1).to_radians();
    let a = (dlat / 2.0).sin().powi(2)
        + lat1.to_radians().cos() * lat2.to_radians().cos() * (dlon / 2.0).sin().powi(2);
    2.0 * r * a.sqrt().min(1.0).asin()
}

fn read_u32(r: &mut impl Read) -> std::io::Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

impl RoadGraph {
    pub fn load(path: &Path) -> std::io::Result<Self> {
        let f = File::open(path)?;
        let mut r = BufReader::with_capacity(1 << 20, f);
        let mut magic = [0u8; 4];
        r.read_exact(&mut magic)?;
        if &magic != b"TRR1" {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "Bad TRR1 header"));
        }
        let n_nodes = read_u32(&mut r)? as usize;
        let n_edges = read_u32(&mut r)? as usize;
        if n_nodes == 0 || n_nodes > 25_000_000 || n_edges > 80_000_000 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "TRR1 dimensions out of bounds"));
        }

        let node_bytes_len = n_nodes.checked_mul(8).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "TRR1 overflow"))?;
        let mut node_bytes = vec![0u8; node_bytes_len];
        r.read_exact(&mut node_bytes)?;
        let mut nodes = Vec::with_capacity(n_nodes);
        let mut pairs: Vec<((i32, i32), u32)> = Vec::with_capacity(n_nodes);
        for i in 0..n_nodes {
            let base = i * 8;
            let la = i32::from_le_bytes(node_bytes[base..base + 4].try_into().unwrap());
            let lo = i32::from_le_bytes(node_bytes[base + 4..base + 8].try_into().unwrap());
            nodes.push((la, lo));
            if la != 0 {
                pairs.push(((la / 50_000, lo / 50_000), i as u32));
            }
        }
        drop(node_bytes);
        pairs.sort_unstable_by_key(|p| p.0);
        let mut grid_cells: Vec<(i32, i32, u32, u32)> = Vec::with_capacity(32768);
        let mut grid_nodes: Vec<u32> = Vec::with_capacity(pairs.len());
        let mut cur_key: Option<(i32, i32)> = None;
        let mut start = 0u32;
        for (k, nid) in pairs {
            if cur_key != Some(k) {
                if let Some((ka, ko)) = cur_key {
                    grid_cells.push((ka, ko, start, (grid_nodes.len() as u32) - start));
                }
                cur_key = Some(k);
                start = grid_nodes.len() as u32;
            }
            grid_nodes.push(nid);
        }
        if let Some((ka, ko)) = cur_key {
            grid_cells.push((ka, ko, start, (grid_nodes.len() as u32) - start));
        }

        let off_bytes_len = (n_nodes + 1).checked_mul(4).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "TRR1 offset overflow"))?;
        let mut off_bytes = vec![0u8; off_bytes_len];
        r.read_exact(&mut off_bytes)?;
        let mut offsets = Vec::with_capacity(n_nodes + 1);
        let mut prev_off = 0u32;
        for i in 0..=n_nodes {
            let b = i * 4;
            let v = u32::from_le_bytes(off_bytes[b..b + 4].try_into().unwrap());
            if v < prev_off || (v as usize) > n_edges {
                return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "TRR1 bad offset table"));
            }
            prev_off = v;
            offsets.push(v);
        }
        drop(off_bytes);

        let edge_bytes_len = n_edges.checked_mul(7).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "TRR1 edge overflow"))?;
        let mut edge_bytes = vec![0u8; edge_bytes_len];
        r.read_exact(&mut edge_bytes)?;
        let mut edges = Vec::with_capacity(n_edges);
        for i in 0..n_edges {
            let b = i * 7;
            let to = u32::from_le_bytes(edge_bytes[b..b + 4].try_into().unwrap());
            if (to as usize) >= n_nodes {
                return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "TRR1 bad edge target"));
            }
            let dist_m = u16::from_le_bytes(edge_bytes[b + 4..b + 6].try_into().unwrap());
            let flags = edge_bytes[b + 6];
            edges.push(Edge { to, dist_m, flags });
        }

        Ok(Self { nodes, offsets, edges, grid_cells, grid_nodes })
    }

    #[allow(dead_code)]
    pub fn node_count(&self) -> usize { self.nodes.len() }
    #[allow(dead_code)]
    pub fn edge_count(&self) -> usize { self.edges.len() }

    fn nearest_node(&self, lat: f64, lon: f64) -> Option<u32> {
        if !lat.is_finite() || !lon.is_finite() || !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
            return None;
        }
        let gla = (lat * 1e6).round() as i32 / 50_000;
        let glo = (lon * 1e6).round() as i32 / 50_000;
        let mut best: Option<(f64, u32)> = None;
        for dla in -2..=2 {
            for dlo in -2..=2 {
                let target = (gla + dla, glo + dlo);
                if let Ok(idx) = self.grid_cells.binary_search_by_key(&target, |c| (c.0, c.1)) {
                    let (_, _, start, len) = self.grid_cells[idx];
                    let end = (start as usize).saturating_add(len as usize).min(self.grid_nodes.len());
                    for &nid in &self.grid_nodes[(start as usize)..end] {
                        let Some(&(nla, nlo)) = self.nodes.get(nid as usize) else { continue };
                        let s = (nla as f64 / 1e6 - lat).powi(2) + ((nlo as f64 / 1e6 - lon) * 0.8).powi(2);
                        if best.map_or(true, |(bs, _)| s < bs) {
                            best = Some((s, nid));
                        }
                    }
                }
            }
        }
        best.map(|x| x.1)
    }

    #[allow(dead_code)]
    pub fn route(&self, lat1: f64, lon1: f64, lat2: f64, lon2: f64, drive: bool) -> Option<(Vec<[f64; 2]>, f64)> {
        self.route_with_avoid(lat1, lon1, lat2, lon2, drive, &[])
    }

    /// Computes road/walk route while avoiding optional `(lat, lon, radius_m)` blocked zones (rubble/closures).
    pub fn route_with_avoid(
        &self,
        lat1: f64,
        lon1: f64,
        lat2: f64,
        lon2: f64,
        drive: bool,
        avoid: &[(f64, f64, f64)],
    ) -> Option<(Vec<[f64; 2]>, f64)> {
        if !lat1.is_finite() || !lon1.is_finite() || !lat2.is_finite() || !lon2.is_finite() {
            return None;
        }
        let start = self.nearest_node(lat1, lon1)?;
        let goal = self.nearest_node(lat2, lon2)?;
        if start == goal {
            let &(gla, glo) = self.nodes.get(goal as usize)?;
            return Some((vec![[lon1, lat1], [glo as f64 / 1e6, gla as f64 / 1e6], [lon2, lat2]], haversine_m(lat1, lon1, lat2, lon2) / 1000.0));
        }

        let &(gla_e6, glo_e6) = self.nodes.get(goal as usize)?;
        let (gla, glo) = (gla_e6 as f64 / 1e6, glo_e6 as f64 / 1e6);

        let is_blocked = |nid: u32| -> bool {
            if avoid.is_empty() { return false; }
            let Some(&(la_e6, lo_e6)) = self.nodes.get(nid as usize) else { return false };
            let (la, lo) = (la_e6 as f64 / 1e6, lo_e6 as f64 / 1e6);
            avoid.iter().any(|&(bla, blo, r_m)| haversine_m(la, lo, bla, blo) <= r_m.max(25.0))
        };

        let mut g_score: HashMap<u32, f32> = HashMap::with_capacity(4096);
        let mut parent: HashMap<u32, u32> = HashMap::with_capacity(4096);
        let mut heap = BinaryHeap::new();
        g_score.insert(start, 0.0);
        let &(sla_e6, slo_e6) = self.nodes.get(start as usize)?;
        let h0 = haversine_m(sla_e6 as f64 / 1e6, slo_e6 as f64 / 1e6, gla, glo) as f32;
        if !h0.is_finite() { return None; }
        heap.push(State { f: h0, g: 0.0, node: start });

        let mut expanded = 0u32;
        while let Some(State { g, node, .. }) = heap.pop() {
            if node == goal {
                let mut rev = vec![goal];
                let mut cur = goal;
                while let Some(&p) = parent.get(&cur) {
                    rev.push(p);
                    if p == start { break; }
                    cur = p;
                }
                rev.reverse();
                let mut total_m = 0.0_f64;
                let mut coords = Vec::with_capacity(rev.len() + 2);
                coords.push([lon1, lat1]);
                for (idx, &nid) in rev.iter().enumerate() {
                    let &(la_e6, lo_e6) = self.nodes.get(nid as usize)?;
                    let (la, lo) = (la_e6 as f64 / 1e6, lo_e6 as f64 / 1e6);
                    coords.push([lo, la]);
                    if idx > 0 {
                        let &(pla, plo) = self.nodes.get(rev[idx - 1] as usize)?;
                        total_m += haversine_m(pla as f64 / 1e6, plo as f64 / 1e6, la, lo);
                    }
                }
                coords.push([lon2, lat2]);
                return Some((coords, total_m / 1000.0));
            }
            if g > *g_score.get(&node).unwrap_or(&f32::INFINITY) { continue; }
            expanded += 1;
            if expanded > 350_000 { break; }

            let s_idx = *self.offsets.get(node as usize)? as usize;
            let e_idx = *self.offsets.get(node as usize + 1)? as usize;
            for edge in &self.edges[s_idx.min(self.edges.len())..e_idx.min(self.edges.len())] {
                if drive && (edge.flags & 2 == 0) { continue; }
                if !drive && (edge.flags & 1 == 0) { continue; }
                let next = edge.to;
                if next != goal && is_blocked(next) { continue; }
                let ng = g + edge.dist_m as f32;
                if ng < *g_score.get(&next).unwrap_or(&f32::INFINITY) {
                    g_score.insert(next, ng);
                    parent.insert(next, node);
                    let Some(&(nla, nlo)) = self.nodes.get(next as usize) else { continue };
                    let h = haversine_m(nla as f64 / 1e6, nlo as f64 / 1e6, gla, glo) as f32;
                    let f = ng + h;
                    if f.is_finite() {
                        heap.push(State { f, g: ng, node: next });
                    }
                }
            }
        }
        None
    }

    /// Computes road-network reachability isochrone GeoJSON polygons for minute thresholds (e.g. [15, 30, 60]).
    pub fn compute_isochrones_geojson(
        &self,
        lat: f64,
        lon: f64,
        drive: bool,
        minutes: &[u32],
        avoid: &[(f64, f64, f64)],
    ) -> Option<String> {
        if !lat.is_finite() || !lon.is_finite() || minutes.is_empty() {
            return None;
        }
        let start = self.nearest_node(lat, lon)?;
        let speed_m_per_min = if drive { 38_000.0 / 60.0 } else { 4_200.0 / 60.0 };
        let mut mins_sorted: Vec<u32> = minutes
            .iter()
            .copied()
            .filter(|&m| m >= 1 && m <= 240)
            .collect();
        if mins_sorted.is_empty() {
            mins_sorted = vec![15, 30, 60];
        }
        mins_sorted.sort_unstable();
        mins_sorted.dedup();
        let max_limit_m = (*mins_sorted.last().unwrap() as f64 * speed_m_per_min) as f32;

        let is_blocked = |nid: u32| -> bool {
            if avoid.is_empty() {
                return false;
            }
            let Some(&(la_e6, lo_e6)) = self.nodes.get(nid as usize) else {
                return false;
            };
            let (la, lo) = (la_e6 as f64 / 1e6, lo_e6 as f64 / 1e6);
            avoid.iter().any(|&(bla, blo, r_m)| haversine_m(la, lo, bla, blo) <= r_m.max(25.0))
        };

        let mut g_score: HashMap<u32, f32> = HashMap::with_capacity(8192);
        let mut heap = BinaryHeap::new();
        g_score.insert(start, 0.0);
        heap.push(State { f: 0.0, g: 0.0, node: start });

        let mut expanded = 0u32;
        while let Some(State { g, node, .. }) = heap.pop() {
            if g > *g_score.get(&node).unwrap_or(&f32::INFINITY) || g > max_limit_m {
                continue;
            }
            expanded += 1;
            if expanded > 450_000 {
                break;
            }
            let s_idx = *self.offsets.get(node as usize)? as usize;
            let e_idx = *self.offsets.get(node as usize + 1)? as usize;
            for edge in &self.edges[s_idx.min(self.edges.len())..e_idx.min(self.edges.len())] {
                if drive && (edge.flags & 2 == 0) {
                    continue;
                }
                if !drive && (edge.flags & 1 == 0) {
                    continue;
                }
                let next = edge.to;
                if is_blocked(next) {
                    continue;
                }
                let ng = g + edge.dist_m as f32;
                if ng <= max_limit_m && ng < *g_score.get(&next).unwrap_or(&f32::INFINITY) {
                    g_score.insert(next, ng);
                    heap.push(State { f: ng, g: ng, node: next });
                }
            }
        }

        // Convert reached nodes into smooth angular sector polygons (largest first so Leaflet/MapLibre layer stacking shows inner zones cleanly)
        let cos_lat = lat.to_radians().cos().abs().max(0.2);
        const BINS: usize = 72;
        let mut features = Vec::with_capacity(mins_sorted.len());

        for &m in mins_sorted.iter().rev() {
            let lim_m = (m as f64 * speed_m_per_min) as f32;
            let mut bin_r = [0.0f64; BINS];
            let mut reached_count = 0usize;
            let mut max_m_reached = 0.0f64;

            for (&nid, &dist) in &g_score {
                if dist > lim_m {
                    continue;
                }
                reached_count += 1;
                if (dist as f64) > max_m_reached {
                    max_m_reached = dist as f64;
                }
                let Some(&(la_e6, lo_e6)) = self.nodes.get(nid as usize) else {
                    continue;
                };
                let nla = la_e6 as f64 / 1e6;
                let nlo = lo_e6 as f64 / 1e6;
                let dy_m = (nla - lat) * 111_320.0;
                let dx_m = (nlo - lon) * 111_320.0 * cos_lat;
                let r_m = (dx_m * dx_m + dy_m * dy_m).sqrt();
                if r_m < 15.0 {
                    continue;
                }
                let mut ang = dy_m.atan2(dx_m);
                if ang < 0.0 {
                    ang += std::f64::consts::TAU;
                }
                let idx = ((ang / std::f64::consts::TAU) * (BINS as f64)).floor() as usize % BINS;
                if r_m > bin_r[idx] {
                    bin_r[idx] = r_m;
                }
            }

            let populated: Vec<usize> = bin_r.iter().enumerate().filter(|&(_, &v)| v > 0.0).map(|(i, _)| i).collect();
            let mut ring: Vec<[f64; 2]> = Vec::with_capacity(BINS + 1);
            if populated.len() < 3 {
                let rad_m = max_m_reached.max(150.0);
                for b in 0..BINS {
                    let ang = (b as f64) * std::f64::consts::TAU / (BINS as f64);
                    let rla = lat + (rad_m * ang.sin()) / 111_320.0;
                    let rlo = lon + (rad_m * ang.cos()) / (111_320.0 * cos_lat);
                    ring.push([rlo, rla]);
                }
            } else {
                // Fill empty sectors from circular nearest neighbors conservatively
                let mut filled = bin_r;
                for b in 0..BINS {
                    if filled[b] > 0.0 {
                        continue;
                    }
                    let mut left = 0.0;
                    let mut right = 0.0;
                    let mut dl = BINS;
                    let mut dr = BINS;
                    for step in 1..BINS {
                        let li = (b + BINS - step) % BINS;
                        if bin_r[li] > 0.0 && dl == BINS {
                            left = bin_r[li];
                            dl = step;
                        }
                        let ri = (b + step) % BINS;
                        if bin_r[ri] > 0.0 && dr == BINS {
                            right = bin_r[ri];
                            dr = step;
                        }
                        if dl < BINS && dr < BINS {
                            break;
                        }
                    }
                    let gap = dl + dr;
                    let interp = if gap > 0 {
                        (left * (dr as f64) + right * (dl as f64)) / (gap as f64)
                    } else {
                        left.max(right)
                    };
                    filled[b] = interp * (if gap > 12 { 0.45 } else { 0.85 });
                }
                for b in 0..BINS {
                    let prev = filled[(b + BINS - 1) % BINS];
                    let cur = filled[b];
                    let next = filled[(b + 1) % BINS];
                    let r_sm = (0.2 * prev + 0.6 * cur + 0.2 * next).max(60.0);
                    let ang = (b as f64) * std::f64::consts::TAU / (BINS as f64);
                    let rla = lat + (r_sm * ang.sin()) / 111_320.0;
                    let rlo = lon + (r_sm * ang.cos()) / (111_320.0 * cos_lat);
                    ring.push([rlo, rla]);
                }
            }
            if let Some(&first) = ring.first() {
                ring.push(first);
            }
            let coords_json = ring
                .iter()
                .map(|c| format!("[{:.6},{:.6}]", c[0], c[1]))
                .collect::<Vec<_>>()
                .join(",");
            features.push(format!(
                r#"{{"type":"Feature","properties":{{"minutes":{},"mode":"{}","reached_nodes":{},"max_dist_km":{:.2}}},"geometry":{{"type":"Polygon","coordinates":[[{}]]}}}}"#,
                m,
                if drive { "drive" } else { "walk" },
                reached_count,
                max_m_reached / 1000.0,
                coords_json
            ));
        }

        Some(format!(
            r#"{{"type":"FeatureCollection","origin":[{:.6},{:.6}],"mode":"{}","features":[{}]}}"#,
            lon,
            lat,
            if drive { "drive" } else { "walk" },
            features.join(",")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::RoadGraph;
    use std::fs;

    fn write_trr1(path: &std::path::Path, nodes: &[(i32, i32)], adj: &[Vec<(u32, u16, u8)>]) {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"TRR1");
        buf.extend_from_slice(&(nodes.len() as u32).to_le_bytes());
        let total_edges: usize = adj.iter().map(|v| v.len()).sum();
        buf.extend_from_slice(&(total_edges as u32).to_le_bytes());
        for &(la, lo) in nodes {
            buf.extend_from_slice(&la.to_le_bytes());
            buf.extend_from_slice(&lo.to_le_bytes());
        }
        let mut off = 0u32;
        for edges in adj {
            buf.extend_from_slice(&off.to_le_bytes());
            off += edges.len() as u32;
        }
        buf.extend_from_slice(&off.to_le_bytes());
        for edges in adj {
            for &(to, d, fl) in edges {
                buf.extend_from_slice(&to.to_le_bytes());
                buf.extend_from_slice(&d.to_le_bytes());
                buf.push(fl);
            }
        }
        fs::write(path, buf).unwrap();
    }

    #[test]
    fn road_graph_rejects_bad_header_and_overflow() {
        let p = std::env::temp_dir().join("siginak_test_bad.trr1");
        fs::write(&p, b"BAD0\x01\x00\x00\x00\x00\x00\x00\x00").unwrap();
        assert!(RoadGraph::load(&p).is_err());

        // Huge node count (>25M) rejected cleanly
        let mut huge = b"TRR1".to_vec();
        huge.extend_from_slice(&30_000_000u32.to_le_bytes());
        huge.extend_from_slice(&0u32.to_le_bytes());
        fs::write(&p, huge).unwrap();
        assert!(RoadGraph::load(&p).is_err());
        let _ = fs::remove_file(&p);
    }

    #[test]
    fn road_graph_routes_around_avoid_zone_and_checks_nan() {
        let p = std::env::temp_dir().join("siginak_test_diamond.trr1");
        // Diamond graph: 0 -> 1 -> 3 (shorter) and 0 -> 2 -> 3 (detour around node 1)
        let nodes = vec![
            (39_900_000, 32_800_000), // 0: start
            (39_905_000, 32_800_000), // 1: short center path
            (39_905_000, 32_820_000), // 2: east detour
            (39_910_000, 32_800_000), // 3: goal
        ];
        let adj = vec![
            vec![(1, 500, 3), (2, 1200, 3)],
            vec![(3, 500, 3)],
            vec![(3, 1200, 3)],
            vec![],
        ];
        write_trr1(&p, &nodes, &adj);
        let rg = RoadGraph::load(&p).expect("load synthetic diamond graph");
        assert_eq!(rg.node_count(), 4);
        assert_eq!(rg.edge_count(), 4);

        // NaN inputs fail safely
        assert!(rg.route(f64::NAN, 32.8, 39.91, 32.8, true).is_none());

        // Normal shortest route goes through node 1 (lon 32.800)
        let (coords_short, _) = rg.route(39.900, 32.800, 39.910, 32.800, true).unwrap();
        assert!(coords_short.iter().all(|c| (c[0] - 32.800).abs() < 0.005));

        // Blocking node 1 forces route through east detour node 2 (lon 32.820)
        let avoid = [(39.905, 32.800, 300.0)];
        let (coords_detour, _) = rg.route_with_avoid(39.900, 32.800, 39.910, 32.800, true, &avoid).unwrap();
        assert!(coords_detour.iter().any(|c| (c[0] - 32.820).abs() < 0.005));
        let _ = fs::remove_file(&p);
    }

    #[test]
    fn ph4_t02_road_graph_computes_isochrone_bands_and_geojson() {
        let p = std::env::temp_dir().join(format!("siginak_test_iso_{}.trr1", std::process::id()));
        // 5x5 grid around (39.90, 32.80), ~600m spacing per step
        let mut nodes = Vec::new();
        let mut adj = vec![Vec::new(); 25];
        for r in 0..5 {
            for c in 0..5 {
                let la = 39_900_000 + (r as i32 - 2) * 5_500;
                let lo = 32_800_000 + (c as i32 - 2) * 7_000;
                nodes.push((la, lo));
            }
        }
        for r in 0..5 {
            for c in 0..5 {
                let id = (r * 5 + c) as u32;
                if c + 1 < 5 {
                    let nid = (r * 5 + c + 1) as u32;
                    adj[id as usize].push((nid, 600, 3));
                    adj[nid as usize].push((id, 600, 3));
                }
                if r + 1 < 5 {
                    let nid = ((r + 1) * 5 + c) as u32;
                    adj[id as usize].push((nid, 600, 3));
                    adj[nid as usize].push((id, 600, 3));
                }
            }
        }
        write_trr1(&p, &nodes, &adj);
        let rg = RoadGraph::load(&p).unwrap();

        let gj = rg
            .compute_isochrones_geojson(39.900, 32.800, false, &[15, 30], &[])
            .expect("isochrone geojson");
        assert!(gj.contains("\"type\":\"FeatureCollection\""));
        assert!(gj.contains("\"minutes\":15"));
        assert!(gj.contains("\"minutes\":30"));
        assert!(gj.contains("\"type\":\"Polygon\""));

        // Verify 15-min walk (~1,050 m limit) reaches fewer grid intersections than 30-min (~2,100 m limit)
        let n15: usize = gj.split("\"minutes\":15,\"mode\":\"walk\",\"reached_nodes\":").nth(1)
            .and_then(|s| s.split(',').next())
            .and_then(|s| s.parse().ok())
            .unwrap();
        let n30: usize = gj.split("\"minutes\":30,\"mode\":\"walk\",\"reached_nodes\":").nth(1)
            .and_then(|s| s.split(',').next())
            .and_then(|s| s.parse().ok())
            .unwrap();
        assert!(n30 > n15 && n15 >= 5, "n15={n15}, n30={n30}");

        let _ = fs::remove_file(&p);
    }
}

