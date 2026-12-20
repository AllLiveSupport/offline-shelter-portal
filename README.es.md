# 🛡️ SISTEMA COMPLETO DE SUPERVIVENCIA Y CONOCIMIENTO OFFLINE (ES — España y Latinoamérica)

> 🌐 **Idiomas:** [🇹🇷 Türkçe](README.md) · [🇬🇧🇺🇸 English](README.en.md) · **🇪🇸 Español** · [🇷🇺 Русский](README.ru.md)  
> ⚖️ **Aviso Legal:** [DISCLAIMER.md](DISCLAIMER.md) · 🔐 **Seguridad:** [SECURITY.md](SECURITY.md) · 📜 **Licencias:** [Código: GPL-3.0](LICENSE) · [Guía: CC BY-SA 4.0](LICENSE-DOCS.md) · 🙏 **Créditos:** [CREDITS.md](CREDITS.md)

[![Code License: GPL v3](https://img.shields.io/badge/Code%20License-GPLv3-blue.svg)](LICENSE)
[![Docs License: CC BY-SA 4.0](https://img.shields.io/badge/Docs%20License-CC%20BY--SA%204.0-lightgrey.svg)](LICENSE-DOCS.md)

> [!CAUTION]
> **DESCARGO DE RESPONSABILIDAD MÉDICO, LEGAL Y DE RADIO:** Esta guía tiene fines exclusivamente educativos y de preparación ante emergencias; no sustituye atención médica, asesoría legal ni servicios oficiales (`112` en España/UE, `911` en México/América). Las transmisiones de radio están reguladas por **URE / Telecomunicaciones** (España), **IFT** (México), **ENACOM** (Argentina), **SUBTEL** (Chile), etc. Los enlaces externos pertenecen a terceros y no están alojados ni garantizados por este repositorio. Los modelos de IA local pueden generar errores ("alucinaciones"); verifica siempre cualquier dato crítico con manuales oficiales. Ver texto completo: **[DISCLAIMER.md](DISCLAIMER.md)**.

**Escenario:** Internet, telefonía móvil y red eléctrica han caído por completo. Solo dispones de tu archivo digital/físico preparado de antemano, energía solar/baterías y equipos de radio. Manual integral adaptado al mundo hispanohablante (**España, México, Cono Sur y Caribe**).

---

## 📑 Índice

- [Arquitectura del Sistema](#arquitectura)
- [Capa 0 — Protocolo de las Primeras 72 Horas (S.T.O.P. · Código X · Prioridades)](#capa-0)
- [Capa 1 — Kiwix, Archivadores Web/Video Open Source e Internet-in-a-Box (IIAB)](#capa-1)
- [Capa 2 — Mapas Offline Mundiales y POI (OsmAnd · IGN · INEGI · Geofabrik)](#capa-2)
- [Capa 3 — Comunicaciones Sin Red (PACE · Meshtastic EU_868/US/ANZ · URE/IFT/ENACOM · HF · Satélite)](#capa-3)
- [Capa 4 — IA Offline en USB Sin Censura y Rápida + RAG con PDFs](#capa-4)
- [Capa 5 — Bibliotecas PDF Gratuitas en Español e Internacionales](#capa-5)
- [Capa 6 — Riesgos Regionales, Fauna Peligrosa y Flora Silvestre (España y LatAm)](#capa-6)
- [Capa 7 — Medicina de Campo (SLEP · Suero Oral OMS), Saneamiento, Agua, Clima y Alimentos](#capa-7)
- [Capa 8 — Psicología, Liderazgo, Guardias, Trueque y EDC en 3 Capas](#capa-8)
- [Capa 9 — Ciberseguridad, Jaula de Faraday Casera, Documentos y Energía LiFePO4](#capa-9)
- [Plan de Acción de 4 Semanas](#plan-accion)

---

<a id="arquitectura"></a>
## 🗺️ ARQUITECTURA DEL SISTEMA — Defensa en 10 Capas

```mermaid
flowchart TD
    A["☁️ SIN RED + SIN INTERNET"] --> B & C & D & E & F & G & H & I & J & K
    B["⚡ CAPA 0\nPrimeras 72 Horas\nS.T.O.P. · Código X SAR"]
    C["📚 CAPA 1\nKiwix + IIAB\n+ ArchiveBox · Browsertrix"]
    D["🗺️ CAPA 2\nMapas Mundiales Offline\nOsmAnd · IGN · Geofabrik"]
    E["📡 CAPA 3\nComunicaciones Descentralizadas\nPACE · Meshtastic · HF · Satélite"]
    F["🤖 CAPA 4\nIA Sin Censura en USB + RAG\nOllama · MoE · PocketPal"]
    G["📖 CAPA 5\nBibliotecas PDF Gratuitas\nHesperian ES · CENAPRED"]
    H["🌎 CAPA 6\nRiesgos España y LatAm\nSismos · Dengue · Alacranes"]
    I["🩺 CAPA 7\nBotiquín · Agua · Clima\nSRO OMS · Buys Ballot · Zeer Pot"]
    J["🧠 CAPA 8\nPsicología · Turnos · Trueque\nLiderazgo · EDC 3 Capas"]
    K["🔐 CAPA 9\nCiberseguridad · Faraday · Energía\nVeraCrypt · OTP · LiFePO4"]
    B & C & D & E & F & G & H & I & J & K --> Z["✅ AUTONOMÍA TOTAL OFFLINE"]
```

---

<a id="capa-0"></a>
## ⚡ CAPA 0 — PROTOCOLO DE LAS PRIMERAS 72 HORAS

### 0.1 Regla S.T.O.P. y Regla de los Tres
* **S — Stop (Detente):** Ante desorientación o crisis, para inmediatamente para no agravar errores.
* **T — Think (Piensa):** Evalúa heridos, grupo y recursos disponibles.
* **O — Observe (Observa):** Analiza entorno, clima, salidas de emergencia, fuentes de agua y refugio.
* **P — Planifica:** Traza un plan por prioridades (seguridad vital primero).

**Regla de los Tres:** **3 minutos** sin aire (o hemorragia grave) · **3 horas** sin refugio en clima extremo · **3 días** sin agua · **3 semanas** sin comida.

### 0.2 Cronograma de Respuesta (0 a 72 Horas)
- **0–10 Minutos:** Ante sismo, agáchate, cúbrete y agárrate (sin ascensores). Cierra llaves de gas, agua y electricidad si hay daños. Calzado resistente, linterna y mochila de emergencia (GHB).
- **10–60 Minutos:** Acude al punto de reunión familiar (**Plan Familiar CENAPRED / Protección Civil**). Llena recipientes/bañera con agua antes de que caiga la presión. Pon el teléfono en modo ahorro / avión (el GPS funciona sin señal).
- **1–24 Horas:** Inicia ventana de comunicación **PACE** (Meshtastic / Radio / Buzón muerto). Asegura refugio térmico. Ubica hospitales, farmacias y gasolineras en **OsmAnd**.
- **24–72 Horas:** Raciona agua/alimentos con transparencia. Excava letrinas **al menos a 30 m cuesta abajo** de fuentes de agua. Organiza turnos de guardia de 2 personas.

### 0.3 Marcaje SAR "Código X" (Búsqueda y Rescate)
`/` = búsqueda en curso; `X` = edificio revisado: **Arriba** fecha/hora de salida, **Izquierda** ID del equipo, **Derecha** peligros (gas, derrumbe), **Abajo** víctimas vivas/fallecidas (`2-L / 0-D`).

---

<a id="capa-1"></a>
## 📚 CAPA 1 — Kiwix, Archivadores Web/Video Open Source e Internet-in-a-Box (IIAB)

### 1.1 Kiwix y Colección ZIM Recomendada
- **Descargar Kiwix:** https://kiwix.org/en/download/ · **F-Droid Android:** https://f-droid.org/packages/org.kiwix.kiwixmobile/
- **Catálogo Web:** https://library.kiwix.org · **Directorio Directo:** https://download.kiwix.org/zim/ · **Paquetes Prepper:** https://get.kiwix.org/

> [!TIP]
> Descarga archivos `.zim` grandes (`maxi` = con imágenes, `nopic` = solo texto ~75% menor) por torrent con `aria2c`:
> ```bash
> aria2c --seed-time=0 "https://download.kiwix.org/zim/wikipedia/wikipedia_es_all_nopic_<FECHA>.zim.torrent"
> ```

| Prioridad | Archivo / Carpeta ZIM | Directorio (`download.kiwix.org/zim/...`) | Contenido |
|-----------|-----------------------|------------------------------------------|-----------|
| 🔴 Nivel 1 | `wikipedia_es_all_nopic` | `/wikipedia/` | Wikipedia en español completa (texto) |
| 🔴 Nivel 1 | `wikimed_en_all` (y ediciones locales) | `/wikipedia/` u `/other/` | Enciclopedia médica offline |
| 🔴 Nivel 1 | `ifixit_en_all` / `es` | `/ifixit/` | Manuales paso a paso de reparación mecánica y electrónica |
| 🔴 Nivel 1 | `wiktionary_es` · `wikibooks_es` · `wikivoyage_es` | `/wiktionary/` · `/wikibooks/` · `/wikivoyage/` | Diccionario, libros técnicos y guías de viaje |
| 🟠 Nivel 2 | **Appropedia** & **Stack Exchange** | `/appropedia/` · `/stack_exchange/` | Tecnología apropiada (agua/solar/cultivo), radioafición, bricolaje |
| 🟠 Nivel 2 | **PhET** & **WikiHow** | `/phet/` · `/wikihow/` | Simulaciones científicas y guías prácticas ilustradas |
| 🟢 Nivel 3 | `wikipedia_es_all_maxi` & `gutenberg_es` | `/wikipedia/` · `/gutenberg/` | Wikipedia en español con imágenes + libros de dominio público |

### 1.2 Software Open Source para Archivar Webs Completas (Imágenes, Video, Audio, Texto y Estructura)

Si `wget` tradicional falla con sitios JavaScript o reproductores de video/audio, utiliza estas herramientas **open source**:

| Herramienta | Qué Descarga (Imagen / Video / Audio / Estructura) | Formato / Visor Offline | Enlace Oficial |
|-------------|----------------------------------------------------|-------------------------|----------------|
| **ArchiveBox** | ✅ **Todo:** HTML, CSS/JS, **imágenes, video y audio (`yt-dlp`)**, PDF, capturas PNG, WARC, repos Git | Tu propia "Wayback Machine" local (`localhost:8000`) | https://github.com/ArchiveBox/ArchiveBox · https://archivebox.io |
| **Browsertrix Crawler** + **ReplayWeb.page** | ✅ **Sitios JS complejos, video/audio incrustado, páginas con login y árbol completo** | Archivo único `.wacz`/`.warc` reproducible offline en navegador | https://github.com/webrecorder/browsertrix-crawler · https://replayweb.page |
| **openZIM `youtube2zim`** | ✅ **Canales/listas de YouTube:** videos (`mp4`/`webm`), audio, miniaturas, subtítulos y menú | Empaqueta directo en **`.zim` para Kiwix** (reproduce video offline) | https://github.com/openzim/youtube |
| **Tube Archivist** + **`yt-dlp`** | ✅ **Biblioteca multimedia:** canales completos, `.mp4`/`.mp3`, subtítulos e índice de transcripciones | Servidor local de video con búsqueda | https://github.com/tubearchivist/tubearchivist · https://github.com/yt-dlp/yt-dlp |
| **Zimit (`openzim/zimit`)** | ✅ Convierte sitios web modernos completos en archivo `.zim` usando navegador real | Archivo `.zim` para **Kiwix** | https://zimit.kiwix.org · https://github.com/openzim/zimit |
| **SingleFile / SingleFileZ** | ✅ Captura una página entera (CSS, imágenes, fuentes, multimedia incrustada) | Un solo archivo `.html` o `.htmlz` | https://github.com/gildas-lormeau/SingleFile |
| **Monolith** | ✅ Empaqueta HTML + CSS + JS + imágenes en un único archivo | Un único `.html` portable | https://github.com/Y2Z/monolith |
| **HTTrack** / **`wget --mirror`** | ✅ Estructura de carpetas completa + HTML + imágenes de webs estáticas | Carpeta local `index.html` (+ `zimwriterfs` a ZIM) | https://www.httrack.com/ |

```bash
# ArchiveBox con Docker Compose:
mkdir -p ~/archivebox/data && cd ~/archivebox
curl -O https://raw.githubusercontent.com/ArchiveBox/ArchiveBox/dev/docker-compose.yml
docker compose run --rm archivebox init && docker compose up -d

# Canal educativo de YouTube a .zim con video y subtítulos:
docker run --rm -v $(pwd)/output:/output openzim/youtube \
  youtube2zim --api-key "<TU_API_KEY>" --type channel --id "<ID_CANAL>"

# Descargar lista de videos + audio + subtítulos en español con yt-dlp:
yt-dlp -f "bv*+ba/b" --write-subs --sub-langs "es,en" --embed-subs -o "%(playlist)s/%(title)s.%(ext)s" "URL_LISTA"
```

### 1.3 Internet-in-a-Box (IIAB) en Raspberry Pi
Convierte una Raspberry Pi 4/5 + SSD en servidor Wi-Fi vecinal con **Kiwix + mapas OpenStreetMap `.mbtiles`**:
```bash
curl iiab.io/install.txt | bash   # Panel: http://box.lan/admin
```
Proyecto completo: https://github.com/JoshKappler/survival-station

---

<a id="capa-2"></a>
## 🗺️ CAPA 2 — Mapas Offline por País y Puntos de Interés (Hospitales, Farmacias, Gasolineras, Mercados)

El chip GPS del móvil funciona sin internet:
1. **OsmAnd** (https://osmand.net · F-Droid): Descarga el mapa estándar de tu país (**España, México, Argentina, Chile, Colombia...**) → Busca offline por categoría: **Hospital, Farmacia, Combustible, Supermercado, Policía, Refugio**.
2. **Organic Maps** (https://organicmaps.app) y **Gaia GPS** (https://www.gaiagps.com/): Alternativas ligeras y topográficas.
3. **Geofabrik (OSM sin procesar):** https://download.geofabrik.de/ — Extrae `.osm.pbf`/`.shp.zip` por país para filtrar en QGIS.
4. **HDX (Instalaciones de Salud):** https://data.humdata.org — GeoPackages nacionales de hospitales y clínicas.
5. **Mapas Topográficos Nacionales / Papel:** **IGN España** (`ign.es`), **INEGI México**, **OpenTopoMap** (https://opentopomap.org). Imprime y plastifica mapas 1:25.000 o 1:50.000 de tu zona.

---

<a id="capa-3"></a>
## 📡 CAPA 3 — Comunicaciones Sin Red (PACE · Meshtastic · URE/IFT/ENACOM · HF · Satélite)

### 3.1 Plan PACE, ICS-213 y Buzones Muertos (Dead Drops)
- **P (Primario):** Celular / repetidor VHF-UHF local. **A (Alternativo):** **Meshtastic LoRa** (sin licencia) o PMR446 / FRS / CB. **C (Contingencia):** **HF (Winlink / JS8Call)** o satélite **Garmin inReach**. **E (Emergencia):** **Buzón muerto (Dead Drop)** con señal visual previa + **Libreta de un solo uso (OTP)** + 3 puntos de encuentro.
- Define horarios fijos de enlace (p. ej. `08:00` y `20:00`, 15 min) para ahorrar batería. Usa formato **ICS-213** en Winlink.

### 3.2 Bandas Meshtastic, Licencias y Frecuencias por Región

| Región / País | Autoridad / Radioaficionados | Voz Sin Licencia / Uso Libre | Perfil Meshtastic | VHF Llamada / APRS |
|---------------|------------------------------|------------------------------|-------------------|--------------------|
| **🇪🇸 España** | **URE** (https://www.ure.es — indicativos **EA/EB/EC**) | **PMR446** (`446.0–446.2 MHz`, 500 mW) · CB 27 MHz | **`EU_868`** (`863–870 MHz`, ciclo 1–10%) | `145.500 MHz` / `144.800 MHz` |
| **🇲🇽 México** | **IFT / FMRE** | FRS / CB 27 MHz | **`US`** (`902–928 MHz`) | `146.520 MHz` / `144.390 MHz` |
| **🇦🇷🇨🇱 Argentina / Chile** | **ENACOM** (AR) / **SUBTEL** (CL) | FRS / Banda Ciudadana CB | **`ANZ`** (`915–928 MHz`) | `146.520 MHz` / `144.390 MHz` |

- **Hardware Meshtastic:** **Heltec LoRa 32 V3** (~\$25), **LilyGO T-Beam V1.2** (~\$35), **LilyGO T-Echo** (~\$45), **RAK WisBlock** (~\$60, ideal para repetidor solar en tejado/cerro). Configura en https://flasher.meshtastic.org y activa canales cifrados **AES-256**.

### 3.3 Modos Digitales HF, NVIS y Satélites Meteorológicos 2025/2026
- **Winlink (Correo por radio HF):** VARA HF / ARDOP / Packet con **Digirig Mobile** (~\$50): https://winlink.org/WinlinkExpress · https://winlink.org/RMSChannels
- **JS8Call (`-24 dB` señal débil + repetidor store-and-forward):** `7.078` / `14.078 MHz` → https://js8call.com
- **FreeDV (Voz digital HF):** https://freedv.org · **APRS:** Direwolf (https://github.com/wb2osz/direwolf), YAAC (https://www.ka2ddo.org/ka2ddo/YAAC.html), APRSdroid (https://aprsdroid.org)
- **NVIS (0–500 km regional):** Dipolo de 40m/80m a 4–7 m del suelo para saltar cordilleras y Andes.
- **AREDN Mesh:** https://www.arednmesh.org · **Satélite:** **Garmin inReach Mini 2**, Zoleo, SPOT X, Iridium 9555, Starlink Portable.

> [!IMPORTANT]
> **ACTUALIZACIÓN SATELITAL 2025/2026:** Los satélites analógicos **NOAA-15, NOAA-18 y NOAA-19 fueron retirados en 2025** (`WXtoImg` quedó obsoleto). Para recibir imágenes meteorológicas gratuitas con RTL-SDR, sintoniza **Meteor-M2-3 / M2-4 LRPT en 137.9 MHz** con **SatDump** (https://github.com/SatDump/SatDump).

---

<a id="capa-4"></a>
## 🤖 CAPA 4 — IA Offline en USB Sin Censura y Rápida + RAG con PDFs

- **Abliterated / Heretic vs Dolphin:** La *abliteration* elimina vectores de rechazo sin degradar lógica; **Dolphin** se entrena sin filtros desde la base.
- **Modelos MoE (Velocidad + Calidad):** **Qwen3-30B-A3B** (30.5B totales / solo **3.3B activos** por token) y **Gemma 4 26B-A4B** ofrecen inteligencia de modelo grande a velocidad de modelo pequeño.

| Modelo | Parámetros / Activos | RAM/VRAM Mín. | Velocidad | Sin Censura | Español | Uso Ideal |
|--------|----------------------|---------------|-----------|-------------|---------|-----------|
| **`phi4-mini`** | 3.8B | 4 GB | ⚡⚡⚡⚡⚡ | Parcial | ★★☆ | Raspberry Pi 5 / portátiles antiguos |
| **`qwen3:8b-instruct-abliterated`** | 8B | 6–8 GB | ⚡⚡⚡⚡ | ✅ Total | ★★★★★ | **#1 para portátiles de 8 GB RAM** |
| **`dolphin3`** (8B) | 8B | 6–8 GB | ⚡⚡⚡⚡ | ✅ Total | ★★★☆ | Programación y asistencia general |
| **`huihui_ai/gemma3-abliterated:12b`** | 12B | 10–12 GB | ⚡⚡⚡ | ✅ Total | ★★★★ | GPUs de gama media |
| **`qwen3-14b-abliterated` (`Q4_K_M`)** | 14B | 12 GB | ⚡⚡⚡ | ✅ Total | ★★★★★ | **16 GB RAM: excelente español y razonamiento** |
| **`Qwen3-30B-A3B` (MoE Abliterated)** | 30.5B / 3.3B | 18–24 GB | ⚡⚡⚡⚡ | ✅ Total | ★★★★★ | Gran capacidad + alta velocidad |
| **`Qwen3.8-27B-Uncensored`** / **`Gemma 4 31B Heretic`** | 27–31B | 20–24 GB | ⚡⚡ | ✅ Total | ★★★★★ | Estaciones con 24 GB VRAM |

**Fuentes GGUF:** `bartowski` (https://huggingface.co/bartowski) · `cognitivecomputations` (https://huggingface.co/cognitivecomputations) · `huihui-ai` · `NousResearch`. Mantén actualizado Ollama / `llama.cpp` y configura `OLLAMA_CONTEXT_LENGTH=16384`.

```bash
# Linux/macOS Ollama Portable en SSD USB rápido (ej. Samsung T7):
export OLLAMA_MODELS="$(cd "$(dirname "$0")" && pwd)/ollama/models"
export OLLAMA_CONTEXT_LENGTH=16384
ollama serve &
ollama pull qwen3:8b-instruct-abliterated && ollama pull mxbai-embed-large
```
En **Open WebUI** (`ghcr.io/open-webui/open-webui:main`), configura Embedding: `Ollama (mxbai-embed-large)` y sube tus PDFs (*Dónde no hay doctor*, *CENAPRED*) a **Workspace > Knowledge** para consultar tus libros sin internet.  
**Alternativas:** **LM Studio** (https://lmstudio.ai) · **Jan** (https://jan.ai) · **Doomsday OS** (https://github.com/cartesia-one/doomsday-os) · **PocketPal AI (Móvil Android/iOS offline)** (https://github.com/a-ghorbani/pocketpal-ai).

---

<a id="capa-5"></a>
## 📖 CAPA 5 — Bibliotecas PDF Gratuitas en Español e Internacionales

| Recurso | Contenido | Enlace Directo |
|---------|-----------|----------------|
| **Hesperian en Español** | *Dónde no hay doctor*, *Dónde no hay dentista*, *Un libro para parteras* (PDFs gratuitos oficiales) | https://hesperian.org/books-and-resources/spanish/ · https://hesperian.org/books-and-resources/ |
| **CENAPRED (México)** | Guías oficiales en PDF: sismos, volcanes, huracanes, Plan Familiar de Protección Civil | https://www.cenapred.gob.mx/es/Publicaciones/ |
| **Protección Civil España & URE** | Guías de autoprotección ciudadana y manuales de radioaficionados | https://www.ure.es · Protección Civil (`proteccioncivil.es`) |
| **Survivor Library & CD3WD** | +13.000 PDFs de dominio público (agricultura, medicina, oficio) y tecnología apropiada | https://www.survivorlibrary.com/library-download.html · https://www.appropedia.org/CD3WD |
| **Lessons In Electric Circuits** | 6 volúmenes abiertos de electricidad y electrónica *(Design Science License)* | https://www.ibiblio.org/kuphaldt/electricCircuits/ |
| **Manuales Militares y Medicina (EN)** | `FM 3-05.70`, `FM 4-25.11`, `Nuclear War Survival Skills`, `JTS TCCC`, `Aerie`, `AWLS`, `FEMA` | https://armypubs.army.mil/ · https://archive.org/details/UsArmyFirstAidManualFm4-25.11 · https://archive.org/details/NuclearWarSurvivalSkillsCressonKearny1987 · https://jts.health.mil/index.cfm/PI_CPGs/cpgs · https://www.ready.gov/sites/default/files/2021-11/are-you-ready-guide.pdf |
| **Gutenberg & FAO** | Libros clásicos y manuales agrícolas/riego de la ONU | https://www.gutenberg.org · https://www.fao.org/publications |

---

<a id="capa-6"></a>
## 🌎 CAPA 6 — Riesgos Regionales, Fauna Peligrosa y Flora Silvestre (España y LatAm)

- **Sismos (Anillo de Fuego / México / Andes):** Triángulo/zona segura junto a muebles sólidos, evacuar tras el sismo sin usar ascensores; cortar gas.
- **Huracanes, Volcanes e Inundaciones:** Mascarillas N95/gafas ante ceniza volcánica (no usar agua en techos cargados de ceniza si es muy pesada sin precaución estructural); jamás cruzar corrientes de agua a pie o en coche.
- **Vectores (Dengue / Chagas) & Garrapatas:** Mosquiteros, eliminar agua estancada, revisar grietas de paredes. Garrapatas: extraer con pinza fina tirando recto hacia arriba; **NUNCA** quemar ni cubrir con aceite/alcohol.
- **Alacranes/Escorpiones (México/zonas áridas) & Víboras (*Bothrops* terciopelo/yarará, *Crotalus* cascabel, *Vipera latastei*):** Sacudir siempre calzado y sábanas. En mordedura de serpiente: calma absoluta, inmovilizar extremidad, retirar anillos/relojes; **NUNCA cortar, succionar, poner torniquete ni hielo**.
- **Flora Silvestre Segura (solo 100% identificada):** **Ortiga** (siempre hervida), **Malva**, **Diente de león**, **Verdolaga (*Portulaca*)**, **Nopal/Tuna** (sin espinas). Evitar látex lechoso, flores en umbela tipo cicuta (*Conium maculatum*) y olor a almendras amargas.

---

<a id="capa-7"></a>
## 🩺 CAPA 7 — Medicina de Campo (SLEP · Suero Oral OMS), Agua, Clima y Alimentos

- **SLEP y Botiquín:** Tabletas sólidas en envase hermético, oscuro y fresco conservan potencia años tras caducar; **NUNCA** usar líquidos, insulina, **tetraciclina**, nitroglicerina o epinefrina caducadas.
- **Suero de Rehidratación Oral Casero (Fórmula OMS):** **1 Litro** de agua potable + **6 cucharaditas rasas (~40 g)** de azúcar + **1/2 cucharadita rasa (~3.5 g)** de sal; disolver bien *(no exceder la sal)*.
- **Saneamiento (OMS / SPHERE):** Letrinas **mínimo a 30 m cuesta abajo** de ríos o pozos; cubrir hoyos (`15–20 cm`) con tierra inmediatamente.
- **Agua:** Filtrar sedimentos → Filtro mecánico (Sawyer Squeeze / Berkey) → **Hervir** (1 min; 3 min a +1.500 m) o **lejía/cloro sin aditivos al 5–6%** (**2 gotas/L** clara, **4 gotas/L** turbia, esperar 30 min) o **SODIS** (6+ h al sol en botella PET transparente).
- **Refugio, Nudos, Orientación y Meteorología:** Aislamiento del suelo ≥10–15 cm; nudos básicos (*As de guía/Bowline, Ballestrinque, Tensor, Ocho, Vuelta de escota, Prusik*). **Ley de Buys Ballot:** En el hemisferio norte, dando la espalda al viento, la baja presión/tormenta está a tu **IZQUIERDA** (en el hemisferio sur, a tu **DERECHA**!).
- **Producción de Alimentos:** Semillas criollas/herencia (no F1); **germinados** en frasco (3–5 días); **Zeer Pot** (dos macetas de barro sin esmaltar + arena húmeda bajan 8–16°C en climas secos); deshidratado solar y ahumado con madera dura (nunca pino).

---

<a id="capa-8"></a>
## 🧠 CAPA 8 — Psicología, Liderazgo, Guardias, Trueque y EDC en 3 Capas

- **Psicología y Grupo:** Asignar tareas inmediatas concretas para cortar el pánico; mantener rutinas diarias; roles por competencia (**Seguridad, Logística/Raciones, Medicina, Energía/Mantenimiento**) y racionamiento transparente.
- **Turnos de Guardia:** Mínimo **2 personas** por puesto, turnos rotativos de 2–4 h cubriendo la caída biológica de alerta entre `03:00 y 05:00`.
- **Trueque:** Café, té, tabaco, alcohol de alta graduación, sal/azúcar/miel, pomadas antibióticas, jabón, lejía, mecheros BIC, ferrocerio, tornillos/clavos, sierras manuales, semillas criollas.
- **EDC en 3 Capas:** *Bolsillo* (navaja/multiherramienta, BIC + ferro, linterna, brújula, silbato, libreta impermeable, USB 64 GB con Kiwix ES) · *Mochila GHB* (agua + Sawyer, comida 3 días, botiquín trauma, mapa en papel, nodo Meshtastic, powerbank 20Ah + panel 25W, SSD 256 GB con ZIM+IA, efectivo) · *Hogar/Vehículo 72h* (lona/tienda, saco -10°C, hacha/sierra, Berkey, radios VHF/HF/PMR, estación LiFePO4 500Wh+, documentos sellados).

---

<a id="capa-9"></a>
## 🔐 CAPA 9 — Ciberseguridad, Jaula de Faraday Casera, Documentos y Energía LiFePO4

- **Jaula de Faraday (EMP / CME):** Caja exterior no conductora recubierta internamente con malla de cobre/aluminio solapada → aislante de cartón/espuma → caja metálica interior o bolsas antiestáticas ESD selladas para SSDs, portátil de respaldo y radios.
- **Seguridad Digital:** **Tails OS** (https://tails.net) · **VeraCrypt** volúmenes ocultos (https://veracrypt.jp) · **KeePassXC** (https://keepassxc.org) · **CyberChef Offline** (https://github.com/gchq/CyberChef/releases) · **Libreta de un solo uso (OTP)** (clave aleatoria ≥ longitud del mensaje, destruir página tras un único uso).
- **Documentos y Energía:** Respalda escrituras, seguros, DNI/CURP/pasaporte y pólizas en copia física impermeable y en contenedor VeraCrypt. Sistema solar: 100–400W + controlador MPPT + batería **LiFePO4** (2000–5000 ciclos, segura en interiores).

---

<a id="plan-accion"></a>
## 🗂️ Plan de Acción de 4 Semanas

1. **Semana 1:** Descarga mapas **OsmAnd** de tu país + mapas **IGN/INEGI/OpenTopoMap** en papel + respalda documentos.
2. **Semana 2:** Descarga **Kiwix** (`wikipedia_es`, `wikimed`, `ifixit`, `appropedia`) + archiva webs/videos con **ArchiveBox / `yt-dlp` / `youtube2zim`** + guarda PDFs de **Hesperian Español**, **CENAPRED** y **Survivor Library**.
3. **Semana 3:** Prepara SSD USB con **Ollama** portátil (`qwen3:8b-instruct-abliterated`, `mxbai-embed-large`) + **Open WebUI** RAG con tus PDFs + **PocketPal AI** en el móvil.
4. **Semana 4:** Configura 2 nodos **Meshtastic** (`EU_868` / `US` / `ANZ` según país), define plan **PACE/Dead Drop** familiar, obtén licencia **URE/IFT/ENACOM** y completa filtro **Sawyer**, sales **SRO**, botiquín, semillas y sistema **LiFePO4**.

> **Aviso:** Consulta [DISCLAIMER.md](DISCLAIMER.md) antes de usar esta guía. ¡Contribuciones y reportes de enlaces rotos mediante Issue/PR son bienvenidos!

