#!/usr/bin/env python3
"""
SIĞINAK PORTAL — PH4-T06 Offline Global GeoNames FTS5 Builder & Query Worker.
Builds geonames_global.sqlite (~35 MB from official GeoNames cities500.zip) using
pure Python stdlib + SQLite FTS5 (unicode61 remove_diacritics 2), and serves
sub-10ms local place searches ("Tokyo", "Berlin", "Kahire", etc.).
Zero network dependencies after install.
"""
import argparse
import io
import json
import os
import sqlite3
import sys
import time
import zipfile

for _io in (sys.stdin, sys.stdout, sys.stderr):
    try:
        if hasattr(_io, "reconfigure"):
            _io.reconfigure(encoding="utf-8", errors="replace")
    except Exception:
        pass

SCHEMA_SQL = """
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;

CREATE TABLE IF NOT EXISTS places (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    ascii_name TEXT NOT NULL DEFAULT '',
    alt_names TEXT NOT NULL DEFAULT '',
    country_code TEXT NOT NULL DEFAULT '',
    admin1 TEXT NOT NULL DEFAULT '',
    feature_code TEXT NOT NULL DEFAULT '',
    lat REAL NOT NULL,
    lon REAL NOT NULL,
    population INTEGER NOT NULL DEFAULT 0,
    elevation_m INTEGER
);

CREATE INDEX IF NOT EXISTS idx_places_pop ON places(population DESC);
CREATE INDEX IF NOT EXISTS idx_places_cc ON places(country_code, population DESC);

CREATE VIRTUAL TABLE IF NOT EXISTS places_fts USING fts5(
    name, ascii_name, alt_names, country_code,
    content='places', content_rowid='id',
    tokenize='unicode61 remove_diacritics 2'
);
"""


def build_db(db_path: str, cities_zip: str, rebuild: bool = False) -> dict:
    t0 = time.monotonic()
    os.makedirs(os.path.dirname(os.path.abspath(db_path)), exist_ok=True)
    if rebuild and os.path.exists(db_path):
        os.remove(db_path)

    conn = sqlite3.connect(db_path)
    try:
        conn.executescript(SCHEMA_SQL)
        count = 0
        with zipfile.ZipFile(cities_zip, "r") as zf:
            txt_names = [n for n in zf.namelist() if n.lower().endswith(".txt")]
            if not txt_names:
                raise RuntimeError("No .txt file inside GeoNames zip")
            target = sorted(txt_names, key=lambda n: zf.getinfo(n).file_size, reverse=True)[0]
            with zf.open(target, "r") as fp:
                reader = io.TextIOWrapper(fp, encoding="utf-8", errors="replace")
                batch = []
                for line in reader:
                    cols = line.rstrip("\r\n").split("\t")
                    if len(cols) < 16:
                        continue
                    try:
                        gid = int(cols[0])
                        lat = float(cols[4])
                        lon = float(cols[5])
                        pop = int(cols[14] or 0)
                        elev = int(cols[15]) if cols[15].lstrip("-").isdigit() else None
                    except ValueError:
                        continue
                    name = cols[1].strip()
                    ascii_name = cols[2].strip() or name
                    alt_names = cols[3].strip()
                    fcode = cols[7].strip()
                    cc = cols[8].strip().upper()
                    admin1 = cols[10].strip()
                    if not name:
                        continue
                    batch.append((gid, name, ascii_name, alt_names, cc, admin1, fcode, lat, lon, pop, elev))
                    if len(batch) >= 5000:
                        conn.executemany(
                            "INSERT OR REPLACE INTO places(id,name,ascii_name,alt_names,country_code,admin1,feature_code,lat,lon,population,elevation_m) VALUES(?,?,?,?,?,?,?,?,?,?,?)",
                            batch,
                        )
                        count += len(batch)
                        batch.clear()
                if batch:
                    conn.executemany(
                        "INSERT OR REPLACE INTO places(id,name,ascii_name,alt_names,country_code,admin1,feature_code,lat,lon,population,elevation_m) VALUES(?,?,?,?,?,?,?,?,?,?,?)",
                        batch,
                    )
                    count += len(batch)
        conn.execute("INSERT INTO places_fts(places_fts) VALUES('rebuild')")
        conn.commit()
    finally:
        conn.close()
    return {"ok": True, "inserted": count, "elapsed_ms": round((time.monotonic() - t0) * 1000.0, 2)}


def query_status(conn: sqlite3.Connection, db_path: str = "") -> dict:
    row = conn.execute("SELECT COUNT(*), MAX(population) FROM places").fetchone()
    sz = os.path.getsize(db_path) if db_path and os.path.exists(db_path) else 0
    return {
        "ok": True,
        "exists": True,
        "total_places": int(row[0] or 0),
        "max_pop": int(row[1] or 0),
        "size_bytes": int(sz),
    }


def search_places(conn: sqlite3.Connection, q: str, country: str = "", limit: int = 20) -> dict:
    t0 = time.monotonic()
    q_clean = (q or "").strip()
    if not q_clean:
        return {"ok": True, "results": [], "elapsed_ms": 0.0}

    tokens = ["".join(ch for ch in tok if ch.isalnum() or ch in ("_", "-")) for tok in q_clean.split()]
    tokens = [t for t in tokens if t]
    limit = max(1, min(int(limit or 20), 60))
    cc = (country or "").strip().upper()

    rows = []
    if tokens:
        fts_expr = " ".join(f"{t}*" for t in tokens)
        sql = """
            SELECT p.id, p.name, p.ascii_name, p.country_code, p.admin1, p.feature_code, p.lat, p.lon, p.population, p.elevation_m
            FROM places_fts
            JOIN places p ON p.id = places_fts.rowid
            WHERE places_fts MATCH ?
        """
        params: list = [fts_expr]
        if cc:
            sql += " AND p.country_code = ?"
            params.append(cc)
        sql += " ORDER BY p.population DESC LIMIT ?"
        params.append(limit)
        try:
            rows = conn.execute(sql, params).fetchall()
        except sqlite3.OperationalError:
            rows = []

    if not rows:
        like = f"%{q_clean}%"
        sql = """
            SELECT id, name, ascii_name, country_code, admin1, feature_code, lat, lon, population, elevation_m
            FROM places
            WHERE (name LIKE ? OR ascii_name LIKE ? OR alt_names LIKE ?)
        """
        params = [like, like, like]
        if cc:
            sql += " AND country_code = ?"
            params.append(cc)
        sql += " ORDER BY population DESC LIMIT ?"
        params.append(limit)
        rows = conn.execute(sql, params).fetchall()

    results = [
        {
            "id": int(r[0]),
            "name": r[1],
            "ascii_name": r[2],
            "country_code": r[3],
            "admin1": r[4],
            "feature_code": r[5],
            "lat": float(r[6]),
            "lon": float(r[7]),
            "population": int(r[8]),
            "elevation_m": r[9],
        }
        for r in rows
    ]
    return {"ok": True, "results": results, "elapsed_ms": round((time.monotonic() - t0) * 1000.0, 2)}


def run_stdio_worker(db_path: str) -> None:
    conn = sqlite3.connect(db_path)
    conn.execute("PRAGMA query_only = ON")
    try:
        for line in sys.stdin:
            raw = line.strip()
            if not raw:
                continue
            try:
                req = json.loads(raw)
                op = req.get("op")
                if op == "status":
                    res = query_status(conn, db_path)
                elif op == "search":
                    res = search_places(conn, req.get("q", ""), req.get("country", ""), req.get("limit", 20))
                else:
                    res = {"ok": False, "error": f"Unknown op: {op}"}
            except Exception as e:
                res = {"ok": False, "error": str(e)}
            sys.stdout.write(json.dumps(res, ensure_ascii=False) + "\n")
            sys.stdout.flush()
    finally:
        conn.close()


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--db", required=True)
    ap.add_argument("--cities-zip", default="")
    ap.add_argument("--rebuild", action="store_true")
    ap.add_argument("--stdio", "--serve-stdio", dest="stdio", action="store_true")
    ap.add_argument("--search", default="")
    ap.add_argument("--country", default="")
    args = ap.parse_args()

    if args.cities_zip:
        info = build_db(args.db, args.cities_zip, rebuild=args.rebuild)
        print(json.dumps(info, ensure_ascii=False))
        return
    if args.stdio:
        run_stdio_worker(args.db)
        return
    conn = sqlite3.connect(args.db)
    try:
        if args.search:
            print(json.dumps(search_places(conn, args.search, args.country), ensure_ascii=False))
        else:
            print(json.dumps(query_status(conn, args.db), ensure_ascii=False))
    finally:
        conn.close()


if __name__ == "__main__":
    main()
