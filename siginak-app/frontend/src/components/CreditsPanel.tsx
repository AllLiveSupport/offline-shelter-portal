import { ExternalLink, Heart, Layers, Scale } from 'lucide-react';

interface CreditEntry {
  name: string;
  author: string;
  license: string;
  usageTr: string;
  usageEn: string;
}

const CREDIT_GROUPS: { titleTr: string; titleEn: string; items: CreditEntry[] }[] = [
  {
    titleTr: 'Gömülü Bağımsız Açık Kaynak Araçlar & Bilgi Sunucuları',
    titleEn: 'Embedded Third-Party Open-Source Tools & Knowledge Servers',
    items: [
      {
        name: 'IT-Tools',
        author: 'Corentin Thomasset (CorentinTh)',
        license: 'GPL-3.0',
        usageTr: '80+ çevrimdışı ağ, kripto, dönüştürme ve geliştirici yardımcı aracı (/it-tools/)',
        usageEn: '80+ offline networking, crypto, encoder & utility tools (/it-tools/)',
      },
      {
        name: 'CyberChef',
        author: 'GCHQ',
        license: 'Apache-2.0',
        usageTr: 'İstemci taraflı veri kodlama, şifreleme ve siber analiz aracı (/cyberchef/)',
        usageEn: 'Client-side encryption, encoding & forensic analysis suite (/cyberchef/)',
      },
      {
        name: 'Kiwix · kiwix-tools · libzim',
        author: 'Kiwix Foundation & openZIM Contributors',
        license: 'GPL-3.0',
        usageTr: 'Wikipedia, tıp, tamir ve TED .zim arşivlerinin çevrimdışı sunumu & OPDS kataloğu',
        usageEn: 'Offline .zim serving for Wikipedia, medical, repair & TED archives + OPDS',
      },
      {
        name: 'Project NOMAD',
        author: 'Crosstalk Solutions / NOMAD Contributors',
        license: 'Open Source',
        usageTr: 'Çevrimdışı saha sağlık & doğal çözüm kütüphanesi referans veri seti',
        usageEn: 'Offline survival health & field remedies dataset structure',
      },
      {
        name: 'Ventoy',
        author: 'longpanda (Ventoy Project)',
        license: 'GPL-3.0',
        usageTr: 'Çift bölümlü önyüklenebilir kurtarma USB yerleşim desteği (ventoy.json)',
        usageEn: 'Dual-partition bootable rescue ISO & data drive layout (ventoy.json)',
      },
    ],
  },
  {
    titleTr: 'Yapay Zeka, Sesli Dikte (Whisper) & Sesli Okuma (Piper)',
    titleEn: 'Local AI, Voice Dictation (Whisper) & Speech Synthesis (Piper)',
    items: [
      {
        name: 'KoboldCpp & llama.cpp',
        author: 'LostRuins · Georgi Gerganov & ggml-org',
        license: 'AGPL-3.0 / MIT',
        usageTr: 'Yerel LLM, Vision (mmproj), BGE-M3 embeddings ve Whisper sunucu motoru',
        usageEn: 'Local LLM, Vision (mmproj), BGE-M3 embeddings & Whisper backend engine',
      },
      {
        name: 'whisper.cpp & OpenAI Whisper',
        author: 'Georgi Gerganov / OpenAI',
        license: 'MIT',
        usageTr: 'Çevrimdışı Türkçe/İngilizce konuşmadan yazıya (STT) dikte & Eller Serbest Mod',
        usageEn: 'Offline multilingual Speech-to-Text dictation & Hands-Free Voice mode',
      },
      {
        name: 'Piper TTS (Fahrettin TR · LibriTTS-R EN)',
        author: 'Michael Hansen (Rhasspy) · Nabu Casa',
        license: 'MIT / CC0 / CC BY 4.0',
        usageTr: 'İnternetsiz Türkçe/İngilizce yapay zeka yanıtları ve protokol sesli okuma',
        usageEn: 'Offline neural voice synthesis for spoken answers & field checklists',
      },
      {
        name: 'Qwen3 / Qwen3.5 / MedGemma 2 / TxGemma / Phi-4-mini / BGE-M3',
        author: 'Alibaba Cloud · Google DeepMind (HAI-DEF) · Microsoft · BAAI',
        license: 'Apache-2.0 / HAI-DEF / MIT',
        usageTr: 'Çevrimdışı akıl yürütme, tıp/toksikoloji referansı, STEM ve anlamsal RAG arama',
        usageEn: 'Offline local reasoning, medical reference, STEM math and hybrid semantic RAG',
      },
    ],
  },
  {
    titleTr: 'PDF Okuyucu, OCR, Nöral Çeviri & Barkod',
    titleEn: 'PDF Reader, OCR, Neural Translation & Barcode',
    items: [
      {
        name: 'Mozilla PDF.js · PyMuPDF · OCRmyPDF · Tesseract OCR',
        author: 'Mozilla · Artifex · James R. Barlow · Tesseract',
        license: 'Apache-2.0 / AGPL-3.0 / MPL-2.0',
        usageTr: 'PDF görüntüleme, seçilebilir metin katmanı ve çok çekirdekli Türkçe/İngilizce OCR',
        usageEn: 'Interactive PDF viewing, text selection layer and multi-core OCR indexing',
      },
      {
        name: 'Argos Translate & CTranslate2',
        author: 'Argos Open Tech (P.J. Finlay) · OpenNMT',
        license: 'MIT',
        usageTr: 'İnternetsiz çift yönlü 9 dil çevirisi (EN↔TR ve afet bölgesi dilleri)',
        usageEn: 'Offline bidirectional neural translation across 9 languages',
      },
      {
        name: 'ZXing GS1 Karekod Çözümleyici',
        author: 'ZXing Contributors',
        license: 'Apache-2.0',
        usageTr: 'İlaç kutusu İTS/GS1 karekod, GTIN, parti ve SKT okuma',
        usageEn: '2D GS1 medication DataMatrix / GTIN / expiry parsing',
      },
    ],
  },
  {
    titleTr: 'Harita, Arazi Verisi, Telsiz & Mesh Haberleşme',
    titleEn: 'Maps, Elevation, Radio & Mesh Communications',
    items: [
      {
        name: 'OpenStreetMap · Protomaps PMTiles · MapLibre GL · Leaflet',
        author: 'OSM Contributors · Brandon Liu · MapLibre · Volodymyr Agafonkin',
        license: 'ODbL / BSD-3-Clause / BSD-2-Clause',
        usageTr: 'Türkiye 81 il ve Dünya vektör/uydu karoları, 207.926+ POI & enkaz rotalama',
        usageEn: 'Offline Turkey & World vector/satellite tiles, POIs & obstacle-aware routing',
      },
      {
        name: 'NASA SRTM DEM · GeoNames',
        author: 'NASA / USGS · GeoNames',
        license: 'Public Domain / CC BY 4.0',
        usageTr: 'Yükseklik profili, kabartma gölgeleme, görüş hattı (LoS) ve küresel şehir dizini',
        usageEn: 'Elevation profile, hillshade terrain, line-of-sight and global place search',
      },
      {
        name: 'Meshtastic · Reticulum (RNS / LXMF) · Codec2 · ATAK CoT',
        author: 'Meshtastic · Mark Qvist · David Rowe · TAK',
        license: 'GPL-3.0 / Reticulum / LGPL-2.1',
        usageTr: 'LoRa USB/TCP köprüsü, kriptografik mesh mesajlaşma, CASEVAC ve GPX/KML/CoT',
        usageEn: 'LoRa mesh gateway, cryptographic store-and-forward, CASEVAC & CoT export',
      },
    ],
  },
  {
    titleTr: 'Uygulama Çekirdeği, Şifreleme & Arayüz Kütüphaneleri',
    titleEn: 'Runtime Stack, Cryptography & UI Libraries',
    items: [
      {
        name: 'Rust · Axum · Tokio · Wry · Tao · Ring · Rustls',
        author: 'Rust Foundation & Open-Source Maintainers',
        license: 'MIT / Apache-2.0 / ISC',
        usageTr: 'Tek dosya sunucu çekirdeği, yerel HTTPS, Ed25519 güncelleme doğrulama, native BitTorrent motoru',
        usageEn: 'Single-binary backend, local TLS, Ed25519 signed bundles & native BitTorrent engine',
      },
      {
        name: 'React · Vite · Tailwind CSS · Lucide Icons · node-qrcode · Fontsource',
        author: 'Meta · Vite · Tailwind Labs · Lucide · Soldair',
        license: 'MIT / ISC / OFL-1.1',
        usageTr: 'Tamamı paket içine gömülü, 0 harici CDN bağımlılıklı masaüstü ve mobil arayüz',
        usageEn: 'Self-contained offline UI with bundled fonts and zero external CDNs',
      },
    ],
  },
];

export function CreditsPanel({ isEn }: { isEn: boolean }) {
  return (
    <div className="space-y-4">
      <div className="tactical-panel rounded-xl p-5 space-y-2 border-l-4 border-l-[#38bdf8]">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Scale className="h-5 w-5 text-[#38bdf8]" />
            <h2 className="text-base font-bold text-[#f8fafc]">
              {isEn
                ? 'Open-Source Credits, Attributions & Acknowledgements (CREDITS.md)'
                : 'Kaynakça, Açık Kaynak Lisansları ve Teşekkürler (CREDITS.md)'}
            </h2>
          </div>
          <span className="rounded border border-[#38bdf8]/40 bg-[#38bdf8]/15 px-2.5 py-0.5 font-mono text-[10px] font-bold text-[#7bd0ff]">
            GPL-3.0 CODE · CC BY-SA 4.0 DOCS
          </span>
        </div>
        <p className="text-xs text-[#cbd5e1] leading-relaxed">
          {isEn
            ? 'SHELTER PORTAL integrates independent open-source tools, local AI engines, and public disaster datasets into a single offline workspace. All upstream tools such as IT-Tools, CyberChef, Kiwix, KoboldCpp, Whisper, Piper, PDF.js, MapLibre, OpenStreetMap, and Meshtastic remain the property of their respective authors and communities.'
            : 'SIĞINAK PORTAL; bağımsız geliştiricilerin ürettiği açık kaynak araçları, yapay zeka motorlarını ve kamu afet arşivlerini internetsiz tek bir arayüzde birleştirir. IT-Tools, CyberChef, Kiwix, KoboldCpp, Whisper, Piper, PDF.js, MapLibre, OpenStreetMap, Reticulum ve Meshtastic gibi tüm bileşenlerin mülkiyeti kendi yazarlarına ve topluluklarına aittir.'}
        </p>
      </div>

      {CREDIT_GROUPS.map((grp) => (
        <div key={grp.titleEn} className="tactical-panel rounded-xl p-4 space-y-3">
          <div className="flex items-center gap-2 text-xs font-bold uppercase tracking-wider text-[#ffc174]">
            <Layers className="h-3.5 w-3.5 text-[#f59e0b]" />
            <span>{isEn ? grp.titleEn : grp.titleTr}</span>
          </div>
          <div className="grid grid-cols-1 gap-2.5 md:grid-cols-2">
            {grp.items.map((it) => (
              <div key={it.name} className="rounded-lg border border-[#1e293b] bg-[#0b1120] p-3 text-xs space-y-1">
                <div className="flex items-center justify-between gap-2">
                  <span className="font-bold text-[#f8fafc]">{it.name}</span>
                  <span className="rounded border border-[#334155] bg-[#111827] px-1.5 py-0.5 font-mono text-[10px] text-[#56e5a9]">
                    {it.license}
                  </span>
                </div>
                <div className="font-mono text-[10px] text-[#7bd0ff]">{it.author}</div>
                <p className="text-[11px] text-[#94a3b8] leading-snug">{isEn ? it.usageEn : it.usageTr}</p>
              </div>
            ))}
          </div>
        </div>
      ))}

      <div className="tactical-panel rounded-xl p-4 space-y-2 border-l-4 border-l-[#10b981] text-xs">
        <div className="flex items-center gap-2 font-bold text-[#56e5a9]">
          <Heart className="h-4 w-4 text-[#ef4444]" />
          <span>{isEn ? 'Acknowledgements' : 'Teşekkür Mesajı'}</span>
        </div>
        <p className="text-[#cbd5e1] leading-relaxed">
          {isEn
            ? 'Deepest gratitude to CorentinTh (IT-Tools), GCHQ (CyberChef), Kiwix Foundation, LostRuins (KoboldCpp), Georgi Gerganov (llama.cpp / whisper.cpp), Michael Hansen (Piper TTS), Brandon Liu (Protomaps), Mozilla (PDF.js), P.J. Finlay (Argos Translate), Mark Qvist (Reticulum), Meshtastic, OpenStreetMap mappers, Project NOMAD, Wikimedia editors, AFAD, Turkish Red Crescent, and every open-source contributor keeping offline knowledge alive.'
            : 'Bilginin kriz anlarında özgür ve erişilebilir kalmasını sağlayan başta CorentinTh (IT-Tools), GCHQ (CyberChef), Kiwix Vakfı, LostRuins (KoboldCpp), Georgi Gerganov (llama.cpp / whisper.cpp), Michael Hansen (Piper TTS), Brandon Liu (Protomaps / PMTiles), Mozilla (PDF.js), P.J. Finlay (Argos Translate), Mark Qvist (Reticulum), Meshtastic Topluluğu, OpenStreetMap haritacıları, Project NOMAD, Vikipedi yazarları, AFAD, Türk Kızılay ve tüm açık kaynak gönüllülerine en içten teşekkürlerimizle.'}
        </p>
        <div className="pt-1 font-mono text-[10px] text-[#94a3b8] flex items-center gap-1.5">
          <ExternalLink className="h-3 w-3 text-[#38bdf8]" />
          <span>GitHub Repo File: CREDITS.md</span>
        </div>
      </div>
    </div>
  );
}

