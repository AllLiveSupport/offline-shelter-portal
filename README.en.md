# 🛡️ SIĞINAK PORTAL / OFFLINE SURVIVAL & KNOWLEDGE SYSTEM (EN — US / UK / CA / AU Edition)

> 🌐 **Languages:** [🇹🇷 Türkçe](README.md) · **🇬🇧🇺🇸 English** · [🇪🇸 Español](README.es.md) · [🇷🇺 Русский](README.ru.md)  
> ⚖️ **Legal Notice:** [DISCLAIMER.md](DISCLAIMER.md) · 🔐 **Security & Takedown:** [SECURITY.md](SECURITY.md) · 📜 **Licenses:** [Code: GNU GPL-3.0](LICENSE) · [Docs: CC BY-SA 4.0](LICENSE-DOCS.md) · 🙏 **Credits:** [CREDITS.md](CREDITS.md)

[![Code License: GPL v3](https://img.shields.io/badge/Code%20License-GPLv3-blue.svg)](LICENSE)
[![Docs License: CC BY-SA 4.0](https://img.shields.io/badge/Docs%20License-CC%20BY--SA%204.0-lightgrey.svg)](LICENSE-DOCS.md)
[![Maps Data: OpenStreetMap ODbL](https://img.shields.io/badge/Map%20Data-OSM%20ODbL%20%2B%20SRTM%20PD-green.svg)](02_HARITALAR_VE_POI/Web_Harita/data/README.md)
[![Offline First: Zero Telemetry](https://img.shields.io/badge/Telemetry-Zero%20%2F%20Air--Gap-orange.svg)](SECURITY.md)

> [!CAUTION]
> **LEGAL, MEDICAL & TELECOM DISCLAIMER:** This software and guide are provided strictly for educational and disaster-preparedness reference; they do not constitute licensed medical, pharmaceutical, legal, or emergency advice. In emergencies, dial `911` (US/CA), `999`/`112` (UK/EU), or `000` (AU). Radio & LoRa transmitters are governed by FCC, Ofcom, ISED, ACMA, and BTK/KEGM—encrypted traffic on amateur radio bands is unlawful in most jurisdictions. Medication/flora databases and local/uncensored LLMs can hallucinate or misread barcodes/scans—never consume wild plants/fungi based solely on software or AI output. External links point only to public/official or open-access sources not hosted here. Full text: **[DISCLAIMER.md](DISCLAIMER.md)**.

**Scenario:** The internet, cellular networks, and electrical grid have failed. All you have is a pre-prepared portable USB/SSD archive, solar/LiFePO4 power, and off-grid radios. A 10-layer resilience blueprint paired with a zero-telemetry cross-platform offline desktop portal.

---

## 💻 SIĞINAK PORTAL (`siginak-app`) & Standalone Offline Map (`acil-harita-app`)

Beyond a static markdown handbook, this repository includes a full **single-binary offline command portal** for **Linux (`x86_64` & `ARM64` Headless SBC)**, **Windows (`x86_64`)**, and **local Wi-Fi mobile browsers**:

### Core Capabilities
- **Smart First-Run Kit & USB Setup Wizard (`16 GB – 1 TB / MAX`):** Detects drive capacity (in GiB vs retail GB) and builds tailored kits (`Disaster`, `Medical`, `Education`, `Kiosk`, `Full Archive`) while preserving 10% free disk safety headroom. Features multi-mirror HTTP + native **BitTorrent P2P** downloading, "Fit-to-Space" priority planning, `.torrent` export for remote PCs, automatic hotplug disk recognition, and missing runtime auto-repair.
- **Offline Knowledge, OCR, Neural Translation & Hands-Free Voice AI:**
  - **Kiwix + Universal Search + LAN OPDS:** Serves Wikipedia, Wikimed, iFixit, PhET, Project Gutenberg, and TED `.zim` archives offline.
  - **PDF Reader & Multi-Core OCR:** `PDF.js` reader paired with `PyMuPDF + Tesseract + OCRmyPDF` to convert scanned PDFs into searchable documents (`_OTOMATIK_OCR`).
  - **Bidirectional 9-Language NMT (`Argos Translate` / `CTranslate2`):** Instant inline translation when selecting text inside PDFs.
  - **Hybrid PDF RAG (`FTS5` + `BGE-M3`) & Local LLM/Vision (`KoboldCpp`):** `Qwen3 / Qwen3.5`, `MedGemma 2`, `Phi-4-mini`, `Dolphin`, plus **Hands-Free Voice Mode (`whisper.cpp` STT + `Piper` EN/TR TTS)**.
- **Offline Turkey Emergency Atlas (`81 Provinces / 207,926 POIs`) & World Layers:**
  - Includes an **already-embedded, repository-ready** OpenStreetMap + NASA SRTM Turkey emergency atlas (`web_harita_core.tar.gz` + `02_HARITALAR_VE_POI/Web_Harita/`) that runs out of the box without any multi-GB download (`© OpenStreetMap contributors ODbL`, `NASA/USGS SRTM Public Domain`).
  - Supports **MGRS / UTM / DD** coordinates, **GPX / KMZ / ATAK `.cot`** export, obstacle-aware **A\* street routing**, **SRTM DEM hillshade & RF Line-of-Sight (LoS)**, Map Field Journal, Sun Compass, and optional Protomaps `.pmtiles` (`world_cities_z0_z8`, `emea_street_z0_z14`, `GeoNames FTS5`).
- **BioMed, Encrypted Health Vault & Document Studio:**
  - **Offline Pill & GS1 DataMatrix Scanner (`pill_catalog.db` + `ZXing WASM`):** Searches OpenFDA NDC, NIH Pillbox, and Turkish İTS catalogs *(informational reference only)*.
  - **Flora & Fungi Toxicology (`flora_fungi.db`):** Cross-checks DanishFungi data with lethal lookalike warnings.
  - **Client-Side AES-256-GCM Family Health Vault (`.sgvault`) + FHIR + Printable QR Emergency Cards**, START Triage & CBRN calculators, and printable Disaster Document Studio.
- **Radio, SDR, Mesh & Storage Utilities:**
  - **Meshtastic (`TAKPacket` CASEVAC) + Reticulum (`RNS/LXMF`) + SatDump (`Meteor-M2` LRPT) + Morse / RF Electronics Lab**.
  - Bundled **`IT-Tools`** (`/it-tools/`) and **`CyberChef`** (`/cyberchef/`), PIN-gated **LAN Wi-Fi Hotspot & QR Community Board**, Teacher/Supervisor PIN **Kiosk Mode**, **Disk Clone Sync**, **Ed25519 + SHA-256 signed `.siginak-update`** bundles, printable **PDF Diagnostic Reports**, and **Ventoy Dual-Partition Rescue USB** guides.

### What Is Included in Git vs Excluded (Map & Data Hygiene)
- **Tracked in Git (~53 MiB total, every file `< 9 MiB`):** Source code ([`siginak-app/`](siginak-app/), [`acil-harita-app/`](acil-harita-app/)), installers/CI ([`packaging/`](packaging/), [`.github/`](.github/)), air-gap tests ([`tests/`](tests/)), and the lightweight OSM/SRTM Turkey emergency atlas ([`02_HARITALAR_VE_POI/Web_Harita/`](02_HARITALAR_VE_POI/Web_Harita/) + `web_harita_core.tar.gz`).
- **Excluded via [`.gitignore`](.gitignore):** Multi-GB user archives (`.zim`, `.gguf`, `.onnx`, `.apk`, `.pdf`), local runtime state (`SIGINAK_DURUM/`), large OSM `.pmtiles`/route graphs (`turkey_vector.pmtiles` ~1.2 GB, `turkey_routes.bin` ~183 MB, `emea_street_z0_z14.pmtiles` ~28 GB — fetched via Portal or see [Web_Harita/data/README.md](02_HARITALAR_VE_POI/Web_Harita/data/README.md)). *Third-party commercial satellite tiles (`turkey_satellite.pmtiles`, ~3.7 GB) are never uploaded to GitHub due to copyright restrictions and asset size limits.*

### Build & Test from Source
```bash
# 1) Build & typecheck Zero-CDN frontend
cd siginak-app/frontend
npm ci && npx tsc --noEmit && npm run build
cd ../..

# 2) Run Rust unit tests
cargo test --manifest-path siginak-app/Cargo.toml
cargo test --manifest-path acil-harita-app/Cargo.toml

# 3) Build desktop release binaries (Linux requires libwebkit2gtk-4.1-dev libgtk-3-dev)
cargo build --release --manifest-path siginak-app/Cargo.toml
cargo build --release --manifest-path acil-harita-app/Cargo.toml

# 4) Headless ARM64 / Raspberry Pi SBC build (zero GUI/GTK deps)
cargo build --release --no-default-features --manifest-path siginak-app/Cargo.toml

# 5) Full multi-distro/Windows packaging: see packaging/package_in_container.sh & .github/workflows/build.yml
```

---

## 📑 Table of Contents

- [System Architecture](#system-architecture)
- [Layer 0 — First 72 Hours Protocol (S.T.O.P. · FEMA X-Code · Priorities)](#layer-0)
- [Layer 1 — Kiwix, Rich-Media Web/Video Archivers & Internet-in-a-Box (IIAB)](#layer-1)
- [Layer 2 — Offline Worldwide Maps & POIs (OsmAnd · USGS TopoView · Geofabrik)](#layer-2)
- [Layer 3 — Multi-Layer Off-Grid Comms (PACE · Meshtastic · FCC/Ofcom/ISED/ACMA · HF · NOAA/SatDump)](#layer-3)
- [Layer 4 — Portable USB Uncensored Fast AI + Offline PDF RAG](#layer-4)
- [Layer 5 — Free Survival, Medical & Engineering PDF Libraries](#layer-5)
- [Layer 6 — Regional Disasters, Wildlife Hazards & Edible Flora (NA / UK / AU)](#layer-6)
- [Layer 7 — Field Medicine (SLEP · WHO ORS), Sanitation, Water, Shelter, Weather & Food Production](#layer-7)
- [Layer 8 — Survival Psychology, Group Leadership, Watch Schedules, Barter & 3-Layer EDC](#layer-8)
- [Layer 9 — Cybersecurity, DIY Faraday Cage, Document Backup & LiFePO4 Power](#layer-9)
- [4-Week Action Plan & Verified Link Index](#action-plan)

---

<a id="system-architecture"></a>
## 🗺️ SYSTEM ARCHITECTURE — 10-Layer Resilience

```mermaid
flowchart TD
    A["☁️ GRID + INTERNET DOWN"] --> B & C & D & E & F & G & H & I & J & K
    B["⚡ LAYER 0\nFirst 72 Hours\nS.T.O.P. · FEMA X-Code"]
    C["📚 LAYER 1\nKiwix + IIAB\n+ ArchiveBox · Browsertrix"]
    D["🗺️ LAYER 2\nOffline Global Maps\nOsmAnd · USGS · Geofabrik"]
    E["📡 LAYER 3\nOff-Grid Comms\nPACE · Meshtastic · HF · NWR"]
    F["🤖 LAYER 4\nPortable Uncensored AI + RAG\nOllama · MoE · PocketPal"]
    G["📖 LAYER 5\nPublic-Domain PDF Vaults\nSurvivor Library · Army Manuals"]
    H["🧭 LAYER 6\nRegional Hazards & Flora\nLyme · Vipers · Poison Ivy"]
    I["🩺 LAYER 7\nMedicine · Water · Weather\nSLEP · ORS · Zeer Pot"]
    J["🧠 LAYER 8\nPsychology · Watch · Barter\nLeadership · 3-Layer EDC"]
    K["🔐 LAYER 9\nCybersec · Faraday · Power\nVeraCrypt · OTP · LiFePO4"]
    B & C & D & E & F & G & H & I & J & K --> Z["✅ FULLY RESILIENT INDIVIDUAL & COMMUNITY"]
```

---

<a id="layer-0"></a>
## ⚡ LAYER 0 — FIRST 72 HOURS CRISIS PROTOCOL

### 0.1 Core Rules: S.T.O.P. & Rule of Threes
* **S — Stop:** Halt immediately when lost or overwhelmed to prevent compounding mistakes.
* **T — Think:** Assess injuries, group members, and immediate tools/resources.
* **O — Observe:** Scan weather, terrain, hazards, shelter, and water indicators.
* **P — Plan:** Build a step-by-step priority plan before acting.

**Rule of Threes:** **3 minutes** without air (or massive hemorrhage) · **3 hours** without shelter in severe weather · **3 days** without water · **3 weeks** without food.

### 0.2 First 72 Hours Timeline

| Time Window | Mandatory Actions |
|-------------|-------------------|
| **0–10 Minutes** | Ensure life safety and stop massive bleeding (**MARCH PAWS**). Shut off gas, main breaker, and water valves if structurally damaged. Put on sturdy boots; grab headlamps and Get-Home Bag (GHB). |
| **10–60 Minutes** | Fill bathtubs, sinks, and clean containers before municipal water pressure drops. Execute family check-in / rally plan. Switch phones to Low Power / Airplane Mode (GPS still works offline!). |
| **1–24 Hours** | Activate **PACE** comms schedule. Establish thermal shelter/insulation. Use **OsmAnd** offline maps to locate nearest hospitals, pharmacies, water sources, and fuel stations. |
| **24–72 Hours** | Ration water and food transparently. Dig sanitation cat-holes/latrines **at least 30 meters (100 ft) downhill** from any water source. Establish a 2-person rotating security watch. |

### 0.3 FEMA Search & Rescue (SAR) "X-Code" Marking
```
          [Exit Date & Time]
                  \   /
[Team / Unit ID]    X     [Hazards: Gas, Collapse, Hazmat]
                  /   \
          [Live: 2-L / Dead: 0-D]
```
- **Single Slash (`/`):** Search currently in progress. **Completed `X`:** Team exited; quadrants record Exit Time (top), Team ID (left), Hazards (right), Live/Dead victim count (bottom).

---

<a id="layer-1"></a>
## 📚 LAYER 1 — Kiwix, Rich-Media Web/Video Archivers & Internet-in-a-Box (IIAB)

### 1.1 Kiwix Official Hubs & Essential ZIM Files
- **Desktop & Mobile Apps:** https://kiwix.org/en/download/ · **F-Droid Android:** https://f-droid.org/packages/org.kiwix.kiwixmobile/
- **Browse Catalog:** https://library.kiwix.org · **Direct HTTP/Torrent Directory:** https://download.kiwix.org/zim/ · **Prepper Packs:** https://get.kiwix.org/

> [!TIP]
> Download large ZIM files (`maxi` = with images, `nopic` = text only ~75% smaller, `mini` = intros ~95% smaller) using `.torrent` / Magnet links via `aria2c`:
> ```bash
> aria2c --seed-time=0 "https://download.kiwix.org/zim/wikipedia/wikipedia_en_all_nopic_<DATE>.zim.torrent"
> ```

| Tier | ZIM File / Directory | Directory (`download.kiwix.org/zim/...`) | Content | Approx. Size |
|------|----------------------|------------------------------------------|---------|--------------|
| 🔴 Tier 1 | `wikipedia_en_all_nopic` | `/wikipedia/` | Full English Wikipedia (7M+ articles, text) | ~22–40 GB |
| 🔴 Tier 1 | `wikimed_en_all` | `/wikipedia/` or `/other/` | Complete offline medical encyclopedia | ~2.5 GB |
| 🔴 Tier 1 | `ifixit_en_all` | `/ifixit/` | Step-by-step repair manuals for tools, engines, electronics | ~3.5 GB |
| 🔴 Tier 1 | `wiktionary_en_all_nopic` | `/wiktionary/` | Complete dictionary & thesaurus | ~3 GB |
| 🔴 Tier 1 | `wikibooks_en_all_nopic` | `/wikibooks/` | Free textbooks (knots, mechanics, science) | ~4 GB |
| 🟠 Tier 2 | **Appropedia** | `/appropedia/` | Appropriate tech: water filters, solar, biogas, farming | ~1–3 GB |
| 🟠 Tier 2 | **Stack Exchange** | `/stack_exchange/` | `amateurradio`, `electronics`, `diy`, `gardening`, `outdoors`, `stackoverflow` | Varies |
| 🟠 Tier 2 | **Ready.gov** & **Low-Tech Mag** | `library.kiwix.org` | Official FEMA disaster docs & off-grid engineering | ~1 GB |
| 🟠 Tier 2 | **PhET** & **WikiHow** | `/phet/` · `/wikihow/` | Interactive STEM simulations + illustrated how-to guides | ~1–15 GB |
| 🟢 Tier 3 | `wikipedia_en_all_maxi` | `/wikipedia/` | Full English Wikipedia WITH all images/diagrams | ~115–120 GB |
| 🟢 Tier 3 | `gutenberg_en_all` | `/gutenberg/` | 70,000+ public-domain classic & technical books | ~60 GB |

### 1.2 Open-Source Software to Archive Full Websites (Images, Video, Audio, Text & Structure)

Standard `wget` misses streaming video, audio, and JavaScript apps. Use these open-source tools to preserve **rich media + complete site structure** offline:

| Tool | What It Captures | Output / Playback | Official Link |
|------|------------------|-------------------|---------------|
| **ArchiveBox** | ✅ **All-in-one:** HTML, CSS/JS, **images, video & audio (via `yt-dlp`)**, PDF, PNG, SingleFile, WARC, Git repos | Self-hosted Wayback Machine UI (`localhost:8000`) | https://github.com/ArchiveBox/ArchiveBox · https://archivebox.io |
| **Browsertrix Crawler** + **ReplayWeb.page** | ✅ **Interactive JS sites, embedded video/audio, logins & full site tree** | Portable `.wacz`/`.warc` replayed offline in browser via ReplayWeb.page | https://github.com/webrecorder/browsertrix-crawler · https://replayweb.page |
| **openZIM `youtube2zim`** | ✅ **YouTube channels/playlists:** videos (`mp4`/`webm`), audio, thumbnails, subtitles, navigation | Packs directly into a **Kiwix `.zim`** file! | https://github.com/openzim/youtube |
| **Tube Archivist** + **`yt-dlp`** | ✅ **Video & audio archive:** full channels, `.mp4`/`.mp3`, subtitles, full-text transcript search | Local self-hosted media server | https://github.com/tubearchivist/tubearchivist · https://github.com/yt-dlp/yt-dlp |
| **Zimit (`openzim/zimit`)** | ✅ Headless-browser crawl of any modern website directly into `.zim` | Standard Kiwix `.zim` file | https://zimit.kiwix.org · https://github.com/openzim/zimit |
| **SingleFile / SingleFileZ** | ✅ Single page with CSS, images, fonts, embedded media | One self-contained `.html` or `.htmlz` file | https://github.com/gildas-lormeau/SingleFile |
| **Monolith** | ✅ Bundles HTML, CSS, JS, and images into one single file | Portable single `.html` | https://github.com/Y2Z/monolith |
| **HTTrack** / **`wget --mirror`** | ✅ Static websites with directory hierarchy and images | Local `index.html` tree (+ `zimwriterfs` to ZIM) | https://www.httrack.com/ |

```bash
# 1) ArchiveBox quick start (Docker Compose):
mkdir -p ~/archivebox/data && cd ~/archivebox
curl -O https://raw.githubusercontent.com/ArchiveBox/ArchiveBox/dev/docker-compose.yml
docker compose run --rm archivebox init && docker compose up -d

# 2) Convert an entire YouTube survival/medical channel into an offline Kiwix .zim:
docker run --rm -v $(pwd)/output:/output openzim/youtube \
  youtube2zim --api-key "<YOUTUBE_API_KEY>" --type channel --id "<CHANNEL_ID>"

# 3) Archive a playlist with video, audio & embedded subtitles using yt-dlp:
yt-dlp -f "bv*+ba/b" --write-subs --sub-langs "en" --embed-subs -o "%(playlist)s/%(title)s.%(ext)s" "PLAYLIST_URL"
```

### 1.3 Internet-in-a-Box (IIAB) on Raspberry Pi
Turns a Raspberry Pi 4/5 + SSD into a community Wi-Fi portal hosting **Kiwix ZIMs + OpenStreetMap `.mbtiles` vector maps**:
```bash
curl iiab.io/install.txt | bash   # Admin UI: http://box.lan/admin
```
Or DIY node blueprint: https://github.com/JoshKappler/survival-station

---

<a id="layer-2"></a>
## 🗺️ LAYER 2 — Offline Worldwide Maps & POIs (Hospitals, Pharmacies, Fuel, Markets)

Internal phone GPS chips work completely offline once regional maps are downloaded:
1. **OsmAnd** (https://osmand.net · F-Droid): Download country/state Standard Maps → Search offline by Category (**Hospital, Pharmacy, Fuel, Supermarket, Police, Shelter**).
2. **Organic Maps** (https://organicmaps.app) & **Gaia GPS** (https://www.gaiagps.com/): Fast open-source and backcountry topo apps.
3. **USGS TopoView (USA Free GeoPDF/GeoTIFF):** Download 7.5-minute topographic quadrangles via https://ngmdb.usgs.gov/topoview/ or **https://www.usgs.gov/**.
4. **Geofabrik (Raw Country OSM Data):** https://download.geofabrik.de/ — `.osm.pbf` / `.shp.zip` for QGIS filtering (`amenity=hospital`, `amenity=pharmacy`).
5. **HDX Health Facilities:** https://data.humdata.org — Clean country GeoPackage datasets.
6. **Paper Topo Maps:** Print regional 1:24k/1:25k/1:50k quads from **OpenTopoMap** (https://opentopomap.org) or USGS/OS Maps and waterproof-seal them.

---

<a id="layer-3"></a>
## 📡 LAYER 3 — Multi-Layer Off-Grid Comms (PACE · Meshtastic · Amateur Radio · HF · Weather)

### 3.1 PACE Plan, ICS-213 & Dead Drops
- **P (Primary):** Cell / local VHF repeater. **A (Alternate):** License-free **Meshtastic** (`US` / `EU_868` / `ANZ`) or GMRS / FRS / PMR446 / AU UHF CB. **C (Contingency):** **HF Radio (Winlink / JS8Call)** or **Garmin inReach** satellite. **E (Emergency):** Physical **Dead Drop** + **One-Time Pad (OTP)** + 3-tier family rally points.
- Schedule fixed check-in windows (e.g., `08:00` and `20:00` for 15 min) to save batteries. Use **ICS-213** structured forms on Winlink/packet nets. On Dead Drops, always check a pre-arranged visual indicator before approaching.

### 3.2 Regional Licensing, Meshtastic Bands & Calling Frequencies

| Jurisdiction | Amateur License Tiers | License-Free / Class Voice | Meshtastic Band | VHF Simplex / APRS |
|--------------|-----------------------|----------------------------|-----------------|--------------------|
| **🇺🇸 USA (FCC)** | Technician · General · Extra | FRS (no license) · MURS · **GMRS** (family license, 462/467 MHz) | **`US`** (`902–928 MHz`, up to 1W) | `146.520 MHz` / `144.390 MHz` |
| **🇨🇦 Canada (ISED)** | Basic · Basic w/ Honours · Advanced | FRS · GMRS (2W max) | **`US`** (`902–928 MHz`) | `146.520 MHz` / `144.390 MHz` |
| **🇬🇧 UK (Ofcom)** | Foundation (10W) · Intermediate (50W) · Full (400W) | **PMR446** (500 mW) | **`EU_868`** (`863–870 MHz`, 1–10% duty cycle) | `145.500 MHz` / `144.800 MHz` |
| **🇦🇺 Australia (ACMA)** | Foundation · Standard · Advanced | **UHF CB** (`476.425–477.4125 MHz`, 80 ch) | **`ANZ`** (`915–928 MHz`) | `146.500 MHz` / `145.175 MHz` |

- **Meshtastic Hardware:** **Heltec LoRa 32 V3** (~\$25), **LilyGO T-Beam V1.2** (~\$35), **LilyGO T-Echo** (~\$45), **RAK WisBlock** (~\$60, best for solar rooftop relays). Flash at https://flasher.meshtastic.org; use **AES-256** private channels (+ ATAK integration).
- **NOAA Weather Radio (USA NWR — Terrestrial VHF Active!):** Continuous NWS broadcasts & SAME alerts on **162.400, 162.425, 162.450, 162.475, 162.500, 162.525, 162.550 MHz**.

### 3.3 HF Digital Modes, AREDN & 2025/2026 Weather Satellite Update
- **Winlink (Radio Email):** VARA HF / ARDOP / Packet via RMS Gateways or direct P2P using **Digirig Mobile** (~\$50) / SignaLink USB: https://winlink.org/WinlinkExpress · https://winlink.org/RMSChannels
- **JS8Call (`-24 dB` Weak Signal + Relay):** `7.078` (40m) / `14.078 MHz` (20m) → https://js8call.com
- **FreeDV (Digital HF Voice):** https://freedv.org · **APRS:** Direwolf (https://github.com/wb2osz/direwolf), YAAC (https://www.ka2ddo.org/ka2ddo/YAAC.html), APRSdroid (https://aprsdroid.org)
- **NVIS (0–300 mile regional HF):** Low 40m/80m dipole hung 15–25 ft high bounces signals straight down over mountains.
- **AREDN High-Speed IP Mesh:** https://www.arednmesh.org
- **Satellite Messengers:** **Garmin inReach Mini 2** (Iridium), Zoleo, SPOT X, Iridium 9555, Starlink Portable.

> [!IMPORTANT]
> **2025/2026 SATELLITE UPDATE:** Legacy analog **NOAA-18** (June 2025), **NOAA-15**, and **NOAA-19** (August 2025) satellites were **decommissioned** (`WXtoImg` no longer receives live NOAA APT). Tune RTL-SDR + V-Dipole/QFH to **Meteor-M2-3 / M2-4** digital **LRPT at 137.9 MHz** using **SatDump** (https://github.com/SatDump/SatDump)!

---

<a id="layer-4"></a>
## 🤖 LAYER 4 — Portable USB Uncensored Fast AI + Offline PDF RAG

- **Abliterated / Heretic vs Dolphin:** Abliteration removes refusal vectors surgically while preserving reasoning; Dolphin is trained cleanly without guardrails.
- **MoE Speed Secret:** **Qwen3-30B-A3B** (30.5B total / **3.3B active**) or **Gemma 4 26B-A4B** delivers 30B-class intelligence at 3–4B token speed *(full weight file must fit in RAM/VRAM)*.

| Model | Total / Active | Min RAM/VRAM | Speed | Uncensored | Best For |
|-------|----------------|--------------|-------|------------|----------|
| **`phi4-mini`** | 3.8B | 4 GB | ⚡⚡⚡⚡⚡ | Partial | Raspberry Pi 5 / old laptops |
| **`qwen3:8b-instruct-abliterated`** | 8B | 6–8 GB | ⚡⚡⚡⚡ | ✅ Full | **#1 for 8 GB RAM laptops** |
| **`dolphin3`** (8B) | 8B | 6–8 GB | ⚡⚡⚡⚡ | ✅ Full | Coding & general tasks |
| **`huihui_ai/gemma3-abliterated:12b`** | 12B | 10–12 GB | ⚡⚡⚡ | ✅ Full | Balanced mid-tier GPUs |
| **`qwen3-14b-abliterated` (`Q4_K_M`)** | 14B | 12 GB | ⚡⚡⚡ | ✅ Full | **16 GB RAM daily powerhouse** |
| **`Qwen3-30B-A3B` (MoE Abliterated)** | 30.5B / 3.3B | 18–24 GB | ⚡⚡⚡⚡ | ✅ Full | Fast 30B-level reasoning |
| **`Qwen3.8-27B-Uncensored`** / **`Gemma 4 31B Heretic`** | 27–31B | 20–24 GB | ⚡⚡ | ✅ Full | RTX 3090/4090/5090 / 32GB Mac |

**GGUF Sources:** `bartowski` (https://huggingface.co/bartowski) · `cognitivecomputations` (https://huggingface.co/cognitivecomputations) · `huihui-ai` · `NousResearch`. Keep `llama.cpp`/Ollama/LM Studio updated (mid-2026+) and set `OLLAMA_CONTEXT_LENGTH=16384`.

```bat
:: Windows Portable USB (start-ollama.bat on fast USB SSD e.g. Samsung T7)
@echo off
set OLLAMA_MODELS=%~d0\ollama\models
set OLLAMA_HOST=127.0.0.1:11434
set OLLAMA_CONTEXT_LENGTH=16384
"%~d0\ollama\ollama.exe" serve
```
```bash
# Pre-pull models + local RAG embedding model before going offline:
ollama pull qwen3:8b-instruct-abliterated && ollama pull mxbai-embed-large
# Connect Open WebUI (ghcr.io/open-webui/open-webui:main) -> Admin > Documents -> Embedding: Ollama (mxbai-embed-large)
# Upload your survival/medical PDFs to Workspace > Knowledge for grounded offline Q&A!
```
**Other Tools:** **LM Studio** (https://lmstudio.ai) · **Jan** (https://jan.ai) · **Doomsday OS** (https://github.com/cartesia-one/doomsday-os) · **PocketPal AI (Android/iOS offline GGUF runner!)** (https://github.com/a-ghorbani/pocketpal-ai).

---

<a id="layer-5"></a>
## 📖 LAYER 5 — Official Agency, Public-Domain & Open-License PDF Libraries

> [!NOTE]
> **Copyright & Link Policy:** No third-party copyrighted PDFs are hosted in this repository. Only official public-agency educational guides, Creative Commons / open-access textbooks, and verified public-domain libraries are linked below.

| Resource | Content & Provenance | Direct URL |
|----------|----------------------|------------|
| **Survivor Library** | 13,000+ public-domain (pre-1923 & government) PDFs: agriculture, medicine, blacksmithing, chemistry | https://www.survivorlibrary.com/library-download.html |
| **CD3WD (Appropedia)** | Open appropriate technology, water engineering & farming archive | https://www.appropedia.org/CD3WD |
| **Lessons In Electric Circuits** | 6-volume open electronics & electrical engineering textbooks (*Design Science License*) | https://www.ibiblio.org/kuphaldt/electricCircuits/ |
| **Hesperian Health Guides** | *Where There Is No Doctor*, *Where There Is No Dentist*, *Midwives* (open health PDFs) | https://hesperian.org/books-and-resources/ |
| **US Army & Navy Public Domain** | `FM 3-05.70`, `FM 4-25.11`, `TC 4-02.3`, `NEETS` Modules (17 U.S.C. § 105 Public Domain) | https://armypubs.army.mil/ · https://archive.org/details/UsArmyFirstAidManualFm4-25.11 · https://archive.org/details/NEETSModule01 |
| **Wilderness & Tactical Medicine** | Aerie, Utah Wild Med U / AWLS, WEM, WMS Guidelines, **JTS CoTCCC (MARCH PAWS)** | https://www.aeriemedicine.com/textbook · https://awls.online · https://www.worldextrememedicine.com/education/free-resources · https://wms.org/wem/guidelines · https://jts.health.mil/index.cfm/PI_CPGs/cpgs |
| **Nuclear War Survival Skills** | Cresson Kearny (ORNL 1987 Public Domain PDF — fallout meters, shelters) | https://archive.org/details/NuclearWarSurvivalSkillsCressonKearny1987 · http://www.oism.org/nwss/ · https://www.survivorlibrary.com/library/nuclear-war-survival-skills.pdf |
| **FEMA, Gutenberg & FAO** | FEMA *Are You Ready?* PDF · Project Gutenberg public-domain classics · UN FAO Manuals | https://www.ready.gov/sites/default/files/2021-11/are-you-ready-guide.pdf · https://www.gutenberg.org · https://www.fao.org/publications |
| **ARRL Amateur Radio Books** | Antenna Book, License Manuals & Operating Guides | https://www.arrl.org/shop/books |

---

<a id="layer-6"></a>
## 🧭 LAYER 6 — Regional Disasters, Wildlife Hazards & Edible Flora (NA / UK / AU)

- **Regional Disasters:** **Tornadoes** (lowest interior room away from windows); **Hurricanes** (evacuate storm-surge zones early, beware Buys Ballot right-front quadrant); **Wildfires** (wool/cotton clothing, N95 smoke protection, defensible perimeter); **Blizzards** (stay with vehicle if stranded, crack downwind window for exhaust safety).
- **Ticks & Lyme Disease (*Ixodes*):** Grasp close to skin with fine-tipped tweezers and pull straight up steadily; disinfect. **NEVER** burn, crush, twist, or apply alcohol/petroleum jelly/oil.
- **Venomous Snakes (Rattlesnakes, Copperheads, Adders, AU Elapids):** Keep victim calm and immobilized; keep limb neutral/below heart (note: Australian elapids use pressure-immobilization bandaging per AU guidelines, whereas North American pit vipers do NOT use tight tourniquets—**never** cut, suck, or apply ice).
- **Toxic Plants:** Avoid **Poison Ivy / Oak / Sumac** (*"leaves of three, let it be"*), **Poison Hemlock** (white umbrella clusters + purple-spotted smooth stem), and milky-sap plants.
- **Reliable Edible Wild Plants (100% ID Only):** **Cattail (*Typha*)** (shoots, pollen, starchy rhizomes), **Broadleaf Plantain (*Plantago*)** (edible greens & wound poultice), **Dandelion**, **Stinging Nettle** (boil/cook to deactivate sting), **White Pine Needles** (vitamin C tea—verify it is true pine, not toxic Yew!).

---

<a id="layer-7"></a>
## 🩺 LAYER 7 — Field Medicine (SLEP · WHO ORS), Sanitation, Water, Weather & Food Production

- **SLEP & Stockpile:** Solid tablets (acetaminophen, ibuprofen, ciprofloxacin, doxycycline) stored cool/dry/dark stay potent years past expiration; **NEVER** use expired liquids, insulin, **tetracycline**, nitroglycerin, or epinephrine. Stock CAT tourniquets, Israeli bandages, chest seals, chlorhexidine/povidone-iodine, and 3–6 months of chronic prescriptions.
- **WHO Homemade ORS (Critical for Diarrhea/Dehydration):** **1 Liter** clean water + **6 level teaspoons (~40 g)** sugar + **1/2 level teaspoon (~3.5 g)** salt; stir completely *(exact salt limit matters!)*.
- **WHO/SPHERE Sanitation:** Locate latrines **at least 30 m (100 ft) downhill** from water sources, 15–50 m from camp; cover cat-holes (15–20 cm deep) immediately.
- **Water:** Pre-filter → Sawyer Squeeze / Berkey → **Boil** (1 min; 3 min above 1,500m / 5,000 ft) or unscented 5–6% **bleach** (**2 drops/L** clear, **4 drops/L** cloudy, wait 30 min) or **SODIS** (6+ hrs sun in clear PET bottle).
- **Shelter, Knots & Navigation:** 10–15 cm ground insulation (Debris Hut stays +10°C at -15°C outside); learn *Bowline, Clove Hitch, Taut-line, Figure-8, Sheet Bend, Prusik*. Use shadow-stick, analog watch, Polaris (NH) / Southern Cross (SH), and account for local magnetic declination.
- **Weather Forecasting & Buys Ballot's Law:** Cirrus (24–48h front), Cirrostratus halo (12–24h precip), Cumulonimbus anvil (thunderstorm). Falling barometer + backing wind = storm incoming. **Buys Ballot's Law (Northern Hemisphere):** Stand with your back to the wind → **low-pressure storm center is to your LEFT** (opposite in Southern Hemisphere).
- **Food Production & Non-Electric Preservation:** **Heirloom** (open-pollinated) seed jars; **Sprouting** lentils/mung/alfalfa in 3–5 days; **Zeer Pot** (nested unglazed clay pots + wet sand drops temp 15–30°F in dry heat); solar dehydration & hardwood smoking (never pine!).

---

<a id="layer-8"></a>
## 🧠 LAYER 8 — Survival Psychology, Leadership, Watch Schedule, Barter & 3-Layer EDC

- **Psychology & Group Dynamics:** Redirect shock into immediate concrete tasks; keep strict daily routines; assign skill-based leads (**Security, Logistics/Rations, Medical, Maintenance/Power**) and enforce transparent rationing.
- **Watch Schedule:** Minimum **2 guards** per post, 2–4 hr rotating shifts to cover the `03:00–05:00` circadian alertness trough; prioritize perimeter sightlines and passive trip alarms.
- **High-Demand Barter:** Coffee, tea, tobacco, high-proof alcohol, salt/sugar/honey, antibiotics/soap/bleach/N95s, BIC lighters, ferro rods, screws/nails, hand saws, heirloom seeds.
- **3-Layer EDC:** *Pocket* (multitool, BIC + ferro, flashlight, compass, whistle, Rite-in-the-Rain, 64GB USB) · *Get-Home Bag* (water + Sawyer, 3-day food, trauma/IFAK, paper topo map, Meshtastic node, 20Ah powerbank + 25W solar, 256GB SSD w/ ZIM+AI, cash) · *72h Home/Vehicle BOB* (shelter/tarp, -10°C bag, axe/saw, Berkey, amateur/GMRS/PMR radios, 500Wh+ LiFePO4 station, waterproof document copies).

---

<a id="layer-9"></a>
## 🔐 LAYER 9 — Cybersecurity, DIY Faraday Cage, Document Backup & LiFePO4 Power

- **DIY Faraday Cage (EMP / Solar CME):** Double-wall nested design: outer plastic/wood tote lined with overlapping copper/aluminum mesh → cardboard/foam insulator → sealed inner metal box / ESD bags for spare offline SSDs, laptop, radios, and MPPT controller.
- **Privacy & Crypto:** **Tails OS** (https://tails.net) · **VeraCrypt** hidden volumes (https://veracrypt.jp) · **KeePassXC** (https://keepassxc.org) · **CyberChef Offline HTML** (https://github.com/gchq/CyberChef/releases) · **One-Time Pad (OTP)** (truly random, key ≥ message, destroy page immediately after single use).
- **Document Backup:** Property deeds, insurance, IDs, medical records, and rally maps stored both waterproof physically and inside VeraCrypt containers.
- **Power:** 100–400W solar + MPPT + **100–200Ah LiFePO4** (2000–5000 cycles, safe indoors, 80–100% usable capacity); wire 12V/USB-C PD directly where possible.

---

<a id="action-plan"></a>
## 🗂️ 4-Week Action Plan

1. **Week 1:** Download **OsmAnd** state/country maps + **USGS/OS** paper topo quads + back up vital records.
2. **Week 2:** Build **Kiwix** library (`wikipedia_en`, `wikimed_en`, `ifixit`, `appropedia`) + archive video tutorials with **ArchiveBox / `yt-dlp` / `youtube2zim`** + download **Survivor Library** / **Hesperian** / **FM 3-05.70** PDFs.
3. **Week 3:** Load USB SSD with portable **Ollama** (`qwen3:8b-instruct-abliterated`, `mxbai-embed-large`) + **Open WebUI** RAG over your PDFs + **PocketPal AI** on mobile.
4. **Week 4:** Deploy 2x **Meshtastic** nodes + study for **FCC/Ofcom/ISED/ACMA** exam + stock **Sawyer** filter, **ORS** ingredients, 3–6 mo meds, heirloom seeds, DIY Faraday cage, and LiFePO4 solar power.

> **Legal & Security Reminder:** Review [DISCLAIMER.md](DISCLAIMER.md), [CONTRIBUTING.md](CONTRIBUTING.md), and [SECURITY.md](SECURITY.md) before use. Pull requests, medical errata, and dead-link/takedown reports are always welcome.

