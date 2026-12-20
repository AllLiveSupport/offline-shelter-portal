# 🔐 Güvenlik Politikası, Hava-Boşluğu (Air-Gap) Mimarisi ve Bildirim / Security Policy

**[🇹🇷 Türkçe](#tr) · [🇬🇧 English](#en)**

---

<a id="tr"></a>
## 🇹🇷 Türkçe — Güvenlik ve Uyar-Kaldır Politikası

### 1. Sıfır Telemetri & Hava-Boşluğu (Air-Gap) Prensibi
SIĞINAK PORTAL **internetsiz çalışma (offline-first)** esaslı tasarlanmıştır:
- Arka planda **analitik, telemetri, otomatik güncelleme veya gizli dış ağ isteği yapılmaz**.
- Dış ağ trafiği yalnızca kullanıcının açıkça başlattığı işlemler sırasında oluşur (Kurulum Sihirbazı dosya/ZIM indirme, torrent aktarımları, uzak Kiwix OPDS kataloğu tarama).
- Çevrimdışı web siteleri (`/local-site/...`), sıkı **`Content-Security-Policy` (`connect-src 'self'`)** ve dizin dışına çıkmayı engelleyen (`path traversal` korumalı) sanal alan içinde sunulur.
- Kişisel Sağlık/Aile Kasası dosyaları (`.sgvault`) sunucuya gönderilmeden doğrudan tarayıcı WebCrypto ile **AES-256-GCM + PBKDF2** şifrelenir; güncelleme paketleri (`.siginak-update`) **Ed25519** imza ve **SHA-256** özet doğrulamasından geçer.

### 2. Güvenlik Açığı Bildirimi
Lütfen **parolalar, path traversal, LAN PIN atlatma, XSS/CSP kaçışı, komut enjeksiyonu veya kriptografik imza doğrulama** konularındaki bulguları herkese açık Issue olarak paylaşmak yerine doğrudan GitHub **Security → Advisories → Report a vulnerability** üzerinden özel bildirin.

### 3. Hatalı Tıbbi Bilgi / Telif / Uyar-Kaldır (Notice & Takedown)
- Tıbbi triyaj, ilaç veritabanı veya zehirli bitki uyarısında kritik bir hata görürseniz kaynak göstergesiyle GitHub Issue açın.
- Üçüncü taraf bir bağlantı veya referans hakkında telif/kaldırma talebiniz varsa GitHub Issue üzerinden bildirmeniz halinde en kısa sürede kaldırılacaktır.

---

<a id="en"></a>
## 🇬🇧 English — Security Policy & Responsible Disclosure

### 1. Zero-Telemetry & Air-Gap Design
SIĞINAK PORTAL (`SHELTER PORTAL`) is engineered for fully disconnected environments:
- **Zero background telemetry, analytics, or silent outbound requests.**
- Network connections only occur when explicitly triggered by the user (Setup Wizard downloads, BitTorrent peer transfers, or manual remote OPDS catalog queries).
- Local archived sites (`/local-site/...`) are sandboxed with strict **CSP headers (`connect-src 'self'`)** and canonicalized path-traversal guards.
- Personal health/family vaults (`.sgvault`) use client-side **WebCrypto AES-256-GCM + PBKDF2**; signed offline bundles (`.siginak-update`) enforce **Ed25519 signature + SHA-256** verification.

### 2. Reporting Security Vulnerabilities
Please do **not** file public Issues for exploitable security bugs (command injection, CSP bypass, path traversal, LAN auth bypass, cryptographic verification flaws). Report privately via GitHub **Security → Advisories → Report a vulnerability**.

### 3. Medical Errata & Notice-and-Takedown
For urgent medical/botanical safety corrections or copyright link removal requests, open a **GitHub Issue** citing the exact file/URL; maintainers review and act promptly.

