#!/usr/bin/env python3
"""
SIĞINAK PORTAL v3 — Faz 6 Hava-Boşluğu (Air-Gap) Regresyon Paketi (PH6-T04)
İnternet tamamen kesik (`unshare -r -n`) ortamda Linux ELF (`SIGINAK_LINUX_PORTABLE`)
ve Windows PE (`SIGINAK_WINDOWS.exe` üzerinden Wine) sürümlerinin tüm v3 API'lerini
doğrular. Canlı veya harici USB disklere dokunmaz.
"""

import hashlib
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LINUX_BIN = ROOT / "dist" / "SIGINAK_LINUX_PORTABLE"
WINDOWS_EXE = ROOT / "dist" / "SIGINAK_WINDOWS.exe"


def req_json(url: str, method: str = "GET", payload=None, timeout: float = 8.0):
    data = json.dumps(payload).encode("utf-8") if payload is not None else None
    headers = {"Content-Type": "application/json"} if data is not None else {}
    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            raw = resp.read().decode("utf-8", errors="replace")
            try:
                return resp.status, json.loads(raw), dict(resp.headers), raw
            except Exception:
                return resp.status, None, dict(resp.headers), raw
    except urllib.error.HTTPError as e:
        raw = e.read().decode("utf-8", errors="replace")
        try:
            return e.code, json.loads(raw), dict(e.headers), raw
        except Exception:
            return e.code, None, dict(e.headers), raw


def seed_isolated_usb(root: Path) -> str:
    (root / "02_HARITALAR_VE_POI/Web_Harita/poi_data").mkdir(parents=True, exist_ok=True)
    (root / "02_HARITALAR_VE_POI/Web_Harita/poi_data/provinces.js").write_text(
        'window.__PROVINCES__ = [{"name":"ANKARA","slug":"ANKARA","count":1,"lat":39.92,"lon":32.86}];\n',
        encoding="utf-8",
    )
    (root / "09_OZEL_ARSIV/Siteler/sm0vpo").mkdir(parents=True, exist_ok=True)
    (root / "09_OZEL_ARSIV/Siteler/sm0vpo/index.html").write_text(
        "<html><title>SM0VPO Circuit Archive</title><body><h1>FM TX/RX</h1></body></html>",
        encoding="utf-8",
    )
    (root / "06_TASINABILIR_YAZILIMLAR/Guvenlik/CyberChef").mkdir(parents=True, exist_ok=True)
    (root / "06_TASINABILIR_YAZILIMLAR/Guvenlik/CyberChef/CyberChef.html").write_text(
        "<html><title>CyberChef</title><body>Offline</body></html>",
        encoding="utf-8",
    )
    (root / "ISOs").mkdir(parents=True, exist_ok=True)
    iso_payload = b"SIGINAK_SYSTEMRESCUE_AIRGAP_TEST_ISO"
    (root / "ISOs/systemrescue-test.iso").write_bytes(iso_payload)
    # Intentionally corrupt SIGINAK_DISK.json so PH6-T03 self-repair runs live
    (root / "SIGINAK_DISK.json").write_text("{corrupt_json", encoding="utf-8")
    return hashlib.sha256(iso_payload).hexdigest()


def verify_v3_portal(base: str, label: str, usb_root: Path, iso_sha: str):
    print(f"\n=== [{label}] V3 Air-Gap Endpoint Doğrulaması ({base}) ===")

    # 1. Core SPA, IT-Tools & OPDS
    st, _, _, html = req_json(f"{base}/")
    assert st == 200 and ("SIGINAK" in html or "SIĞINAK" in html or "<html" in html.lower()), f"{label} root {st}"
    st, _, _, it_html = req_json(f"{base}/it-tools/")
    assert st == 200 and len(it_html) > 200, f"{label} /it-tools/ {st}"
    st, _, hdrs, opds_xml = req_json(f"{base}/opds")
    assert st == 200 and "<feed" in opds_xml, f"{label} /opds {st}"
    print(f"  [OK] Core SPA + /it-tools/ + /opds Atom feed")

    # 2. Local static site sandbox & path traversal guard
    st, _, hdrs, site_html = req_json(f"{base}/local-site/09_OZEL_ARSIV/Siteler/sm0vpo/index.html")
    assert st == 200 and "SM0VPO Circuit Archive" in site_html, f"{label} local-site {st}"
    csp = {k.lower(): v for k, v in hdrs.items()}.get("content-security-policy", "")
    assert "connect-src 'self'" in csp, f"{label} missing strict CSP: {csp}"
    st_trav, _, _, _ = req_json(f"{base}/api/sdr/satdump/image/..%2F..%2Fsecret.png")
    assert st_trav in (400, 403, 404), f"{label} traversal status {st_trav}"
    print(f"  [OK] /local-site/ Sandbox CSP & path-traversal guard")

    # 3. Hardware SBC, Status, BioMed & Shelter/Field Forms
    st, status_j, _, _ = req_json(f"{base}/api/status")
    assert st == 200 and status_j["usb_found"] is True, f"{label} /api/status {st}"
    assert "hardware" in status_j and "arch" in status_j["hardware"], status_j.get("hardware")
    has_py = (label == "LINUX") or (usb_root / "05_TARAYICI_VE_CEVIRI/Argos_LibreTranslate/python_windows/python.exe").is_file()
    st, pill_j, _, _ = req_json(f"{base}/api/med/pill-search?q=PAROL")
    if has_py:
        assert st == 200 and len(pill_j.get("results", [])) >= 1, f"{label} pill search {st}: {pill_j}"
        assert "TIBBİ UYARI" in pill_j.get("disclaimer_tr", ""), f"{label} missing pill disclaimer"
        st, flora_j, _, _ = req_json(f"{base}/api/med/flora-search?q=kuzugobegi")
        assert st == 200 and len(flora_j.get("results", [])) >= 1, f"{label} flora search {st}: {flora_j}"
        assert "GARANTİ EDEMEZ" in flora_j.get("mandatory_fungi_warning_tr", ""), f"{label} missing fungi lock"
        assert "Gyromitra esculenta" in json.dumps(flora_j["results"]), f"{label} missing deadly lookalike"
    else:
        assert st == 503 and pill_j.get("ok") is False, f"{label} unexpected unconfigured pill response: {st} {pill_j}"
    st, rep_j, _, _ = req_json(
        f"{base}/api/field/reports",
        method="POST",
        payload={"kind": "damage", "item": {"id": f"dmg_{label}", "title": f"{label} Köprü Hasarı", "severity": "CRITICAL", "coords": "39.92, 32.86"}},
    )
    assert st == 200 and rep_j.get("ok"), f"{label} field report {st}"
    st, geo_j, _, _ = req_json(f"{base}/api/field/export.geojson")
    assert st == 200 and len(geo_j.get("features", [])) >= 1, f"{label} field geojson {st}"
    print(f"  [OK] Hardware/Arch, BioMed Pill+Flora, Field Forms -> GeoJSON")

    # 4. Faz 5: Meshtastic, Reticulum/LXMF/Codec2, APRS/ICS-213, Morse 700Hz, Celestial, RF Lab
    st, mesh_j, _, _ = req_json(f"{base}/api/mesh/status")
    assert st == 200 and "ports" in mesh_j, f"{label} mesh/status {st}"
    st, rns_j, _, _ = req_json(f"{base}/api/rns/status")
    assert st == 200 and rns_j.get("ok") and len(rns_j["identity"]["dest_hash"]) == 32, f"{label} rns/status {st}"

    # Morse synthetic 700 Hz -> decode "SOS"
    st, tw, _, _ = req_json(f"{base}/api/sdr/morse/test-wav?text=SOS&freq_hz=700&wpm=15")
    assert st == 200 and tw.get("ok"), f"{label} morse test-wav {st}"
    st, mdec, _, _ = req_json(f"{base}/api/sdr/morse/decode", method="POST", payload={"wav_b64": tw["wav_b64"]})
    assert st == 200 and mdec.get("text") == "SOS", f"{label} morse decode {mdec}"

    # Celestial Sun + Polaris
    st, cel, _, _ = req_json(f"{base}/api/nav/celestial?lat=39.9255&lon=32.8663&ts_utc=1774000560&shadow_deg=90&polaris_deg=39.9")
    assert st == 200 and abs(cel["nav"]["solar_azimuth_deg"] - 180.0) < 4.0, f"{label} celestial {cel}"

    # RF Lab + Atlas
    st, rf_j, _, _ = req_json(f"{base}/api/rf/calculate?freq_mhz=144.8&distance_km=10")
    assert st == 200 and abs(rf_j["rf"]["quarter_wave_cm"] - 49.17) < 0.25, f"{label} rf calc {rf_j}"
    st, atlas_j, _, _ = req_json(f"{base}/api/rf/atlas")
    assert st == 200 and len(atlas_j.get("static_sites", [])) >= 1, f"{label} rf atlas {atlas_j}"
    print(f"  [OK] Meshtastic, RNS, Morse 700Hz->SOS, Celestial Sun/Polaris & RF Lab")

    # 5. Faz 6: Ventoy Recovery USB + Corrupt SIGINAK_DISK.json Auto-Repair
    st, rplan, _, _ = req_json(f"{base}/api/recovery/plan?disk_gb=128&iso_reserve_gb=4")
    assert st == 200 and rplan["plan"]["efi_boot_mb"] == 32, f"{label} recovery plan {rplan}"
    st, rver, _, _ = req_json(
        f"{base}/api/recovery/verify-iso",
        method="POST",
        payload={"rel_path": "ISOs/systemrescue-test.iso", "expected_sha256": iso_sha},
    )
    assert st == 200 and rver.get("matched") is True, f"{label} recovery verify {rver}"
    st, vj, _, _ = req_json(f"{base}/api/recovery/write-ventoy-json", method="POST", payload={})
    assert st == 200 and (usb_root / "ventoy/ventoy.json").is_file(), f"{label} ventoy.json write"

    st, rep_m, _, _ = req_json(f"{base}/api/disk/repair-manifest", method="POST", payload={"label": f"E2E_{label}"})
    assert st == 200 and rep_m.get("recovered_from_corrupt") is True, f"{label} repair-manifest {rep_m}"
    assert "tool_cyberchef" in rep_m.get("added_ids", []), f"{label} cyberchef not detected: {rep_m}"
    assert len(rep_m["marker"]["manifest_sha256"]) == 64
    assert (usb_root / "SIGINAK_DISK.json.corrupt").is_file()
    print(f"  [OK] Ventoy Rescue ISO SHA-256 + Corrupt SIGINAK_DISK.json Auto-Repair")

    # 6. 16 GB – 1 TB / MAX profilleri (GB etiketi vs GiB gerçek kapasite) & Kiwix Torrent URL
    st, presets_j, _, _ = req_json(f"{base}/api/catalog/presets?lang=tr")
    assert st == 200 and len(presets_j.get("presets", [])) == 8, f"{label} presets list {st}: {presets_j}"
    st, p1t, _, _ = req_json(f"{base}/api/catalog/preset?tier=1024g&lang=tr")
    assert st == 200 and p1t.get("real_usb_mb") == 953674, f"{label} 1TB preset {st}: {p1t}"
    assert p1t.get("budget_mb") == (953674 * 90) // 100, f"{label} 1TB 90% budget {p1t.get('budget_mb')}"
    st, pmax, _, _ = req_json(f"{base}/api/catalog/preset?tier=max&lang=tr")
    assert st == 200 and pmax.get("real_usb_mb") == 0 and pmax.get("budget_mb", 0) >= p1t.get("budget_mb", 0), f"{label} max preset {st}: {pmax}"
    assert pmax.get("total_mb", 0) >= p1t.get("total_mb", 0), f"{label} max covers all catalog content"
    st, cat_j, _, _ = req_json(f"{base}/api/catalog")
    torrent_items = [it for it in cat_j.get("items", []) if it.get("torrent_url")]
    assert len(torrent_items) >= 1, f"{label} catalog has no kiwix torrent_url"
    assert all(str(t["torrent_url"]).endswith(".zim.torrent") for t in torrent_items), f"{label} torrent_url format"
    print(f"  [OK] Presets 16 GB–1 TB/MAX, 1TB=953674 MiB usable & {len(torrent_items)} Kiwix .torrent URLs")

    # 7. New v3/v4 Features: Wiped USB Plan, Diagnostics PDF data, Map Journal GPX/KML/CoT, Doc Studio, Community /pano, Kiosk PIN
    st, plan_j, _, _ = req_json(f"{base}/api/downloads/plan", method="POST", payload={"ids": ["runtime_kiwix"], "night_mode": True, "save": True})
    assert st == 200 and plan_j.get("ok") and plan_j["plan"]["night_mode"] is True, f"{label} downloads/plan {st}"
    st, mj_j, _, _ = req_json(
        f"{base}/api/field/map-journal",
        method="POST",
        payload={"title": "Su Kaynağı", "note": "Güneş pusulalı ölçüm", "category": "water", "lat": 39.921, "lon": 32.861, "bearing_deg": 140},
    )
    assert st == 200 and mj_j.get("ok"), f"{label} map-journal {st}"
    for ext, needle in [("export.gpx", "<wpt "), ("export.kml", "<Placemark>"), ("export.cot", "<events>")]:
        st, _, _, body_x = req_json(f"{base}/api/field/map-journal/{ext}")
        assert st == 200 and needle in body_x, f"{label} map-journal {ext} {st}"
    st, doc_j, _, _ = req_json(f"{base}/api/docs/records", method="POST", payload={"template": "damage", "title": "Tutanak 1", "payload": {"location": "Merkez"}})
    assert st == 200 and doc_j.get("ok"), f"{label} docs/records {st}"
    st, _, _, pano_html = req_json(f"{base}/pano")
    assert st == 200 and "SIĞINAK" in pano_html, f"{label} /pano {st}"
    st, comm_j, _, _ = req_json(f"{base}/api/community/posts", method="POST", payload={"sender": "Komşu-A", "category": "water_safe", "text": "Depo dolu", "lat": 39.93, "lon": 32.87})
    assert st == 200 and comm_j.get("ok"), f"{label} community/posts {st}"
    st, diag_j, _, _ = req_json(f"{base}/api/system/diagnostics-report")
    assert st == 200 and diag_j.get("disk_writable") is True and len(diag_j.get("report_sha256", "")) == 64, f"{label} diagnostics {st}"
    st, lock_j, _, _ = req_json(f"{base}/api/kiosk/lock", method="POST", payload={"pin": "2468", "high_contrast": True})
    assert st == 200 and lock_j.get("kiosk_enabled") is True, f"{label} kiosk/lock {st}"
    st_blk, _, _, _ = req_json(f"{base}/api/settings", method="POST", payload={"lang": "en"})
    assert st_blk == 423, f"{label} expected 423 KIOSK_LOCKED got {st_blk}"
    st_unl, _, _, _ = req_json(f"{base}/api/kiosk/unlock", method="POST", payload={"pin": "2468"})
    assert st_unl == 200, f"{label} kiosk/unlock {st_unl}"
    print(f"  [OK] Planner, Map Journal GPX/KML/CoT, Doc Studio, Community /pano, Diagnostics & Kiosk PIN")

    # 8. Clean stop-all
    req_json(f"{base}/api/services/stop-all", method="POST", payload={})


def wait_port(port: int, timeout_s: float = 25.0) -> bool:
    deadline = time.time() + timeout_s
    while time.time() < deadline:
        try:
            with socket.create_connection(("127.0.0.1", port), timeout=0.4):
                st, j, _, _ = req_json(f"http://127.0.0.1:{port}/api/status", timeout=1.5)
                if st == 200 and isinstance(j, dict):
                    return True
        except Exception:
            pass
        time.sleep(0.25)
    return False


def main():
    skip_wine = "--skip-wine" in sys.argv
    if not LINUX_BIN.is_file():
        print(f"MISSING {LINUX_BIN}", file=sys.stderr)
        sys.exit(2)

    tmp_dir = Path(tempfile.mkdtemp(prefix="siginak_v3_airgap_"))
    try:
        # 1. Native Linux Portable Release
        usb_lin = tmp_dir / "usb_linux"
        iso_sha_lin = seed_isolated_usb(usb_lin)
        env_lin = os.environ.copy()
        env_lin["SIGINAK_USB_ROOT"] = str(usb_lin)
        env_lin["SIGINAK_PORT"] = "18981"
        env_lin["SIGINAK_HTTPS_PORT"] = "18982"
        env_lin["SIGINAK_HEADLESS"] = "1"
        env_lin["XDG_CONFIG_HOME"] = str(tmp_dir / "cfg_lin")
        log_lin = open(tmp_dir / "linux.log", "wb")
        proc_lin = subprocess.Popen(
            [str(LINUX_BIN), "--headless"],
            env=env_lin,
            stdout=log_lin,
            stderr=subprocess.STDOUT,
        )
        try:
            if not wait_port(18981, 20.0):
                raise RuntimeError("Linux headless failed to start:\n" + (tmp_dir / "linux.log").read_text(errors="replace"))
            verify_v3_portal("http://127.0.0.1:18981", "LINUX", usb_lin, iso_sha_lin)
        finally:
            proc_lin.terminate()
            try:
                proc_lin.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc_lin.kill()
            log_lin.close()

        # 2. Windows PE Portable Release under Wine (if wine exists and not skipped)
        if not skip_wine and WINDOWS_EXE.is_file() and shutil.which("wine"):
            usb_win = tmp_dir / "usb_win"
            iso_sha_win = seed_isolated_usb(usb_win)
            wpfx = tmp_dir / "wineprefix"
            wpfx.mkdir(parents=True, exist_ok=True)
            env_win = os.environ.copy()
            env_win["WINEPREFIX"] = str(wpfx)
            env_win["WINEDEBUG"] = "-all"
            env_win["DISPLAY"] = ""
            env_win["SIGINAK_USB_ROOT"] = f"Z:{str(usb_win)}".replace("/", "\\")
            env_win["SIGINAK_PORT"] = "18983"
            env_win["SIGINAK_HTTPS_PORT"] = "18984"
            env_win["SIGINAK_HEADLESS"] = "1"
            log_win = open(tmp_dir / "wine.log", "wb")
            proc_win = subprocess.Popen(
                ["wine", str(WINDOWS_EXE), "--headless"],
                env=env_win,
                stdout=log_win,
                stderr=subprocess.STDOUT,
            )
            try:
                if not wait_port(18983, 35.0):
                    raise RuntimeError("Wine Windows headless failed to start:\n" + (tmp_dir / "wine.log").read_text(errors="replace"))
                verify_v3_portal("http://127.0.0.1:18983", "WINDOWS_WINE", usb_win, iso_sha_win)
            finally:
                proc_win.terminate()
                try:
                    proc_win.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    proc_win.kill()
                subprocess.run(["wineserver", "-k"], env=env_win, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                log_win.close()
        else:
            print("NOTE: Wine or SIGINAK_WINDOWS.exe skipped")

        print("\nALL_V3_AIRGAP_E2E_PASSED")
    finally:
        shutil.rmtree(tmp_dir, ignore_errors=True)


if __name__ == "__main__":
    main()

