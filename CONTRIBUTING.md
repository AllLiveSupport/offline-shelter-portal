# 🤝 Katkı Rehberi / Contributing Guide

**[🇹🇷 Türkçe](#tr) · [🇬🇧 English](#en)**

---

<a id="tr"></a>
## 🇹🇷 Türkçe — Katkıda Bulunma ve Güvenli İçerik Politikası

SIĞINAK PORTAL projesinin amacı internetsiz ortamda hayatta kalma, haritalama, iletişim, saha tıbbı ve yerel yapay zeka araçlarını **yasal, doğrulanmış ve tamamen çevrimdışı** biçimde sunmaktır.

### Neler Ekleyebilirsiniz?
- `siginak-app/`, `acil-harita-app/`, `packaging/` ve `tests/` için hata düzeltmeleri, performans veya erişilebilirlik iyileştirmeleri
- Resmi kurumların halka açık eğitim PDF bağlantıları (`AFAD`, `Türk Kızılay`, `FEMA`, `CENAPRED`, `WHO` vb.) — yalnızca doğrudan resmi kaynak URL'si olarak
- Açık kaynak yazılım, Kiwix `.zim`, Hesperian veya kamu malı teknik arşiv güncellemeleri
- Yerel dil/bölge rehberi iyileştirmeleri (`README*.md`) ve kırık bağlantı düzeltmeleri

### Kesin Kurallar (Pull Request Açmadan Önce Kontrol Edin)
1. **Telifli / Korsan İçerik Kesinlikle Yasaktır:** Ticari kitap PDF'leri, karma korsan torrent listeleri veya izin verilmemiş kaynakları eklemeyin. Yalnızca kamu malı, Creative Commons, açık erişim veya resmi kurum bağlantıları kabul edilir.
2. **Ticari Uydu Görüntüsü / Özel Veri Eklemeyin:** Google, Esri, Bing, Maxar veya lisanssız ticari uydu karolarını (`.pmtiles` vb.) asla depoya yüklemeyin. Harita verileri yalnızca OpenStreetMap (`ODbL`) veya kamu malı (NASA SRTM) kaynaklı olabilir.
3. **Büyük İkili Dosya ve Kişisel Veri Yüklemeyin:** `*.zim`, `*.gguf`, `*.pmtiles`, `*.apk`, `*.pdf`, `*.sgvault`, kişisel disk yolları (`/home/...`, `/run/media/...`), API anahtarları veya özel sertifikalar kesinlikle commit edilmemelidir (`.gitignore` kurallarını koruyun).
4. **Düz Çeviri Yapmayın:** Yeni bir dil eklerken o bölgenin acil numaralarını, telsiz bant mevzuatını (`BTK/KEGM`, `FCC`, `Ofcom` vb.) ve doğal tehlikelerini yerelleştirin.
5. **Çift Lisans Onayı:**
   - Yazılım kodu, scriptler ve paketleme dosyaları (**`siginak-app/`**, **`acil-harita-app/`**, **`packaging/`**, **`tests/`**) katkılarınızı **[GNU GPL-3.0](LICENSE)** altında,
   - Rehber ve dokümantasyon (`README*.md`, `*.md`) katkılarınızı **[CC BY-SA 4.0](LICENSE-DOCS.md)** altında yayınlamayı kabul etmiş olursunuz.

### Hata, Güvenlik Açığı veya Telif Bildirimi
Güvenlik açığı veya yanlış tıbbi/hukuki içerik ya da bağlantı kaldırma (Notice & Takedown) talebi için **[SECURITY.md](SECURITY.md)** dosyasını inceleyip GitHub Issue açabilirsiniz.

---

<a id="en"></a>
## 🇬🇧 English — Contributing & Safe Content Policy

This repository curates **legal, verified, zero-telemetry** offline survival documentation and single-binary desktop/USB software.

### What Can You Contribute?
- Bug fixes, UI/accessibility improvements, and offline engineering PRs in `siginak-app/`, `acil-harita-app/`, `packaging/`, and `tests/`
- Official public agency disaster-preparedness links (`Ready.gov/FEMA`, `AFAD`, `Red Cross`, `WHO`, `JTS CoTCCC`, `Hesperian`, etc.) — links only, never re-hosted copyrighted files
- Open-source tool updates (`Kiwix`, `KoboldCpp`, `whisper.cpp`, `Piper`, `Protomaps`, `Meshtastic`, `Reticulum`, `SatDump`)
- Regional emergency handbook updates (`README*.md`) and broken-link fixes

### Strict Rules
1. **No Pirated or Ambiguous Copyrighted Files:** Do NOT submit links to commercial book mirrors or mixed copyrighted collections. Only public domain, Creative Commons, open-access, and official agency URLs are accepted.
2. **No Proprietary Map/Satellite Tiles:** Never commit commercial satellite imagery (Google, Esri, Bing, Maxar, etc.) or proprietary map dumps. Map layers in git must strictly rely on OpenStreetMap (`ODbL`) or public-domain elevation sources (NASA SRTM).
3. **Keep the Repo Lean & Private-Free:** Never commit large binaries (`*.zim`, `*.gguf`, `*.pmtiles`, `*.apk`, `*.pdf`), personal vaults (`.sgvault`), private keys, or local developer paths.
4. **Localize, Don't Just Translate:** Adapt emergency numbers, amateur/ISM radio laws, and regional biological/weather hazards per region.
5. **Dual-License Agreement:** By submitting a Pull Request, you license:
   - Software source code & build scripts under **[GNU GPL-3.0](LICENSE)**, and
   - Handbook & documentation prose under **[CC BY-SA 4.0](LICENSE-DOCS.md)**.

### Takedown, Medical Errata & Security Reports
Please review **[SECURITY.md](SECURITY.md)** and open a GitHub Issue or Private Security Advisory as appropriate.
