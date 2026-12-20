# 🛡️ SIĞINAK PORTAL & TAM OFLİNE HAYATTA KALMA SİSTEMİ (TR — Türkiye Edisyonu)

> 🌐 **Diller / Languages:** **🇹🇷 Türkçe** · [🇬🇧🇺🇸 English](README.en.md) · [🇪🇸 Español](README.es.md) · [🇷🇺 Русский](README.ru.md)  
> ⚖️ **Yasal Bildirim:** [DISCLAIMER.md](DISCLAIMER.md) · 🔐 **Güvenlik & Uyar-Kaldır:** [SECURITY.md](SECURITY.md) · 📜 **Lisanslar:** [Kod: GNU GPL-3.0](LICENSE) · [Rehber: CC BY-SA 4.0](LICENSE-DOCS.md) · 🙏 **Kaynakça & Teşekkür:** [CREDITS.md](CREDITS.md)

[![Code License: GPL v3](https://img.shields.io/badge/Code%20License-GPLv3-blue.svg)](LICENSE)
[![Docs License: CC BY-SA 4.0](https://img.shields.io/badge/Docs%20License-CC%20BY--SA%204.0-lightgrey.svg)](LICENSE-DOCS.md)
[![Maps Data: OpenStreetMap ODbL](https://img.shields.io/badge/Map%20Data-OSM%20ODbL%20%2B%20SRTM%20PD-green.svg)](02_HARITALAR_VE_POI/Web_Harita/data/README.md)
[![Offline First: Zero Telemetry](https://img.shields.io/badge/Telemetry-Zero%20%2F%20Air--Gap-orange.svg)](SECURITY.md)

> [!CAUTION]
> **YASAL VE TIBBİ SORUMLULUK REDDİ:** Bu yazılım ve rehber yalnızca eğitim ve afet hazırlığı bilgilendirmesi amaçlıdır; tıbbi tanı/tedavi, eczacılık, hukuki danışmanlık veya profesyonel acil müdahale yerine geçmez. Gerçek acil durumlarda **112**'yi arayın. Telsiz ve LoRa/Reticulum yayınları Türkiye'de **BTK / KEGM** kurallarına tabidir; amatör bantlarda şifreli haberleşme yasaktır. İlaç/bitki veritabanları ve yerel/sansürsüz AI modelleri halüsinasyon veya okuma hatası üretebilir; yabani bitki/mantarları asla yalnızca yazılım/AI çıktısına güvenerek tüketmeyin. Dış bağlantılar yalnızca kamuya açık/resmi kaynaklara işaret eder ve tarafımızca barındırılmaz. Tam hukuki metin: **[DISCLAIMER.md](DISCLAIMER.md)**.

**Senaryo:** İnternet, GSM, fiber altyapı ve elektrik şebekesi tamamen çöktü. Elinde sadece önceden hazırladığın taşınabilir USB/SSD arşiv, güneş/LiFePO4 enerji ve telsiz donanımın var. Türkiye koşullarına özel bireysel ve topluluk düzeyinde hayatta kalma kılavuzu + sıfır bağımlılıklı masaüstü komuta portalı.

---

## 💻 SIĞINAK PORTAL (`siginak-app`) & Bağımsız Acil Harita (`acil-harita-app`)

Bu depo yalnızca 10 katmanlı bir hayatta kalma rehberi değil; **Linux (`x86_64` / `ARM64` SBC Headless)**, **Windows (`x86_64`)** ve **yerel Wi-Fi üzerinden mobil tarayıcılarda** sıfır dış sunucuyla çalışan eksiksiz bir **çevrimdışı USB komuta portalı** içerir:

### Öne Çıkan Modüller
- **Akıllı İlk Kurulum & USB Kit Sihirbazı (`16 GB – 1 TB / MAX`):** Hedef sürücü kapasitesine ve amaca (`Afet`, `Tıp`, `Eğitim`, `Kiosk`, `Tam Set`) göre paketleri hesaplar; diskin %10'unu güvenlik payı olarak korur. Çoklu ayna HTTP + yerleşik **BitTorrent P2P** motoru, "Sığan Önceliği" planlayıcı, başka bilgisayarda indirmek için `.torrent` dışa aktarma, otomatik yeni USB algılama ve eksik motor tamamlama içerir.
- **Bilgi, OCR, Nöral Çeviri & Eller Serbest Sesli Yapay Zeka:**
  - **Kiwix + Evrensel Arama + LAN OPDS:** Wikipedia, Wikimed, iFixit, PhET, Gutenberg ve TED `.zim` arşivlerini tek arayüzde indeksler.
  - **PDF Okuyucu & Otomatik Çok Çekirdekli OCR:** `PDF.js` okuyucu, `PyMuPDF + Tesseract + OCRmyPDF` ile taranmış PDF'leri aranabilir hale getirir (`_OTOMATIK_OCR`).
  - **9 Dilde Çift Yönlü Çeviri (`Argos Translate` / `CTranslate2`):** PDF'ten metin seçildiğinde anında çeviri köprüsü.
  - **Hibrit PDF RAG (`FTS5` + `BGE-M3`) & Yerel LLM / Vision (`KoboldCpp`):** `Qwen3 / Qwen3.5`, `MedGemma 2`, `Phi-4-mini`, `Dolphin` modelleri + **`whisper.cpp` (STT) & `Piper` (TR/EN TTS) ile Eller Serbest Sesli Sohbet**.
- **Türkiye Acil Haritası (`81 İl / 207.926 POI`) & Dünya Atlası:**
  - Depo içinde **doğrudan gömülü** açık lisanslı Türkiye harita çekirdeği (`web_harita_core.tar.gz` + `02_HARITALAR_VE_POI/Web_Harita/`) kutudan çıktığı gibi internetsiz çalışır (`© OpenStreetMap contributors ODbL` + `NASA/USGS SRTM Public Domain`).
  - `MGRS / UTM / Ondalık` koordinat, GPX / KMZ / **ATAK `.cot`** dışa aktarma, enkaz/engel bilincine sahip **A\* sokak rotalama**, **SRTM DEM kabartma & RF Görüş Hattı (LoS)**, Harita Üzerinde Saha Günlüğü ve Güneş Pusulası.
- **Biyomedikal, Sağlık Kasası & Afet Belgeleri:**
  - **İlaç & İTS Karekod Tarayıcı (`pill_catalog.db` + `ZXing WASM`):** TİTCK İTS, OpenFDA NDC ve NIH Pillbox kataloğuyla çevrimdışı arama *(yalnızca referans amaçlıdır)*.
  - **Bitki/Mantar Toksikolojisi (`flora_fungi.db`):** DanishFungi + Türkiye zehirli tür ve "Ölümcül İkizler" karşılaştırma tablosu.
  - **WebCrypto AES-256-GCM Aile Sağlık Kasası (`.sgvault`) + FHIR + Yazdırılabilir QR Afet Kartı**, START Triyaj, WHO ORS ve KBRN hesaplayıcılar, Belge & Tutanak Stüdyosu.
- **Telsiz, SDR, Mesh & Sistem Araçları:**
  - **Meshtastic (`TAKPacket` CASEVAC) + Reticulum (`RNS/LXMF`) + SatDump (`Meteor-M2` LRPT) + Mors / RF Elektronik Laboratuvarı**.
  - Yerleşik **`IT-Tools`** (`/it-tools/`) ve **`CyberChef`** (`/cyberchef/`), şifreli LAN **Wi-Fi Hotspot & QR Topluluk Panosu**, öğretmen/sorumlu PIN'li **Sığınak/Okul Kiosk Modu**, **Disk Klonlama**, **Ed25519 + SHA-256 imzalı `.siginak-update`** çevrimdışı paketleme, yazdırılabilir **PDF Teşhis Raporu** ve **Ventoy Çift Bölümlü Kurtarma USB** rehberi.

### Türkiye Haritası & Depodaki Dosya Düzeni
- **Depoda Hazır Bulunanlar:** [`siginak-app/`](siginak-app/), [`acil-harita-app/`](acil-harita-app/), [`packaging/`](packaging/), [`tests/`](tests/), [`02_HARITALAR_VE_POI/Web_Harita/`](02_HARITALAR_VE_POI/Web_Harita/) *(81 İl `poi_data/`, OSM `map_data/`, `relief_tiles/`, Leaflet, MapLibre & `ACIL_HARITA_TR.html` — toplam ~53 MiB, tüm dosyalar `< 9 MiB`)*.
- **Git'ten Hariç Tutulan Büyük Veri Dosyaları ([`.gitignore`](.gitignore)):** `.zim`, `.gguf`, `.onnx`, `.apk`, `.pdf` indirmeleri, yerel durum (`SIGINAK_DURUM/`), `turkey_vector.pmtiles` (~1.2 GB — ODbL), `turkey_routes.bin` (~183 MB — OSM) ve `emea_street_z0_z14.pmtiles` (~28 GB — Protomaps) GitHub 100 MB sınırı nedeniyle git içinde tutulmaz; Portal içi indirici veya [Web_Harita/data/README.md](02_HARITALAR_VE_POI/Web_Harita/data/README.md) üzerinden eklenir. *Ticari kaynaklı `turkey_satellite.pmtiles` (~3.7 GB) telif hakları ve 2 GB Release sınırı nedeniyle GitHub'a yüklenmez.*

### Kaynak Koddan Derleme & Çalıştırma
```bash
# 1) Ön yüz (Zero-CDN Vite SPA) derleme
cd siginak-app/frontend
npm ci && npx tsc --noEmit && npm run build
cd ../..

# 2) Birim testleri (offline)
cargo test --manifest-path siginak-app/Cargo.toml
cargo test --manifest-path acil-harita-app/Cargo.toml

# 3) Masaüstü Release ikilileri (Linux için: libwebkit2gtk-4.1-dev libgtk-3-dev)
cargo build --release --manifest-path siginak-app/Cargo.toml
cargo build --release --manifest-path acil-harita-app/Cargo.toml

# 4) Raspberry Pi / ARM64 Sunucu (GUI olmadan Headless mod)
cargo build --release --no-default-features --manifest-path siginak-app/Cargo.toml

# 5) Tüm paketler (.deb, .rpm, .AppImage, .tar.gz, Windows .exe + NSIS installer)
# Bkz: packaging/package_in_container.sh & .github/workflows/build.yml
```
> USB veya yerel diske `SIGINAK_LINUX_PORTABLE` / `SIGINAK_WINDOWS.exe` koyduğunuzda uygulama kök dizindeki arşivi otomatik algılar; ilk kez sıfırdan başlıyorsanız **Kurulum Sihirbazı** tüm çalıştırıcı motorları ve veri paketlerini seçtiğiniz diske indirir.

---

## 📑 İçindekiler

- [Sistem Mimarisi](#sistem-mimarisi)
- [Katman 0 — İlk 72 Saat Kriz Protokolü (STOP · AFAD · X-Kodu)](#katman-0)
- [Katman 1 — Kiwix, ZIM Arşivleri, Zengin Medya Web/Video Arşivleme & IIAB](#katman-1)
- [Katman 2 — Her Ülke İçin Offline Haritalar ve POI (Hastane, Eczane, Yakıt, Market)](#katman-2)
- [Katman 3 — Çok Katmanlı İletişim (PACE · Meshtastic EU_868 · KEGM/TRAC · HF · Uydu)](#katman-3)
- [Katman 4 — USB'den Çalışan Sansürsüz, Hızlı AI + Offline PDF RAG](#katman-4)
- [Katman 5 — Hayatta Kalma Kitaplığı ve Doğrudan PDF Kaynakları](#katman-5)
- [Katman 6 — Türkiye'ye Özel Coğrafya, Afetler, KKKA, Engerek & Bitkiler](#katman-6)
- [Katman 7 — Saha Tıbbı, İlaç Stoku (SLEP), WHO ORS, Su, Barınak, Hava & Gıda Üretimi](#katman-7)
- [Katman 8 — Psikoloji, Grup Liderliği, Güvenlik Nöbeti, Takas & EDC](#katman-8)
- [Katman 9 — Siber Güvenlik, DIY Faraday Kafesi, e-Devlet Yedekleme & Enerji](#katman-9)
- [Haftalık Eylem Planı & Doğrulanmış Link İndeksi](#eylem-plani)

---

<a id="sistem-mimarisi"></a>
## 🗺️ SİSTEM MİMARİSİ — 10 Katmanlı Tam Bağımsızlık

```mermaid
flowchart TD
    A["☁️ ŞEBEKE + İNTERNET ÇÖKTÜ"] --> B & C & D & E & F & G & H & I & J & K
    B["⚡ KATMAN 0\nİlk 72 Saat Eylem Planı\nSTOP · AFAD · X-Kodu"]
    C["📚 KATMAN 1\nKiwix + IIAB\n+ ArchiveBox · Browsertrix"]
    D["🗺️ KATMAN 2\nOffline Dünya Haritaları\nOsmAnd · Geofabrik · HDX"]
    E["📡 KATMAN 3\nŞebekesiz İletişim\nPACE · Meshtastic · HF · Uydu"]
    F["🤖 KATMAN 4\nUSB Sansürsüz AI + RAG\nOllama · MoE · PocketPal"]
    G["📖 KATMAN 5\nÜcretsiz PDF Kitap Arşivleri\nTıp · Askeri · Mühendislik"]
    H["🇹🇷 KATMAN 6\nTürkiye Coğrafyası & Tehlikeler\nDeprem · KKKA · Engerek · Bitki"]
    I["🩺 KATMAN 7\nSaha Tıbbı · Su · Barınak\nStok · ORS · Hava · Gıda Üretimi"]
    J["🧠 KATMAN 8\nPsikoloji · Grup · Güvenlik\nNöbet · Takas · 3 Katman EDC"]
    K["🔐 KATMAN 9\nSiber Güvenlik · Faraday · Enerji\nVeraCrypt · OTP · LiFePO4"]
    B & C & D & E & F & G & H & I & J & K --> Z["✅ TAM OFLİNE DİRENÇLİ BİREY & TOPLULUK"]
```

---

<a id="katman-0"></a>
## ⚡ KATMAN 0 — İLK 72 SAAT KRİZ PROTOKOLÜ (Dakika-Dakika Rehber)

Acil bir olayda en tehlikeli faktör bilgi eksikliği değil, **panik ve plansız harekettir**.

### 0.1 Altın Kurallar: S.T.O.P. ve 3-3-3

* **S — Stop (Dur):** Tehlike anında veya kaybolduğunda hareketi derhal kes. Panikle hata zinciri başlatma.
* **T — Think (Düşün):** Fiziksel durumunu, gruptakileri ve elindeki kaynakları değerlendir.
* **O — Observe (Gözlemle):** Çevreyi, hava durumunu, çıkış yollarını, tehlikeleri, su/barınak imkanlarını tara.
* **P — Plan (Planla):** Adım adım hareket planı çıkar; önce can güvenliği, sonra temel ihtiyaçlar.

**Hayatta Kalma Öncelik Sırası (3-3-3 Kuralı):**
- **3 dakika** oksijensiz / şiddetli kanamayla
- **3 saat** sert iklimde barınaksız / hipotermsiz
- **3 gün** susuz
- **3 hafta** yiyeceksiz

### 0.2 İlk 72 Saat Zaman Çizelgesi

```mermaid
flowchart LR
    T1["⏱️ İLK 10 DAKİKA\nS.T.O.P.\nCan güvenliği + Kanama durdur\nGaz/Elektrik/Su vanasını kapat\nAyakkabı + GHB çantanı al"] --> T2
    T2["⏱️ İLK 1 SAAT\nAile Toplanma / Check-in\ne-Devlet Toplanma Alanına geç\nEvdeki küvet/kapları suyla doldur\nTelefonu Güç Tasarrufuna al"] --> T3
    T3["⏱️ İLK 24 SAAT\nPACE İletişimi başlat\nSu arıtma ve sığınak kur\nKiwix + OsmAnd haritasını aç\nGıda rasyonlamasına başla"] --> T4
    T4["⏱️ 24–72 SAAT\n2 kişilik nöbet düzeni kur\nSanitasyon çukuru aç (30m kuralı)\nTopluluk beceri haritası çıkar\nUzun vadeli su/gıda planına geç"]
```

| Zaman Dilimi | Zorunlu Eylemler |
|--------------|------------------|
| **0–10 Dakika** | Depremse **Çök-Kapan-Tutun**; sarsıntı bitince asansör kullanmadan çık. Gaz/elektrik/su vanalarını kapat. Sağlam ayakkabı, fener ve Acil Çantanı (GHB) yanına al. |
| **10–60 Dakika** | Önceden **e-Devlet**'ten kontrol ettiğin AFAD **Acil Durum Toplanma Alanı**na ulaş. Şebeke basıncı düşmeden temiz kapları/küveti musluk suyuyla doldur. Telefon pilini korumak için ekran parlaklığını düşür, gereksiz radyoları kapat. |
| **1–24 Saat** | Aile içi **PACE** iletişim planını devreye sok (belirlenen saatte Meshtastic/Telsiz/Dead Drop kontrolü). Soğuk/yağmur varsa barınak izolasyonunu kur. **Kiwix** ve **OsmAnd** offline haritası üzerinden en yakın hastane, eczane ve su noktalarını işaretle. |
| **24–72 Saat** | Gıda ve suyu ölçülü dağıt. Çöp ve insan atığı için su kaynağından **en az 30 m uzak** çukur aç. Mahalle/aile içi **2'şer kişilik nöbet** düzenini kur. |

### 0.3 Arama Kurtarma İşaretleme Sistemi (FEMA "X-Kodu")

Afet sonrası kurtarma ekipleri binaların giriş yanına standart **X-işareti** çizer:

```
          [Tarih & Saat (Çıkış)]
                    \   /
[Ekip / Birim ID]    X     [Tehlikeler: Gaz, Çökme vb.]
                    /   \
          [Canlı: 2-L / Ölü: 0-D]
```

- **Tek Eğik Çizgi (`/`):** Arama *şu anda içeride devam ediyor* (yanında giriş saati ve ekip kodu yazar).
- **Tamamlanmış `X`:** Çıkışta ikinci çizgi atılır → **Üst:** Tarih/saat, **Sol:** Ekip ID, **Sağ:** Tehlikeler, **Alt:** Canlı (`L`) ve ölü (`D`) sayısı (örn. `2-L / 0-D`).

---

<a id="katman-1"></a>
## 📚 KATMAN 1 — Kiwix, Zengin Medya Web/Video Arşivleme & Internet-in-a-Box (IIAB)

### 1.1 Kiwix Resmi İndirme Adresleri

[Kiwix](https://kiwix.org), tüm web sitelerini tek `.zim` dosyasına sıkıştırarak Android, iOS, Linux, Windows, macOS ve Raspberry Pi'de internetsiz çalıştırır.

| Platform / Amaç | Doğrudan Link |
|-----------------|---------------|
| **Kiwix Masaüstü & Mobil İndir** | https://kiwix.org/en/download/ |
| **Web ZIM Kütüphanesi (Arama + Magnet)** | https://library.kiwix.org |
| **Doğrudan Dosya Dizini (HTTP/wget)** | https://download.kiwix.org/zim/ |
| **Hazır Prepper / Acil Paketleri** | https://get.kiwix.org/ |
| **Android Açık Kaynak APK (F-Droid)** | https://f-droid.org/packages/org.kiwix.kiwixmobile/ |

> [!TIP]
> Büyük ZIM dosyalarını (20 GB+) `.torrent` / Magnet ile **aria2c** veya **qBittorrent** üzerinden indirin:
> ```bash
> aria2c --seed-time=0 "https://download.kiwix.org/zim/wikipedia/wikipedia_tr_all_nopic_<TARIH>.zim.torrent"
> ```

### 1.2 Zorunlu ZIM Dosyaları (`download.kiwix.org/zim/` Klasörleri)

Etiketler: **`maxi`** (metin + tüm görseller), **`nopic`** (tam metin, görselsiz — ~%75 daha küçük), **`mini`** (yalnızca özet — ~%95 daha küçük).

| Öncelik | ZIM Dosyası / Klasör | Dizin (`download.kiwix.org/zim/...`) | İçerik | Boyut |
|---------|----------------------|--------------------------------------|--------|-------|
| 🔴 Tier 1 | `wikipedia_tr_all_nopic` | `/wikipedia/` | Türkçe Wikipedia'nın tamamı (metin) | ~6 GB |
| 🔴 Tier 1 | `wikimed_en_all` | `/wikipedia/` veya `/other/` | Tıp ansiklopedisi: ilaç, hastalık, cerrahi, anatomi | ~2.5 GB |
| 🔴 Tier 1 | `ifixit_en_all` | `/ifixit/` | Binlerce cihaz, araç, jeneratör ve ev aleti tamir rehberi | ~3.5 GB |
| 🔴 Tier 1 | `wiktionary_tr` & `en` | `/wiktionary/` | Türkçe ve İngilizce kapsamlı sözlük | ~3.5 GB |
| 🔴 Tier 1 | `wikibooks_tr` & `en` | `/wikibooks/` | Ücretsiz ders, düğüm, elektronik, tarım kitapları | ~4 GB |
| 🔴 Tier 1 | `wikivoyage_tr` & `en` | `/wikivoyage/` | Seyahat, bölge, dil ve acil durum rehberleri | ~1 GB |
| 🟠 Tier 2 | **Appropedia** | `/appropedia/` veya Kütüphane | Su filtreleri, güneş ocağı, biyogaz, permakültür | ~1–3 GB |
| 🟠 Tier 2 | **Stack Exchange** | `/stack_exchange/` | `amateurradio`, `electronics`, `diy`, `gardening`, `cooking`, `stackoverflow` | Değişken |
| 🟠 Tier 2 | **PhET Simulations** | `/phet/` | İnteraktif fizik, kimya, matematik simülasyonları | ~1 GB |
| 🟠 Tier 2 | **WikiHow** & **Low-Tech Mag** | `/wikihow/` · `library.kiwix.org` | Görselli pratik rehberler + düşük teknolojili yaşam | ~1–15 GB |
| 🟠 Tier 2 | `wikipedia_en_all_nopic` | `/wikipedia/` | Tüm İngilizce Wikipedia (metin) | ~22 GB |
| 🟢 Tier 3 | `wikipedia_en_all_maxi` | `/wikipedia/` | Görseller dahil tam İngilizce Wikipedia | ~115–120 GB |
| 🟢 Tier 3 | `gutenberg_en_all` | `/gutenberg/` | Project Gutenberg: 70.000+ ücretsiz klasik kitap | ~60 GB |

---

### 1.3 İstediğin Web Sitesini (Resim + Video + Ses + Metin + Site Yapısı) Tamamen İndiren Açık Kaynak Yazılımlar

Sadece düz HTML kopyalayan `wget` modern video/ses oynatıcıları ve JavaScript sitelerini kaçırır. Aşağıdaki **açık kaynak yazılımlar** bir web sitesinin **tüm medya varlıklarını (resim, video, ses, altyazı, font, CSS, JS) ve site yapısını** eksiksiz arşivler:

| Açık Kaynak Araç | Ne Arşivler? (Resim / Video / Ses / Yapı) | Format / Nasıl Açılır? | GitHub / Resmi Link |
|------------------|-------------------------------------------|------------------------|---------------------|
| **ArchiveBox** | ✅ **Hepsi!** Sayfa yapısı (HTML), CSS/JS, **resim, video, ses (`yt-dlp` ile)**, PDF, PNG ekran görüntüsü, WARC, Git reposu | Kişisel "Wayback Machine" web arayüzü (`localhost:8000`) | https://github.com/ArchiveBox/ArchiveBox · https://archivebox.io |
| **Browsertrix Crawler** + **ReplayWeb.page** | ✅ **Etkileşimli JS siteler + gömülü video/ses + giriş gerektiren sayfalar + tam site ağacı** | Tek `.wacz`/`.warc` dosyası → **ReplayWeb.page** ile internetsiz tarayıcıda birebir çalışır! | https://github.com/webrecorder/browsertrix-crawler · https://replayweb.page |
| **openZIM `youtube2zim`** | ✅ **YouTube kanalı / oynatma listesi:** tüm videolar (`mp4`/`webm`), ses, küçük resimler, altyazılar, kanal menü yapısı | Doğrudan **Kiwix `.zim` dosyası** üretir → Kiwix uygulamasında video izlenir! | https://github.com/openzim/youtube |
| **Tube Archivist** + **`yt-dlp`** | ✅ **Video & Ses kütüphanesi:** kanallar, tam video/ses (`.mp4`/`.mp3`), altyazılar ve tam metin arama indeksi | Yerel YouTube benzeri web sunucusu | https://github.com/tubearchivist/tubearchivist · https://github.com/yt-dlp/yt-dlp |
| **Zimit (`openzim/zimit`)** | ✅ Web sitelerini gerçek tarayıcı (Browsertrix) ile tarayıp Kiwix `.zim`'e çevirir | `.zim` dosyası → **Kiwix**'te açılır | https://zimit.kiwix.org · https://github.com/openzim/zimit |
| **SingleFile / SingleFileZ** | ✅ Tek sayfadaki tüm HTML, CSS, font, **resim, gömülü medya** | Tek taşınabilir `.html` (veya zip `.htmlz`) dosyası | https://github.com/gildas-lormeau/SingleFile |
| **Monolith** | ✅ Tek sayfanın HTML + CSS + görsel + JS'ini tek `.html` dosyasına gömer | Tek `.html` dosyası (her tarayıcıda açılır) | https://github.com/Y2Z/monolith |
| **HTTrack** / **`wget --mirror`** | ✅ Statik web sitelerinin tüm klasör yapısını, HTML'ini ve resimlerini indirir | Yerel `index.html` klasör ağacı (+ `zimwriterfs` ile ZIM'e çevrilir) | https://www.httrack.com/ |

#### Hızlı Kurulum ve Kullanım Komutları

**1) ArchiveBox (Her Şeyi — Site + Video + Ses + PDF + Ekran Görüntüsü — Tek Yerde Arşivle):**
```bash
mkdir -p ~/archivebox/data && cd ~/archivebox
curl -O https://raw.githubusercontent.com/ArchiveBox/ArchiveBox/dev/docker-compose.yml
docker compose run --rm archivebox init
docker compose run --rm archivebox manage createsuperuser
docker compose up -d
# Tarayıcıda: http://localhost:8000 -> URL ekle (yt-dlp video/ses + SingleFile + WARC otomatik iner)
```

**2) YouTube Hayatta Kalma / Tıp / Tamir Kanalını Kiwix `.zim` Dosyasına Çevirme (`youtube2zim`):**
```bash
docker run --rm -v $(pwd)/output:/output openzim/youtube \
  youtube2zim --api-key "<YOUTUBE_API_ANAHTARIN>" --type channel --id "<KANAL_ID>"
# Oluşan .zim dosyasını telefon veya bilgisayardaki Kiwix'te video dahil internetsiz izle!
```

**3) Herhangi Bir Web Sitesini Zimit ile Kiwix `.zim` Dosyasına Dönüştürme:**
```bash
# Küçük siteler (~1000 sayfa): https://zimit.kiwix.org adresinden tarayıcıyla ücretsiz üret.
# Büyük/JS-ağır siteler için Docker ile:
docker run --rm -v $(pwd)/output:/output ghcr.io/openzim/zimit \
  --seeds="https://hedefsite.com" --name="site_arsiv" --pageLimit=10000
```

**4) Tek Sayfa (Monolith) & Çoklu Video/Ses (`yt-dlp`):**
```bash
# Tek web sayfasını tüm görselleriyle tek HTML yapma:
monolith https://ornek.com/makale -o makale.html

# Bir eğitim oynatma listesini video + ses + Türkçe/İngilizce altyazılarla arşivleme:
yt-dlp -f "bv*+ba/b" --write-subs --sub-langs "tr,en" --embed-subs -o "%(playlist)s/%(title)s.%(ext)s" "PLAYLIST_URL"
```

---

### 1.4 Internet-in-a-Box (IIAB) + Raspberry Pi Topluluk Sunucusu

Raspberry Pi 4/5 (4–8 GB RAM) + NVMe/SSD cihazını mahallenin ortak offline Wi-Fi portalına çevirir (içinde **Kiwix + OpenStreetMap `.mbtiles` haritaları** bir arada):

```bash
curl iiab.io/install.txt | bash
# Yönetim paneli: http://box.lan/admin
```

Yalnızca Kiwix servisi için:
```bash
sudo apt update && sudo apt install -y kiwix-tools
kiwix-serve --port=8080 --daemon /media/ssd/zim/*.zim
```
- **Tam Açık Kaynak Node Planı:** https://github.com/JoshKappler/survival-station

---

<a id="katman-2"></a>
## 🗺️ KATMAN 2 — Her Ülke İçin Offline Haritalar ve POI (Hastane, Eczane, Market, Yakıt)

Telefonlardaki GPS çipi uydulardan tek yönlü sinyal alır; **internet ve şebeke gerekmez**. Sadece ülke haritası önceden indirilmiş olmalıdır.

1. **OsmAnd** (https://osmand.net · Play Store · App Store · F-Droid):
   - `☰ Menü → Haritaları İndir → Kıta → Ülke` üzerinden **Standart Harita** indir (*Türkiye ~1.2 GB*).
   - `🔍 Ara → Kategoriler`: **Hastane, Klinik, Eczane, Benzin İstasyonu, Süpermarket, Polis/Jandarma, Sığınak** noktalarını internet olmadan mesafeye göre listeler ve yönlendirir.
2. **Organic Maps** (https://organicmaps.app) & **Gaia GPS** (https://www.gaiagps.com/): Açık kaynak ve topoğrafik alternatifler.
3. **Geofabrik (Ham OSM Ülke Verisi):** https://download.geofabrik.de/ — Tüm ülkeler `.osm.pbf`/`.shp.zip` formatında; QGIS'te `amenity=hospital`, `amenity=pharmacy`, `shop=supermarket` katmanları filtrelenip çıktı alınabilir.
4. **HDX (BM Sağlık Tesisleri Verisi):** https://data.humdata.org — Arama: *"Health Facilities Turkey"* (veya herhangi bir ülke) → GeoPackage indir.
5. **Kağıt Topoğrafik Harita (Şart!):** **Harita Genel Müdürlüğü** (https://www.hgk.msb.gov.tr) veya **OpenTopoMap** (https://opentopomap.org) üzerinden bölgenin 1:25.000 / 1:50.000 çıktısını alıp laminasyon/su geçirmez kılıfla sakla.

---

<a id="katman-3"></a>
## 📡 KATMAN 3 — Çok Katmanlı İletişim (PACE · Meshtastic · KEGM/TRAC · HF · Uydu)

### 3.1 PACE İletişim Planı ve Aile Protokolü

- **P — Primary (Birincil):** Normal telefon / yerel VHF-UHF röle.
- **A — Alternate (Alternatif):** Lisanssız **Meshtastic LoRa (`EU_868`)** veya **PMR446** telsiz.
- **C — Contingency (Olağanüstü Durum):** Şehir/bölge dışı **HF Kısa Dalga (Winlink / JS8Call)** veya **Garmin inReach Uydu**.
- **E — Emergency (Son Çare):** Elektrik/cihaz yokken fiziksel **Dead Drop (Bırakma Noktası)** + **One-Time Pad (OTP)** kağıt not + 3 aşamalı buluşma noktası (Yakın AFAD Toplanma Alanı / İlçe Dışı / Şehir Dışı).

**Aile Check-In & Dead Drop Kuralları:**
- Pili korumak için sabit pencereler belirle (örn. her gün **08:00** ve **20:00**'de 15 dk).
- Kısa durum formatı: `KİMDEN -> DURUM (1:Güvende, 2:Hareket Halinde, 3:Acil) -> KONUM KODU -> SAAT`.
- Amatör ağlarda yazılı standart form: **ICS-213** (`Olay | Kime | Kimden | Konu | Tarih/Saat | Mesaj | Onay`).
- **Dead Drop:** Önceden seçilen 3 gizli noktada uzaktan görünecek **görsel işaret** kullan (örn. taş konumu/renkli ip = *"Not var / Güvenli"*). İşaret bozuksa yaklaşma!

---

### 3.2 Meshtastic (LoRa Mesh — Türkiye `EU_868`) & PMR446

- **Türkiye Yasal Durumu:** Meshtastic, **BTK KET (Kısa Mesafe Erişimli Telsizler)** yönetmeliği kapsamında ISM bandında çalışır; **Amatör Telsiz Belgesi gerektirmez**.
- **Frekans Seçimi:** Türkiye ve Avrupa standardı **`EU_868` (863–870 MHz; ana kanal 869.40–869.65 MHz, %1–%10 görev çevrimi, +14 ile +27 dBm ERP)** profilidir. 433 MHz Türkiye'de amatör telsizler ve kumandalarla çakıştığı için **868 MHz (`EU_868`)** donanım seçilmelidir.
- **Donanımlar:** **Heltec LoRa 32 V3** (~\$25), **LilyGO T-Beam V1.2** (GPS+18650, ~\$35), **LilyGO T-Echo** (E-ink, ~\$45), **RAK WisBlock** (güneş rölesi için en verimli, ~\$60).
- **Kurulum:** https://flasher.meshtastic.org → Firmware yükle → Meshtastic App (Android/iOS) → Bölge **`EU_868`** → **AES-256** özel kanal oluştur (ATAK ile harita takibi destekler).
- **PMR446 (En Basit Yedek):** 446.000–446.200 MHz, maks. 500 mW, lisanssız.

---

### 3.3 Türkiye Amatör Telsizcilik (KEGM / MEB / TRAC)

Başvurular **Kıyı Emniyeti Genel Müdürlüğü** ([kiyiemniyeti.gov.tr](https://kiyiemniyeti.gov.tr)), sınavlar MEB e-Sınav merkezlerinde yapılır. Eğitim desteği: **TRAC** ([trac.org.tr/egitim](https://www.trac.org.tr/egitim)).

| Sınıf | Sınav & Puan | Çağrı İşareti | Yetkiler |
|-------|--------------|---------------|----------|
| **A Sınıfı** | A/B sınavından **75+** | **`TA`** | Tahsisli tüm HF, VHF, UHF bantlarında izin verilen maksimum güçler |
| **B Sınıfı** | A/B sınavından **60–74** | **`TB`** | VHF/UHF (144–146 / 430–440 MHz) + kendi imalatı max 5W cihazla belirli HF bantları |
| **C Sınıfı** | C sınavından **60+** | **`TB`** | Başlangıç: Sadece 144–146 MHz ve 430–440 MHz, **en fazla 5W** |

> *(Not: `TC` özel etkinlik çağrı işaretidir; C sınıfına verilmez).*

**Telsiz & SDR Önerileri:** Baofeng UV-5R (~\$25), Yaesu FT-60R (~\$150), HF Saha: Xiegu G90 (~\$400) / Yaesu FT-891 (~\$700), Baz: ICOM IC-7300 (~\$1200). Sadece dinleme (lisanssız): **RTL-SDR Blog V4** (~\$30), Airspy HF+ (~\$170).

---

### 3.4 HF Dijital Modlar, NVIS, AREDN & 2026 Uydu Güncellemesi

- **Winlink (Telsizle E-posta):** VARA HF / ARDOP / Packet ile HF üzerinden internet bağlı RMS Gateway'lere veya P2P doğrudan e-posta aktarır. Arayüz: **Digirig Mobile** (~\$50) / SignaLink USB. Link: https://winlink.org/WinlinkExpress · https://winlink.org/RMSChannels
- **JS8Call:** `-24 dB` gürültü altında klavyeden klavyeye mesajlaşma + *Store-and-Forward Relay* (aradaki istasyon üzerinden aktarım). Link: https://js8call.com
- **FreeDV:** HF dijital ses (`700D` modu parazitte net ses). Link: https://freedv.org
- **APRS (144.800 MHz):** GPS konum + kısa paket mesaj. Yazılım: **Direwolf** (https://github.com/wb2osz/direwolf), **YAAC** (https://www.ka2ddo.org/ka2ddo/YAAC.html), **APRSdroid** (https://aprsdroid.org).
- **NVIS Anten (Türkiye İçi 0–500 km):** 40m/80m tel dipolü yerden 4–7 metre yükseğe gererek dağlık arazideki kör noktaları iyonosferden dikey yansımayla aşarsın.
- **AREDN Mesh:** Ubiquiti/MikroTik cihazlarda 2.4/5.8 GHz amatör bantta yüksek hızlı IP mesh (lisanslı): https://www.arednmesh.org
- **Uydu Mesajlaşma:** **Garmin inReach Mini 2** (Iridium), Zoleo, SPOT X, Iridium 9555, Starlink Portable.

> [!IMPORTANT]
> **2025/2026 HAVA UYDUSU GÜNCELLEMESİ:** Analog **NOAA-18** (Haziran 2025), **NOAA-15** ve **NOAA-19** (Ağustos 2025) uyduları **emekliye ayrılmıştır**; `WXtoImg` artık canlı NOAA yayını alamaz. Güncel ücretsiz hava görüntüsü için **Meteor-M2-3** ve **Meteor-M2-4** uydularının **137.9 MHz LRPT** dijital yayınını RTL-SDR + **SatDump** (https://github.com/SatDump/SatDump) ile çözün!

### 3.5 Türkiye & Uluslararası Acil Frekans Kartı

| Frekans | Band / Mod | Kullanım |
|---------|------------|----------|
| **145.500 MHz** | VHF (FM) | **Türkiye Ulusal VHF Simpleks Acil & Çağrı** |
| **433.500 MHz** | UHF (FM) | **Türkiye Ulusal UHF Şehir İçi / Enkaz Acil** |
| **144.800 MHz** | VHF (FSK) | **APRS Ulusal / Avrupa GPS & Paket** |
| **446.000–446.200 MHz** | UHF (FM) | **PMR446 Lisanssız El Telsizi** |
| **868 MHz (`EU_868`)** | ISM / LoRa | **Meshtastic Türkiye Standart Bandı (Lisanssız)** |
| **7.090 / 7.092 MHz** | HF 40m (LSB) | **Türkiye Gündüz Afet Koordinasyonu** |
| **3.760 / 3.777 MHz** | HF 80m (LSB) | **Türkiye Gece Afet Haberleşmesi** |
| **7.078 / 14.078 MHz** | HF (USB) | **JS8Call Zayıf Sinyal Mesajlaşma** |
| **14.300 MHz** | HF 20m (USB) | **IARU Uluslararası Acil Koordinasyon** |
| **156.800 MHz / 121.500 MHz** | VHF | **Deniz Kanal 16 / Havacılık Acil** |
| **406.028 MHz / 137.900 MHz** | UHF / VHF | **COSPAS-SARSAT Kurtarma / Meteor-M2 LRPT** |

---

<a id="katman-4"></a>
## 🤖 KATMAN 4 — USB'den Çalışan Sansürsüz, Hızlı AI + Offline PDF RAG

### 4.1 Hız + Kalite + Sansürsüzlük Formülü: MoE & Abliterated Modeller

- **Abliterated / Heretic Modeller:** Modelin zekasını koruyarak yalnızca yapay reddetme ("bunu söyleyemem") vektörlerini cerrahi olarak temizler. **Dolphin** serisi ise filtresiz veri setiyle eğitilir.
- **MoE (Mixture of Experts) Avantajı:** Örn. **Qwen3-30B-A3B** (30.5B toplam / sadece **3.3B aktif**) veya **Gemma 4 26B-A4B** yüksek bilgi kapasitesini çok küçük model hızında sunar *(tüm ağırlık RAM/VRAM'e sığmalıdır)*.

| Model | Boyut / Aktif | Min RAM/VRAM | Hız | Sansür | Türkçe | Kullanım |
|-------|---------------|--------------|-----|--------|--------|----------|
| **`phi4-mini`** | 3.8B | 4 GB | ⚡⚡⚡⚡⚡ | Kısmi | ★★☆ | Raspberry Pi 5 / eski laptop |
| **`qwen3:8b-instruct-abliterated`** | 8B | 6–8 GB | ⚡⚡⚡⚡ | ✅ Tam | ★★★★★ | **8 GB RAM laptop için #1** |
| **`dolphin3`** (8B) | 8B | 6–8 GB | ⚡⚡⚡⚡ | ✅ Tam | ★★★ | Kodlama, genel komut takibi |
| **`huihui_ai/gemma3-abliterated:12b`** | 12B | 10–12 GB | ⚡⚡⚡ | ✅ Tam | ★★★★ | Dengeli orta sistem |
| **`qwen3-14b-abliterated` (`Q4_K_M`)** | 14B | 12 GB | ⚡⚡⚡ | ✅ Tam | ★★★★★ | **16 GB RAM için en güçlü Türkçe** |
| **`Qwen3-30B-A3B` (MoE Abliterated)** | 30.5B / 3.3B | 18–24 GB | ⚡⚡⚡⚡ | ✅ Tam | ★★★★★ | 30B zekası + yüksek hız |
| **`Dolphin 3.0 Mistral 24B`** / **`Qwen3.8-27B-Uncensored`** | 24–27B | 16–24 GB | ⚡⚡ | ✅ Tam | ★★★★☆ | RTX 3090/4090/5090 iş istasyonu |

**Güvenilir GGUF Kaynakları:** `bartowski` (https://huggingface.co/bartowski) · `cognitivecomputations` (https://huggingface.co/cognitivecomputations) · `huihui-ai` · `NousResearch` · `orcarouter`.  
*(Not: Yeni Qwen3.x / Gemma 4 modelleri için **Ollama / LM Studio / llama.cpp** güncel tutulmalı ve akıl yürütme döngüsü olmaması için **`OLLAMA_CONTEXT_LENGTH=16384`** ayarlanmalıdır).*

### 4.2 Taşınabilir USB Ollama + Open WebUI Offline PDF RAG Kurulumu

**USB Kök Dizininde Windows (`start-ollama.bat`) ve Linux/Mac (`start-ollama.sh`):**
```bat
@echo off
set OLLAMA_MODELS=%~d0\ollama\models
set OLLAMA_HOST=127.0.0.1:11434
set OLLAMA_CONTEXT_LENGTH=16384
"%~d0\ollama\ollama.exe" serve
```
```bash
export OLLAMA_MODELS="$(cd "$(dirname "$0")" && pwd)/ollama/models"
export OLLAMA_CONTEXT_LENGTH=16384
ollama serve
```

Modelleri ve **RAG embedding modelini** tek seferde USB SSD'ye (Samsung T7 / SanDisk Extreme) indir:
```bash
ollama pull qwen3:8b-instruct-abliterated
ollama pull dolphin3
ollama pull mxbai-embed-large    # PDF kitaplarını offline taramak için şart!
```

**Open WebUI ile Kitaplarını AI'a Okut (Offline PDF RAG):**
```bash
docker run -d --name open-webui -p 3000:8080 --add-host=host.docker.internal:host-gateway \
  -v open-webui:/app/backend/data --restart always ghcr.io/open-webui/open-webui:main
```
`http://localhost:3000` → **Admin Panel > Settings > Documents** → Embedding Engine: **Ollama (`mxbai-embed-large`)** seç → **Workspace > Knowledge** içine AFAD, Hesperian ve hayatta kalma PDF'lerini yükle.

**Alternatif Araçlar:** **LM Studio** (https://lmstudio.ai) · **Jan** (https://jan.ai — sıfır telemetri) · **Doomsday OS** (https://github.com/cartesia-one/doomsday-os) · **PocketPal AI (Android/iOS telefonda offline GGUF çalıştırır!)** (https://github.com/a-ghorbani/pocketpal-ai).

---

<a id="katman-5"></a>
## 📖 KATMAN 5 — Resmi Afet Yayınları & Açık Lisanslı PDF Kaynakları

> [!NOTE]
> **Telif ve Bağlantı İlkesi:** Bu depoda üçüncü taraf PDF dosyaları barındırılmaz; yalnızca resmi kurumların ücretsiz halk eğitim yayınları, Creative Commons / açık eğitim kaynakları ve kamu malı (Public Domain) kütüphanelerin doğrudan URL'leri listelenir.

### 5.1 Açık Lisanslı & Kamu Malı Kütüphaneler
| Arşiv / Repo | İçerik & Lisans | Doğrudan Link |
|--------------|-----------------|---------------|
| **Survivor Library** | 13.000+ kamu malı (1923 öncesi & devlet yayını) PDF: tarım, demircilik, kimya, marangozluk, tıp | https://www.survivorlibrary.com/library-download.html |
| **CD3WD (Appropedia)** | Kırsal kalkınma, su mühendisliği ve düşük teknoloji açık kütüphanesi | https://www.appropedia.org/CD3WD |
| **Lessons In Electric Circuits** | Tony Kuphaldt 6 ciltlik açık kaynak elektronik/elektrik ders arşivi *(Design Science License)* | https://www.ibiblio.org/kuphaldt/electricCircuits/ |
| **Project Gutenberg & FAO** | Kamu malı teknik/klasik kitaplar & BM FAO tarım/sulama yayınları | https://www.gutenberg.org · https://www.fao.org/publications |

### 5.2 Resmi Kurum, Tıp, Afet, KBRN & Telsiz PDF'leri
- **AFAD Temel Eğitim Kitapları (Resmi Türkiye PDF):** https://www.afad.gov.tr/temel-egitim-kitaplari *(Kişisel yedekleme ve eğitim için resmi siteden indiriniz)*
- **Türk Kızılay Akademi (İlk Yardım & Psikolojik İlk Yardım Türkçe PDF):** https://kizilayakademi.org.tr
- **Hesperian Sağlık Rehberleri (*Where There Is No Doctor / Köylülere Doktor Olmadığı Zaman*, *Su & Sanitasyon TR*):** https://hesperian.org/books-and-resources/ · Türkçe Su Rehberi PDF: https://hesperian.org/wp-content/uploads/pdf/tr_cgeh_2011/tr_cgeh_2011_06.pdf
- **IASC / WHO Acil Durumlarda Ruh Sağlığı:** https://interagencystandingcommittee.org
- **TTB & TATD Acil Rehberleri:** https://www.ttb.org.tr · https://tatd.org.tr
- **ABD Kamu Malı Askeri & İlk Yardım Kılavuzları (`FM 3-05.70`, `FM 4-25.11`, `NEETS`):** https://armypubs.army.mil/ · https://archive.org/details/UsArmyFirstAidManualFm4-25.11 · https://archive.org/details/NEETSModule01
- **JTS TCCC (Taktik Travma / MARCH PAWS):** https://jts.health.mil/index.cfm/PI_CPGs/cpgs
- **Wilderness Medicine (Açık Erişim Ders Kitapları):** https://www.aeriemedicine.com/textbook · https://awls.online · https://www.worldextrememedicine.com/education/free-resources · https://wms.org/wem/guidelines
- **Nuclear War Survival Skills (Cresson Kearny — ORNL Kamu Malı PDF):** https://archive.org/details/NuclearWarSurvivalSkillsCressonKearny1987 · http://www.oism.org/nwss/ · https://www.survivorlibrary.com/library/nuclear-war-survival-skills.pdf
- **FEMA Are You Ready? (Kamu Malı PDF):** https://www.ready.gov/sites/default/files/2021-11/are-you-ready-guide.pdf
- **ARRL & TRAC Telsiz Kaynakları:** https://www.arrl.org/shop/books · https://www.trac.org.tr/egitim

---

<a id="katman-6"></a>
## 🇹🇷 KATMAN 6 — Türkiye'ye Özel Coğrafya, Afetler, KKKA, Engerek & Bitkiler

- **Deprem & Toplanma Alanı:** Sarsıntıda **Çök-Kapan-Tutun**; ardından önceden **turkiye.gov.tr** üzerinden öğrenilen **Acil Durum Toplanma Alanı**na git ve tabeladaki QR kodla teyit et.
- **Sel:** Diz boyu akan suya ASLA girme / araç sürme.
- **Orman Yangını:** Sentetik giysi giyme (eriyip deriye yapışır); pamuklu/yün giy, erken tahliye ol.
- **Kene ve KKKA (Tokat, Sivas, Kelkit Vadisi vb.):** İnce uçlu cımbızla deriye en yakın yerden tutup **düz çek** ve antiseptik sür. **ASLA alkol, kolonya, yağ, vazelin, ateş/sigara kullanma ve keneyi ezme** (virüsü kana kusar!). 2–14 gün içinde yüksek ateş/kanama olursa acil tıbbi yardım al.
- **Türkiye Engerekleri (*Montivipera xanthina*, *Macrovipera lebetina*):** Hastayı sakin ve hareketsiz yatır, uzvu kalp hizasında/altında tut, yüzük/saat çıkar. **ASLA kesme, emme, turnike veya buz uygulama.**
- **Akrepler (Güney/Güneydoğu):** Ayakkabı ve uyku tulumunu silkele; sokmada sabunlu su + soğuk kompres, sistemik belirtide acil müdahale.
- **Türkiye Yenilebilir Yabani Bitkileri:** **Isırgan Otu** (mutlaka haşla!), **Ebegümeci**, **Karahindiba**, **Radika**, **Yabani Hardal** (haşla). **Sütlü özsu, beyaz şemsiye çiçek (baldıran otu ölümcüldür!), üçlü parlak yaprak ve acı badem kokusundan kesin kaçın!**

---

<a id="katman-7"></a>
## 🩺 KATMAN 7 — Saha Tıbbı, İlaç Stoku (SLEP), WHO ORS, Su, Barınak, Hava & Gıda Üretimi

### 7.1 Tıbbi Stok, SLEP ve WHO Ev Yapımı ORS
- **SLEP Programı:** Serin, karanlık, kuru, hava geçirmez saklanan katı tabletler (parasetamol, ibuprofen, siprofloksasin, doksisiklin) yıllarca kararlılığını korur. **ASLA tarihi geçmiş kullanılmaması gerekenler:** Sıvılar, insülin, **tetrasiklin**, nitrogliserin, epinefrin.
- **Stok Listesi:** Reçeteli geniş spektrumlu antibiyotik (hekim onaylı), 3–6 aylık kronik ilaçlar, CAT Turnike + İsrail bandajı + Chest Seal + Povidon-İyot/Klorheksidin, Loperamid, İbuprofen/Parasetamol, ORS paketleri.
- **WHO Ev Yapımı ORS (İshal/Sıvı Kaybı İçin):** **1 Litre** temiz su + **6 silme çay kaşığı (~40 g)** şeker + **1/2 silme çay kaşığı (~3.5 g)** tuz → eriyene kadar karıştır *(fazla tuz tehlikelidir!)*.

### 7.2 Sanitasyon (WHO / SPHERE) & Su Arıtma
- **Tuvalet/Atık Çukuru:** Su kaynağından **en az 30 metre (100 ft) uzaklıkta ve eğim/akıntı olarak aşağısında**, barınaktan 15–50 m uzakta, cat-hole 15–20 cm derinlikte olmalı.
- **Su Arıtma:** Tülbentle kaba süzme → Mekanik filtre (Sawyer Squeeze / LifeStraw / Berkey) → **Kaynatma** (1 dk; 1500m+ rakımda 3 dk) veya **Katkısız Çamaşır Suyu %5–6** (berrak suya **2 damla / 1 L**, bulanık suya **4 damla / 1 L**, 30 dk bekle) veya **SODIS** (şeffaf PET şişede 6+ saat güneş).

### 7.3 Barınak, Yön Bulma & İnternetsiz Hava Tahmini
- **Barınak:** Zemin ısısı havadan 2–3x hızlı soğutur → min. 10–15 cm kuru yalıtım. Doğal **Debris Hut** -15°C dış ortamda içi +10°C tutabilir. 6 temel düğüm: *Bowline, Clove Hitch, Taut-line Hitch, Figure-8, Sheet Bend, Prusik*.
- **Yön Bulma:** Pusula (TR deklinasyonu ~+5°–+6° Doğu), Güneş çubuk gölge (Batı→Doğu), Analog saat (akrep güneşe, akrep–12 ortası Güney), **Kutup Yıldızı** (Büyükayı ön 2 yıldız × 5).
- **Hava Tahmini & Buys Ballot Yasası:** Sirüs (24–48s değişim), Sirostratüs Hale (12–24s yağış), Kümülonimbus (fırtına). Barometrede hızlı düşüş = fırtına. **Buys Ballot Yasası (Kuzey Yarımküre):** Sırtını rüzgara dön → Alçak basınç/fırtına merkezi **SOLUNDA**dır.

### 7.4 Gıda Üretimi & Elektriksiz Soğutma
- **Filizlendirme (3–5 günde taze besin):** Kavanozda mercimek/maş/yonca tohumunu günde 2 kez durula.
- **Atalık (Heirloom) Tohum:** F1 hibrit değil açık tozlaşan tohumları oksijen emicili cam kavanozda sakla.
- **Zeer Pot (Elektriksiz Buzdolabı):** İç içe iki sırsız toprak saksı + aradaki 5 cm boşluğa sürekli ıslak tutulan kum → kuru iklimde iç sıcaklık **8–16°C** düşer.
- **Tütsüleme & Kurutma:** Et/balık tuzlanıp sert ağaç dumanında (<30°C) tütsülenir (*çam/reçineli ağaç kullanma!*). Mylar + oksijen emicide pirinç/fasulye/buğday **25–30 yıl** dayanır.

---

<a id="katman-8"></a>
## 🧠 KATMAN 8 — Psikoloji, Grup Liderliği, Güvenlik Nöbeti, Takas & EDC

- **Psikoloji & Grup:** Panikteki insanlara hemen somut küçük görevler ver; günlük rutin (yemek/temizlik/sohbet) kur. Becerilere göre 4 rol (**Güvenlik, Lojistik/Rasyon, Tıp/Hijyen, Teknik/Enerji**) belirle ve rasyonları şeffaf dağıt.
- **Nöbet Çizelgesi:** Mümkünse **asla tek kişi nöbet tutma (en az 2 kişi)**. Vardiya 2–4 saat; biyolojik dikkat düşüşü olan **03:00–05:00** aralığı için vardiyaları her gün kaydır.
- **Takas Değerleri:** Kahve, çay, tütün, yüksek alkol, tuz/şeker/bal, antibiyotik merhem, ağrı kesici, sabun, çamaşır suyu, BIC çakmak, ferro çubuk, vida/çivi, el testeresi, atalık tohum.
- **3 Katmanlı EDC:**
  1. *Cep:* Çakı/Leatherman, BIC çakmak + ferro, fener, pusula, düdük, Rite-in-the-Rain defter, 64 GB USB (Kiwix TR + PDF'ler).
  2. *GHB Çanta:* 2–3 L su + Sawyer Squeeze, 3 günlük kuru gıda, 30 günlük ilaç + Travma kiti (CAT Turnike, İsrail bandajı, Chest Seal), kağıt harita, **Meshtastic 868 MHz node**, 20.000 mAh powerbank + 25W güneş paneli, 256 GB USB SSD (ZIM + AI), nakit para.
  3. *Ev/Araç (72s BOB):* Çadır/branda, -10°C uyku tulumu, balta/testere, Berkey filtre, PMR446 + HF/VHF telsiz, 500Wh+ LiFePO4 güç istasyonu, su geçirmez tapu/evrak dosyası.

---

<a id="katman-9"></a>
## 🔐 KATMAN 9 — Siber Güvenlik, DIY Faraday Kafesi, e-Devlet Yedekleme & Enerji

- **DIY Faraday Kafesi (EMP / CME):** Plastik/ahşap dış kutu içine kesintisiz bindirmeli bakır/alüminyum örgü → karton/köpük yalıtkan katman → iç metal kutu/ESD torba. İçine yedek laptop, SSD/USB ve telsiz koy.
- **Dijital Güvenlik:** **Tails OS** (https://tails.net) · **VeraCrypt** Portable & Gizli Hacim (https://veracrypt.jp) · **KeePassXC** (https://keepassxc.org) · **CyberChef Offline HTML** (https://github.com/gchq/CyberChef/releases).
- **One-Time Pad (OTP):** Zarla üretilmiş tamamen rastgele, mesajdan uzun anahtar; her sayfa **sadece 1 kez** kullanılıp imha edilir.
- **Türkiye Evrak Yedekleme:** **turkiye.gov.tr** üzerinden barkodlu Tapu dökümü, DASK, kimlik, diploma ve Toplanma Alanı çıktısını hem su geçirmez fiziksel poşette hem VeraCrypt konteynerinde sakla.
- **Enerji (LiFePO4 + Güneş):** 100–400W panel + MPPT + **100–200Ah LiFePO4** (2000–5000 döngü, gaz çıkarmaz). Mümkünse 12V / USB-C PD ile doğrudan besleme yap.

---

<a id="eylem-plani"></a>
## 🗂️ Haftalık Eylem Planı & Doğrulanmış Linkler

1. **Hafta 1 (Harita & Evrak):** e-Devlet Toplanma Alanı + Tapu/DASK yedekle → OsmAnd Türkiye haritasını indir → Bölge kağıt haritası + pusula al.
2. **Hafta 2 (Bilgi & Medya Arşivi):** Kiwix + `wikipedia_tr` + `wikimed_en` + `ifixit` indir → **ArchiveBox / `yt-dlp` / `youtube2zim`** ile önemli eğitim videolarını ve siteleri kaydet → Hesperian, AFAD, Kızılay ve Survivor Library PDF'lerini indir.
3. **Hafta 3 (USB AI + RAG):** USB SSD'ye Portable Ollama + `qwen3:8b-instruct-abliterated` + `mxbai-embed-large` + Open WebUI kur; PDF'leri Knowledge Base'e bağla.
4. **Hafta 4 (İletişim, Tıp & Enerji):** PMR446 + 2x Meshtastic `EU_868` kur → PACE + Dead Drop + check-in saatini ailece belirle → KEGM/TRAC sınavına hazırlan → Sawyer filtre, ORS malzemesi, 3–6 aylık ilaç, atalık tohum ve LiFePO4/güneş panelini tamamla.

> **Katkı, Güvenlik & Düzeltme:** Açık kaynak yazılım katkıları için [CONTRIBUTING.md](CONTRIBUTING.md), güvenlik ve uyar-kaldır bildirimleri için [SECURITY.md](SECURITY.md), kullanmadan önce ise **[DISCLAIMER.md](DISCLAIMER.md)** dosyasını inceleyin.

