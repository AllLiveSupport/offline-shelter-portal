# Çevrimdışı Türkiye Harita Veri Paketi (`Web_Harita/data/`)

Bu klasörde yer alan yüksek boyutlu ikili harita dosyaları GitHub'ın **100 MB/dosya** git limiti ve **2 GB/dosya** Release limiti nedeniyle `.gitignore` ile hariç tutulmuştur:

- `turkey_vector.pmtiles` (~1.2 GB — `z0–z14` Türkiye OpenStreetMap vektör binalar, yollar ve sokaklar · `ODbL`)
- `turkey_routes.bin` (~183 MB — 6.59M düğüm çevrimdışı sokak yönlendirme grafı · `OSM ODbL`)
- `emea_street_z0_z14.pmtiles` (~28 GB — Protomaps resmi Avrupa/Orta Doğu/Kafkasya sokak katmanı) + `world_cities_z0_z8.pmtiles` + `geonames_global.sqlite` (Portal üzerinden doğrudan indirilebilir)
- `turkey_satellite.pmtiles` (~3.7 GB — Opsiyonel yüksek çözünürlüklü uydu katmanı; 3.7 GB boyutu nedeniyle ve üçüncü taraf uydu görüntüsü telif haklarına saygı gereği GitHub veya Release'e yüklenmez, yalnızca kullanıcının kendi yasal yerel arşivi için yerel diskte tanınır)

## Depo İçinde Doğrudan Bulunan Güvenli Türkiye Harita Çekirdeği

Ana proje reposunda (`02_HARITALAR_VE_POI/Web_Harita/` ve `siginak-app/assets/web_harita_core.tar.gz` içinde):
- **81 İl / 207.926 Acil POI verileri (`poi_data/`)** — Hastane, eczane, içme suyu, toplanma alanı, akaryakıt, market (`© OpenStreetMap contributors`, **ODbL**)
- **Türkiye yol, akarsu ve idari sınır vektörleri (`map_data/`)** — (`© OpenStreetMap contributors`, **ODbL**)
- **Arazi kabartma gölgeleme karoları (`relief_tiles/`)** — (**NASA/USGS SRTM Public Domain**)
- **Leaflet (`BSD-2`), MapLibre GL JS & PMTiles (`BSD-3`), `ACIL_HARITA_TR.html` (`GPL-3.0`) ve `usb_harita_sunucu.py` (`GPL-3.0`)**

Yani hiçbir büyük `.pmtiles` dosyası indirmeden bile, **depoyu klonladığınız anda Türkiye Acil Durum Haritası ve 207.926 POI arama internet olmadan kutudan çıktığı gibi çalışır.**
