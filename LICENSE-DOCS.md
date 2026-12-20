# 📜 Dual License Overview / Çift Lisans Yapısı

SIĞINAK PORTAL / Offline Survival Kit uses a **clean dual-license structure** to respect embedded copyleft software requirements while keeping all disaster-preparedness handbook guides freely shareable across the humanitarian/open-knowledge community:

---

## 1. Software Code, Desktop Portals & Build Scripts — GNU GPL-3.0

All original Rust, TypeScript/React, Python, shell, NSIS, and container packaging source code in:
- [`siginak-app/`](siginak-app/)
- [`acil-harita-app/`](acil-harita-app/)
- [`packaging/`](packaging/)
- [`tests/`](tests/)
- [`02_HARITALAR_VE_POI/Web_Harita/ACIL_HARITA_TR.html`](02_HARITALAR_VE_POI/Web_Harita/ACIL_HARITA_TR.html) and [`usb_harita_sunucu.py`](02_HARITALAR_VE_POI/Web_Harita/usb_harita_sunucu.py)

is licensed under the **GNU General Public License v3.0 (`GPL-3.0-only`)**.  
See the full canonical text in **[`LICENSE`](LICENSE)**.  
*(Required in particular because compiled `siginak-app` binaries bundle static upstream `IT-Tools` web assets licensed under `GPL-3.0`.)*

---

## 2. Handbook Guides & Documentation — CC BY-SA 4.0

Original survival handbook text, crisis protocols, checklists, mermaid diagrams, and translations in:
- [`README.md`](README.md) (Türkçe)
- [`README.en.md`](README.en.md) (English)
- [`README.es.md`](README.es.md) (Español)
- [`README.ru.md`](README.ru.md) (Русский)
- Standalone `.md` guide files in this repository

are licensed under **Creative Commons Attribution-ShareAlike 4.0 International (`CC BY-SA 4.0`)**:  
<https://creativecommons.org/licenses/by-sa/4.0/legalcode>

---

## 3. Map Extracts & Third-Party Assets Included or Referenced

- **Turkey Vector Extracts & 81-Province POI Data (`map_data/`, `poi_data/`, `siginak-app/assets/web_harita_core.tar.gz`):** Derived from [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors under the **Open Database License (`ODbL 1.0`)**.
- **Terrain Relief Tiles (`relief_tiles/`):** Derived from **NASA / USGS SRTM** elevation data (**Public Domain**).
- **Map Engines & Bundled Libraries:** Leaflet (`BSD-2-Clause`), MapLibre GL JS & Protomaps PMTiles (`BSD-3-Clause`), PDF.js (`Apache-2.0`), ZXing (`Apache-2.0`), CyberChef (`Apache-2.0`), IT-Tools (`GPL-3.0`), Fontsource Inter & JetBrains Mono (`SIL OFL 1.1`). See **[`CREDITS.md`](CREDITS.md)** for full upstream attributions.
- **External Links & User-Downloaded Archives:** Third-party `.zim` archives, AI model weights, and official/public-domain PDFs remain under their respective owners' licenses and copyrights.

