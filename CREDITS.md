# 📜 Kaynakça, Üçüncü Taraf Açık Kaynak Projeler & Teşekkürler (Credits & Attributions)

> 🌐 **Bu belge SIĞINAK PORTAL projesinin ayakta durmasını sağlayan tüm üçüncü taraf açık kaynak yazılımları, yapay zeka modellerini, çevrimdışı ansiklopedi/harita arşivlerini ve kamu kütüphanelerini belgelemek ve sahiplerine hakkını teslim etmek amacıyla hazırlanmıştır.**

SIĞINAK PORTAL, bağımsız geliştiricilerin, vakıfların ve açık kaynak topluluklarının ürettiği araçları **internetsiz afet/sığınak kullanımına uygun tek bir çevrimdışı çatı altında birleştiren** (`GNU GPL-3.0`) bir orkestrasyon arayüzü ve açık bilgi rehberidir (`CC BY-SA 4.0`). Aşağıda listelenen araçların, motorların, modellerin ve veri kümelerinin fikri mülkiyeti kendi yazarlarına ve topluluklarına aittir.

---

## 1. Gömülü Web Araçları, Bilgi Sunucuları & Saha Paketleri

| Proje / Araç | Sahibi / Geliştirici | Lisans | SIĞINAK PORTAL İçindeki Kullanım Yeri |
| :--- | :--- | :--- | :--- |
| **[IT-Tools](https://github.com/CorentinTh/it-tools)** | Corentin Thomasset (**CorentinTh**) | GPL-3.0 | **IT-Tools & Hesaplar (`siginak-app/assets/it-tools`, `/it-tools/`):** Alt ağ hesaplayıcı, SHA-256/AES/RSA kripto, JSON/YAML/Regex, QR ve 80+ yardımcı araç |
| **[CyberChef](https://github.com/gchq/CyberChef)** | **GCHQ** (UK Government Communications Headquarters) | Apache-2.0 | **Tıbbi Triyaj & Kasa / Siber Araçlar (`/cyberchef/`):** İstemci taraflı şifreleme, kod çözme ve veri analizi |
| **[Kiwix](https://www.kiwix.org/) & [kiwix-tools](https://github.com/kiwix/kiwix-tools) / [libzim](https://github.com/openzim/libzim)** | **Kiwix Foundation** & openZIM Contributors | GPL-3.0 | **Kiwix & Evrensel Arama (`kiwix-serve`, `kiwix-manage`):** `.zim` ansiklopedi, tıp, tamir ve TED arşivlerinin çevrimdışı sunumu & OPDS |
| **[Project NOMAD](https://github.com/Crosstalk-Solutions/project-nomad)** | Crosstalk Solutions / **NOMAD Contributors** | Açık Kaynak | **Tıbbi Triyaj & Kasa (`NOMAD Doğal/İlk Yardım`):** Çevrimdışı saha sağlık veri seti yapısı ve esin kaynağı |
| **[Ventoy](https://www.ventoy.net/)** | **longpanda** (Ventoy Project) | GPL-3.0 | **Kurtarma USB (Ventoy):** Çift bölümlü önyüklenebilir kurtarma ISO ve veri USB yerleşim düzeni (`packaging/ventoy/ventoy.json`) |

---

## 2. Yerel Yapay Zeka Motorları, Konuşma (STT/TTS) & Açık Ağırlıklı Modeller

| Proje / Model | Sahibi / Kurum | Lisans | Kullanım Yeri |
| :--- | :--- | :--- | :--- |
| **[KoboldCpp](https://github.com/LostRuins/koboldcpp)** | **LostRuins** & Katkıcılar | AGPL-3.0 | **Yerel AI Sunucusu:** Tek çalıştırılabilir ikili ile LLM sohbet, GGUF embeddings, Vision (`mmproj`) ve sesli dikte sunucusu |
| **[llama.cpp](https://github.com/ggml-org/llama.cpp)** | **Georgi Gerganov** & `ggml-org` | MIT | KoboldCpp altındaki temel CPU/Vulkan/CUDA GGUF çıkarım çekirdeği |
| **[whisper.cpp](https://github.com/ggml-org/whisper.cpp) & Whisper** | **Georgi Gerganov** / **OpenAI** | MIT | **Sesli Dikte & Eller Serbest Sesli Mod:** Çevrimdışı `ggml-small-q5_1.bin` ses-metin (STT) çözümü |
| **[Piper TTS](https://github.com/rhasspy/piper)** | **Michael Hansen (Rhasspy)** & **OHF-Voice / Nabu Casa** | MIT / CC0 / CC BY 4.0 | **Sesli Okuma (TTS):** Çevrimdışı Türkçe (`tr_TR-fahrettin-medium` · CC0) ve İngilizce (`en_US-libritts_r-medium` · CC BY 4.0) nöral ses sentezi |
| **Qwen3 / Qwen3.5 / Qwen2.5-Coder** | **Alibaba Cloud (Qwen Team)** | Apache-2.0 / Qwen License | Çevrimdışı genel sohbet, RAG, çok modlu görsel (`mmproj`) ve teknik kod/RF analizi |
| **Huihui Abliterated Qwen Varyantları** | **huihui-ai** Açık Topluluğu | Model Kaynak Lisansı | Çevrimdışı sansürsüz bilgi erişimi profili |
| **MedGemma 2 / TxGemma / TranslateGemma** | **Google DeepMind / Health AI Developer Foundations** | HAI-DEF Kullanım Koşulları | Klinik özet, farmakoloji/toksikoloji ve çok dilli uzman modelleri *(tıbbi tanı yerine geçmez)* |
| **Phi-4-mini-instruct** | **Microsoft** | MIT | Çevrimdışı STEM, matematik, fizik ve mühendislik hesapları |
| **Dolphin 3.0 (Llama 3.1)** | **Cognitive Computations (Eric Hartford)** | Llama 3.1 Community | Genel amaçlı çevrimdışı yardımcı dil modeli seçeneği |
| **BGE-M3** | **BAAI** (Beijing Academy of Artificial Intelligence) | MIT | Çok dilli yoğun vektör arama (PDF RAG anlamsal geri getirme) |

---

## 3. PDF Okuyucu, OCR (Metin Tanıma), Çeviri & Barkod

| Proje / Araç | Sahibi / Kurum | Lisans | Kullanım Yeri |
| :--- | :--- | :--- | :--- |
| **[PDF.js](https://mozilla.github.io/pdf.js/)** (`pdfjs-dist` + `pdf.worker.min.mjs`) | **Mozilla** | Apache-2.0 | **PDF Kütüphane Okuyucu:** Sayfa görüntüleme, metin seçimi (`textLayer`) ve anında çeviri köprüsü |
| **[PyMuPDF (fitz)](https://github.com/pymupdf/PyMuPDF)** | **Artifex Software** | AGPL-3.0 | Arka plan PDF metin çıkarımı ve OCR öncesi sayfa işleme |
| **[Tesseract OCR](https://github.com/tesseract-ocr/tesseract)** & `tessdata_fast` | Google / **Tesseract Contributors** | Apache-2.0 | Taranmış görüntülerden Türkçe + 8 dilde çok çekirdekli metin tanıma |
| **[OCRmyPDF](https://github.com/ocrmypdf/OCRmyPDF)** | **James R. Barlow** | MPL-2.0 | PDF dosyalarına aranabilir metin katmanı ekleme hattı |
| **[Argos Translate](https://github.com/argosopentech/argos-translate)** | **Argos Open Tech (P.J. Finlay)** | MIT | **Çift Yönlü Çeviri Stüdyosu:** İnternetsiz EN↔TR (+AR/FA/RU/UK/DE/FR/ES) nöral makine çevirisi |
| **[CTranslate2](https://github.com/OpenNMT/CTranslate2)** | **OpenNMT** | MIT | Argos Translate altındaki hızlı C++ çıkarım motoru |
| **[ZXing-cpp](https://github.com/zxing-cpp/zxing-cpp) & `zxing_reader.wasm`** | **ZXing-cpp / ZXing Contributors** | Apache-2.0 | **İlaç & İTS Barkod Tarayıcı:** İstemci taraflı GS1 Karekod / GTIN / SKT WebAssembly çözümleme |

---

## 4. Harita, Yükseklik, Telsiz & Mesh İletişim Standartları

| Proje / Veri | Sahibi / Kurum | Lisans | Kullanım Yeri |
| :--- | :--- | :--- | :--- |
| **[OpenStreetMap](https://www.openstreetmap.org/)** | **OpenStreetMap Contributors** | ODbL | Türkiye 81 il ve Dünya vektör haritaları, 207.926 POI verisi ve sokak rota grafiği (`map_data/`, `poi_data/`) |
| **[Protomaps](https://protomaps.com/) · [PMTiles](https://github.com/protomaps/PMTiles) · [go-pmtiles](https://github.com/protomaps/go-pmtiles)** | **Brandon Liu (Protomaps)** | BSD-3-Clause | Tek dosyalı çevrimdışı vektör harita karoları (`pmtiles` Rust crate + JS) |
| **[MapLibre GL JS](https://maplibre.org/)** | **MapLibre Organization** | BSD-3-Clause | Etkileşimli çevrimdışı vektör harita ve 3D arazi/bina görünümü |
| **[Leaflet](https://leafletjs.com/)** | **Volodymyr Agafonkin & Katkıcılar** | BSD-2-Clause | Türkiye Acil Harita çekirdeği, mesafe/alan ölçümü ve karo katmanlama |
| **NASA / USGS SRTM DEM** | **NASA / USGS** | Kamu Malı | Kabartma gölgelendirme (`relief_tiles/`), izohips ve telsiz görüş hattı (`dem.rs`) |
| **[GeoNames](https://www.geonames.org/)** | GeoNames Contributors | CC BY 4.0 | Küresel şehir/yerleşim yeri koordinat arama FTS5 veritabanı |
| **[Meshtastic](https://meshtastic.org/)** | **Meshtastic Project** | GPL-3.0 | USB/TCP LoRa mesh düğüm tarama ve `TAKPacket` CASEVAC acil konum pini |
| **[Reticulum Network Stack (RNS)](https://reticulum.network/) & LXMF** | **Mark Qvist** | Reticulum / MIT | Kriptografik gecikme-toleranslı mesajlaşma (`X25519` + `LXMF`) ve `KISS` köprüsü |
| **[Codec2](https://github.com/drowe67/codec2)** | **David Rowe** | LGPL-2.1 | Ultra düşük bit hızlı (2.4 kbps) ses çerçeveleme referans mimarisi |
| **ATAK Cursor on Target (CoT)** | **TAK Product Center / MITRE** | Açık Şema | Saha günlüğü pinlerini ATAK uyumlu `.cot` XML olarak dışa aktarma |
| **[SatDump](https://github.com/SatDump/SatDump)** | **Aang23 & SatDump Contributors** | GPL-3.0 | Meteor-M2 dijital LRPT uydu görüntüsü çözme & harita katmanı içe aktarma |

---

## 5. Ansiklopedi, Sağlık, Botanik ve Kamu Afet Kaynakları *(Yalnızca Harici Link / Kullanıcı İndirmesi)*

- **Wikimedia Foundation & Toplulukları (`CC BY-SA 4.0`):** Wikipedia, Wiktionary, Wikibooks, Wikisource, Wikivoyage, Wikiquote, Wikiversity (Kiwix `.zim` derlemeleri).
- **Açık Eğitim & Teknik ZIM Ekosistemi:** PhET (`CC BY 4.0`), Project Gutenberg (Kamu Malı), LibreTexts, iFixit, Stack Exchange, Ready.gov (Kamu Malı), Survivor Library (Kamu Malı), Appropedia & CD3WD, TED (`CC BY-NC-ND` harici ZIM).
- **Resmi Kurum & Kamu Kütüphaneleri:** AFAD, Türk Kızılay Akademi, Hesperian Health Guides (`CC BY-NC-SA` / ücretsiz PDF), Tony Kuphaldt (*Lessons In Electric Circuits*, Design Science License), ABD Ordusu / Donanması Kamu Malı El Kitapları (`FM 3-05.70`, `FM 4-25.11`, `NEETS`, `Nuclear War Survival Skills` ORNL), JTS CoTCCC.
- **Biyomedikal & Botanik Referans Veri Kümeleri:** TİTCK İTS kamuya açık ilaç kataloğu, OpenFDA NDC, NIH/NLM Pillbox, Danish Fungi (`DF20`) & zehirli bitki/mantar güvenlik kaynakları.

---

## 6. Uygulama Çekirdeği, Kriptografi ve Arayüz Kütüphaneleri

- **Rust Ekosistemi:** [Tokio](https://tokio.rs/) (MIT), [Axum](https://github.com/tokio-rs/axum) (MIT), [Serde](https://serde.rs/) (MIT/Apache-2.0), [Wry & Tao](https://github.com/tauri-apps/wry) (MIT/Apache-2.0), [Rustls](https://github.com/rustls/rustls) (Apache-2.0/MIT/ISC), [Ring](https://github.com/briansmith/ring) (ISC/OpenSSL), [Reqwest](https://github.com/seanmonstar/reqwest) (MIT/Apache-2.0), `rust-embed`, `rcgen`, `axum-server`, `sha2`, `flate2`, `tar`, `ruzstd`, `lzma-rs`, `sysinfo`, `pmtiles`, `windows-sys`.
- **Ön Yüz (Frontend):** [React](https://react.dev/) (MIT), [Vite](https://vite.dev/) (MIT), [Tailwind CSS](https://tailwindcss.com/) (MIT), [Lucide Icons](https://lucide.dev/) (ISC), [node-qrcode](https://github.com/soldair/node-qrcode) (MIT), [Inter & JetBrains Mono Fontsource](https://fontsource.org/) (SIL OFL 1.1).

---

## 🙏 Teşekkür ve Saygı Notu (Acknowledgements)

Bu projenin arkasındaki en büyük güç tek bir kişi veya yapı değil; bilginin özgürce paylaşılması, şebeke dışı krizlerde insan hayatının korunması ve dijital dirençlilik için yıllardır karşılıksız çalışan **tüm açık kaynak geliştiricileri, OpenStreetMap harita gönüllüleri, Vikipedi yazarları, afet kurtarma ekipleri, amatör telsizciler ve kamuya açık bilimsel veri yayınlayan kurumlardır.**

Başta **CorentinTh (IT-Tools)**, **GCHQ (CyberChef)**, **Kiwix Vakfı**, **LostRuins (KoboldCpp)**, **Georgi Gerganov (`llama.cpp` / `whisper.cpp`)**, **Michael Hansen (Piper TTS)**, **Brandon Liu (Protomaps / PMTiles)**, **Mozilla (PDF.js)**, **P.J. Finlay (Argos Translate)**, **Mark Qvist (Reticulum)**, **Meshtastic Topluluğu**, **OpenStreetMap Gönüllüleri**, **Tauri (Wry/Tao) Ekibi**, **Project NOMAD**, **Hesperian**, **AFAD / Türk Kızılay** ve emeği geçen her bir katkı sunana en içten teşekkürlerimizi sunarız.

> Bir yanlışlık, güncel olmayan lisans veya eksik atıf görürseniz lütfen bir GitHub Issue veya Pull Request açın — her emeğe ve lisansa doğru atıf vermek bizim için temel bir ilkedir.
